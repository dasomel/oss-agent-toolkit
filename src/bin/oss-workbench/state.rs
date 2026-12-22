//! Workbench state: one append-only JSONL audit log, which is also the only record store.
//!
//! D1: proposals are derived by replaying the log, so a record and its audit entry cannot
//! diverge. An exclusive file lock is held for the whole command, which serialises writers.
//! Cost: every command reads the full log. Escape hatch: a database with transactions.

use crate::{
    proposal::{Proposal, Status},
    request::Kind,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    env,
    ffi::OsString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
};

const LOG_FILE: &str = "audit.jsonl";
const MAX_LINK_HOPS: usize = 40;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Create,
    Approve,
    Reject,
    Export,
}

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub action: Action,
    pub id: String,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<Proposal>,
}

impl Event {
    pub fn new(action: Action, id: &str) -> Self {
        Self {
            action,
            id: id.to_string(),
            at: jiff::Timestamp::now().to_string(),
            reviewer: None,
            reason: None,
            proposal: None,
        }
    }
}

pub struct Record {
    pub proposal: Proposal,
    pub status: Status,
    pub created_at: String,
    pub decision: Option<Event>,
}

pub struct Store {
    log: File,
    committed: u64,
    pub records: BTreeMap<String, Record>,
}

/// Resolves every symlink, including dangling ones, for a path that may not exist yet.
fn resolve(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| format!("Invalid state path: {e}"))?;
    let split = |p: &Path| -> Vec<OsString> {
        p.components()
            .map(|c| c.as_os_str().to_os_string())
            .collect()
    };
    let mut pending: VecDeque<OsString> = split(&absolute).into();
    let mut resolved = PathBuf::new();
    let mut hops = 0;
    while let Some(part) = pending.pop_front() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                resolved.pop();
            }
            Some(Component::CurDir) | None => {}
            _ => {
                resolved.push(&part);
                if let Ok(target) = fs::read_link(&resolved) {
                    hops += 1;
                    if hops > MAX_LINK_HOPS {
                        return Err("Too many symlinks in the state path.".into());
                    }
                    resolved.pop();
                    for component in split(&target).into_iter().rev() {
                        pending.push_front(component);
                    }
                }
            }
        }
    }
    Ok(resolved)
}

/// Returns the state directory only if it lies outside the OpenForge checkout.
/// Identity is compared by device and inode, so case-insensitive spellings are caught.
fn state_dir(openforge: &Path) -> Result<PathBuf, String> {
    let configured = env::var_os("OSS_WORKBENCH_STATE_DIR")
        .filter(|v| !v.is_empty())
        .ok_or("Set OSS_WORKBENCH_STATE_DIR to a directory outside the OpenForge checkout.")?;
    let dir = resolve(Path::new(&configured))?;
    let root = fs::metadata(openforge).map_err(|e| format!("Unable to inspect OpenForge: {e}"))?;
    let inside = dir
        .ancestors()
        .filter_map(|a| fs::metadata(a).ok())
        .any(|m| (m.dev(), m.ino()) == (root.dev(), root.ino()));
    if inside {
        return Err("Refusing: OSS_WORKBENCH_STATE_DIR resolves inside the OpenForge root.".into());
    }
    Ok(dir)
}

fn id_number(id: &str) -> Option<u64> {
    let digits = id.strip_prefix("p-")?;
    digits.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
    digits.parse().ok()
}

/// Opens the log and verifies the opened handle before anything can write to it.
/// A symlink is never followed, and a hard link (possibly into OpenForge) is refused.
fn open_log(path: &Path) -> Result<File, String> {
    let fail = |e: std::io::Error| format!("Unable to open Workbench state: {e}");
    let refuse = || "Refusing: the audit log is not a regular file without hard links.".to_string();
    let mut options = OpenOptions::new();
    options.read(true).append(true).mode(0o600);
    let log = loop {
        match fs::symlink_metadata(path) {
            Ok(found) if found.is_file() => break options.open(path).map_err(fail)?,
            Ok(_) => return Err(refuse()),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                match options.clone().create_new(true).open(path) {
                    Ok(log) => break log,
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(fail(e)),
                }
            }
            Err(e) => return Err(fail(e)),
        }
    };
    let opened = log.metadata().map_err(fail)?;
    let named = fs::symlink_metadata(path).map_err(fail)?;
    let same = (opened.dev(), opened.ino()) == (named.dev(), named.ino());
    if !same || !opened.is_file() || opened.nlink() != 1 {
        return Err(refuse());
    }
    Ok(log)
}

impl Store {
    pub fn open(openforge: &Path) -> Result<Self, String> {
        let dir = state_dir(openforge)?;
        let fail = |e: std::io::Error| format!("Unable to open Workbench state: {e}");
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(fail)?;
        let mut log = open_log(&dir.join(LOG_FILE))?;
        log.lock().map_err(fail)?;
        let mut bytes = Vec::new();
        log.read_to_end(&mut bytes).map_err(fail)?;
        // A crash can leave a final line without its newline; that event never committed.
        let committed = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let mut store = Self {
            log,
            committed: committed as u64,
            records: BTreeMap::new(),
        };
        for (number, line) in bytes[..committed].split(|b| *b == b'\n').enumerate() {
            if line.is_empty() {
                continue;
            }
            let corrupt = || format!("Audit log is corrupt at line {}.", number + 1);
            let event: Event = serde_json::from_slice(line).map_err(|_| corrupt())?;
            store.check(&event).ok_or_else(corrupt)?;
            store.commit(event);
        }
        Ok(store)
    }

    /// Whether `event` is complete and a legal transition from the current state.
    fn check(&self, event: &Event) -> Option<()> {
        let filled = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.trim().is_empty());
        id_number(&event.id)?;
        if event.at.is_empty() {
            return None;
        }
        let status = self.records.get(&event.id).map(|r| r.status);
        let legal = match event.action {
            Action::Create => {
                let proposal = event.proposal.as_ref()?;
                let request = &proposal.request;
                status.is_none()
                    && !request.rationale.trim().is_empty()
                    && !request.evidence.is_empty()
                    && !proposal.base.snapshot.is_empty()
                    && (request.kind == Kind::Add || proposal.before.is_some())
            }
            Action::Approve | Action::Reject => {
                status == Some(Status::Proposed) && filled(&event.reviewer) && filled(&event.reason)
            }
            Action::Export => status == Some(Status::Approved),
        };
        legal.then_some(())
    }

    /// Applies an event that `check` accepted.
    fn commit(&mut self, mut event: Event) {
        match event.action {
            Action::Create => {
                if let Some(proposal) = event.proposal.take() {
                    let record = Record {
                        proposal,
                        status: Status::Proposed,
                        created_at: event.at,
                        decision: None,
                    };
                    self.records.insert(event.id, record);
                }
            }
            Action::Approve | Action::Reject => {
                if let Some(record) = self.records.get_mut(&event.id) {
                    record.status = if event.action == Action::Approve {
                        Status::Approved
                    } else {
                        Status::Rejected
                    };
                    record.decision = Some(event);
                }
            }
            Action::Export => {}
        }
    }

    /// One past the highest id, so a missing record never causes reuse of a later one.
    pub fn next_id(&self) -> Result<String, String> {
        let highest = self.records.keys().filter_map(|id| id_number(id)).max();
        let next = highest.unwrap_or(0).checked_add(1);
        next.map(|n| format!("p-{n}"))
            .ok_or_else(|| "Proposal ids are exhausted.".into())
    }

    pub fn append(&mut self, event: Event) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Unable to write the audit log: {e}");
        self.check(&event).ok_or("Invalid state transition.")?;
        let mut line = serde_json::to_vec(&event).map_err(|e| e.to_string())?;
        line.push(b'\n');
        // Drop only an uncommitted tail left by a crash, never a complete line.
        if self.log.metadata().map_err(fail)?.len() > self.committed {
            self.log.set_len(self.committed).map_err(fail)?;
        }
        self.log.write_all(&line).map_err(fail)?;
        self.log.sync_data().map_err(fail)?;
        self.committed += line.len() as u64;
        self.commit(event);
        Ok(())
    }

    /// Ids are generated (`p-N`) and only ever used as map keys, never as paths.
    pub fn record(&self, id: &str) -> Result<&Record, String> {
        if id_number(id).is_none() {
            return Err("Invalid proposal id; expected the form p-1.".into());
        }
        self.records
            .get(id)
            .ok_or_else(|| format!("Unknown proposal: {id}"))
    }
}
