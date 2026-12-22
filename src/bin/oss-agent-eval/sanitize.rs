//! Removes local paths, emails and account identifiers before anything is saved.

use serde_json::Value;
use std::path::Path;

#[derive(Default)]
pub struct Sanitizer {
    replacements: Vec<(String, &'static str)>,
}

impl Sanitizer {
    /// Registers a path (and its canonical form) to be shown as `label`.
    pub fn path(&mut self, path: &Path, label: &'static str) {
        let canonical = std::fs::canonicalize(path).ok();
        for p in [Some(path.to_path_buf()), canonical].into_iter().flatten() {
            let text = p.to_string_lossy().into_owned();
            if text.len() > 3 {
                self.replacements.push((text, label));
            }
        }
        // Longest first, so a parent path never clips a child path.
        self.replacements
            .sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    }

    pub fn text(&self, input: &str) -> String {
        let mut text = input.to_string();
        for (from, to) in &self.replacements {
            text = text.replace(from, to);
        }
        redact_tokens(&redact_labelled(&redact_assigned(&redact_homes(&text))))
    }

    pub fn value(&self, value: &mut Value) {
        match value {
            Value::String(s) => *s = self.text(s),
            Value::Array(items) => items.iter_mut().for_each(|v| self.value(v)),
            Value::Object(map) => {
                for (key, v) in map.iter_mut() {
                    let key = key.to_ascii_lowercase();
                    let credential = CREDENTIAL_NAMES.iter().any(|name| key.contains(name));
                    if v.is_string() && ID_KEYS.contains(&key.as_str()) {
                        *v = Value::String("<id>".into());
                    } else if v.is_string() && credential {
                        *v = Value::String("<secret>".into());
                    } else {
                        self.value(v);
                    }
                }
            }
            _ => {}
        }
    }
}

const ID_KEYS: [&str; 4] = ["request_id", "message_id", "session_id", "thread_id"];

/// Matched anywhere in a name, so `secret_access_key` and `DB_PASSWORD` count too.
const CREDENTIAL_NAMES: [&str; 9] = [
    "authorization",
    "cookie",
    "api_key",
    "api-key",
    "apikey",
    "password",
    "passwd",
    "secret",
    "token",
];

/// Replaces each `marker` and the run of characters after it that `tail` accepts.
/// `starts` decides whether the text before a match makes it a real one.
fn redact_after(
    input: &str,
    marker: &str,
    label: &str,
    starts: fn(Option<char>) -> bool,
    tail: fn(char) -> bool,
) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(at) = rest.find(marker) {
        let after = &rest[at + marker.len()..];
        out.push_str(&rest[..at]);
        if starts(out.chars().last()) {
            out.push_str(label);
            let end = after.find(|c| !tail(c)).unwrap_or(after.len());
            rest = &after[end..];
        } else {
            out.push_str(marker);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn redact_homes(input: &str) -> String {
    // A user name may contain spaces, so only punctuation ends it.
    let name = |c: char| !"/\\\"'`:,;()<>|\n\r\t".contains(c);
    let encoded = |c: char| !c.is_whitespace() && !"/\"'`".contains(c);
    let any = |_: Option<char>| true;
    let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let mut text = redact_after(input, "/Users/", "<home>", any, name);
    text = redact_after(&text, "/home/", "<home>", any, name);
    text = redact_after(&text, "-Users-", "<encoded-home>", any, encoded);
    text = redact_after(&text, "-home-", "<encoded-home>", boundary, encoded);
    // Only the directory itself: "/rooted" or "/root-cause" are not homes.
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("/root") {
        let after = &rest[at + 5..];
        let longer = after.starts_with(|c: char| c.is_alphanumeric() || "-_".contains(c));
        out.push_str(&rest[..at]);
        out.push_str(if longer { "/root" } else { "<home>" });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Values introduced by a label, such as `Bearer x` or `session_id: x`.
fn redact_labelled(input: &str) -> String {
    const LABELS: [&str; 9] = [
        "bearer ",
        "session_id",
        "session id",
        "request_id",
        "request id",
        "request-id",
        "message_id",
        "message id",
        "thread_id",
    ];
    let value = |c: char| c.is_ascii_alphanumeric() || "._~+/=-".contains(c);
    let mut text = input.to_string();
    for label in LABELS {
        let mut from = 0;
        while let Some(at) = text[from..].to_ascii_lowercase().find(label) {
            let after = from + at + label.len();
            let gap = text[after..]
                .find(|c| !" \t:=\"'\\".contains(c))
                .unwrap_or(text.len() - after);
            let start = after + gap;
            let length = text[start..]
                .find(|c| !value(c))
                .unwrap_or(text.len() - start);
            if length > 0 {
                text.replace_range(start..start + length, "<id>");
            }
            from = after;
        }
    }
    text
}

/// Credentials assigned with `:` or `=`. Prose such as "token count" is kept.
fn redact_assigned(input: &str) -> String {
    let mut text = input.to_string();
    for name in CREDENTIAL_NAMES {
        let mut from = 0;
        while let Some(at) = text[from..].to_ascii_lowercase().find(name) {
            let name_end = from + at + name.len();
            // The name may be the start of a longer one, such as `token_value`.
            let after = text[name_end..]
                .find(|c: char| !c.is_ascii_alphanumeric() && !"_-".contains(c))
                .map_or(text.len(), |rest| name_end + rest);
            from = after;
            let gap = text[after..]
                .find(|c| !" \t:=\"'\\".contains(c))
                .unwrap_or(text.len() - after);
            if !text[after..after + gap].contains([':', '=']) {
                continue;
            }
            let start = after + gap;
            // These headers hold several values, so the whole line goes.
            let ends = |c: char| match name {
                "authorization" | "cookie" => "\r\n\"".contains(c),
                _ => c.is_whitespace() || "\"',;&".contains(c),
            };
            let value = text[start..].to_ascii_lowercase();
            let scheme = ["bearer ", "basic "]
                .iter()
                .find(|scheme| value.starts_with(**scheme))
                .map_or(0, |scheme| scheme.len());
            let length = value[scheme..]
                .find(ends)
                .map_or(value.len(), |end| scheme + end);
            if length > 0 {
                text.replace_range(start..start + length, "<secret>");
            }
        }
    }
    text
}

fn is_uuid(word: &str) -> bool {
    word.len() == 36
        && word.char_indices().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// (prefix, minimum remainder, whether the remainder must contain a digit)
const TOKEN_PREFIXES: [(&str, usize, bool); 23] = [
    ("ghp_", 16, false),
    ("gho_", 16, false),
    ("ghu_", 16, false),
    ("ghs_", 16, false),
    ("ghr_", 16, false),
    ("github_pat_", 16, false),
    ("AIza", 16, false),
    ("AKIA", 16, false),
    ("ASIA", 16, false),
    ("sk-", 8, false),
    ("xoxb-", 8, false),
    ("xoxp-", 8, false),
    ("xoxa-", 8, false),
    ("xapp-", 8, false),
    ("glpat-", 8, false),
    ("req_", 8, true),
    ("msg_", 8, true),
    ("toolu_", 8, true),
    ("call_", 8, true),
    ("resp_", 8, true),
    ("sess_", 8, true),
    ("org-", 12, true),
    ("user-", 12, true),
];

fn classify(word: &str) -> Option<&'static str> {
    let email = word
        .replace("%40", "@")
        .split_once('@')
        .is_some_and(|(local, domain)| {
            !local.is_empty() && domain.contains('.') && !domain.ends_with('.')
        });
    let token = TOKEN_PREFIXES.iter().any(|(prefix, length, digit)| {
        word.strip_prefix(prefix).is_some_and(|rest| {
            rest.len() >= *length && (!digit || rest.chars().any(|c| c.is_ascii_digit()))
        })
    });
    let jwt = word.starts_with("eyJ") && word.matches('.').count() >= 2;
    if email {
        Some("<email>")
    } else if token || jwt || is_uuid(word) || word.starts_with("acct_") {
        Some("<id>")
    } else {
        None
    }
}

fn redact_tokens(input: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let trimmed = word.trim_end_matches('.');
        match classify(trimmed) {
            Some(label) => {
                out.push_str(label);
                out.push_str(&word[trimmed.len()..]);
            }
            None => out.push_str(word),
        }
        word.clear();
    };
    for c in input.chars() {
        if c.is_ascii_alphanumeric() || "._+-@%".contains(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::Sanitizer;
    use serde_json::json;

    #[test]
    fn credentials_with_longer_names_or_schemes_are_removed() {
        for input in [
            "secret_access_key=zz-value",
            "\"token_value\": \"zz-value\"",
            "PASSWORD_HASH: zz-value",
            "Authorization: Basic zz-value",
            "Proxy-Authorization: Digest user=a, response=zz-value",
            "token: Bearer zz-value",
            "api_key = basic zz-value",
        ] {
            let text = Sanitizer::default().text(input);
            assert!(!text.contains("zz-value"), "{input} became {text}");
        }
    }

    #[test]
    fn credentials_under_json_keys_are_removed() {
        let mut value = json!({"env": {"DB_PASSWORD": "zz-value", "secret_access_key": "zz-value"},
            "Proxy-Authorization": "Basic zz-value", "output_tokens": 12, "project": "beluga"});
        Sanitizer::default().value(&mut value);
        assert!(!value.to_string().contains("zz-value"), "{value}");
        assert_eq!(value["output_tokens"], 12);
        assert_eq!(value["project"], "beluga");
    }

    #[test]
    fn prose_about_credentials_is_kept() {
        let prose = "The token count, basic authorization model and secret scanning are declared.";
        assert_eq!(Sanitizer::default().text(prose), prose);
    }
}
