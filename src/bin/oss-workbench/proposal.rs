//! Proposal validation and lifecycle: proposed -> approved | rejected, decisions are final.

use crate::{
    Source, patch,
    request::{Request, clean, validate},
    state::{Action, Event, Record, Store},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io::Read, path::Path};

pub const RELATIONSHIPS: &str = "portfolio/relationships.json";
const MAX_PROPOSAL_BYTES: u64 = 64 * 1024;
const LABEL: &str = "PROPOSAL - NOT CANONICAL until merged into OpenForge";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Proposed,
    Approved,
    Rejected,
}

/// The exact relationships source the proposal was written against.
#[derive(Serialize, Deserialize)]
pub struct Base {
    pub commit: Option<String>,
    pub working_tree: Option<String>,
    pub snapshot: String,
}

#[derive(Serialize, Deserialize)]
pub struct Proposal {
    pub request: Request,
    pub before: Option<Value>,
    pub base: Base,
}

/// Reads the raw source. The library load runs first and enforces path and size limits.
fn snapshot(source: &Source) -> Result<String, String> {
    source
        .ontology
        .relationships(None)
        .map_err(|e| e.to_string())?;
    fs::read_to_string(source.root.join(RELATIONSHIPS))
        .map_err(|e| format!("Unable to read {RELATIONSHIPS}: {e}"))
}

/// Reads the proposal before any lock is taken, so a slow input cannot block others.
pub fn read_request(file: &Path) -> Result<Request, String> {
    let fail = |e: std::io::Error| format!("Unable to read the proposal file: {e}");
    let regular = |m: fs::Metadata| {
        m.is_file()
            .then_some(())
            .ok_or("The proposal file must be a regular file.")
    };
    // Checked before opening, because opening a FIFO blocks.
    regular(fs::metadata(file).map_err(fail)?)?;
    let handle = fs::File::open(file).map_err(fail)?;
    regular(handle.metadata().map_err(fail)?)?;
    let mut bytes = Vec::new();
    handle
        .take(MAX_PROPOSAL_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() as u64 > MAX_PROPOSAL_BYTES {
        return Err("The proposal file is too large.".into());
    }
    let request: Request =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid proposal: {e}"))?;
    request.check_input()?;
    Ok(request)
}

pub fn propose(source: &Source, store: &mut Store, request: Request) -> Result<Value, String> {
    let snapshot = snapshot(source)?;
    let before = validate(source, &request)?;
    // A stale proposal can no longer be applied, so it does not block a new one.
    let pending = store.records.values().any(|r| {
        r.proposal.request.same_edge(&request)
            && r.status != Status::Rejected
            && r.proposal.base.snapshot == snapshot
    });
    if pending {
        return Err("Duplicate: an open proposal already covers that relationship.".into());
    }
    let provenance = source.ontology.source_provenance();
    let text = |key: &str| provenance[key].as_str().map(str::to_owned);
    let id = store.next_id()?;
    // A change that cannot become a patch must fail here, not after approval.
    patch::apply(&snapshot, &request)?;
    let mut event = Event::new(Action::Create, &id);
    event.proposal = Some(Proposal {
        request,
        before,
        base: Base {
            commit: text("commit"),
            working_tree: text("working_tree"),
            snapshot,
        },
    });
    store.append(event)?;
    show(store, &id)
}

fn summary(id: &str, record: &Record) -> Value {
    let request = &record.proposal.request;
    json!({"id":id,"state":record.status,"kind":request.kind,"source":request.source,
        "target":request.target,"type":request.relation,"status":request.status,
        "created_at":record.created_at})
}

pub fn list(store: &Store) -> Value {
    let mut ids: Vec<&String> = store.records.keys().collect();
    ids.sort_by_key(|id| (id.len(), id.as_str()));
    let items: Vec<Value> = ids
        .into_iter()
        .map(|id| summary(id, &store.records[id]))
        .collect();
    json!({"label":LABEL,"proposals":items})
}

pub fn show(store: &Store, id: &str) -> Result<Value, String> {
    let record = store.record(id)?;
    let Proposal {
        request,
        before,
        base,
    } = &record.proposal;
    let mut after = match before {
        Some(current) => current.clone(),
        None => json!({"source":request.source,"target":request.target,"type":request.relation,
            "impact":request.impact,"scope":request.scope}),
    };
    after["status"] = json!(request.status);
    if let Some(url) = request.evidence_url() {
        after["evidence"] = json!(url);
    } else if !request.needs_evidence()
        && let Some(edge) = after.as_object_mut()
    {
        edge.remove("evidence");
    }
    let decision = record.decision.as_ref().map(|d| {
        json!({"decision":d.action,"reviewer":d.reviewer,"reviewer_identity":"self-asserted",
            "reason":d.reason,"at":d.at})
    });
    Ok(
        json!({"label":LABEL,"id":id,"state":record.status,"created_at":record.created_at,
        "diff":{"kind":request.kind,"before":before,"after":after},
        "rationale":request.rationale,"evidence":request.evidence,
        "base":{"file":RELATIONSHIPS,"commit":base.commit,"working_tree":base.working_tree},
        "decision":decision}),
    )
}

pub fn decide(
    source: &Source,
    store: &mut Store,
    id: &str,
    approve: bool,
    reviewer: &str,
    reason: &str,
) -> Result<Value, String> {
    let record = store.record(id)?;
    let status = record.status;
    if status != Status::Proposed {
        return Err(format!("{id} is already {status:?}; decisions are final.",));
    }
    // Rejection must stay possible when the source has moved on or is unreadable.
    if approve && snapshot(source)? != record.proposal.base.snapshot {
        return Err(format!(
            "Stale: {RELATIONSHIPS} changed since {id} was proposed; only reject is possible."
        ));
    }
    clean(reviewer)?;
    clean(reason)?;
    if reviewer.trim().is_empty() || reason.trim().is_empty() {
        return Err("Reviewer and reason must not be empty.".into());
    }
    let action = if approve {
        Action::Approve
    } else {
        Action::Reject
    };
    let mut event = Event::new(action, id);
    event.reviewer = Some(reviewer.trim().to_string());
    event.reason = Some(reason.trim().to_string());
    store.append(event)?;
    show(store, id)
}

/// Every refusal returns before the export event is appended.
pub fn export(source: &Source, store: &mut Store, id: &str) -> Result<String, String> {
    let record = store.record(id)?;
    if record.status != Status::Approved {
        return Err(format!(
            "Only approved proposals can be exported; {id} is not."
        ));
    }
    let Proposal { request, base, .. } = &record.proposal;
    let current = snapshot(source)?;
    if current != base.snapshot {
        return Err(format!(
            "Stale: {RELATIONSHIPS} changed since {id} was proposed. Propose it again."
        ));
    }
    validate(source, request)?;
    let changed = patch::apply(&current, request)?;
    let diff = patch::unified(RELATIONSHIPS, &current, &changed);
    store.append(Event::new(Action::Export, id))?;
    Ok(diff)
}
