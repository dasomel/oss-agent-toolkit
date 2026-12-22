//! Temporary git checkout of the synthetic fixture, shared by the Workbench tests.

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

pub const RELATIONSHIPS: &str = "portfolio/relationships.json";
/// Hand-formatted like the real source, so formatting churn would be visible.
pub const SOURCE: &str = r#"{
  "version": "openforge-relationships/v1",
  "updated_at": "2026-12-20",
  "relationship_types": ["consumes", "provides"],
  "relationship_statuses": ["implemented", "tested", "proposed", "absent"],
  "relationships": [
    {"source":"sample-consumer","target":"sample-platform","type":"consumes","impact":"low","scope":"fixture {status}","status":"implemented"}
  ],
  "standards": []
}
"#;

pub struct Lab {
    pub dir: TempDir,
}

impl Lab {
    pub fn new() -> Self {
        let lab = Self {
            dir: TempDir::new().unwrap(),
        };
        let portfolio = lab.openforge().join("portfolio");
        fs::create_dir_all(&portfolio).unwrap();
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/openforge/portfolio");
        for entry in fs::read_dir(fixture).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), portfolio.join(entry.file_name())).unwrap();
        }
        fs::write(lab.openforge().join(RELATIONSHIPS), SOURCE).unwrap();
        lab.git(&["init", "-q"]);
        lab.git(&["add", "."]);
        lab.git(&["commit", "-qm", "synthetic fixture"]);
        lab
    }

    pub fn openforge(&self) -> PathBuf {
        self.dir.path().join("openforge")
    }

    pub fn state(&self) -> PathBuf {
        self.dir.path().join("state")
    }

    pub fn git(&self, args: &[&str]) -> Output {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.openforge())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            // Background maintenance would change files while a test compares them.
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        output
    }

    pub fn command(&self, state: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_oss-workbench"));
        command
            .args(args)
            .env("OPENFORGE_REPO_PATH", self.openforge())
            .env("OSS_WORKBENCH_STATE_DIR", state);
        command
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.command(&self.state(), args).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {stderr}");
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn refused(&self, args: &[&str], because: &str) {
        let output = self.command(&self.state(), args).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{args:?} must fail");
        assert!(stderr.contains(because), "{args:?}: {stderr}");
        assert!(output.stdout.is_empty(), "{args:?} printed on failure");
    }

    pub fn file(&self, proposal: &Value) -> String {
        let path = self.dir.path().join("proposal.json");
        fs::write(&path, proposal.to_string()).unwrap();
        path.to_str().unwrap().to_string()
    }

    pub fn propose(&self, proposal: &Value) -> Value {
        let out = self.ok(&["propose", "--file", &self.file(proposal)]);
        serde_json::from_str(&out).unwrap()
    }

    pub fn decide(&self, id: &str, verdict: &str) {
        self.ok(&[
            "decide",
            id,
            verdict,
            "--reviewer",
            "alice",
            "--reason",
            "checked",
        ]);
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.state().join("audit.jsonl")).unwrap_or_default()
    }

    pub fn actions(&self) -> Vec<String> {
        self.log()
            .lines()
            .map(|l| {
                let event: Value = serde_json::from_str(l).unwrap();
                event["action"].as_str().unwrap().to_string()
            })
            .collect()
    }

    /// Every file under the checkout, `.git` included, with its exact bytes.
    pub fn tree(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.openforge()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path, bytes);
                }
            }
        }
        files
    }
}

pub fn addition() -> Value {
    json!({"kind":"add","source":"sample-platform","target":"sample-consumer","type":"provides",
        "impact":"medium","scope":"sample API","status":"proposed","rationale":"mirrors consumer",
        "evidence":["https://github.com/example/sample-platform/pull/1"]})
}

pub fn status_change() -> Value {
    json!({"kind":"status","source":"sample-consumer","target":"sample-platform",
        "type":"consumes","status":"tested","rationale":"tests exist","evidence":["ci run 1","https://github.com/example/sample-platform/actions/runs/1"]})
}
