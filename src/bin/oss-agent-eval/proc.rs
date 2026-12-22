//! Child process execution with a deadline and whole-tree cleanup.

use crate::interrupt::interrupted;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const MAX_CAPTURE: usize = 16 * 1024 * 1024;

pub struct Captured {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

fn drain(mut pipe: impl Read + Send + 'static) -> (Arc<Mutex<Vec<u8>>>, mpsc::Receiver<()>) {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let (done, finished) = mpsc::channel();
    let sink = Arc::clone(&buffer);
    thread::spawn(move || {
        let mut chunk = [0_u8; 8192];
        while let Ok(n @ 1..) = pipe.read(&mut chunk) {
            let Ok(mut data) = sink.lock() else { break };
            // Keep reading past the cap so the child never blocks on a full pipe.
            let room = MAX_CAPTURE.saturating_sub(data.len());
            data.extend_from_slice(&chunk[..n.min(room)]);
        }
        // The receiver may have given up already; nothing to report then.
        let _ = done.send(());
    });
    (buffer, finished)
}

fn text(buffer: &Mutex<Vec<u8>>) -> String {
    buffer
        .lock()
        .map(|data| String::from_utf8_lossy(&data).into_owned())
        .unwrap_or_default()
}

/// True once the child has exited. It is deliberately left unreaped, so its
/// pid, which is also its group id, cannot be reused before the group is killed.
fn exited(child: &mut Child) -> Result<bool, String> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(Pid::from_child(child)), options)
        .map(|status| status.is_some())
        .map_err(|e| format!("cannot observe the client: {e}"))
}

/// Kills the child's process group. Must be called before the child is reaped.
/// A helper that leaves the group (for example with setsid) is not covered.
fn kill_group(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};

    // Fails harmlessly when only the exited leader remains.
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
}

pub fn run(command: &mut Command, timeout: Duration) -> Result<Captured, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("child pipes unavailable".into());
    };
    let (stdout, stdout_done) = drain(out);
    let (stderr, stderr_done) = drain(err);
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let observed = loop {
        match exited(&mut child) {
            Ok(false) => {}
            other => break other.map(|_| ()),
        }
        if interrupted() {
            break Ok(());
        }
        if Instant::now() >= deadline {
            timed_out = true;
            break Ok(());
        }
        thread::sleep(Duration::from_millis(20));
    };
    kill_group(&mut child);
    let status = child.wait().map_err(|e| e.to_string())?;
    observed?;
    // The group is gone, so pipes close now unless a detached helper holds them.
    let grace = Instant::now() + Duration::from_secs(1);
    for done in [stdout_done, stderr_done] {
        let _ = done.recv_timeout(grace.saturating_duration_since(Instant::now()));
    }
    Ok(Captured {
        stdout: text(&stdout),
        stderr: text(&stderr),
        exit_code: status.code(),
        timed_out,
    })
}
