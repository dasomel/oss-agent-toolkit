//! Query behaviour: filters, unknown projects, and unresolved references.

mod common;
#[path = "common/edit.rs"]
mod edit;

use common::checkout;
use edit::edit;
use oss_agent_toolkit::{Ontology, OntologyError};
use serde_json::json;

#[test]
fn filters_projects() {
    let dir = checkout();
    let source = Ontology::new(dir.path()).unwrap();
    let ids = |status, category, role| {
        let result = source.list_projects(status, category, role).unwrap();
        result["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(Some("active"), None, None), ["sample-platform"]);
    assert_eq!(ids(None, Some("tools"), None), ["sample-consumer"]);
    assert_eq!(ids(None, None, Some("consumer")), ["sample-consumer"]);
}

#[test]
fn empty_string_filters_mean_no_filter() {
    let dir = checkout();
    let source = Ontology::new(dir.path()).unwrap();
    let projects = source.list_projects(Some(""), Some(""), Some("")).unwrap();
    assert_eq!(projects["projects"].as_array().unwrap().len(), 2);
    let edges = source.relationships(Some("")).unwrap();
    assert_eq!(edges["relationships"].as_array().unwrap().len(), 1);
}

#[test]
fn unknown_project_is_a_typed_error_everywhere() {
    let dir = checkout();
    let source = Ontology::new(dir.path()).unwrap();
    for result in [
        source.get_project("nope"),
        source.project_evidence("nope"),
        source.relationships(Some("nope")),
    ] {
        let Err(error @ OntologyError::ProjectNotFound { .. }) = result else {
            panic!("expected project_not_found, got {result:?}");
        };
        assert_eq!(error.body()["error"], "project_not_found");
        assert_eq!(error.body()["project_id"], "nope");
        assert_eq!(error.body()["source"]["file"], "portfolio/projects.json");
    }
}

#[test]
fn known_project_without_relationships_is_an_empty_list() {
    let dir = checkout();
    edit(dir.path(), "relationships.json", |d| {
        d["relationships"] = json!([]);
    });
    let result = Ontology::new(dir.path())
        .unwrap()
        .relationships(Some("sample-platform"))
        .unwrap();
    assert_eq!(result["relationships"], json!([]));
}

#[test]
fn unresolved_capability_references_are_reported() {
    let dir = checkout();
    edit(dir.path(), "capability-ownership.json", |d| {
        d["capabilities"][0]["owner"] = json!("missing-project");
    });
    let gaps = Ontology::new(dir.path())
        .unwrap()
        .capability_gaps()
        .unwrap();
    assert_eq!(gaps["gaps"][0]["owner_valid"], false);
}

#[test]
fn invalid_consumers_are_listed_by_name() {
    let dir = checkout();
    edit(dir.path(), "capability-ownership.json", |d| {
        d["capabilities"][0]["consumers"] = json!(["ghost", "sample-consumer", "phantom"]);
    });
    let gaps = Ontology::new(dir.path())
        .unwrap()
        .capability_gaps()
        .unwrap();
    assert_eq!(
        gaps["gaps"][0]["invalid_consumers"],
        json!(["ghost", "phantom"])
    );
    assert_eq!(gaps["gaps"][0]["owner_valid"], true);
}
