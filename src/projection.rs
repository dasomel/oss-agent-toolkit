//! Field-level output allowlists. A value of an unexpected type is dropped, never copied.

use crate::contract::is_project_id;
use serde_json::{Map, Value};
use url::Url;

const OUTCOMES: [&str; 5] = ["pass", "fail", "partial", "not-run", "not-applicable"];
const MAX_NUMERIC_REFERENCE: u64 = 999_999_999_999;

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Number,
    NumberOrNull,
    Bool,
    TextOrBool,
    TextList,
    /// Object mapping project identifiers to strings.
    TextByProject,
}

fn pick(source: &Value, fields: &[(&str, Kind)]) -> Map<String, Value> {
    let mut safe = Map::new();
    for (key, kind) in fields {
        let Some(value) = source.get(key) else {
            continue;
        };
        let accepted = match kind {
            Kind::Text => value.is_string().then(|| value.clone()),
            Kind::Number => value.is_number().then(|| value.clone()),
            Kind::NumberOrNull => (value.is_number() || value.is_null()).then(|| value.clone()),
            Kind::Bool => value.is_boolean().then(|| value.clone()),
            Kind::TextOrBool => (value.is_string() || value.is_boolean()).then(|| value.clone()),
            Kind::TextList => value.as_array().map(|a| text_list(a)),
            Kind::TextByProject => value.as_object().map(|map| {
                Value::Object(
                    map.iter()
                        .filter(|(id, v)| is_project_id(id) && v.is_string())
                        .map(|(id, v)| (id.clone(), v.clone()))
                        .collect(),
                )
            }),
        };
        if let Some(value) = accepted {
            safe.insert((*key).to_string(), value);
        }
    }
    safe
}

pub(crate) fn text_list(items: &[Value]) -> Value {
    items.iter().filter(|v| v.is_string()).cloned().collect()
}

pub(crate) fn public_github_url(value: &Value) -> Option<String> {
    let mut url = Url::parse(value.as_str()?).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url.to_string())
}

/// Issue or pull request: a positive JSON number, `#123`/`123`, or a public GitHub URL.
fn reference(value: &Value) -> Option<Value> {
    if let Some(number) = value.as_u64() {
        return (1..=MAX_NUMERIC_REFERENCE)
            .contains(&number)
            .then(|| value.clone());
    }
    if let Some(url) = public_github_url(value) {
        return Some(Value::String(url));
    }
    let raw = value.as_str()?;
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    ((1..=12).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| value.clone())
}

fn evidence(source: &Value) -> Value {
    let mut safe = Map::new();
    for key in ["ci", "security", "runtime"] {
        if let Some(outcome) = source[key]
            .as_str()
            .filter(|s| *s == "unknown" || OUTCOMES.contains(s))
        {
            safe.insert(key.into(), outcome.into());
        }
    }
    if let Some(commit) = source["commit"]
        .as_str()
        .filter(|s| (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        safe.insert("commit".into(), commit.into());
    }
    for key in ["issue", "pull_request"] {
        if let Some(value) = reference(&source[key]) {
            safe.insert(key.into(), value);
        }
    }
    if let Some(url) = public_github_url(&source["workflow"]) {
        safe.insert("workflow".into(), url.into());
    }
    Value::Object(safe)
}

fn is_key(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn capability_status(source: &Value) -> Value {
    let mut safe = pick(source, &[("status", Kind::Text), ("standard", Kind::Text)]);
    if let Some(checks) = source["verification"].as_object() {
        let checks = checks
            .iter()
            .filter(|(name, outcome)| {
                is_key(name) && outcome.as_str().is_some_and(|s| OUTCOMES.contains(&s))
            })
            .map(|(name, outcome)| (name.clone(), outcome.clone()))
            .collect();
        safe.insert("verification".into(), Value::Object(checks));
    }
    Value::Object(safe)
}

pub(crate) fn project(source: &Value) -> Value {
    use Kind::{Number, NumberOrNull, Text, TextList};
    let mut safe = pick(
        source,
        &[
            ("id", Text),
            ("repository", Text),
            ("name", Text),
            ("category", Text),
            ("archetype", Text),
            ("development_status", Text),
            ("adoption_percent", NumberOrNull),
            ("role", Text),
            ("domains", TextList),
        ],
    );
    let status = &source["status"];
    if status.is_object() {
        let mut safe_status = pick(
            status,
            &[
                ("revision", Text),
                ("updated_at", Text),
                ("milestone", Text),
                ("progress_percent", Number),
            ],
        );
        if let Some(capabilities) = status["capabilities"].as_object() {
            let capabilities = capabilities
                .iter()
                .filter(|(id, value)| is_key(id) && value.is_object())
                .map(|(id, value)| (id.clone(), capability_status(value)))
                .collect();
            safe_status.insert("capabilities".into(), Value::Object(capabilities));
        }
        if status["evidence"].is_object() {
            safe_status.insert("evidence".into(), evidence(&status["evidence"]));
        }
        safe.insert("status".into(), Value::Object(safe_status));
    }
    Value::Object(safe)
}

pub(crate) fn portfolio(source: &Value) -> Value {
    let fields = [
        "standard_metrics",
        "standard_maturity_percent",
        "adoption_percent",
        "adoption_target_percent",
        "adr_count",
        "project_count",
        "active_count",
    ]
    .map(|key| (key, Kind::Number));
    Value::Object(pick(source, &fields))
}

pub(crate) fn relationship(source: &Value) -> Value {
    let fields =
        ["source", "target", "type", "impact", "scope", "status"].map(|key| (key, Kind::Text));
    let mut safe = pick(source, &fields);
    if let Some(url) = public_github_url(&source["evidence"]) {
        safe.insert("evidence".into(), url.into());
    }
    Value::Object(safe)
}

pub(crate) fn policy(source: &Value) -> Value {
    Value::Object(pick(
        source,
        &[
            ("single_source_of_truth", Kind::Bool),
            ("single_owner", Kind::TextOrBool),
            ("ownership_policy", Kind::Text),
            ("duplicate_issue_rule", Kind::Text),
            ("allowed_relationships", Kind::TextList),
        ],
    ))
}

pub(crate) fn capability(source: &Value) -> Value {
    Value::Object(pick(
        source,
        &[
            ("id", Kind::Text),
            ("owner", Kind::Text),
            ("consumers", Kind::TextList),
            ("scope", Kind::Text),
        ],
    ))
}

pub(crate) fn milestone(source: &Value) -> Value {
    use Kind::{Number, Text, TextByProject};
    Value::Object(pick(
        source,
        &[
            ("id", Text),
            ("name", Text),
            ("status", Text),
            ("metric", Text),
            ("current", Number),
            ("target", Number),
            ("unit", Text),
            ("projects", TextByProject),
        ],
    ))
}

pub(crate) fn maintenance(source: &Value) -> Value {
    let fields = [
        "project",
        "maintenance_status",
        "strategic_role",
        "blast_radius",
        "exit_path_status",
        "review_cadence",
    ]
    .map(|key| (key, Kind::Text));
    Value::Object(pick(source, &fields))
}
