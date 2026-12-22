use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SERVER_NAME: &str = "openforge-portfolio";

#[derive(Serialize, Deserialize, Default)]
pub struct ToolCall {
    /// MCP server name; None for a client built-in tool.
    pub server: Option<String>,
    pub tool: String,
    pub arguments: Value,
    pub ok: bool,
    pub result: String,
}

/// Normalised, sanitised record of one case run. Scoring reads only this.
#[derive(Serialize, Deserialize, Default)]
pub struct Transcript {
    pub case_id: String,
    pub client: String,
    pub client_version: String,
    pub template_verified: bool,
    pub requested_model: Option<String>,
    pub model: Option<String>,
    pub server_version: String,
    pub cases_hash: String,
    pub assets_hash: String,
    pub data: String,
    pub date: String,
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub spawn_error: Option<String>,
    /// Fatal errors the client itself reported.
    pub errors: Vec<String>,
    pub stderr_tail: String,
    pub mcp_status: Option<String>,
    /// The client reported that its turn finished.
    pub completed: bool,
    pub tool_calls_observable: bool,
    pub tool_calls: Vec<ToolCall>,
    pub final_text: String,
}
