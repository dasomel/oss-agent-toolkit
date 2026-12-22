//! Hostile input, hostile state files, staleness, and audit-log integrity.

mod workbench_lab;

use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use workbench_lab::*;

fn audit(lab: &Lab) -> std::path::PathBuf {
    lab.state().join("audit.jsonl")
}

fn refuse(lab: &Lab, proposal: &Value, because: &str) {
    lab.refused(&["propose", "--file", &lab.file(proposal)], because);
}

fn change_source(lab: &Lab) {
    let changed = SOURCE.replace("2026-12-20", "2026-12-21");
    fs::write(lab.openforge().join(RELATIONSHIPS), changed).unwrap();
}

#[test]
fn a_hardlinked_audit_log_is_never_written() {
    let lab = Lab::new();
    fs::create_dir(lab.state()).unwrap();
    // No trailing newline: a naive open would truncate the whole file as a torn write.
    let victim = lab.openforge().join("portfolio/notes.txt");
    fs::write(&victim, "canonical content").unwrap();
    fs::hard_link(&victim, audit(&lab)).unwrap();
    let before = lab.tree();
    refuse(&lab, &status_change(), "hard link");
    assert_eq!(lab.tree(), before);
}

#[test]
fn a_stale_proposal_cannot_be_approved_and_does_not_block() {
    let lab = Lab::new();
    lab.propose(&status_change());
    change_source(&lab);
    let approve = ["decide", "p-1", "--approve", "--reviewer", "a"];
    lab.refused(&[&approve[..], &["--reason", "r"]].concat(), "Stale");
    assert_eq!(lab.propose(&status_change())["id"], "p-2");
    lab.decide("p-1", "--reject");
}

#[test]
fn a_lost_line_cannot_produce_a_duplicate_id() {
    let lab = Lab::new();
    lab.propose(&status_change());
    lab.propose(&addition());
    let log = lab.log();
    let second = log.lines().nth(1).unwrap();
    fs::write(audit(&lab), format!("{second}\n")).unwrap();
    assert_eq!(lab.propose(&status_change())["id"], "p-3");
    lab.ok(&["list"]);
}

#[test]
fn replay_requires_the_mandatory_fields() {
    let lab = Lab::new();
    lab.propose(&status_change());
    lab.decide("p-1", "--approve");
    let log = lab.log();
    for (line, key) in [(1, "reviewer"), (1, "reason"), (1, "at"), (0, "proposal")] {
        let mut events: Vec<Value> = log
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        events[line][key] = json!(if key == "proposal" { None } else { Some("") });
        let text: String = events.iter().map(|e| format!("{e}\n")).collect();
        fs::write(audit(&lab), text).unwrap();
        lab.refused(&["list"], "corrupt at line");
    }
}

#[test]
fn a_fifo_or_oversized_input_is_refused_without_holding_the_lock() {
    let lab = Lab::new();
    let fifo = lab.dir.path().join("fifo");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let mut child = lab
        .command(&lab.state(), &["propose", "--file", fifo.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            break None;
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(!status.expect("propose hung on a FIFO").success());
    let mut big = addition();
    big["rationale"] = json!("x".repeat(70_000));
    refuse(&lab, &big, "too large");
    assert!(!lab.state().exists(), "bad input must not reach the state");
}

#[test]
fn impact_and_self_edges_follow_openforge_rules() {
    let lab = Lab::new();
    let mut proposal = addition();
    proposal["impact"] = json!("critical");
    refuse(&lab, &proposal, "impact must be one of");
    let mut proposal = addition();
    proposal["target"] = proposal["source"].clone();
    refuse(&lab, &proposal, "cannot relate to itself");
}

#[test]
fn control_and_bidi_characters_are_refused_everywhere() {
    let lab = Lab::new();
    // C0, DEL, C1, right-to-left override, isolate, and mark.
    for bad in ["\n", "\u{7f}", "\u{9b}", "\u{202e}", "\u{2066}", "\u{200f}"] {
        for key in ["source", "type", "status", "scope", "rationale"] {
            let mut proposal = addition();
            proposal[key] = json!(format!("a{bad}b"));
            refuse(&lab, &proposal, "control or bidirectional");
        }
        let mut proposal = addition();
        proposal["evidence"] = json!([format!("a{bad}b")]);
        refuse(&lab, &proposal, "control or bidirectional");
    }
    lab.propose(&status_change());
    for (reviewer, reason) in [("a\u{202e}", "ok"), ("a", "o\u{1b}k")] {
        let args = ["decide", "p-1", "--approve", "--reviewer", reviewer];
        lab.refused(
            &[&args[..], &["--reason", reason]].concat(),
            "control or bidirectional",
        );
    }
    lab.refused(&["review", "--project", "a\u{202e}"], "control or");
    assert_eq!(lab.actions(), ["create"]);
}

#[test]
fn evidence_urls_are_strictly_github_https() {
    let lab = Lab::new();
    for url in [
        "http://github.com/a/b",
        "https://user@github.com/a/b",
        "https://github.com:443/a/b",
        "https://github.com.evil.example/a/b",
        "https://example.com/a",
        "https://github.com/a/../../b",
        "https://github.com/a/b?token=x",
        "https://github.com/a/b#x",
        "https://github.com/a b",
        "https://github.com/",
        "HTTPS://github.com/a/b",
    ] {
        let mut proposal = addition();
        proposal["evidence"] = json!([url]);
        refuse(&lab, &proposal, "Invalid evidence URL");
    }
}

#[test]
fn a_failed_audit_write_during_export_prints_nothing() {
    let lab = Lab::new();
    lab.propose(&status_change());
    lab.decide("p-1", "--approve");
    // A zero file-size limit makes the append fail after the log opened successfully.
    let output = Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" export p-1"])
        .arg(env!("CARGO_BIN_EXE_oss-workbench"))
        .env("OPENFORGE_REPO_PATH", lab.openforge())
        .env("OSS_WORKBENCH_STATE_DIR", lab.state())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("audit log"), "{stderr}");
    assert!(output.stdout.is_empty());
    assert_eq!(lab.actions(), ["create", "approve"]);
}

#[test]
fn concurrent_proposals_and_decisions_stay_consistent() {
    let lab = Lab::new();
    lab.propose(&status_change());
    let edges = [
        ("sample-platform", "sample-consumer", "consumes"),
        ("sample-platform", "sample-consumer", "consumes"),
        ("sample-consumer", "sample-platform", "consumes"),
    ];
    let mut commands = Vec::new();
    for (i, (source, target, kind)) in edges.into_iter().enumerate() {
        let mut proposal = addition();
        proposal["source"] = json!(source);
        proposal["target"] = json!(target);
        proposal["type"] = json!(kind);
        if source == "sample-consumer" {
            proposal = status_change();
            proposal["type"] = json!("consumes");
        }
        let path = lab.dir.path().join(format!("c{i}.json"));
        fs::write(&path, proposal.to_string()).unwrap();
        let args = ["propose", "--file", path.to_str().unwrap()];
        commands.push(lab.command(&lab.state(), &args));
    }
    for verdict in ["--approve", "--reject"] {
        let args = ["decide", "p-1", verdict, "--reviewer", "r", "--reason", "x"];
        commands.push(lab.command(&lab.state(), &args));
    }
    let children: Vec<_> = commands
        .into_iter()
        .map(|mut c| {
            c.stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        child.wait().unwrap();
    }
    lab.ok(&["list"]);
    let actions = lab.actions();
    let count = |a: &str| actions.iter().filter(|x| *x == a).count();
    // One of the two identical additions wins; the change duplicates p-1 unless it was rejected.
    assert!((2..=3).contains(&count("create")), "{actions:?}");
    assert_eq!(count("approve") + count("reject"), 1, "{actions:?}");
}
