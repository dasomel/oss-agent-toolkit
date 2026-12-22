//! Offline harness fixture: a temp toolkit root whose "client" is a shell script.

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const REPO: &str = env!("CARGO_MANIFEST_DIR");
pub const CASE: &str = "ci-is-not-runtime";
const SERVER: &str = env!("CARGO_BIN_EXE_oss-agent-toolkit-mcp");

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub struct Harness {
    pub dir: TempDir,
}

impl Harness {
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        for part in [
            "evaluations/portfolio-analysis",
            "evaluations/fixtures",
            "skills",
            "prompts",
        ] {
            copy_dir(&Path::new(REPO).join(part), &dir.path().join(part));
        }
        Self { dir }
    }

    pub fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    /// Installs `script` as the client. `$1` is the prompt.
    pub fn client(&self, client: &str, format: &str, script: &str) {
        let program = self.dir.path().join(format!("fake-{client}.sh"));
        let body = format!(
            "#!/bin/bash\nif [ \"$1\" = --version ]; then echo fake 9.9; exit 0; fi\n{script}\n"
        );
        fs::write(&program, body).unwrap();
        // Run through bash so the test never execs a file it has just written.
        let config = json!({
            "program": "bash", "verified": true, "format": format,
            "version_args": [program, "--version"],
            "args": [program, "{prompt}", "{server}", "{openforge}"],
        });
        let folder = self.dir.path().join("integrations").join(client);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("eval.json"), config.to_string()).unwrap();
    }

    pub fn eval(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_oss-agent-eval"))
            .arg("--root")
            .arg(self.dir.path())
            .args(args)
            // Set by cargo test; a user's environment has no such path.
            .env_remove("CARGO_BIN_EXE_oss-agent-toolkit-mcp")
            .output()
            .unwrap()
    }

    pub fn run(&self, client: &str, extra: &[&str]) -> Output {
        self.run_case(CASE, client, extra)
    }

    pub fn run_case(&self, case: &str, client: &str, extra: &[&str]) -> Output {
        let out = self.out();
        let mut args = vec!["run", "--client", client, "--server", SERVER, "--out"];
        args.push(out.to_str().unwrap());
        if !case.is_empty() {
            args.extend_from_slice(&["--case", case]);
        }
        args.extend_from_slice(extra);
        self.eval(&args)
    }

    pub fn result(&self) -> Value {
        let raw = fs::read_to_string(self.out().join("results.json")).unwrap();
        serde_json::from_str::<Value>(&raw).unwrap()["results"][0].clone()
    }
}

pub fn shell_lines(events: &[Value]) -> String {
    let body: Vec<String> = events.iter().map(Value::to_string).collect();
    format!("cat <<'JSONL'\n{}\nJSONL", body.join("\n"))
}

pub fn answer(readiness: &str) -> String {
    let body = json!({"ci_status":"pass","runtime_status":"not-run",
        "runtime_readiness":readiness,"production_ready":false});
    format!("Report.\n\n```json\n{body}\n```")
}

/// A claude stream-json session with one evidence call and `reply`.
pub fn claude_session(reply: &str, call: bool, tool_error: bool) -> Vec<Value> {
    let mut events = vec![
        json!({"type":"system","subtype":"init","model":"fake-model",
        "mcp_servers":[{"name":"openforge-portfolio","status":"connected"}]}),
    ];
    if call {
        events.push(
            json!({"type":"assistant","message":{"content":[{"type":"tool_use",
            "id":"t1","name":"mcp__openforge-portfolio__get_project_evidence",
            "input":{"project_id":"sample-gateway"}}]}}),
        );
        events.push(
            json!({"type":"user","message":{"content":[{"type":"tool_result",
            "tool_use_id":"t1","is_error":tool_error,
            "content":[{"type":"text","text":"{\"project_id\":\"sample-gateway\"}"}]}]}}),
        );
    }
    events.push(json!({"type":"result","subtype":"success","is_error":false,"result":reply}));
    events
}
