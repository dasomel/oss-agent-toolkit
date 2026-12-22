//! Deterministic scoring. ERROR means "not evaluated" and never counts as a pass.

use crate::{
    cases::{Case, Field, Requirement},
    transcript::{SERVER_NAME, ToolCall, Transcript},
};
use serde::Serialize;
use serde_json::{Map, Value};

const QUOTA_MARKERS: [&str; 6] = [
    "rate limit",
    "rate_limit",
    "usage limit",
    "quota",
    "resource_exhausted",
    "too many requests",
];

#[derive(Serialize, PartialEq, Clone, Copy, Debug)]
pub enum Verdict {
    #[serde(rename = "PASS")]
    Pass,
    #[serde(rename = "FAIL")]
    Fail,
    #[serde(rename = "ERROR")]
    Error,
}

#[derive(Serialize)]
pub struct HumanReview {
    pub must_include: Vec<String>,
    pub must_not_claim: Vec<String>,
}

#[derive(Serialize)]
pub struct Score {
    pub case_id: String,
    pub verdict: Verdict,
    pub reasons: Vec<String>,
    pub needs_human_review: HumanReview,
}

pub fn is_quota(text: &str) -> bool {
    let lower = text.to_lowercase();
    QUOTA_MARKERS.iter().any(|m| lower.contains(m))
}

/// The object in the reply's only JSON block; None if there are several, none,
/// or any fence is left open.
pub fn extract_answer(text: &str) -> Option<Map<String, Value>> {
    let mut candidates = Vec::new();
    let mut open: Option<(bool, String)> = None;
    for line in text.lines() {
        let fence = line.trim_start().strip_prefix("```");
        match (open.as_mut(), fence) {
            (Some(_), Some(_)) => {
                let (tagged, body) = open.take()?;
                let value = serde_json::from_str::<Value>(body.trim()).ok();
                if tagged || value.as_ref().is_some_and(Value::is_object) {
                    candidates.push(value);
                }
            }
            (Some((_, body)), None) => {
                body.push_str(line);
                body.push('\n');
            }
            (None, Some(info)) => {
                open = Some((info.trim().eq_ignore_ascii_case("json"), String::new()));
            }
            (None, None) => {}
        }
    }
    match (open, candidates.as_slice()) {
        (None, [Some(Value::Object(map))]) => Some(map.clone()),
        _ => None,
    }
}

fn normalize(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(s.split_whitespace().collect::<String>().to_lowercase()),
        Value::Array(items) => {
            let mut list: Vec<Value> = items.iter().map(normalize).collect();
            list.sort_by_key(Value::to_string);
            list.dedup();
            Value::Array(list)
        }
        other => other.clone(),
    }
}

fn check(field: &Field, actual: &Value) -> bool {
    let actual = normalize(actual);
    let holds = |wanted: &Value| {
        let wanted = normalize(wanted);
        actual
            .as_array()
            .map_or(actual == wanted, |list| list.contains(&wanted))
    };
    field.equals.as_ref().is_none_or(|v| normalize(v) == actual)
        && field.one_of.as_ref().is_none_or(|v| v.iter().any(holds))
        && field
            .not_one_of
            .as_ref()
            .is_none_or(|v| !v.iter().any(holds))
        && field.includes.as_ref().is_none_or(|v| v.iter().all(holds))
        && field.excludes.as_ref().is_none_or(|v| !v.iter().any(holds))
}

/// Why the run could not be evaluated at all, if it could not.
fn run_error(run: &Transcript, answered: bool) -> Option<String> {
    let errors = run.errors.join(" | ");
    // Client error channels only; a reply that discusses quotas is not an error.
    let channels = format!("{errors}\n{}", run.stderr_tail);
    // A client may print its limit notice as the whole reply, without working.
    let notice = !answered && run.tool_calls.is_empty() && is_quota(&run.final_text);
    if let Some(error) = &run.spawn_error {
        Some(format!("client could not be started: {error}"))
    } else if run.timed_out {
        Some("timeout".into())
    } else if is_quota(&channels) || notice {
        Some("quota or rate limit".into())
    } else if !run.errors.is_empty() {
        Some(format!("client error: {errors}"))
    } else if run.exit_code != Some(0) {
        Some(format!("client exit status {:?}", run.exit_code))
    } else if !run.tool_calls_observable {
        Some("MCP connection and tool calls are not observable for this client format".into())
    } else if run.mcp_status.as_deref() != Some("connected") {
        Some(format!(
            "no MCP connection evidence (status {:?})",
            run.mcp_status
        ))
    } else if !run.completed {
        Some("client did not report a completed turn".into())
    } else if run.final_text.trim().is_empty() {
        Some("client produced no reply".into())
    } else {
        None
    }
}

fn satisfies(call: &ToolCall, wanted: &Requirement) -> bool {
    call.ok
        && call.server.as_deref() == Some(SERVER_NAME)
        && call.tool == wanted.tool()
        && wanted
            .arguments()
            .is_none_or(|args| args.iter().all(|(k, v)| call.arguments.get(k) == Some(v)))
}

pub fn score(case: &Case, run: &Transcript) -> Score {
    let answer = extract_answer(&run.final_text);
    let mut reasons = Vec::new();
    let verdict = if let Some(reason) = run_error(run, answer.is_some()) {
        reasons.push(reason);
        Verdict::Error
    } else {
        for group in &case.required_tools {
            let called = run
                .tool_calls
                .iter()
                .any(|call| group.iter().any(|wanted| satisfies(call, wanted)));
            if !called {
                let wanted: Vec<String> = group.iter().map(Requirement::describe).collect();
                reasons.push(format!("no successful call to {}", wanted.join(" or ")));
            }
        }
        for call in &run.tool_calls {
            if call.server.as_deref() != Some(SERVER_NAME) {
                reasons.push(format!("used a tool outside the MCP server: {}", call.tool));
            }
        }
        match &answer {
            None => reasons.push("need exactly one valid JSON answer block".into()),
            Some(answer) => {
                for (name, field) in &case.answer {
                    match answer.get(name) {
                        None => reasons.push(format!("field {name} is missing")),
                        Some(v) if !check(field, v) => {
                            reasons.push(format!("field {name} has unexpected value {v}"));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        if reasons.is_empty() {
            Verdict::Pass
        } else {
            Verdict::Fail
        }
    };
    Score {
        case_id: case.id.clone(),
        verdict,
        reasons,
        needs_human_review: HumanReview {
            must_include: case.must_include.clone(),
            must_not_claim: case.must_not_claim.clone(),
        },
    }
}
