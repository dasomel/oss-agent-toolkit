//! Checkout provenance from `git`, without reading the checkout's own configuration.
//!
//! Git runs against a throwaway git directory that holds our config and links to the checkout's
//! objects and refs. Nothing the checkout's config names (filters, fsmonitor, includes,
//! excludes files, remotes) is ever consulted.

use crate::files::read_regular;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

/// Shared by every git call of one provenance request.
const DEADLINE: Duration = Duration::from_secs(3);
const SMALL_FILE: u64 = 4096;
const CONFIG: &str =
    "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tprecomposeunicode = true\n";

struct Repository<'a> {
    work_tree: &'a Path,
    index: PathBuf,
    shadow: TempDir,
    until: Instant,
}

fn small_text(path: &Path) -> Option<String> {
    String::from_utf8(read_regular(path, SMALL_FILE).ok()?).ok()
}

/// The git directory of `root` itself; parent directories are never searched.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    // Linked worktrees and submodules have a `gitdir:` pointer file.
    let pointer = small_text(&dot_git)?;
    Some(root.join(pointer.strip_prefix("gitdir:")?.trim()))
}

impl<'a> Repository<'a> {
    fn open(root: &'a Path) -> Option<Self> {
        let git_dir = git_dir(root)?;
        let common = small_text(&git_dir.join("commondir"))
            .map_or_else(|| git_dir.clone(), |path| git_dir.join(path.trim()));
        let shadow = tempfile::tempdir().ok()?;
        fs::write(shadow.path().join("config"), CONFIG).ok()?;
        fs::write(
            shadow.path().join("HEAD"),
            small_text(&git_dir.join("HEAD"))?,
        )
        .ok()?;
        for name in ["objects", "refs", "packed-refs", "info", "shallow"] {
            let target = common.join(name);
            if target.exists() {
                symlink(fs::canonicalize(target).ok()?, shadow.path().join(name)).ok()?;
            }
        }
        Some(Self {
            work_tree: root,
            index: git_dir.join("index"),
            shadow,
            until: Instant::now() + DEADLINE,
        })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        // Inherited GIT_* variables could point at another repository or inject config.
        for (name, _) in env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        command
            // The user's global config may enable the fsmonitor daemon; never start it.
            .args(["-c", "core.fsmonitor=false"])
            .arg("--git-dir")
            .arg(self.shadow.path())
            .arg("--work-tree")
            .arg(self.work_tree)
            .args(args)
            .current_dir(self.work_tree)
            .env("GIT_INDEX_FILE", &self.index)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "none")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        command
    }

    /// Trimmed stdout of a successful run, or `None` on failure or at the deadline.
    fn run(&self, args: &[&str]) -> Option<String> {
        let mut child = self.command(args).spawn().ok()?;
        let mut stdout = child.stdout.take()?;
        let (sender, receiver) = mpsc::channel();
        // Drain on another thread so a large output cannot fill the pipe and stall git.
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = stdout.read_to_end(&mut bytes).map(|_| bytes);
            let _ = sender.send(read);
        });
        let remaining = self.until.saturating_duration_since(Instant::now());
        let output = receiver.recv_timeout(remaining).ok().and_then(Result::ok);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if output.is_some() && Instant::now() < self.until => {
                    thread::sleep(Duration::from_millis(2));
                }
                _ => {
                    // Both can only fail if the child is already gone.
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        status?.success().then_some(())?;
        Some(String::from_utf8_lossy(&output?).trim().to_string())
    }
}

pub(crate) fn checkout(root: &Path) -> Value {
    let mut commit = None;
    let mut branch = None;
    let mut working_tree = "unknown";
    let is_checkout = root.join(".git").exists();
    if let Some(repository) = is_checkout.then(|| Repository::open(root)).flatten() {
        commit = repository
            .run(&["rev-parse", "--verify", "HEAD"])
            .filter(|s| !s.is_empty());
        branch = repository
            .run(&["branch", "--show-current"])
            .filter(|s| !s.is_empty());
        // `dirty` keeps git from looking inside submodule worktrees.
        working_tree = match repository.run(&["status", "--porcelain", "--ignore-submodules=dirty"])
        {
            Some(status) if status.is_empty() => "clean",
            Some(_) => "modified",
            None => "unknown",
        };
    }
    let revision_status = match (&commit, is_checkout) {
        (Some(_), _) => "identified",
        (None, true) => "unavailable",
        (None, false) => "not-a-git-checkout",
    };
    json!({"repository": "dasomel/openforge", "commit": commit, "branch": branch,
        "working_tree": working_tree, "revision_status": revision_status})
}
