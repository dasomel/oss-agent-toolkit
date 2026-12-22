//! Turns a fixture checkout into a committed git repository.

use std::{fs, path::Path, process::Command};

/// Run git in `root`; returns trimmed stdout.
pub fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        // Background maintenance would change files while a test runs.
        .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

pub fn init(root: &Path) {
    git(root, &["init", "--quiet", "--initial-branch=trunk"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "--quiet", "-m", "fixture"]);
}

/// Change a tracked file without changing its size, so git has to re-read it.
pub fn modify(root: &Path) {
    let path = root.join("portfolio/milestones.json");
    let text = fs::read_to_string(&path).unwrap().replace("MVP", "mvp");
    fs::remove_file(&path).unwrap();
    fs::write(path, text).unwrap();
}
