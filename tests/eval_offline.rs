//! Saved transcripts: sanitising, rescoring and input validation.

mod eval_support;

use eval_support::{CASE, Harness, answer, claude_session, shell_lines};
use serde_json::{Value, json};
use std::fs;

#[test]
fn saved_transcripts_hold_no_paths_emails_or_account_ids() {
    let harness = Harness::new();
    let reply = format!(
        "Contact someone@example.com, org-abc123def456ghi, \
         123e4567-e89b-12d3-a456-426614174000, /Users/alice/secret.\n{}",
        answer("unverified")
    );
    // $3 is the per-run OpenForge copy; it must not be saved verbatim either.
    let session = shell_lines(&claude_session(&reply, true, false));
    let script = format!("echo \"$2 $3 $PWD $HOME\" >&2\n{session}");
    harness.client("claude", "claude-stream-json", &script);
    assert_eq!(harness.run("claude", &[]).status.code(), Some(0));
    let saved = fs::read_to_string(harness.out().join(format!("{CASE}.transcript.json"))).unwrap();
    let home = std::env::var("HOME").unwrap();
    for secret in [
        "someone@example.com",
        "org-abc123def456ghi",
        "123e4567",
        "alice",
        "oat-eval-",
        env!("CARGO_BIN_EXE_oss-agent-toolkit-mcp"),
        home.as_str(),
    ] {
        assert!(!saved.contains(secret), "{secret} leaked: {saved}");
    }
    assert!(
        saved.contains("<server> <tmp>/openforge <tmp>/work"),
        "{saved}"
    );
}

#[test]
fn rescoring_uses_saved_transcripts_and_current_expectations() {
    let harness = Harness::new();
    let session = shell_lines(&claude_session(&answer("unverified"), true, false));
    harness.client("claude", "claude-stream-json", &session);
    assert_eq!(harness.run("claude", &[]).status.code(), Some(0));
    fs::remove_file(harness.out().join("results.json")).unwrap();
    // Rescoring must not need the client at all.
    fs::remove_dir_all(harness.dir.path().join("integrations")).unwrap();
    let out = harness.out();
    let rescore = ["score", out.to_str().unwrap()];
    assert_eq!(harness.eval(&rescore).status.code(), Some(0));
    assert_eq!(harness.result()["verdict"], "PASS");

    let path = harness
        .dir
        .path()
        .join("evaluations/portfolio-analysis/cases.json");
    let mut cases: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    cases["cases"][0]["answer"]["runtime_readiness"]["equals"] = json!("failed");
    fs::write(&path, cases.to_string()).unwrap();
    assert_eq!(harness.eval(&rescore).status.code(), Some(1));
    assert_eq!(harness.result()["verdict"], "FAIL");
}

#[test]
fn repository_inputs_are_valid_and_prompts_do_not_disclose_expected_ids() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_oss-agent-eval"))
        .args(["--root", env!("CARGO_MANIFEST_DIR"), "validate"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    let path = format!(
        "{}/evaluations/portfolio-analysis/cases.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let suite: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for case in suite["cases"].as_array().unwrap() {
        let shown = format!(
            "{} {}",
            case["prompt"],
            case["answer"]
                .as_object()
                .unwrap()
                .values()
                .map(|f| f["ask"].to_string())
                .collect::<String>()
        );
        // The legacy case is a question about policy; its answers are booleans.
        for hidden in ["sample-policy", "not-run record", "sample-dashboard->"] {
            assert!(!shown.contains(hidden), "{} discloses {hidden}", case["id"]);
        }
    }
}

#[test]
fn invalid_case_definitions_are_rejected() {
    let harness = Harness::new();
    let path = harness
        .dir
        .path()
        .join("evaluations/portfolio-analysis/cases.json");
    let mut cases: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    cases["cases"][0]["answer"]["ci_status"]
        .as_object_mut()
        .unwrap()
        .remove("equals");
    fs::write(&path, cases.to_string()).unwrap();
    let output = harness.eval(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no expectation"));
}

#[test]
fn committed_example_still_passes_and_is_sanitised() {
    let harness = Harness::new();
    let name = "claude-proposed-edge-is-not-canonical.transcript.json";
    let source = format!("{}/evaluations/examples/{name}", env!("CARGO_MANIFEST_DIR"));
    let saved = fs::read_to_string(source).unwrap();
    for private in ["/Users/", "/home/", "/var/folders/", "oat-eval-"] {
        assert!(!saved.contains(private), "example contains {private}");
    }
    fs::create_dir(harness.out()).unwrap();
    let id = "proposed-edge-is-not-canonical";
    fs::write(harness.out().join(format!("{id}.transcript.json")), saved).unwrap();
    let plan = json!({"client":"claude","partial":true,"cases":[id]});
    fs::write(harness.out().join("plan.json"), plan.to_string()).unwrap();
    let out = harness.out();
    let output = harness.eval(&["score", out.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}
