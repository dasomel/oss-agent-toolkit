//! End-to-end approval flows of the real `oss-workbench` binary.

mod workbench_lab;

use serde_json::{Value, json};
use std::fs;
use workbench_lab::*;

/// Applies a patch to a copy of the source and returns (result, added, removed lines).
fn apply(source: &str, patch: &str) -> (Value, usize, usize) {
    let copy = Lab::new();
    fs::write(copy.openforge().join(RELATIONSHIPS), source).unwrap();
    copy.git(&["add", "."]);
    copy.git(&["commit", "-qm", "variant", "--allow-empty"]);
    let file = copy.dir.path().join("change.patch");
    fs::write(&file, patch).unwrap();
    copy.git(&["apply", "--check", file.to_str().unwrap()]);
    copy.git(&["apply", file.to_str().unwrap()]);
    let numstat = String::from_utf8(copy.git(&["diff", "--numstat"]).stdout).unwrap();
    let mut columns = numstat.split_whitespace().map(|n| n.parse().unwrap_or(0));
    let (added, removed) = (columns.next().unwrap(), columns.next().unwrap());
    let text = fs::read_to_string(copy.openforge().join(RELATIONSHIPS)).unwrap();
    (serde_json::from_str(&text).unwrap(), added, removed)
}

#[test]
fn approved_addition_exports_an_applicable_minimal_patch() {
    let lab = Lab::new();
    let before = lab.tree();
    let shown = lab.propose(&addition());
    assert_eq!(shown["state"], "proposed");
    assert!(shown["label"].as_str().unwrap().contains("NOT CANONICAL"));
    assert_eq!(shown["diff"]["before"], Value::Null);
    let head = String::from_utf8(lab.git(&["rev-parse", "HEAD"]).stdout).unwrap();
    assert_eq!(shown["base"]["commit"], head.trim());
    lab.refused(&["export", "p-1"], "Only approved");
    lab.decide("p-1", "--approve");
    let patch = lab.ok(&["export", "p-1"]);
    assert_eq!(lab.tree(), before, "OpenForge must be byte-identical");
    assert_eq!(lab.actions(), ["create", "approve", "export"]);

    let (result, added, removed) = apply(SOURCE, &patch);
    // The previous last element gains a comma, plus one new line.
    assert_eq!((added, removed), (2, 1));
    assert_eq!(
        result["relationships"][1],
        json!({"source":"sample-platform","target":"sample-consumer","type":"provides",
            "impact":"medium","scope":"sample API","status":"proposed"})
    );
}

#[test]
fn approved_status_change_touches_only_that_line() {
    let lab = Lab::new();
    let before = lab.tree();
    lab.propose(&status_change());
    lab.decide("p-1", "--approve");
    let patch = lab.ok(&["export", "p-1"]);
    assert_eq!(lab.tree(), before);
    let (result, added, removed) = apply(SOURCE, &patch);
    assert_eq!((added, removed), (1, 1));
    assert_eq!(result["relationships"][0]["status"], "tested");
    assert_eq!(result["relationships"][0]["scope"], "fixture {status}");
}

#[test]
fn rejection_is_final_and_never_exports() {
    let lab = Lab::new();
    let before = lab.tree();
    lab.propose(&status_change());
    lab.decide("p-1", "--reject");
    lab.refused(&["export", "p-1"], "Only approved");
    let again = ["decide", "p-1", "--approve", "--reviewer", "bob"];
    lab.refused(&[&again[..], &["--reason", "no"]].concat(), "final");
    assert_eq!(lab.actions(), ["create", "reject"]);
    let shown: Value = serde_json::from_str(&lab.ok(&["show", "p-1"])).unwrap();
    assert_eq!(shown["state"], "rejected");
    assert_eq!(shown["decision"]["reviewer"], "alice");
    assert_eq!(lab.tree(), before);
}

#[test]
fn review_keeps_dimensions_apart_and_unknown_is_not_failure() {
    let lab = Lab::new();
    let before = lab.tree();
    let report: Value = serde_json::from_str(&lab.ok(&["review"])).unwrap();
    assert_eq!(report["source"]["file"], "portfolio/projects.json");
    assert!(report["source"]["commit"].is_string());
    let platform = &report["projects"][0];
    assert_eq!(platform["ci"]["project"], "pass");
    assert_eq!(platform["runtime"]["project"], "not-run");
    assert_eq!(platform["security"]["project"], "unknown");
    assert_eq!(platform["missing"], json!(["security"]));
    assert!(platform.get("score").is_none());
    let consumer: Value =
        serde_json::from_str(&lab.ok(&["review", "--project", "sample-consumer"])).unwrap();
    assert_eq!(
        consumer["projects"][0]["missing"],
        json!(["ci", "tests", "security", "runtime", "freshness"])
    );
    lab.refused(&["review", "--project", "ghost"], "Project not found");
    assert_eq!(lab.tree(), before);
    assert!(
        !lab.state().exists(),
        "review must not need or create state"
    );
}

const EDGE: &str = r#"{"source":"sample-consumer","target":"sample-platform","type":"consumes","impact":"low","scope":"fixture {status}","status":"implemented"}"#;
const PROOF: &str = "https://github.com/example/sample-platform/pull/2";

fn export(source: &str, proposal: &Value) -> (Value, Value) {
    let lab = Lab::new();
    fs::write(lab.openforge().join(RELATIONSHIPS), source).unwrap();
    let shown = lab.propose(proposal);
    lab.decide("p-1", "--approve");
    let patch = lab.ok(&["export", "p-1"]);
    let (result, ..) = apply(source, &patch);
    (
        shown["diff"]["after"].clone(),
        result["relationships"].clone(),
    )
}

#[test]
fn patches_apply_at_every_position_and_line_ending() {
    let other = EDGE.replace("consumes", "provides");
    let list = |edges: &[&str]| SOURCE.replace(EDGE, &edges.join(",\n    "));
    let cases = [
        (list(&[EDGE, &other]), 0),
        (list(&[&other, EDGE]), 1),
        (list(&[EDGE]), 0),
        (list(&[EDGE]).trim_end().to_string(), 0),
        (list(&[EDGE, &other]).replace('\n', "\r\n"), 0),
    ];
    let one_line = SOURCE.replace('\n', "").replace("    ", "");
    let empties = [list(&[]), one_line.replace(EDGE, "")];
    // Each case has its own checkout and state, so they can run side by side.
    std::thread::scope(|scope| {
        for (source, position) in &cases {
            scope.spawn(move || {
                let (_, edges) = export(source, &status_change());
                assert_eq!(edges[*position]["status"], "tested", "{source:?}");
            });
            scope.spawn(move || {
                let (_, edges) = export(source, &addition());
                let last = edges.as_array().unwrap().last().unwrap();
                assert_eq!(last["source"], "sample-platform", "{source:?}");
            });
        }
        for empty in &empties {
            scope.spawn(move || {
                let (_, edges) = export(empty, &addition());
                assert_eq!(edges.as_array().unwrap().len(), 1, "{empty:?}");
            });
        }
    });
}

/// OpenForge's validator: `implemented`/`tested` need https evidence, other statuses must not.
#[test]
fn evidence_field_follows_the_openforge_status_rule() {
    let mut add = addition();
    add["status"] = json!("implemented");
    let (after, edges) = export(SOURCE, &add);
    assert_eq!(edges[1]["evidence"], add["evidence"][0]);
    assert_eq!(after, edges[1]);

    let mut promote = status_change();
    promote["status"] = json!("tested");
    promote["evidence"] = json!(["ci run 1", PROOF]);
    let (after, edges) = export(SOURCE, &promote);
    assert_eq!(edges[0]["evidence"], PROOF);
    assert_eq!(after, edges[0]);

    let with_evidence = SOURCE.replace(
        r#""status":"implemented"}"#,
        &format!(r#""status":"implemented","evidence":"{PROOF}"}}"#),
    );
    let mut demote = status_change();
    demote["status"] = json!("proposed");
    let (after, edges) = export(&with_evidence, &demote);
    assert_eq!(edges[0].get("evidence"), None);
    assert_eq!(after, edges[0]);

    let lab = Lab::new();
    add["evidence"] = json!(["ci run 1"]);
    lab.refused(&["propose", "--file", &lab.file(&add)], "requires https");
}

#[test]
fn an_edge_with_non_text_evidence_is_refused_not_duplicated() {
    let lab = Lab::new();
    let source = SOURCE.replace(
        r#""status":"implemented"}"#,
        r#""status":"implemented","evidence":null}"#,
    );
    fs::write(lab.openforge().join(RELATIONSHIPS), source).unwrap();
    let file = lab.file(&status_change());
    lab.refused(&["propose", "--file", &file], "evidence is not text");
}

#[test]
fn a_leading_tilde_in_the_checkout_path_is_expanded() {
    let lab = Lab::new();
    let output = lab
        .command(&lab.state(), &["review"])
        .env("HOME", lab.dir.path())
        .env("OPENFORGE_REPO_PATH", "~/openforge")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
