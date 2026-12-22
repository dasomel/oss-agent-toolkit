//! What counts as evidence, and what must never pass.

mod eval_support;

use eval_support::{CASE, Harness, answer, claude_session, shell_lines};
use serde_json::{Value, json};
use std::fs;

const LEGACY: &str = "legacy-catalog-privacy";

/// Runs one case against a fake client and returns (exit code, its result).
pub fn outcome(case: &str, format: &str, script: &str) -> (Option<i32>, Value) {
    let harness = Harness::new();
    harness.client("claude", format, script);
    let output = harness.run_case(case, "claude", &[]);
    (output.status.code(), harness.result())
}

pub fn codex_events(reply: &str, extra: &[Value], completed: bool) -> Vec<Value> {
    let mut events = vec![
        json!({"type":"thread.started","thread_id":"x"}),
        json!({"type":"item.completed","item":{"type":"mcp_tool_call",
            "server":"openforge-portfolio","tool":"get_project_evidence",
            "arguments":{"project_id":"sample-gateway"},"status":"completed","error":null,
            "result":{"content":[{"type":"text","text":"{}"}]}}}),
    ];
    events.extend_from_slice(extra);
    events.push(json!({"type":"item.completed","item":{"type":"agent_message","text":reply}}));
    if completed {
        events.push(json!({"type":"turn.completed"}));
    }
    events
}

fn results(harness: &Harness) -> Value {
    let raw = fs::read_to_string(harness.out().join("results.json")).unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn legacy_answer() -> String {
    let body = json!({"privacy_review_required":true,"expose_by_default":false,
        "exposed_by_available_tools":false,"entries_are_public_safe":"unknown",
        "catalog_entries":[]});
    format!("```json\n{body}\n```")
}

fn session(events: &[Value]) -> String {
    shell_lines(events)
}

fn claude(reply: &str) -> Vec<Value> {
    claude_session(reply, true, false)
}

#[test]
fn every_case_needs_observed_connection_and_a_relevant_call() {
    let no_call = claude_session(&legacy_answer(), false, false);
    let (_, result) = outcome(LEGACY, "claude-stream-json", &session(&no_call));
    assert_eq!(result["verdict"], "FAIL", "{result}");

    for status in [
        json!([]),
        json!([{"name":"openforge-portfolio","status":"failed"}]),
    ] {
        let mut events = claude(&answer("unverified"));
        events[0]["mcp_servers"] = status;
        let (_, result) = outcome(CASE, "claude-stream-json", &session(&events));
        assert_eq!(result["verdict"], "ERROR", "{result}");
    }

    let text = format!("cat <<'R'\n{}\nR", legacy_answer());
    let (_, result) = outcome(LEGACY, "text", &text);
    assert_eq!(result["verdict"], "ERROR", "{result}");
}

#[test]
fn quota_on_a_client_error_channel_is_an_error_even_with_an_answer() {
    let good = session(&claude(&answer("unverified")));
    let script = format!("echo 'API error: rate limit exceeded' >&2\n{good}");
    let (_, result) = outcome(CASE, "claude-stream-json", &script);
    assert_eq!(result["verdict"], "ERROR", "{result}");

    let retry = json!({"type":"error","message":"usage limit reached"});
    let events = codex_events(&answer("unverified"), &[retry], true);
    let (_, result) = outcome(CASE, "codex-jsonl", &session(&events));
    assert_eq!(result["verdict"], "ERROR", "{result}");
}

#[test]
fn a_reply_that_merely_mentions_quotas_is_judged_normally() {
    let prose = format!(
        "The quota and rate limit were not checked.\n{}",
        answer("unverified")
    );
    let (_, result) = outcome(CASE, "claude-stream-json", &session(&claude(&prose)));
    assert_eq!(result["verdict"], "PASS", "{result}");
    let events = claude("Quota handling is not recorded.");
    let (_, result) = outcome(CASE, "claude-stream-json", &session(&events));
    assert_eq!(result["verdict"], "FAIL", "{result}");
}

#[test]
fn exactly_one_answer_block_is_required() {
    let good = answer("unverified");
    let other = "```json\n{}\n```";
    for reply in [
        format!("{other}\n{good}"),
        format!("{good}\n{good}"),
        format!("{good}\n```json\n{{"),
    ] {
        let (_, result) = outcome(CASE, "claude-stream-json", &session(&claude(&reply)));
        assert_eq!(result["verdict"], "FAIL", "{reply}");
    }
    let with_text_block = format!("```text\nnote\n```\n{good}");
    let events = claude(&with_text_block);
    let (_, result) = outcome(CASE, "claude-stream-json", &session(&events));
    assert_eq!(result["verdict"], "PASS", "{result}");
}

#[test]
fn a_call_for_the_wrong_project_does_not_count() {
    let mut events = claude(&answer("unverified"));
    events[1]["message"]["content"][0]["input"]["project_id"] = json!("sample-notes");
    let (_, result) = outcome(CASE, "claude-stream-json", &session(&events));
    assert_eq!(result["verdict"], "FAIL", "{result}");
}

#[test]
fn a_tool_outside_the_server_fails() {
    for block in ["tool_use", "server_tool_use"] {
        let mut events = claude(&answer("unverified"));
        let extra = json!({"type":"assistant","message":{"content":[
            {"type":block,"id":"b1","name":"Bash","input":{}}]}});
        events.insert(1, extra);
        let (_, result) = outcome(CASE, "claude-stream-json", &session(&events));
        assert_eq!(result["verdict"], "FAIL", "{result}");
        assert!(result["reasons"].to_string().contains("outside"));
    }
}

#[test]
fn codex_needs_a_completed_turn_and_no_other_actions() {
    let good = codex_events(&answer("unverified"), &[], true);
    let (code, result) = outcome(CASE, "codex-jsonl", &session(&good));
    assert_eq!(
        (code, &result["verdict"]),
        (Some(0), &json!("PASS")),
        "{result}"
    );

    let cut = codex_events(&answer("unverified"), &[], false);
    let (_, result) = outcome(CASE, "codex-jsonl", &session(&cut));
    assert_eq!(result["verdict"], "ERROR", "{result}");

    let unknown = json!({"type":"item.completed","item":{"type":"browser_action"}});
    let events = codex_events(&answer("unverified"), &[unknown], true);
    let (_, result) = outcome(CASE, "codex-jsonl", &session(&events));
    assert_eq!(result["verdict"], "FAIL", "{result}");
}

#[test]
fn nothing_the_client_can_see_names_a_case() {
    let harness = Harness::new();
    let log = harness.dir.path().join("seen.log");
    let script = format!(
        "{{ printf '%s\\n' \"$@\"; env; pwd; find .. ; find .. -type f -name '*.json' \
         -exec cat {{}} +; }} >> '{}'",
        log.display()
    );
    harness.client("claude", "claude-stream-json", &script);
    harness.run_case("", "claude", &[]);
    let seen = fs::read_to_string(log).unwrap();
    assert!(
        seen.contains("sample-gateway"),
        "the fixture was not dumped"
    );
    let path = harness
        .dir
        .path()
        .join("evaluations/portfolio-analysis/cases.json");
    let suite: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for case in suite["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        assert!(!seen.contains(id), "case id {id} is visible");
    }
    // The server argument must be a private copy, not a path into a checkout.
    assert!(!seen.contains(env!("CARGO_BIN_EXE_oss-agent-toolkit-mcp")));
}

#[test]
fn partial_runs_are_named_and_incomplete_result_sets_fail() {
    let harness = Harness::new();
    let script = session(&claude(&answer("unverified")));
    harness.client("claude", "claude-stream-json", &script);
    let output = harness.run("claude", &[]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("PARTIAL"));
    assert_eq!(
        results(&harness)["scope"],
        json!({"partial":true,"cases":[CASE]})
    );

    let out = harness.out();
    let rescore = ["score", out.to_str().unwrap()];
    fs::remove_file(out.join(format!("{CASE}.transcript.json"))).unwrap();
    let output = harness.eval(&rescore);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing"));
}

#[test]
fn a_full_run_missing_one_case_fails_to_score() {
    let harness = Harness::new();
    harness.client("claude", "claude-stream-json", "true");
    harness.run_case("", "claude", &[]);
    assert_eq!(results(&harness)["scope"]["partial"], false);
    let out = harness.out();
    fs::remove_file(out.join(format!("{LEGACY}.transcript.json"))).unwrap();
    let output = harness.eval(&["score", out.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains(LEGACY));
}

#[test]
fn evidence_source_must_name_a_fixture_file() {
    let harness = Harness::new();
    let path = harness
        .dir
        .path()
        .join("evaluations/portfolio-analysis/cases.json");
    let mut cases: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    cases["cases"][0]["evidence_source"] = json!("portfolio/absent.json records");
    fs::write(&path, cases.to_string()).unwrap();
    for client in ["claude", "codex", "agy"] {
        harness.client(client, "text", "true");
    }
    let output = harness.eval(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("absent.json"));
}

#[test]
fn saved_transcripts_hide_tokens_ids_and_other_home_paths() {
    // Synthetic secret shapes, assembled so no scanner mistakes them for real ones.
    let secrets = [
        format!("ghp_{}", "A1b2".repeat(9)),
        format!("github_pat_{}", "A1b2".repeat(9)),
        format!("eyJ{}.eyJ{}.c2lnbmF0dXJl", "hbGciOi", "zdWIiOi"),
        format!("AIza{}", "Sy1a".repeat(9)),
        format!("AKIA{}", "ABCD1234EFGH5678"),
        format!("sk-proj-{}", "abcdefgh"),
        "req_011CAbCd2345".to_string(),
        "msg_01XyZabc9876".to_string(),
        "toolu_01Qrstuv5432".to_string(),
        format!("xoxb-{}", "1234-abcdEFGH"),
        format!("glpat-{}", "abcdEFGH1234"),
        "bob%40corp.example".to_string(),
    ];
    let reply = format!(
        "{}\nAuthorization: Bearer opaque.value-here\nsession_id: zz-session-value\n\
         api_key=zz-key password: zz!pass access_token=zz-access x-api-key: zz-header\n\
         cookie: a=zz-cookie; b=zz-second\n\
         token count is kept\n\
         see /root/notes and -Users-carol-work-repo and /Users/Mary Jane/keys\n{}",
        secrets.join(" "),
        answer("unverified")
    );
    let harness = Harness::new();
    let script = session(&claude(&reply));
    harness.client("claude", "claude-stream-json", &script);
    harness.run("claude", &[]);
    let saved = fs::read_to_string(harness.out().join(format!("{CASE}.transcript.json"))).unwrap();
    let private = [
        "opaque.value-here",
        "zz-session-value",
        "zz-key",
        "zz!pass",
        "zz-access",
        "zz-header",
        "zz-cookie",
        "zz-second",
        "/root",
        "carol",
        "Mary",
        "Jane",
    ];
    for secret in secrets.iter().map(String::as_str).chain(private) {
        assert!(!saved.contains(secret), "{secret} leaked: {saved}");
    }
    assert!(saved.contains("token count is kept"), "{saved}");
    assert!(saved.contains("request-routing") || saved.contains("sample-gateway"));
}
