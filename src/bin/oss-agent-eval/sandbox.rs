//! Temporary directories, the fixture copy and the server probe.

use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // Opaque: the client sees this path, so it must not hint at the case.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, Ordering::SeqCst);
        let name = format!("oat-{}-{nanos}-{serial}", std::process::id());
        let path = env::temp_dir().join(name);
        fs::create_dir(&path).map_err(|e| format!("cannot create temp dir: {e}"))?;
        fs::canonicalize(&path).map(Self).map_err(|e| e.to_string())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Best effort: a leftover temp dir holds only synthetic data.
        drop(fs::remove_dir_all(&self.0));
    }
}

pub fn copy_fixture(from: &Path, to: &Path) -> Result<(), String> {
    let target = to.join("portfolio");
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(from.join("portfolio")).map_err(|e| format!("fixture: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        fs::copy(entry.path(), target.join(entry.file_name())).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// MCP initialize against the server itself: clients do not report its version.
/// Also proves the fixture passes the server's startup validation.
pub fn server_version(server: &Path, fixture: &Path) -> Result<String, String> {
    let mut child = Command::new(server)
        .env("OPENFORGE_REPO_PATH", fixture)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start --server: {e}"))?;
    let request = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"oss-agent-eval","version":env!("CARGO_PKG_VERSION")}}});
    let (send, receive) = mpsc::channel();
    let mut stdin = child.stdin.take();
    if let Some(stdin) = stdin.as_mut() {
        writeln!(stdin, "{request}").map_err(|e| format!("server closed stdin: {e}"))?;
    }
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || {
            let mut line = String::new();
            if BufReader::new(stdout).read_line(&mut line).is_ok() {
                drop(send.send(line));
            }
        });
    }
    let line = receive.recv_timeout(Duration::from_secs(10));
    drop(child.kill());
    drop(child.wait());
    let response: Value = line
        .ok()
        .and_then(|l| serde_json::from_str(&l).ok())
        .ok_or("server did not answer MCP initialize; check --server and the fixture")?;
    let info = &response["result"]["serverInfo"];
    match (info["name"].as_str(), info["version"].as_str()) {
        (Some(name), Some(version)) => Ok(format!("{name} {version}")),
        _ => Err("server initialize response has no serverInfo".into()),
    }
}
