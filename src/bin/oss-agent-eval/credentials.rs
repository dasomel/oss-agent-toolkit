//! Removes credentials recognised by the name or marker that introduces them.

use serde_json::Value;

/// Matched anywhere in a name, so `secret_access_key` and `DB_PASSWORD` count too.
const CREDENTIAL_NAMES: [&str; 13] = [
    "authorization",
    "cookie",
    "api_key",
    "api-key",
    "apikey",
    "api key",
    "password",
    "passwd",
    "passphrase",
    "private_key",
    "private-key",
    "secret",
    "token",
];

pub fn is_credential(key: &str) -> bool {
    CREDENTIAL_NAMES.iter().any(|name| key.contains(name))
}

/// Usage fields such as `output_tokens` hold counts, not credentials.
pub fn is_counter(key: &str) -> bool {
    key.ends_with("tokens")
}

/// Replaces every string and number under a credential key; counters keep numbers.
pub fn redact_all(value: &mut Value, counter: bool) {
    match value {
        Value::Number(_) if counter => {}
        Value::String(_) | Value::Number(_) => *value = Value::String("<secret>".into()),
        Value::Array(items) => items.iter_mut().for_each(|v| redact_all(v, counter)),
        Value::Object(map) => map
            .iter_mut()
            .for_each(|(key, v)| redact_all(v, is_counter(&key.to_ascii_lowercase()))),
        Value::Null | Value::Bool(_) => {}
    }
}

pub fn redact_text(input: &str) -> String {
    redact_assigned(&redact_url_logins(&redact_private_keys(input)))
}

/// PEM private key blocks; a block that is cut off goes to the end of the text.
fn redact_private_keys(input: &str) -> String {
    let last_end = input.rfind("-----END ");
    let mut out = String::new();
    let mut rest = input;
    while let Some(at) = rest.find("-----BEGIN ") {
        let (before, block) = rest.split_at(at);
        out.push_str(before);
        let title = block[11..].split("-----").next().unwrap_or("");
        let body = block[11 + title.len()..].trim_start_matches('-');
        let ends = last_end > Some(input.len() - block.len());
        let marker_only = !ends && !body.starts_with(['\r', '\n', '\\']);
        if !title.contains("PRIVATE KEY") || marker_only {
            out.push_str(&block[..11]);
            rest = &block[11..];
            continue;
        }
        out.push_str("<secret>");
        let end = block.find("-----END ").map(|end| end + 9);
        rest = end.map_or("", |end| {
            block[end..]
                .split_once("-----")
                .map_or("", |(_, tail)| tail)
        });
    }
    out + rest
}

/// `user:password` in `scheme://user:password@host`.
fn redact_url_logins(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(at) = rest.find("://") {
        let (before, tail) = rest.split_at(at + 3);
        out.push_str(before);
        let end = tail
            .find(|c: char| c.is_whitespace() || "/?#\"'`<>\\".contains(c))
            .unwrap_or(tail.len());
        rest = match tail[..end].rfind('@') {
            Some(login) if tail[..login].contains(':') => {
                out.push_str("<secret>");
                &tail[login..]
            }
            _ => tail,
        };
    }
    out + rest
}

/// Removes what follows a credential name, in one forward pass.
///
/// After a JSON key only its value goes, so the rest of the document survives.
/// Anywhere else the rest of the line goes: code, headers, Markdown and shell
/// flags end a value in too many ways to parse each of them.
fn redact_assigned(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::new();
    let mut copied = 0;
    let mut at = 0;
    while at < input.len() {
        let name = CREDENTIAL_NAMES
            .iter()
            .find(|name| lower.as_bytes()[at..].starts_with(name.as_bytes()));
        let Some(name) = name else {
            at += 1;
            continue;
        };
        // The name may be the start of a longer one, such as `token_value`.
        let tail = &input[at + name.len()..];
        let word = tail.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "_-".contains(c));
        let end = input.len() - word.len();
        let counter = is_counter(&lower[at..end]);
        let found = json_value(word, counter).or_else(|| {
            let flag = is_flag(&input[copied..at]);
            text_value(word, counter, flag).map(|(start, end)| (start, end, String::new()))
        });
        at = end;
        if let Some((start, stop, quote)) = found.filter(|(start, stop, _)| start < stop) {
            out.push_str(&input[copied..end + start]);
            out.push_str(&format!("{quote}<secret>{quote}"));
            copied = end + stop;
            at = copied;
        }
    }
    out.push_str(&input[copied..]);
    out
}

/// The value range when `word` continues a JSON key (`": value`), with the quote
/// to put around the replacement. An empty range means the value is kept.
fn json_value(word: &str, counter: bool) -> Option<(usize, usize, String)> {
    let key = word.trim_start_matches('\\').strip_prefix('"')?;
    let quote = &word[..word.len() - key.len()];
    let value = key.trim_start().strip_prefix(':')?.trim_start();
    let start = word.len() - value.len();
    let string = value.trim_start_matches('\\');
    let depth = value.len() - string.len();
    if let Some(string) = string.strip_prefix('"') {
        let start = word.len() - string.len();
        let end = closing_quote(string, '"', depth).unwrap_or_else(|| line_end(string));
        return Some((start, start + end, String::new()));
    }
    let length = if value.starts_with(['[', '{']) {
        bracketed_length(value)
    } else {
        let scalar = value
            .find(|c: char| c.is_whitespace() || ",]}\\".contains(c))
            .unwrap_or(value.len());
        let number = value[..scalar].parse::<f64>().is_ok();
        let literal = ["true", "false", "null"].contains(&&value[..scalar]);
        if literal || (number && counter) {
            return Some((start, start, String::new()));
        }
        // Anything else is not JSON, so the text rule applies.
        number.then_some(scalar)?
    };
    Some((start, start + length, quote.into()))
}

/// The rest of the line after `:` or `=`, or after a flag such as `--token`.
fn text_value(word: &str, counter: bool, flag: bool) -> Option<(usize, usize)> {
    let rest = word.trim_start_matches(|c| " \t\"'`\\])>*?".contains(c));
    let value = match rest.strip_prefix([':', '=']) {
        Some(value) => value,
        None if flag && word.starts_with([' ', '\t']) => word,
        None => return None,
    };
    let start = word.len() - value.trim_start_matches([' ', '\t']).len();
    let value = &word[start..];
    if counter && starts_with_number(value) {
        return None;
    }
    let line = line_end(value);
    let mut end = line;
    if let Some(quote) = value.chars().next().filter(|c| "\"'`".contains(*c)) {
        // A quoted value may continue on later lines.
        if !value[1..line].contains(quote) {
            end = closing_quote(&value[1..], quote, 0).map_or(line, |close| close + 1);
        }
    } else if value[..line].trim_end().len() <= 2 {
        // `password:` or `password: |` with the value indented below.
        for next in value[line..].split_inclusive('\n') {
            if !next.trim().is_empty() && !next.starts_with([' ', '\t']) {
                break;
            }
            end += next.len();
        }
        end = value[..end].trim_end().len();
    }
    Some((start, start + end))
}

fn is_flag(before: &str) -> bool {
    let name = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c);
    let flag = &before[before.trim_end_matches(name).len()..];
    flag.starts_with("--")
}

/// Reads only the number, so a long line of counters is not rescanned for each.
fn starts_with_number(value: &str) -> bool {
    let end = value
        .find(|c: char| !c.is_ascii_digit() && !".,;+-eE".contains(c))
        .unwrap_or(value.len());
    value.starts_with(|c: char| c.is_ascii_digit() || "+-".contains(c))
        && !value[end..].starts_with(|c: char| !c.is_whitespace())
}

fn line_end(text: &str) -> usize {
    text.find(['\r', '\n']).unwrap_or(text.len())
}

/// Position where the string ends, before any backslashes of its closing quote.
/// `depth` is the number of backslashes before the opening quote: a string nested
/// in other JSON strings. Quotes and backslashes inside it are escaped once more.
fn closing_quote(text: &str, quote: char, depth: usize) -> Option<usize> {
    let mut escapes = 0;
    for (at, c) in text.char_indices() {
        if c == quote && closes(escapes, depth) {
            return Some(at - depth);
        }
        escapes = if c == '\\' { escapes + 1 } else { 0 };
    }
    None
}

/// Whether a quote after `escapes` backslashes is a delimiter at this nesting depth.
fn closes(escapes: usize, depth: usize) -> bool {
    escapes % (2 * depth + 2) == depth
}

/// Length up to the bracket that closes the first one, or everything if none does.
fn bracketed_length(value: &str) -> usize {
    let mut open = 0;
    let mut quoted = false;
    let mut escapes = 0;
    let mut depth = None;
    for (at, c) in value.char_indices() {
        match c {
            // See `closing_quote`: any other quote is inside a string.
            '"' if closes(escapes, *depth.get_or_insert(escapes)) => quoted = !quoted,
            '[' | '{' if !quoted => open += 1,
            ']' | '}' if !quoted => open -= 1,
            _ => {}
        }
        escapes = if c == '\\' { escapes + 1 } else { 0 };
        if open == 0 {
            return at + 1;
        }
    }
    value.len()
}
