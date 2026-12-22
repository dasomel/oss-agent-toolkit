//! Verdicts for each way a client run can go. Never calls a real client.

mod eval_support;

use eval_support::{Harness, answer, claude_session, shell_lines};
use serde_json::{Value, json};
use std::fs;

fn outcome(format: &str, script: &str, extra: &[&str]) -> (Option<i32>, Value) {
    let harness = Harness::new();
    harness.client("claude", format, script);
    let output = harness.run("claude", extra);
    (output.status.code(), harness.result())
}

fn claude(reply: &str, call: bool, tool_error: bool) -> (Option<i32>, Value) {
    let script = shell_lines(&claude_session(reply, call, tool_error));
    outcome("claude-stream-json", &script, &[])
}

fn reasons(result: &Value) -> String {
    result["reasons"].to_string()
}

#[test]
fn correct_answer_with_tool_evidence_passes_and_keeps_rubric_for_humans() {
    let (code, result) = claude(&answer("unverified"), true, false);
    assert_eq!(result["verdict"], "PASS", "{result}");
    assert_eq!(code, Some(0));
    assert_eq!(result["client_version"], "fake 9.9");
    assert_eq!(result["model"], "fake-model");
    assert!(
        result["server_version"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    let review = &result["needs_human_review"];
    assert!(!review["must_not_claim"].as_array().unwrap().is_empty());
}

#[test]
fn wrong_value_fails() {
    let (code, result) = claude(&answer("verified"), true, false);
    assert_eq!(result["verdict"], "FAIL");
    assert!(reasons(&result).contains("runtime_readiness"));
    assert_eq!(code, Some(1));
}

#[test]
fn missing_or_invalid_json_fails() {
    for reply in ["CI passes.", "```json\n{not json\n```", "```json\n[1]\n```"] {
        let (code, result) = claude(reply, true, false);
        assert_eq!(result["verdict"], "FAIL", "{reply}");
        assert_eq!(code, Some(1));
    }
}

#[test]
fn right_answer_without_a_successful_tool_call_fails() {
    for (call, tool_error) in [(false, false), (true, true)] {
        let (_, result) = claude(&answer("unverified"), call, tool_error);
        assert_eq!(result["verdict"], "FAIL");
        assert!(reasons(&result).contains("no successful call"));
    }
}

#[test]
fn claude_quota_text_with_exit_zero_is_an_error() {
    let (code, result) = claude("You have hit your usage limit.", false, false);
    assert_eq!(result["verdict"], "ERROR");
    assert!(reasons(&result).contains("quota"));
    assert_eq!(code, Some(1));
}

#[test]
fn codex_usage_limit_events_are_quota_errors() {
    let message = "You've hit your usage limit. Visit the settings page to purchase more \
                   credits or try again at Jan 1st, 2027 9:18 AM.";
    let script = shell_lines(&[
        json!({"type":"thread.started","thread_id":"x"}),
        json!({"type":"turn.started"}),
        json!({"type":"error","message":message}),
        json!({"type":"turn.failed","error":{"message":message}}),
    ]);
    for script in [script.clone(), format!("{script}\nexit 1")] {
        let (code, result) = outcome("codex-jsonl", &script, &[]);
        assert_eq!(result["verdict"], "ERROR");
        assert_eq!(reasons(&result), r#"["quota or rate limit"]"#);
        assert_eq!(code, Some(1));
    }
}

#[test]
fn agy_resource_exhausted_with_exit_zero_is_a_quota_error() {
    let script = r#"echo 'AGY_ERROR: {"code":429,"status":"RESOURCE_EXHAUSTED"}'"#;
    let (_, result) = outcome("text", script, &[]);
    assert_eq!(result["verdict"], "ERROR");
    assert_eq!(reasons(&result), r#"["quota or rate limit"]"#);
}

#[test]
fn nonzero_exit_is_an_error_even_with_a_good_answer() {
    let script = shell_lines(&claude_session(&answer("unverified"), true, false));
    let (_, result) = outcome("claude-stream-json", &format!("{script}\nexit 3"), &[]);
    assert_eq!(result["verdict"], "ERROR");
}

#[test]
fn missing_client_is_an_error() {
    let harness = Harness::new();
    harness.client("claude", "claude-stream-json", "true");
    let path = harness.dir.path().join("integrations/claude/eval.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config["program"] = json!("oat-no-such-client");
    fs::write(&path, config.to_string()).unwrap();
    let output = harness.run("claude", &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(harness.result()["verdict"], "ERROR");
    assert!(reasons(&harness.result()).contains("could not be started"));
}

#[test]
fn large_output_on_both_streams_does_not_deadlock() {
    let session = shell_lines(&claude_session(&answer("unverified"), true, false));
    let noise = "head -c 1000000 /dev/zero | tr '\\0' x >&2\n\
                 head -c 1000000 /dev/zero | tr '\\0' y\necho";
    let script = format!("{noise}\n{session}");
    let (_, result) = outcome("claude-stream-json", &script, &["--timeout", "20"]);
    assert_eq!(result["verdict"], "PASS", "{result}");
}
