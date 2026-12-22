//! Client process cleanup: deadline, normal exit and interruption.
#![cfg(unix)]

mod eval_support;

use eval_support::{CASE, Harness, answer, claude_session, shell_lines};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

fn alive(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid.trim()])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&out.stdout);
    // A zombie is only waiting for its new parent to reap it.
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

fn assert_all_dead(pids: &Path, count: usize) {
    sleep(Duration::from_millis(500));
    let recorded = fs::read_to_string(pids).unwrap();
    assert_eq!(recorded.lines().count(), count, "{recorded}");
    for pid in recorded.lines() {
        assert!(!alive(pid), "{pid} survived");
    }
}

fn good_session() -> String {
    shell_lines(&claude_session(&answer("unverified"), true, false))
}

#[test]
fn timeout_is_an_error_and_kills_the_process_group() {
    let harness = Harness::new();
    let pids = harness.dir.path().join("pids");
    let script = format!(
        "sleep 30 &\necho $! >> '{0}'\nbash -c 'sleep 30 & echo $! >> \"{0}\"; wait' &\n\
         echo $$ >> '{0}'\nwait",
        pids.display()
    );
    harness.client("claude", "claude-stream-json", &script);
    let started = Instant::now();
    let output = harness.run("claude", &["--timeout", "2"]);
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(harness.result()["reasons"].to_string(), r#"["timeout"]"#);
    assert_all_dead(&pids, 3);
}

#[test]
fn a_helper_left_behind_on_normal_exit_is_killed_promptly() {
    let harness = Harness::new();
    let pids = harness.dir.path().join("pids");
    let script = format!(
        "sleep 30 &\necho $! >> '{}'\n{}",
        pids.display(),
        good_session()
    );
    harness.client("claude", "claude-stream-json", &script);
    let started = Instant::now();
    let output = harness.run("claude", &["--timeout", "60"]);
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_all_dead(&pids, 1);
}

#[test]
fn a_pipe_held_outside_the_group_does_not_stall_the_run() {
    let harness = Harness::new();
    let pids = harness.dir.path().join("pids");
    // `set -m` gives the helper its own group, which is outside the guarantee.
    let script = format!(
        "set -m\nsleep 30 &\necho $! >> '{}'\nset +m\n{}",
        pids.display(),
        good_session()
    );
    harness.client("claude", "claude-stream-json", &script);
    let started = Instant::now();
    let output = harness.run("claude", &["--timeout", "60"]);
    let elapsed = started.elapsed();
    let pid = fs::read_to_string(&pids).unwrap();
    drop(Command::new("kill").arg(pid.trim()).status());
    assert!(elapsed < Duration::from_secs(15), "{elapsed:?}");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn interrupt_and_terminate_stop_clients_and_remove_temp_dirs() {
    for signal in ["-INT", "-TERM", "-HUP", "-QUIT"] {
        let harness = Harness::new();
        let pids = harness.dir.path().join("pids");
        let cwd = harness.dir.path().join("cwd");
        let script = format!(
            "pwd > '{}'\nsleep 30 &\necho $! >> '{1}'\necho $$ >> '{1}'\nwait",
            cwd.display(),
            pids.display()
        );
        harness.client("claude", "claude-stream-json", &script);
        let out = harness.out();
        let temp_root = harness.dir.path().join("tmp");
        fs::create_dir(&temp_root).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_oss-agent-eval"))
            .arg("--root")
            .arg(harness.dir.path())
            .args([
                "run",
                "--client",
                "claude",
                "--case",
                CASE,
                "--timeout",
                "60",
            ])
            .args([
                "--server",
                env!("CARGO_BIN_EXE_oss-agent-toolkit-mcp"),
                "--out",
            ])
            .arg(&out)
            .env("TMPDIR", &temp_root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while fs::read_to_string(&pids).map_or(0, |s| s.lines().count()) < 2 {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "client not started"
            );
            sleep(Duration::from_millis(50));
        }
        let kill = Command::new("kill")
            .args([signal, &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        let status = child.wait().unwrap();
        assert!(
            status.code().is_some_and(|c| c != 0),
            "{signal}: {status:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(25));
        assert_all_dead(&pids, 2);
        let work = fs::read_to_string(&cwd).unwrap();
        let temp = Path::new(work.trim()).parent().unwrap();
        assert!(!temp.exists(), "{signal}: temp dir left behind");
        let leftover = fs::read_dir(&temp_root).unwrap().count();
        assert_eq!(leftover, 0, "{signal}: temp dirs left behind");
        assert!(!out.join("results.json").exists());
    }
}
