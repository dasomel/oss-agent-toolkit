//! Refusals: concurrency, crashes, stale bases, bad input, and state inside OpenForge.

mod workbench_lab;

use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink};
use workbench_lab::*;

#[test]
fn concurrent_decisions_record_exactly_one() {
    let lab = Lab::new();
    lab.propose(&status_change());
    let children: Vec<_> = (0..6)
        .map(|i| {
            let verdict = ["--approve", "--reject"][i % 2];
            let args = ["decide", "p-1", verdict, "--reviewer", "r", "--reason", "x"];
            let mut command = lab.command(&lab.state(), &args);
            command.stdout(std::process::Stdio::null());
            command.stderr(std::process::Stdio::null());
            command.spawn().unwrap()
        })
        .collect();
    let winners = children
        .into_iter()
        .map(|mut c| c.wait().unwrap())
        .filter(|s| s.success())
        .count();
    assert_eq!(winners, 1);
    assert_eq!(lab.actions().len(), 2);
}

#[test]
fn a_torn_write_is_discarded_and_corruption_fails_closed() {
    let lab = Lab::new();
    lab.propose(&status_change());
    let committed = lab.log();
    let path = lab.state().join("audit.jsonl");
    fs::write(&path, format!("{committed}{{\"action\":\"appr")).unwrap();
    lab.decide("p-1", "--approve");
    assert_eq!(lab.actions(), ["create", "approve"]);
    fs::write(&path, format!("{committed}garbage\n")).unwrap();
    lab.refused(&["list"], "corrupt at line 2");
}

#[test]
fn stale_base_is_refused_without_logging_an_export() {
    let lab = Lab::new();
    lab.propose(&status_change());
    lab.decide("p-1", "--approve");
    let changed = SOURCE.replace("2026-12-20", "2026-12-21");
    fs::write(lab.openforge().join(RELATIONSHIPS), changed).unwrap();
    lab.refused(&["export", "p-1"], "Stale");
    assert_eq!(lab.actions(), ["create", "approve"]);
}

#[test]
fn invalid_proposals_are_not_stored() {
    let lab = Lab::new();
    let cases: [(&str, Value, &str); 8] = [
        ("source", json!("ghost"), "Unknown project"),
        ("type", json!("owns"), "Unknown relationship type"),
        ("status", json!("done"), "Unknown relationship status"),
        ("rationale", json!("  "), "rationale"),
        ("evidence", json!([]), "evidence"),
        ("impact", Value::Null, "impact and scope"),
        ("kind", json!("remove"), "Invalid proposal"),
        ("owner", json!("x"), "Invalid proposal"),
    ];
    for (key, value, because) in cases {
        let mut proposal = addition();
        proposal[key] = value;
        lab.refused(&["propose", "--file", &lab.file(&proposal)], because);
    }
    let mut existing = status_change();
    existing["kind"] = json!("add");
    existing["impact"] = json!("low");
    existing["scope"] = json!("fixture");
    lab.refused(
        &["propose", "--file", &lab.file(&existing)],
        "already exists",
    );
    let mut unchanged = status_change();
    unchanged["status"] = json!("implemented");
    lab.refused(
        &["propose", "--file", &lab.file(&unchanged)],
        "already has that",
    );
    assert_eq!(lab.log(), "");
    lab.propose(&addition());
    lab.refused(
        &["propose", "--file", &lab.file(&addition())],
        "open proposal",
    );
    assert_eq!(lab.actions(), ["create"]);
}

#[test]
fn hostile_ids_are_refused() {
    let lab = Lab::new();
    for id in ["../p-1", "p-../../etc", "/etc/passwd", "p-"] {
        lab.refused(&["show", id], "Invalid proposal id");
        lab.refused(&["export", id], "Invalid proposal id");
    }
}

#[test]
fn state_inside_openforge_is_refused_however_it_is_spelled() {
    let lab = Lab::new();
    let before = lab.tree();
    let root = lab.openforge();
    let link = lab.dir.path().join("link");
    symlink(&root, &link).unwrap();
    let dangling = lab.dir.path().join("dangling");
    symlink(root.join("not-yet"), &dangling).unwrap();
    let inside = [
        root.clone(),
        root.join("state"),
        link.join("new/deeper"),
        dangling,
        lab.dir.path().join("missing/../openforge/state"),
    ];
    for state in inside {
        let output = lab.command(&state, &["list"]).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{state:?}");
        assert!(stderr.contains("inside the OpenForge root"), "{stderr}");
    }
    fs::create_dir(lab.state()).unwrap();
    symlink(root.join(RELATIONSHIPS), lab.state().join("audit.jsonl")).unwrap();
    lab.refused(&["list"], "not a regular file");
    assert_eq!(lab.tree(), before);
}
