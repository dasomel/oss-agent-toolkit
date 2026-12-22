//! Turns client output into the normalised transcript fields.

use crate::{
    config::Format,
    transcript::{SERVER_NAME, ToolCall, Transcript},
};
use serde_json::Value;

const MAX_RESULT_CHARS: usize = 4000;

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Text of an MCP result, whether a plain string or a list of content blocks.
fn content_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items.iter().map(|v| string(&v["text"])).collect(),
        Value::Object(map) => map.get("content").map(content_text).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The server reports failures as a JSON object with an `error` string.
fn succeeded(result: &str) -> bool {
    serde_json::from_str::<Value>(result).map_or(true, |v| !v["error"].is_string())
}

fn truncate(text: &str) -> String {
    text.chars().take(MAX_RESULT_CHARS).collect()
}

pub fn parse(format: Format, stdout: &str, out: &mut Transcript) {
    out.tool_calls_observable = format != Format::Text;
    if format == Format::Text {
        out.final_text = stdout.to_string();
        out.errors.extend(
            stdout
                .lines()
                .filter(|l| l.contains("AGY_ERROR"))
                .map(str::to_string),
        );
        return;
    }
    let mut pending: Vec<String> = Vec::new();
    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            if line.contains("AGY_ERROR") {
                out.errors.push(line.to_string());
            }
            continue;
        };
        if format == Format::ClaudeStreamJson {
            claude(&event, out, &mut pending);
        } else {
            codex(&event, out);
        }
    }
    out.tool_calls.iter_mut().for_each(resource_read);
}

/// Client resource-read helpers count as a use of the server they name.
fn resource_read(call: &mut ToolCall) {
    let helper = ["ReadMcpResourceTool", "read_mcp_resource"].contains(&call.tool.as_str());
    if helper && call.arguments["server"] == SERVER_NAME {
        call.server = Some(SERVER_NAME.into());
        call.tool = string(&call.arguments["uri"]);
    }
}

/// `pending[i]` is the tool_use id of `out.tool_calls[i]`.
fn claude(event: &Value, out: &mut Transcript, pending: &mut Vec<String>) {
    let blocks = event["message"]["content"].as_array();
    match event["type"].as_str() {
        Some("system") if event["subtype"] == "init" => {
            out.model = event["model"].as_str().map(str::to_string);
            out.mcp_status = event["mcp_servers"]
                .as_array()
                .and_then(|list| list.iter().find(|s| s["name"] == SERVER_NAME))
                .map(|s| string(&s["status"]));
        }
        Some("assistant") => {
            for block in blocks.into_iter().flatten() {
                let kind = block["type"].as_str().unwrap_or_default();
                if !kind.ends_with("tool_use") {
                    continue;
                }
                let name = string(&block["name"]);
                let prefixed = name.strip_prefix("mcp__").filter(|_| kind == "tool_use");
                let (server, tool) = match prefixed {
                    Some(rest) => match rest.split_once("__") {
                        Some((server, tool)) => (Some(server.to_string()), tool.to_string()),
                        None => (None, name.clone()),
                    },
                    None => (None, name.clone()),
                };
                pending.push(string(&block["id"]));
                out.tool_calls.push(ToolCall {
                    server,
                    tool,
                    arguments: block["input"].clone(),
                    ..ToolCall::default()
                });
            }
        }
        Some("user") => {
            for block in blocks.into_iter().flatten() {
                let id = string(&block["tool_use_id"]);
                let Some(index) = pending.iter().position(|p| *p == id) else {
                    continue;
                };
                let result = content_text(&block["content"]);
                let call = &mut out.tool_calls[index];
                call.ok = block["is_error"] != true && succeeded(&result);
                call.result = truncate(&result);
            }
        }
        Some("result") => {
            out.completed = true;
            out.final_text = string(&event["result"]);
            if event["is_error"] == true {
                let detail = [&event["result"], &event["subtype"], &event["errors"]]
                    .iter()
                    .filter(|v| !v.is_null())
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                out.errors.push(detail);
            }
        }
        _ => {}
    }
}

fn codex(event: &Value, out: &mut Transcript) {
    if event["type"] == "turn.completed" {
        out.completed = true;
    }
    if event["type"] == "turn.failed" {
        out.errors.push(string(&event["error"]["message"]));
    }
    // Top-level "error" events can be transient retries; turn.failed is fatal.
    if event["type"] == "error" {
        out.stderr_tail.push_str(&string(&event["message"]));
        out.stderr_tail.push('\n');
    }
    if event["type"] != "item.completed" {
        return;
    }
    let item = &event["item"];
    match item["type"].as_str() {
        Some("agent_message") => out.final_text = string(&item["text"]),
        Some("reasoning" | "todo_list") => {}
        Some("error") => {
            out.stderr_tail.push_str(&string(&item["message"]));
            out.stderr_tail.push('\n');
        }
        Some("mcp_tool_call") => {
            let result = content_text(&item["result"]);
            let server = item["server"].as_str().map(str::to_string);
            let completed = item["status"] == "completed";
            if completed && server.as_deref() == Some(SERVER_NAME) {
                out.mcp_status = Some("connected".into());
            }
            out.tool_calls.push(ToolCall {
                server,
                tool: string(&item["tool"]),
                arguments: item["arguments"].clone(),
                ok: completed && item["error"].is_null() && succeeded(&result),
                result: truncate(&result),
            });
        }
        // Anything else is treated as an action outside the MCP server.
        kind => out.tool_calls.push(ToolCall {
            tool: kind.unwrap_or("untyped item").to_string(),
            ok: true,
            ..ToolCall::default()
        }),
    }
}
