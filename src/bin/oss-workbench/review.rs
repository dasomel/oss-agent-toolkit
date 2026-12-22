//! Evidence triage: each dimension is reported separately and is never combined into a score.

use crate::Source;
use serde_json::{Map, Value, json};

const UNKNOWN: &str = "unknown";

/// The project-level record plus per-capability checks for one dimension.
fn dimension(evidence: &Value, key: Option<&str>, checks: &[&str]) -> (Value, bool) {
    let recorded = key.and_then(|k| evidence["evidence"][k].as_str());
    let mut capabilities = Map::new();
    for item in evidence["capability_verification"]
        .as_array()
        .into_iter()
        .flatten()
    {
        for check in checks {
            if let Some(value) = item["verification"][*check].as_str() {
                let name = item["capability"].as_str().unwrap_or_default();
                let label = if checks.len() == 1 {
                    name.to_string()
                } else {
                    format!("{name}/{check}")
                };
                capabilities.insert(label, value.into());
            }
        }
    }
    let missing = recorded.is_none() && capabilities.is_empty();
    let mut result = Map::new();
    if key.is_some() {
        result.insert("project".into(), recorded.unwrap_or(UNKNOWN).into());
    }
    result.insert("capabilities".into(), capabilities.into());
    (result.into(), missing)
}

fn triage(id: &str, evidence: &Value) -> Value {
    let mut entry = Map::new();
    entry.insert("project_id".into(), id.into());
    let mut missing = Vec::new();
    let dimensions: [(&str, Option<&str>, &[&str]); 4] = [
        ("ci", Some("ci"), &["ci"]),
        ("tests", None, &["unit", "integration"]),
        ("security", Some("security"), &["security"]),
        ("runtime", Some("runtime"), &["runtime"]),
    ];
    for (name, key, checks) in dimensions {
        let (value, absent) = dimension(evidence, key, checks);
        entry.insert(name.into(), value);
        if absent {
            missing.push(name);
        }
    }
    if evidence["freshness"]["status"] == UNKNOWN {
        missing.push("freshness");
    }
    let declared: Map<String, Value> = evidence["capability_verification"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some((
                c["capability"].as_str()?.to_string(),
                c["implementation_status"].clone(),
            ))
        })
        .collect();
    entry.insert("declared_implementation".into(), declared.into());
    entry.insert("freshness".into(), evidence["freshness"].clone());
    entry.insert("missing".into(), json!(missing));
    let mut references = Map::new();
    for key in ["commit", "workflow", "issue", "pull_request"] {
        if let Some(value) = evidence["evidence"].get(key) {
            references.insert(key.into(), value.clone());
        }
    }
    entry.insert("references".into(), references.into());
    entry.into()
}

pub fn review(source: &Source, project: Option<&str>) -> Result<Value, String> {
    let list = source
        .ontology
        .list_projects(None, None, None)
        .map_err(|e| e.to_string())?;
    project.map(crate::request::clean).transpose()?;
    let ids: Vec<&str> = match project {
        Some(id) => vec![id],
        None => list["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
            .collect(),
    };
    let mut projects = Vec::new();
    for id in ids {
        let evidence = source
            .ontology
            .project_evidence(id)
            .map_err(|e| e.to_string())?;
        projects.push(triage(id, &evidence));
    }
    let origin = &list["source"];
    Ok(json!({
        "source":{"file":origin["file"],"commit":origin["checkout"]["commit"],
            "working_tree":origin["checkout"]["working_tree"],"freshness":origin["freshness"]},
        "interpretation":"Values are claims recorded in the source. unknown/missing means no record, not failure; not-run means unverified; a CI pass is not runtime proof.",
        "projects":projects
    }))
}
