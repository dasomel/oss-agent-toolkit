//! Source files: fail closed on anything unsafe to read.

mod common;
#[path = "common/edit.rs"]
mod edit;

use common::checkout;
use edit::edit;
use oss_agent_toolkit::Ontology;
use serde_json::json;
use std::fs;

fn error(root: &std::path::Path) -> String {
    Ontology::new(root)
        .unwrap()
        .overview()
        .unwrap_err()
        .to_string()
}

#[test]
fn counts_every_source() {
    let dir = checkout();
    let overview = Ontology::new(dir.path()).unwrap().overview().unwrap();
    assert_eq!(
        overview["counts"],
        json!({"projects": 2, "relationships": 1, "milestones": 2,
            "capabilities": 1, "maintenance_records": 1})
    );
}

#[test]
fn missing_source_fails_closed() {
    let dir = checkout();
    fs::remove_file(dir.path().join("portfolio/milestones.json")).unwrap();
    let message = Ontology::new(dir.path())
        .unwrap()
        .milestones()
        .unwrap_err()
        .to_string();
    assert!(message.contains("missing"), "{message}");
    assert!(!message.contains(dir.path().to_str().unwrap()));
}

#[test]
fn malformed_json_fails_closed() {
    let dir = checkout();
    fs::write(dir.path().join("portfolio/projects.json"), "{broken").unwrap();
    assert!(error(dir.path()).contains("valid JSON"));
}

#[cfg(unix)]
#[test]
fn symlink_escaping_the_root_is_rejected() {
    let dir = checkout();
    let outside = tempfile::NamedTempFile::new().unwrap();
    let path = dir.path().join("portfolio/projects.json");
    fs::copy(&path, outside.path()).unwrap();
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(outside.path(), &path).unwrap();
    assert!(error(dir.path()).contains("escapes"));
}

#[cfg(unix)]
#[test]
fn a_symlink_inside_the_root_is_followed() {
    let dir = checkout();
    let data = dir.path().join("data");
    fs::rename(dir.path().join("portfolio"), &data).unwrap();
    std::os::unix::fs::symlink(&data, dir.path().join("portfolio")).unwrap();
    assert!(Ontology::new(dir.path()).unwrap().overview().is_ok());
}

#[test]
fn a_source_that_is_not_a_regular_file_is_rejected() {
    for fifo in [false, true] {
        let dir = checkout();
        let path = dir.path().join("portfolio/projects.json");
        fs::remove_file(&path).unwrap();
        if fifo {
            let status = std::process::Command::new("mkfifo").arg(&path).status();
            assert!(status.unwrap().success());
        } else {
            fs::create_dir(&path).unwrap();
        }
        assert!(error(dir.path()).contains("not a file"));
    }
}

#[test]
fn oversized_source_is_rejected() {
    let dir = checkout();
    let file = fs::File::options()
        .write(true)
        .open(dir.path().join("portfolio/projects.json"))
        .unwrap();
    file.set_len(10 * 1024 * 1024 + 1).unwrap();
    assert!(error(dir.path()).contains("safety limit"));
}

#[test]
fn non_git_checkout_is_explicit() {
    let dir = checkout();
    let provenance = Ontology::new(dir.path()).unwrap().source_provenance();
    assert_eq!(provenance["revision_status"], "not-a-git-checkout");
    assert!(provenance["commit"].is_null());
}

#[test]
fn old_and_future_dates_are_not_current() {
    for (date, expected) in [("2000-01-01", "stale"), ("2999-01-01", "future-dated")] {
        let dir = checkout();
        edit(dir.path(), "milestones.json", |d| {
            d["updated_at"] = json!(date)
        });
        let result = Ontology::new(dir.path()).unwrap().milestones().unwrap();
        assert_eq!(result["source"]["freshness"]["status"], expected);
    }
}
