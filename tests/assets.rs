//! Prompt, skill, registry, and schema consistency.

use jsonschema::Validator;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(relative: &str) -> Value {
    serde_json::from_slice(&fs::read(root().join(relative)).unwrap()).unwrap()
}

fn validator(schema: &str) -> Validator {
    jsonschema::options()
        .should_validate_formats(true)
        .build(&read_json(schema))
        .unwrap()
}

fn markdown_files(dir: PathBuf) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(markdown_files(path));
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }
    found
}

/// The YAML mapping between an opening and a closing line that are each exactly `---`.
fn parse_front_matter(text: &str) -> Result<Value, String> {
    let mut lines = text.lines();
    if lines.next() != Some("---") {
        return Err("missing YAML front matter".into());
    }
    let mut yaml = String::new();
    for line in lines {
        if line.trim_end() == "---" {
            let meta: Value = yaml_serde::from_str(&yaml).map_err(|e| e.to_string())?;
            return match meta.is_object() {
                true => Ok(meta),
                false => Err("front matter is not a mapping".into()),
            };
        }
        yaml.push_str(line);
        yaml.push('\n');
    }
    Err("front matter is not closed".into())
}

fn front_matter(path: &Path) -> Value {
    parse_front_matter(&fs::read_to_string(path).unwrap())
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// An absent list is empty; anything but a list of strings is an error.
fn names<'a>(parent: &'a Value, key: &str) -> Result<Vec<&'a str>, String> {
    let Some(value) = parent.get(key) else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .and_then(|items| items.iter().map(Value::as_str).collect())
        .ok_or_else(|| format!("'{key}' must be a list of strings"))
}

fn check_prompt(meta: &Value, tools: &HashSet<&str>) -> Result<(), String> {
    for key in [
        "id",
        "name",
        "description",
        "version",
        "inputs",
        "integrations",
        "output",
    ] {
        if meta.get(key).is_none_or(Value::is_null) {
            return Err(format!("missing '{key}'"));
        }
    }
    let integrations = &meta["integrations"];
    if !integrations.is_object() {
        return Err("'integrations' must be a mapping".into());
    }
    for skill in names(integrations, "skills")? {
        if !root().join("skills").join(skill).join("SKILL.md").is_file() {
            return Err(format!("unknown skill '{skill}'"));
        }
    }
    let mcp = integrations.get("mcp").unwrap_or(&Value::Null);
    if integrations.get("mcp").is_some() && !mcp.is_object() {
        return Err("'mcp' must be a mapping".into());
    }
    for tool in names(mcp, "tools")? {
        if !tools.contains(tool) {
            return Err(format!("unknown MCP tool '{tool}'"));
        }
    }
    Ok(())
}

fn registry_tools(registry: &Value) -> HashSet<&str> {
    registry["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect()
}

#[test]
fn prompts_have_metadata_unique_ids_and_resolvable_references() {
    let registry = read_json("mcp/tool-registry.json");
    let tools = registry_tools(&registry);
    let prompts = markdown_files(root().join("prompts"));
    let mut ids = HashSet::new();
    for path in &prompts {
        let shown = path.display();
        let meta = front_matter(path);
        check_prompt(&meta, &tools).unwrap_or_else(|e| panic!("{shown}: {e}"));
        let id = meta["id"].as_str().unwrap().to_string();
        assert!(ids.insert(id), "{shown}: duplicate prompt id");
    }
    for required in [
        "claude-project",
        "agy-project",
        "gpt-project",
        "oss-project-engineering",
    ] {
        assert!(ids.contains(required), "missing prompt '{required}'");
    }
}

#[test]
fn malformed_prompt_metadata_is_rejected() {
    let tools = HashSet::from(["known"]);
    let good = "---\nid: a\nname: a\ndescription: a\nversion: 1\ninputs: []\n\
                integrations:\n  skills: []\n  mcp:\n    tools: [known]\noutput: {}\n---\nbody\n";
    let check = |text: &str| parse_front_matter(text).and_then(|m| check_prompt(&m, &tools));
    assert_eq!(check(good), Ok(()));
    let cases = [
        (
            "skills: []",
            "skills: oss-portfolio-analysis",
            "list of strings",
        ),
        ("skills: []", "skills: [nope]", "unknown skill"),
        ("tools: [known]", "tools: known", "list of strings"),
        ("tools: [known]", "tools: [other]", "unknown MCP tool"),
        (
            "integrations:\n  skills: []\n  mcp:\n    tools: [known]",
            "integrations: null",
            "integrations",
        ),
        ("output: {}\n---\n", "output: {}\n---oops\n", "not closed"),
        ("---\nid: a", "id: a", "missing YAML"),
        ("name: a\n", "", "missing 'name'"),
    ];
    for (from, to, expected) in cases {
        assert!(good.contains(from), "{from}");
        let error = check(&good.replacen(from, to, 1)).expect_err(to);
        assert!(error.contains(expected), "{to}: {error}");
    }
}

#[test]
fn skill_names_match_their_directories() {
    let mut count = 0;
    for entry in fs::read_dir(root().join("skills")).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let meta = front_matter(&dir.join("SKILL.md"));
        assert_eq!(meta["name"].as_str(), dir.file_name().unwrap().to_str());
        assert!(meta["description"].is_string());
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn registry_conforms_to_its_schema() {
    let schema = validator("schemas/mcp-tool-registry.schema.json");
    let registry = read_json("mcp/tool-registry.json");
    let errors: Vec<String> = schema
        .iter_errors(&registry)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");

    let mut broken = registry;
    broken["tools"][0]["name"] = json!("Not-Valid");
    assert!(!schema.is_valid(&broken));
}

#[test]
fn registry_status_values_are_restricted_and_everything_listed_is_implemented() {
    let schema = validator("schemas/mcp-tool-registry.schema.json");
    let registry = read_json("mcp/tool-registry.json");
    for list in ["tools", "resources"] {
        for entry in registry[list].as_array().unwrap() {
            assert_eq!(entry["status"], "implemented", "{entry}");
        }
        let mut broken = registry.clone();
        broken[list][0]["status"] = json!("shipped");
        assert!(!schema.is_valid(&broken), "{list}");
    }
    let mut broken = registry;
    broken["status"] = json!("done");
    assert!(!schema.is_valid(&broken));
}

#[test]
fn evidence_schema_accepts_valid_and_rejects_invalid_records() {
    let schema = validator("schemas/evidence.schema.json");
    let valid = json!({"project_id": "sample-platform", "evidence_type": "ci",
        "verification_status": "observed", "observed_at": "2026-12-20T00:00:00Z",
        "source_revision": "0123456789abcdef", "source_uri": "portfolio/projects.json"});
    assert!(schema.is_valid(&valid));
    for (key, value) in [
        ("verification_status", json!("passed")),
        ("evidence_type", json!("opinion")),
        ("observed_at", json!("yesterday")),
        ("unexpected", json!(true)),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = value;
        assert!(!schema.is_valid(&invalid), "{key} accepted");
    }
    let mut incomplete = valid;
    incomplete.as_object_mut().unwrap().remove("observed_at");
    assert!(!schema.is_valid(&incomplete));
}
