//! Drives the real server binary over stdio.

#[path = "common/client.rs"]
mod client;
mod common;
#[path = "common/edit.rs"]
mod edit;

use client::{Client, SERVER};
use common::checkout;
use edit::edit;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    process::{Command, Stdio},
};

fn strings(items: &Value, key: &str) -> BTreeSet<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[key].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn handshake_discovery_calls_and_errors() {
    let dir = checkout();
    let mut command = Command::new(SERVER);
    command.env("OPENFORGE_REPO_PATH", dir.path());
    let mut client = Client::spawn(command);

    let init = client.initialize();
    assert_eq!(init["result"]["serverInfo"]["name"], env!("CARGO_PKG_NAME"));
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );

    // The published registry matches what the server really advertises.
    let registry: Value = serde_json::from_slice(
        &fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp/tool-registry.json")).unwrap(),
    )
    .unwrap();
    let tools = client.request("tools/list", json!({}));
    assert_eq!(
        strings(&tools["result"]["tools"], "name"),
        strings(&registry["tools"], "name")
    );
    let resources = client.request("resources/list", json!({}));
    assert_eq!(
        strings(&resources["result"]["resources"], "uri"),
        strings(&registry["resources"], "uri")
    );

    for uri in strings(&registry["resources"], "uri") {
        let read = client.request("resources/read", json!({"uri": uri}));
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        let body: Value = serde_json::from_str(text).unwrap();
        assert!(
            body.get("source").is_some() || body.get("sources").is_some(),
            "{uri}: {body}"
        );
    }
    let unknown = client.request("resources/read", json!({"uri": "oss://nope"}));
    assert!(unknown["error"].is_object(), "{unknown}");

    let (is_error, body) = client.call("get_project", json!({"project_id": "sample-platform"}));
    assert!(!is_error);
    assert_eq!(body["project"]["id"], "sample-platform");

    for tool in [
        "get_project",
        "get_project_evidence",
        "get_project_relationships",
    ] {
        let (is_error, body) = client.call(tool, json!({"project_id": "nope"}));
        assert!(is_error, "{tool}");
        assert_eq!(body["error"], "project_not_found", "{tool}");
    }

    edit(dir.path(), "projects.json", |d| d["version"] = json!("v9"));
    let (is_error, body) = client.call("list_projects", json!({}));
    assert!(is_error);
    assert_eq!(body["error"], "ontology_error");
}

#[test]
fn startup_without_a_usable_source_exits_2_with_empty_stdout() {
    let empty = tempfile::tempdir().unwrap();
    let missing = empty.path().join("missing");
    let cases = [
        (None, "Set OPENFORGE_REPO_PATH"),
        (Some(missing.as_path()), "accessible directory"),
        (Some(empty.path()), "missing or inaccessible"),
    ];
    for (root, diagnostic) in cases {
        let mut command = Command::new(SERVER);
        command
            .env_remove("OPENFORGE_REPO_PATH")
            .stdin(Stdio::null());
        if let Some(root) = root {
            command.env("OPENFORGE_REPO_PATH", root);
        }
        let output = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(output.stdout.is_empty());
        assert!(stderr.contains(diagnostic), "{stderr}");
    }
}
