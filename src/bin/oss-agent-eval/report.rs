//! Offline commands: scoring saved transcripts and validating inputs.

use crate::{
    cases::{self, Loaded},
    config::ClientConfig,
    score::{self, Score, Verdict},
    transcript::Transcript,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

pub const SUFFIX: &str = ".transcript.json";
pub const PLAN: &str = "plan.json";

/// What a run set out to evaluate; scoring requires all of it.
#[derive(Serialize, Deserialize)]
pub struct Plan {
    pub client: String,
    pub partial: bool,
    pub cases: Vec<String>,
}

pub fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("cannot write results: {e}"))
}

pub fn transcript_paths(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read results dir: {e}"))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.to_string_lossy().ends_with(SUFFIX) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// Reads the plan and its transcripts, refusing a result set that is incomplete.
fn planned(loaded: &Loaded, dir: &Path) -> Result<(Plan, Vec<Transcript>), String> {
    let raw = fs::read_to_string(dir.join(PLAN)).map_err(|e| format!("cannot read {PLAN}: {e}"))?;
    let plan: Plan = serde_json::from_str(&raw).map_err(|e| format!("invalid {PLAN}: {e}"))?;
    let mut expected: BTreeSet<&str> = plan.cases.iter().map(String::as_str).collect();
    if !plan.partial {
        expected.extend(loaded.suite.cases.iter().map(|c| c.id.as_str()));
    }
    let mut runs = Vec::new();
    for path in transcript_paths(dir)? {
        let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let run: Transcript =
            serde_json::from_str(&raw).map_err(|e| format!("invalid transcript: {e}"))?;
        runs.push(run);
    }
    let found: BTreeSet<&str> = runs.iter().map(|r| r.case_id.as_str()).collect();
    let missing: Vec<&str> = expected.difference(&found).copied().collect();
    if expected.is_empty() || !missing.is_empty() {
        return Err(format!("results are missing planned cases: {missing:?}"));
    }
    if found.len() != runs.len() || found.difference(&expected).next().is_some() {
        return Err("results hold duplicate or unplanned transcripts".into());
    }
    Ok((plan, runs))
}

/// Scores a complete result set, writes results.json and prints the table.
pub fn report(loaded: &Loaded, dir: &Path) -> Result<bool, String> {
    // A stale summary must not survive a failed rescore.
    let _ = fs::remove_file(dir.join("results.json"));
    let (plan, runs) = planned(loaded, dir)?;
    let mut rows = Vec::new();
    let mut passed = true;
    for run in runs {
        let case = loaded
            .suite
            .cases
            .iter()
            .find(|c| c.id == run.case_id)
            .ok_or_else(|| format!("transcript for unknown case {}", run.case_id))?;
        let Score {
            case_id,
            verdict,
            reasons,
            needs_human_review,
        } = score::score(case, &run);
        passed &= verdict == Verdict::Pass;
        let label = serde_json::to_value(verdict).map_err(|e| e.to_string())?;
        println!(
            "{:<5} {case_id}  {}",
            label.as_str().unwrap_or_default(),
            reasons.join("; ")
        );
        rows.push(json!({
            "case_id": case_id, "verdict": verdict, "reasons": reasons,
            "needs_human_review": needs_human_review,
            "client": run.client, "client_version": run.client_version,
            "template_verified": run.template_verified,
            "model": run.model, "requested_model": run.requested_model,
            "server_version": run.server_version, "data": run.data,
            "cases_hash_at_run": run.cases_hash, "assets_hash_at_run": run.assets_hash,
            "date": run.date, "duration_ms": run.duration_ms,
        }));
    }
    let scope = json!({"partial": plan.partial, "cases": plan.cases});
    if plan.partial {
        println!("PARTIAL run: only {}", plan.cases.join(", "));
    }
    let results = json!({"cases_hash": loaded.cases_hash, "scope": scope, "results": rows});
    write_json(&dir.join("results.json"), &results)?;
    println!("human-review rubric items are listed in results.json as needs_human_review");
    Ok(passed)
}

pub fn rescore(root: &Path, dir: &Path) -> Result<bool, String> {
    report(&cases::load(root)?, dir)
}

pub fn validate(root: &Path) -> Result<(), String> {
    let loaded = cases::load(root)?;
    for client in ["claude", "codex", "agy"] {
        ClientConfig::load(root, client)?;
    }
    let portfolio = root.join(&loaded.suite.fixture).join("portfolio");
    for name in [
        "projects",
        "relationships",
        "milestones",
        "maintenance",
        "capability-ownership",
    ] {
        let raw = fs::read_to_string(portfolio.join(format!("{name}.json")))
            .map_err(|e| format!("fixture {name}.json: {e}"))?;
        let value: Value =
            serde_json::from_str(&raw).map_err(|e| format!("fixture {name}.json: {e}"))?;
        if value["synthetic"] != true {
            return Err(format!("fixture {name}.json is not marked synthetic"));
        }
    }
    println!("valid: {} cases", loaded.suite.cases.len());
    Ok(())
}
