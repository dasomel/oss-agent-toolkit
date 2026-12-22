//! Checkout provenance: accurate, bounded in time, and unable to be steered or to run programs.

#[path = "common/client.rs"]
mod client;
mod common;
#[path = "common/repo.rs"]
mod repo;

use client::{Client, SERVER};
use common::checkout;
use oss_agent_toolkit::Ontology;
use repo::{git, init, modify};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::channel,
    time::Duration,
};

fn provenance(root: &Path) -> Value {
    Ontology::new(root).unwrap().source_provenance()
}

/// An executable that leaves a marker when anything runs it.
fn trap(root: &Path) -> (PathBuf, PathBuf) {
    let marker = root.join(".git/launched");
    let script = root.join(".git/trap.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    (script, marker)
}

fn append(path: &Path, bytes: &[u8]) {
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

#[test]
fn reports_commit_branch_and_clean_or_modified_tree() {
    let dir = checkout();
    init(dir.path());
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let clean = provenance(dir.path());
    assert_eq!(
        clean,
        json!({"repository": "dasomel/openforge", "commit": head, "branch": "trunk",
            "working_tree": "clean", "revision_status": "identified"})
    );
    modify(dir.path());
    assert_eq!(provenance(dir.path())["working_tree"], "modified");
}

#[test]
fn untracked_files_count_and_info_exclude_is_honoured() {
    let dir = checkout();
    init(dir.path());
    fs::write(dir.path().join("ignored.tmp"), "x").unwrap();
    append(&dir.path().join(".git/info/exclude"), b"\nignored.tmp\n");
    assert_eq!(provenance(dir.path())["working_tree"], "clean");
    fs::write(dir.path().join("untracked.json"), "{}").unwrap();
    assert_eq!(provenance(dir.path())["working_tree"], "modified");
}

#[test]
fn linked_worktree_is_identified() {
    let dir = checkout();
    init(dir.path());
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    git(
        dir.path(),
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "side",
            linked.to_str().unwrap(),
        ],
    );
    let result = provenance(&linked);
    assert_eq!(result["branch"], "side");
    assert_eq!(result["working_tree"], "clean");
    assert_eq!(result["commit"], git(&linked, &["rev-parse", "HEAD"]));
}

#[test]
fn checkout_config_cannot_launch_fsmonitor_or_filter_programs() {
    // Driver names as raw bytes: one ordinary, one that is not UTF-8.
    for driver in [b"probe".as_slice(), b"\xff".as_slice()] {
        let dir = checkout();
        let root = dir.path();
        let mut attributes = b"*.json filter=".to_vec();
        attributes.extend_from_slice(driver);
        attributes.push(b'\n');
        fs::write(root.join(".gitattributes"), attributes).unwrap();
        init(root);
        let (script, marker) = trap(root);
        let script = script.display();
        let mut config = format!("[core]\n\tfsmonitor = {script}\n[filter \"").into_bytes();
        config.extend_from_slice(driver);
        config.extend(format!("\"]\n\tclean = {script}\n\trequired = true\n").into_bytes());
        append(&root.join(".git/config"), &config);
        modify(root);

        let result = provenance(root);
        assert!(!marker.exists(), "program launched for driver {driver:?}");
        assert_eq!(result["working_tree"], "modified");
    }
}

#[test]
fn partial_clone_config_cannot_launch_a_remote_helper() {
    let dir = checkout();
    let root = dir.path();
    init(root);
    let (script, marker) = trap(root);
    let head = git(root, &["rev-parse", "HEAD"]);
    let config = format!(
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tpartialClone = origin\n\
         [remote \"origin\"]\n\turl = ext::{}\n\tpromisor = true\n\
         [protocol \"ext\"]\n\tallow = always\n",
        script.display()
    );
    append(&root.join(".git/config"), config.as_bytes());
    // A missing HEAD commit is what makes git try to fetch it.
    fs::remove_file(root.join(".git/objects").join(&head[..2]).join(&head[2..])).unwrap();

    let result = provenance(root);
    assert!(!marker.exists(), "remote helper was launched");
    assert_eq!(result["working_tree"], "unknown");
}

#[test]
fn a_blocking_git_read_hits_the_deadline_and_data_still_loads() {
    let dir = checkout();
    let root = dir.path().to_path_buf();
    init(&root);
    let fifo = root.join(".gitignore");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let (sender, receiver) = channel();
    let thread_root = root.clone();
    std::thread::spawn(move || {
        let source = Ontology::new(&thread_root).unwrap();
        sender.send(source.overview().unwrap()).unwrap();
    });
    let overview = receiver
        .recv_timeout(Duration::from_secs(8))
        .expect("provenance must give up on a blocked git");
    assert_eq!(overview["counts"]["projects"], 2);
    let checkout = &overview["sources"]["projects"]["checkout"];
    assert_eq!(checkout["working_tree"], "unknown");
    assert_eq!(checkout["revision_status"], "identified");
}

#[test]
fn inherited_git_variables_cannot_redirect_to_another_repository() {
    let dir = checkout();
    init(dir.path());
    let other = checkout();
    fs::write(other.path().join("other"), "x").unwrap();
    init(other.path());
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let git_dir = other.path().join(".git");

    let mut command = Command::new(SERVER);
    command
        .env("OPENFORGE_REPO_PATH", dir.path())
        .env("GIT_DIR", &git_dir)
        .env("GIT_COMMON_DIR", &git_dir)
        .env("GIT_WORK_TREE", other.path())
        .env("GIT_INDEX_FILE", git_dir.join("index"))
        .env("GIT_OBJECT_DIRECTORY", git_dir.join("objects"))
        .env("GIT_CONFIG_PARAMETERS", "'core.bare'='true'");
    let mut client = Client::spawn(command);
    client.initialize();
    let (_, body) = client.call("get_portfolio_overview", json!({}));
    let checkout = &body["sources"]["projects"]["checkout"];
    assert_eq!(checkout["commit"], head);
    assert_eq!(checkout["working_tree"], "clean");
}

#[test]
fn an_empty_git_directory_does_not_borrow_the_parent_commit() {
    let parent = checkout();
    let child = parent.path().join("child");
    fs::create_dir_all(child.join(".git")).unwrap();
    fs::create_dir(child.join("portfolio")).unwrap();
    init(parent.path());
    let result = provenance(&child);
    assert!(result["commit"].is_null(), "{result}");
    assert_eq!(result["revision_status"], "unavailable");
}

#[test]
fn leading_tilde_in_the_configured_path_is_expanded() {
    let dir = checkout();
    let name = dir.path().file_name().unwrap().to_str().unwrap();
    let mut command = Command::new(SERVER);
    command
        .env("HOME", dir.path().parent().unwrap())
        .env("OPENFORGE_REPO_PATH", format!("~/{name}"));
    let mut client = Client::spawn(command);
    assert!(client.initialize()["result"].is_object());
}
