use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    ClaudeStreamJson,
    CodexJsonl,
    /// Plain stdout: tool calls cannot be observed.
    Text,
}

/// Argv template for one client, from integrations/<client>/eval.json.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientConfig {
    pub program: String,
    /// True only once the template has been exercised against the real client.
    pub verified: bool,
    pub format: Format,
    pub default_model: Option<String>,
    pub version_args: Vec<String>,
    pub args: Vec<String>,
    #[serde(default)]
    pub model_args: Vec<String>,
    #[serde(default)]
    pub trailing_args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub env_remove: Vec<String>,
    /// JSON files written below the temp directory before the client starts.
    #[serde(default)]
    pub files: BTreeMap<String, Value>,
}

pub struct Values<'a> {
    pub prompt: &'a str,
    pub server: &'a str,
    pub openforge: &'a str,
    pub tmpdir: &'a str,
    pub model: Option<&'a str>,
}

impl Values<'_> {
    /// Single left-to-right pass, so placeholder text inside a value is never expanded.
    pub fn render(&self, template: &str) -> String {
        let table = [
            ("{prompt}", self.prompt),
            ("{server}", self.server),
            ("{openforge}", self.openforge),
            ("{tmpdir}", self.tmpdir),
            ("{model}", self.model.unwrap_or_default()),
        ];
        let mut out = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            rest = &rest[start..];
            match table.iter().find(|(key, _)| rest.starts_with(key)) {
                Some((key, value)) => {
                    out.push_str(value);
                    rest = &rest[key.len()..];
                }
                None => {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    fn render_json(&self, value: &Value) -> Value {
        match value {
            Value::String(s) => Value::String(self.render(s)),
            Value::Array(items) => items.iter().map(|v| self.render_json(v)).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.render_json(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

impl ClientConfig {
    pub fn load(root: &Path, client: &str) -> Result<Self, String> {
        let relative = format!("integrations/{client}/eval.json");
        let raw = fs::read_to_string(root.join(&relative))
            .map_err(|e| format!("cannot read {relative}: {e}"))?;
        let config: Self = serde_json::from_str(&raw).map_err(|e| format!("{relative}: {e}"))?;
        let templates = format!(
            "{:?}{:?}{}",
            config.args,
            config.trailing_args,
            serde_json::to_string(&config.files).unwrap_or_default()
        );
        for needed in ["{prompt}", "{server}", "{openforge}"] {
            if !templates.contains(needed) {
                return Err(format!("{relative}: missing placeholder {needed}"));
            }
        }
        let escapes = |name: &String| {
            Path::new(name)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        };
        if config.files.keys().any(escapes) {
            return Err(format!(
                "{relative}: file names must stay below the temp dir"
            ));
        }
        Ok(config)
    }

    pub fn argv(&self, values: &Values) -> Vec<String> {
        let model = values.model.map(|_| &self.model_args);
        self.args
            .iter()
            .chain(model.into_iter().flatten())
            .chain(&self.trailing_args)
            .map(|arg| values.render(arg))
            .collect()
    }

    pub fn write_files(&self, values: &Values, tmpdir: &Path) -> Result<(), String> {
        for (name, content) in &self.files {
            let path = tmpdir.join(name);
            let parent = path.parent().unwrap_or(tmpdir);
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            fs::write(&path, values.render_json(content).to_string()).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
