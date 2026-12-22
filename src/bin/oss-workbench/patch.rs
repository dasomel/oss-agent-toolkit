//! Textual edits to the relationships source, so formatting outside the change is untouched.
//! D2: the file is hand-formatted; re-serialising it would rewrite every line.

use crate::request::{Kind, Request};
use serde_json::Value;
use std::ops::Range;

const CONTEXT: usize = 3;

/// Index just past the closing quote of the string that opens at `start`.
fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() && bytes[i] != b'"' {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(bytes.len())
}

/// Index just past the string, array, or object that opens at `start`.
fn value_end(bytes: &[u8], start: usize) -> Option<usize> {
    let (mut i, mut depth) = (start, 0_usize);
    while i < bytes.len() {
        match bytes[i] {
            b'"' => i = string_end(bytes, i) - 1,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ if depth == 0 => return None,
            _ => {}
        }
        i += 1;
        if depth == 0 {
            return Some(i);
        }
    }
    None
}

/// Span of the value of a top-level `key` in the JSON object `text`.
fn value_span(text: &str, key: &str) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let (mut i, mut depth) = (0, 0_usize);
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let end = string_end(bytes, i);
                if depth == 1
                    && serde_json::from_str::<String>(&text[i..end]).is_ok_and(|s| s == key)
                    && let Some(rest) = text[end..].trim_start().strip_prefix(':')
                {
                    let start = text.len() - rest.trim_start().len();
                    return Some(start..value_end(bytes, start)?);
                }
                i = end;
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Spans of the objects directly inside the array `text`.
fn elements(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let (mut i, mut depth, mut start) = (0, 0_usize, 0);
    let mut spans = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = string_end(bytes, i);
                continue;
            }
            b'{' | b'[' => {
                if depth == 1 {
                    start = i;
                }
                depth += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 1 {
                    spans.push(start..i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    spans
}

fn quoted(value: &str) -> String {
    Value::from(value).to_string()
}

/// D3: `evidence` follows OpenForge's rule: set for implemented/tested, absent otherwise.
/// Other references stay in the Workbench log.
fn change_edge(object: &mut String, request: &Request) -> Option<()> {
    let status = value_span(object, "status")?;
    object.replace_range(status, &quoted(&request.status));
    let evidence = value_span(object, "evidence");
    match (request.evidence_url(), evidence) {
        (Some(url), Some(span)) => object.replace_range(span, &quoted(url)),
        (Some(url), None) => {
            let end = value_span(object, "status")?.end;
            object.insert_str(end, &format!(",\"evidence\":{}", quoted(url)));
        }
        (None, Some(span)) if !request.needs_evidence() => {
            let key = object[..span.start].rfind("\"evidence\"")?;
            let before = object[..key].trim_end();
            if before.ends_with(',') {
                let comma = before.len() - 1;
                object.replace_range(comma..span.end, "");
            } else {
                let rest = object[span.end..].trim_start().strip_prefix(',')?;
                let next = object.len() - rest.len();
                object.replace_range(key..next, "");
            }
        }
        _ => {}
    }
    Some(())
}

pub fn apply(text: &str, request: &Request) -> Result<String, String> {
    let lost = "Unable to locate the change in the relationships source.";
    let array = value_span(text, "relationships").ok_or(lost)?;
    let spans: Vec<Range<usize>> = elements(&text[array.clone()])
        .into_iter()
        .map(|s| s.start + array.start..s.end + array.start)
        .collect();
    let mut result = text.to_string();
    match request.kind {
        Kind::Status => {
            let (element, edge) = spans
                .into_iter()
                .filter_map(|s| Some((s.clone(), serde_json::from_str::<Value>(&text[s]).ok()?)))
                .find(|(_, edge)| request.matches(edge))
                .ok_or(lost)?;
            if edge.get("evidence").is_some_and(|v| !v.is_string()) {
                return Err(
                    "The edge's evidence is not text; correct it in OpenForge first.".into(),
                );
            }
            let mut object = text[element.clone()].to_string();
            change_edge(&mut object, request).ok_or(lost)?;
            result.replace_range(element, &object);
        }
        Kind::Add => {
            let mut fields = vec![
                ("source", request.source.as_str()),
                ("target", &request.target),
                ("type", &request.relation),
                ("impact", request.impact.as_deref().unwrap_or_default()),
                ("scope", request.scope.as_deref().unwrap_or_default()),
                ("status", &request.status),
            ];
            if let Some(url) = request.evidence_url() {
                fields.push(("evidence", url));
            }
            let body: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}:{}", quoted(k), quoted(v)))
                .collect();
            let object = format!("{{{}}}", body.join(","));
            match spans.last() {
                Some(last) => {
                    let line = text[..last.start].rfind('\n').map_or(0, |i| i + 1);
                    let indent = &text[line..last.start];
                    let separator = if line > 0 && indent.trim().is_empty() {
                        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
                        format!(",{newline}{indent}")
                    } else {
                        ",".into()
                    };
                    result.insert_str(last.end, &(separator + &object));
                }
                None => result.insert_str(array.start + 1, &object),
            }
        }
    }
    Ok(result)
}

/// A single-hunk unified diff; proposals change exactly one contiguous region.
pub fn unified(path: &str, old: &str, new: &str) -> String {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let limit = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(limit)
        .take_while(|(x, y)| x == y)
        .count();
    let from = prefix.saturating_sub(CONTEXT);
    let trailing = suffix.min(CONTEXT);
    let (a_end, b_end) = (a.len() - suffix, b.len() - suffix);
    let mut out = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -{},{} +{},{} @@\n",
        from + 1,
        a_end + trailing - from,
        from + 1,
        b_end + trailing - from,
    );
    let mut push = |mark: char, lines: &[&str]| {
        for line in lines {
            out.push(mark);
            out.push_str(line);
            if !line.ends_with('\n') {
                out.push_str("\n\\ No newline at end of file\n");
            }
        }
    };
    push(' ', &a[from..prefix]);
    push('-', &a[prefix..a_end]);
    push('+', &b[prefix..b_end]);
    push(' ', &a[a_end..a_end + trailing]);
    out
}
