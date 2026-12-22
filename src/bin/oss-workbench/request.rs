//! The proposal payload and its validation, against the input alone and against OpenForge.

use crate::Source;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// OpenForge `ALLOWED_IMPACT` in `templates/scripts/generate-portfolio.py`.
const ALLOWED_IMPACT: [&str; 3] = ["high", "medium", "low"];
/// OpenForge `EVIDENCE_STATUSES` (same file): these require https evidence, others forbid it.
const EVIDENCE_STATUSES: [&str; 2] = ["implemented", "tested"];
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Add,
    Status,
}

/// The `--file` payload.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub kind: Kind,
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub relation: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub evidence: Vec<String>,
}

impl Request {
    pub fn matches(&self, item: &Value) -> bool {
        item["source"] == self.source.as_str()
            && item["target"] == self.target.as_str()
            && item["type"] == self.relation.as_str()
    }

    pub fn same_edge(&self, other: &Self) -> bool {
        (&self.source, &self.target, &self.relation)
            == (&other.source, &other.target, &other.relation)
    }

    pub fn needs_evidence(&self) -> bool {
        EVIDENCE_STATUSES.contains(&self.status.as_str())
    }

    /// The reference that becomes the edge's `evidence` field, if the status carries one.
    pub fn evidence_url(&self) -> Option<&str> {
        self.evidence
            .iter()
            .map(String::as_str)
            .find(|e| self.needs_evidence() && is_github_url(e))
    }

    /// Checks that need no OpenForge source and no state.
    pub fn check_input(&self) -> Result<(), String> {
        let optional = [&self.impact, &self.scope];
        for text in [&self.source, &self.target, &self.relation, &self.status]
            .into_iter()
            .chain([&self.rationale])
            .chain(&self.evidence)
            .chain(optional.into_iter().flatten())
        {
            clean(text)?;
        }
        let blank = |s: &str| s.trim().is_empty();
        if blank(&self.rationale) {
            return Err("A rationale is required.".into());
        }
        if self.evidence.is_empty() || self.evidence.iter().any(|e| blank(e)) {
            return Err("At least one non-empty evidence reference is required.".into());
        }
        if self
            .evidence
            .iter()
            .any(|e| e.contains("://") && !is_github_url(e))
        {
            return Err("Invalid evidence URL: only https://github.com/<path> is accepted.".into());
        }
        // Every relation in OpenForge `ontology/relations.json` is `irreflexive`.
        if self.source == self.target {
            return Err("A project cannot relate to itself.".into());
        }
        match self.kind {
            Kind::Add if optional.iter().any(|v| v.as_deref().is_none_or(blank)) => {
                Err("Adding a relationship requires impact and scope.".into())
            }
            Kind::Add if !ALLOWED_IMPACT.contains(&self.impact.as_deref().unwrap_or_default()) => {
                Err(format!("impact must be one of {ALLOWED_IMPACT:?}."))
            }
            Kind::Status if optional.iter().any(|v| v.is_some()) => {
                Err("A status change cannot set impact or scope.".into())
            }
            _ => Ok(()),
        }
    }
}

/// Refuses control (C0, DEL, C1) and bidirectional formatting characters.
pub fn clean(text: &str) -> Result<(), String> {
    let hostile = |c: char| {
        c.is_control()
            || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if text.chars().any(hostile) {
        return Err("Input contains control or bidirectional formatting characters.".into());
    }
    Ok(())
}

/// Requires the canonical spelling, which rules out userinfo, ports, and dot segments.
/// It says nothing about whether the repository is public.
fn is_github_url(raw: &str) -> bool {
    raw.starts_with("https://github.com/")
        && url::Url::parse(raw).is_ok_and(|u| {
            u.as_str() == raw && u.path() != "/" && u.query().is_none() && u.fragment().is_none()
        })
}

/// Checks a request against the current source and returns the edge it would change.
pub fn validate(source: &Source, request: &Request) -> Result<Option<Value>, String> {
    let projects = source
        .ontology
        .list_projects(None, None, None)
        .map_err(|e| e.to_string())?;
    let listed = |list: &Value, wanted: &str, key: Option<&str>| {
        list.as_array()
            .into_iter()
            .flatten()
            .any(|v| key.map_or(v, |k| &v[k]).as_str() == Some(wanted))
    };
    for id in [&request.source, &request.target] {
        if !listed(&projects["projects"], id, Some("id")) {
            return Err(format!("Unknown project: {id}"));
        }
    }
    let graph = source
        .ontology
        .relationships(None)
        .map_err(|e| e.to_string())?;
    if !listed(&graph["relationship_types"], &request.relation, None) {
        return Err(format!("Unknown relationship type: {}", request.relation));
    }
    if !listed(&graph["relationship_statuses"], &request.status, None) {
        return Err(format!("Unknown relationship status: {}", request.status));
    }
    let existing: Vec<&Value> = graph["relationships"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| request.matches(item))
        .collect();
    let before = match (request.kind, existing.as_slice()) {
        (Kind::Add, []) => None,
        (Kind::Add, _) => return Err("Duplicate: that relationship already exists.".into()),
        (Kind::Status, [current]) => {
            if current["status"] == request.status.as_str() {
                return Err("Duplicate: the relationship already has that status.".into());
            }
            Some((*current).clone())
        }
        (Kind::Status, []) => return Err("No such relationship to change.".into()),
        (Kind::Status, _) => return Err("The source has that relationship more than once.".into()),
    };
    let kept = before.as_ref().is_some_and(|b| b["evidence"].is_string());
    if request.needs_evidence() && request.evidence_url().is_none() && !kept {
        return Err(format!(
            "Status {} requires https://github.com/ evidence.",
            request.status
        ));
    }
    Ok(before)
}
