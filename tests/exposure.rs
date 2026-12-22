//! Output allowlists: documented fields are exposed with their types, nothing else is.

mod common;
#[path = "common/edit.rs"]
mod edit;

use common::checkout;
use edit::edit;
use oss_agent_toolkit::Ontology;
use serde_json::{Value, json};

#[test]
fn milestone_and_policy_fields_of_the_v1_contract_are_exposed() {
    let dir = checkout();
    let source = Ontology::new(dir.path()).unwrap();
    let milestones = source.milestones().unwrap();
    assert_eq!(
        milestones["milestones"][0],
        json!({"id": "mvp", "name": "MVP", "status": "implementing",
            "metric": "adoption_percent", "current": 61.5, "target": 70, "unit": "%"})
    );
    assert_eq!(
        milestones["milestones"][1]["projects"],
        json!({"sample-platform": "design-adopted"})
    );
    assert_eq!(
        source.capability_ownership().unwrap()["policy"],
        json!({"single_source_of_truth": true,
            "duplicate_issue_rule": "Do not duplicate owned capabilities.",
            "allowed_relationships": ["owns", "consumes"]})
    );
}

#[test]
fn numeric_issue_and_pull_request_stay_numbers_and_null_is_omitted() {
    let dir = checkout();
    let source = Ontology::new(dir.path()).unwrap();
    let evidence = source.project_evidence("sample-platform").unwrap()["evidence"].clone();
    assert_eq!(evidence["issue"], json!(114));
    assert!(evidence.get("pull_request").is_none());

    edit(dir.path(), "projects.json", |d| {
        let e = &mut d["projects"][0]["status"]["evidence"];
        e["issue"] = json!(1.5);
        e["pull_request"] = json!(7);
    });
    let evidence = source.project_evidence("sample-platform").unwrap()["evidence"].clone();
    assert!(evidence.get("issue").is_none());
    assert_eq!(evidence["pull_request"], json!(7));
}

#[test]
fn private_values_and_wrong_types_never_leak() {
    let dir = checkout();
    let secret = json!({"owner_email": "private@example.invalid"});
    let leak = |d: &mut Value, pointer: &str, key: &str| {
        d.pointer_mut(pointer).unwrap()[key] = secret.clone();
    };
    edit(dir.path(), "projects.json", |d| {
        for key in ["archetype", "adoption_percent", "owner_email"] {
            leak(d, "/projects/0", key);
        }
        for key in ["revision", "milestone", "progress_percent", "owner_email"] {
            leak(d, "/projects/0/status", key);
        }
        leak(d, "/projects/0/status/capabilities/sample-api", "standard");
        leak(d, "/projects/0/status/evidence", "issue");
        leak(d, "/portfolio", "adr_count");
    });
    edit(dir.path(), "relationships.json", |d| {
        for key in ["impact", "scope", "evidence", "owner_email"] {
            leak(d, "/relationships/0", key);
        }
    });
    edit(dir.path(), "capability-ownership.json", |d| {
        for key in ["duplicate_issue_rule", "single_owner", "owner_email"] {
            leak(d, "/policy", key);
        }
        d["policy"]["allowed_relationships"] = json!([secret]);
        leak(d, "/capabilities/0", "scope");
    });
    edit(dir.path(), "milestones.json", |d| {
        for key in ["metric", "current", "unit", "owner_email"] {
            leak(d, "/milestones/0", key);
        }
        leak(d, "/milestones/1/projects", "sample-platform");
        d["milestones"][1]["projects"]["private@example.invalid"] = json!("x");
        d["allowed_statuses"] = json!([secret]);
    });
    edit(dir.path(), "maintenance.json", |d| {
        for key in ["strategic_role", "review_cadence"] {
            leak(d, "/projects/0", key);
        }
        d["projects"][0]["maintenance_owner"] = json!("private@example.invalid");
    });

    let source = Ontology::new(dir.path()).unwrap();
    let rendered = json!([
        source.overview().unwrap(),
        source.list_projects(None, None, None).unwrap(),
        source.project_evidence("sample-platform").unwrap(),
        source.relationships(None).unwrap(),
        source.capability_ownership().unwrap(),
        source.milestones().unwrap(),
        source.maintenance().unwrap(),
    ])
    .to_string();
    assert!(!rendered.contains("private@example.invalid"), "{rendered}");
    assert!(!rendered.contains("owner_email"), "{rendered}");
    assert!(!rendered.contains("maintenance_owner"), "{rendered}");
}

#[test]
fn only_public_github_urls_without_query_survive() {
    let dir = checkout();
    edit(dir.path(), "projects.json", |d| {
        let status = &mut d["projects"][0]["status"];
        status["proposed_relationships"] = json!([{"target": "sample-consumer"}]);
        status["evidence"]["issue"] = json!("https://internal.example.invalid/issue/1");
        status["evidence"]["pull_request"] =
            json!("https://github.com/example/repo/pull/1?token=secret#frag");
        status["evidence"]["workflow"] = json!("https://user:pw@github.com/example/repo");
    });
    edit(dir.path(), "relationships.json", |d| {
        d["relationships"][0]["evidence"] = json!("https://internal.example.invalid/private");
    });
    let source = Ontology::new(dir.path()).unwrap();
    let project = source.get_project("sample-platform").unwrap();
    assert_eq!(
        project["project"]["status"]["evidence"]["pull_request"],
        "https://github.com/example/repo/pull/1"
    );
    let rendered = json!([project, source.relationships(None).unwrap()]).to_string();
    for forbidden in [
        "internal.example.invalid",
        "token=secret",
        "user:pw",
        "proposed_relationships",
    ] {
        assert!(!rendered.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn evidence_values_are_validated_one_by_one() {
    let cases = [
        ("ci", json!("pass"), true),
        ("ci", json!("unknown"), true),
        ("ci", json!("passed"), false),
        ("security", json!("fail"), true),
        ("runtime", json!("green"), false),
        ("commit", json!("abcdef0"), true),
        ("commit", json!("abcdef"), false),
        ("commit", json!("abcdefg"), false),
        ("commit", json!("a".repeat(65)), false),
        ("issue", json!("#12"), true),
        ("issue", json!("#"), false),
        ("issue", json!(0), false),
        ("workflow", json!("https://github.com/a/b"), true),
        ("workflow", json!("http://github.com/a/b"), false),
        ("workflow", json!("https://github.com:8443/a/b"), false),
        ("workflow", json!("https://user@github.com/a/b"), false),
        (
            "workflow",
            json!("https://github.com.evil.example/a"),
            false,
        ),
    ];
    for (key, value, kept) in cases {
        let dir = checkout();
        edit(dir.path(), "projects.json", |d| {
            d["projects"][0]["status"]["evidence"] = json!({ key: value.clone() });
        });
        let source = Ontology::new(dir.path()).unwrap();
        let evidence = source.project_evidence("sample-platform").unwrap()["evidence"].clone();
        assert_eq!(
            evidence.get(key).is_some(),
            kept,
            "{key}={value}: {evidence}"
        );
    }
}
