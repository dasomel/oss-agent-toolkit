//! Source structure: fail closed on anything the reader does not support.

mod common;
#[path = "common/edit.rs"]
mod edit;

use common::checkout;
use edit::edit;
use oss_agent_toolkit::Ontology;
use serde_json::json;

fn error(root: &std::path::Path) -> String {
    Ontology::new(root)
        .unwrap()
        .overview()
        .unwrap_err()
        .to_string()
}

#[test]
fn unsupported_or_malformed_structures_fail_closed() {
    let cases: [(&str, &str, serde_json::Value, &str); 8] = [
        (
            "projects.json",
            "/version",
            json!("openforge-portfolio/v9"),
            "version must be",
        ),
        (
            "projects.json",
            "/updated_at",
            json!(20991231),
            "updated_at",
        ),
        (
            "projects.json",
            "/updated_at",
            json!("not-a-date"),
            "updated_at",
        ),
        (
            "projects.json",
            "/projects",
            json!({}),
            "projects must be an array",
        ),
        (
            "projects.json",
            "/projects/0/category",
            json!(null),
            "category",
        ),
        (
            "projects.json",
            "/projects/0/name",
            json!({"nested": 1}),
            "name",
        ),
        (
            "projects.json",
            "/projects/0/id",
            json!("../x"),
            "identifier",
        ),
        (
            "capability-ownership.json",
            "/capabilities/0/consumers",
            json!([1]),
            "consumers",
        ),
    ];
    for (file, pointer, value, expected) in cases {
        let dir = checkout();
        edit(dir.path(), file, |data| {
            *data.pointer_mut(pointer).unwrap() = value;
        });
        let message = error(dir.path());
        assert!(message.contains(expected), "{pointer}: {message}");
    }
}

#[test]
fn every_required_record_field_fails_closed() {
    let cases = [
        (
            "relationships.json",
            "relationships",
            &["source", "target", "type", "status"][..],
        ),
        ("milestones.json", "milestones", &["id", "name", "status"]),
        (
            "maintenance.json",
            "projects",
            &["project", "maintenance_status"],
        ),
        (
            "capability-ownership.json",
            "capabilities",
            &["id", "owner"],
        ),
        (
            "projects.json",
            "projects",
            &["repository", "development_status", "role"],
        ),
    ];
    for (file, list, fields) in cases {
        for field in fields {
            for bad in [json!(null), json!(""), json!(3)] {
                let dir = checkout();
                edit(dir.path(), file, |d| d[list][0][*field] = bad.clone());
                let message = error(dir.path());
                assert!(message.contains(field), "{file} {field}={bad}: {message}");
            }
        }
    }
}

#[test]
fn dates_must_be_exactly_yyyy_mm_dd() {
    for date in [
        "2026-1-5",
        "2026-12-2",
        " 2026-12-20",
        "2026-12-20 ",
        "+2026-12-20",
        "2026-13-01",
    ] {
        let dir = checkout();
        edit(dir.path(), "projects.json", |d| {
            d["updated_at"] = json!(date)
        });
        assert!(error(dir.path()).contains("updated_at"), "{date:?}");
    }
}
