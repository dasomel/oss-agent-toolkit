use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, collections::HashSet, fs, path::Path};

pub const CASES_PATH: &str = "evaluations/portfolio-analysis/cases.json";
const SKILL_PATH: &str = "skills/oss-portfolio-analysis/SKILL.md";
const PROMPT_PATH: &str = "prompts/portfolio/analyze-portfolio.md";
pub const TOOLS: [&str; 7] = [
    "get_portfolio_overview",
    "list_projects",
    "get_project",
    "get_project_relationships",
    "get_capability_ownership",
    "get_project_evidence",
    "find_capability_gaps",
];

#[derive(Deserialize)]
pub struct Suite {
    pub fixture: String,
    pub cases: Vec<Case>,
}

/// A tool name or resource URI, optionally with arguments the call must carry.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Requirement {
    Name(String),
    Call {
        tool: String,
        arguments: BTreeMap<String, Value>,
    },
}

impl Requirement {
    pub fn tool(&self) -> &str {
        match self {
            Requirement::Name(tool) | Requirement::Call { tool, .. } => tool,
        }
    }

    pub fn arguments(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Requirement::Name(_) => None,
            Requirement::Call { arguments, .. } => Some(arguments),
        }
    }

    pub fn describe(&self) -> String {
        match self.arguments() {
            Some(args) => format!("{}({})", self.tool(), serde_json::json!(args)),
            None => self.tool().to_string(),
        }
    }
}

#[derive(Deserialize)]
pub struct Case {
    pub id: String,
    pub prompt: String,
    /// Each inner list is a set of alternatives; one of them must have succeeded.
    pub required_tools: Vec<Vec<Requirement>>,
    pub answer: BTreeMap<String, Field>,
    pub must_include: Vec<String>,
    pub must_not_claim: Vec<String>,
    /// Fixture file, relative to the fixture root, followed by an optional locator.
    pub evidence_source: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Shown to the agent. Must describe the field without giving the answer.
    pub ask: String,
    // `equals: null` is a legitimate expectation, so keep "absent" distinct.
    #[serde(default, deserialize_with = "present")]
    pub equals: Option<Value>,
    #[serde(default)]
    pub one_of: Option<Vec<Value>>,
    #[serde(default)]
    pub not_one_of: Option<Vec<Value>>,
    #[serde(default)]
    pub includes: Option<Vec<Value>>,
    #[serde(default)]
    pub excludes: Option<Vec<Value>>,
}

fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    fs::read_to_string(root.join(relative)).map_err(|e| format!("cannot read {relative}: {e}"))
}

/// FNV-1a: stable across toolchains; identifies file versions, not a security digest.
fn fnv1a(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("fnv1a64:{hash:016x}")
}

pub struct Loaded {
    pub suite: Suite,
    pub cases_hash: String,
    pub assets_hash: String,
    skill: String,
    contract: String,
}

pub fn load(root: &Path) -> Result<Loaded, String> {
    let raw = read(root, CASES_PATH)?;
    let suite: Suite = serde_json::from_str(&raw).map_err(|e| format!("{CASES_PATH}: {e}"))?;
    let skill = read(root, SKILL_PATH)?;
    let contract = read(root, PROMPT_PATH)?
        .replace("{{focus}}", "the task below")
        .replace("{{as_of}}", "the current snapshot");
    let mut ids = HashSet::new();
    for case in &suite.cases {
        let id = &case.id;
        let safe = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !safe || !ids.insert(id.clone()) {
            return Err(format!("case id {id:?} is unsafe or duplicated"));
        }
        if case.answer.is_empty() || case.must_include.is_empty() || case.must_not_claim.is_empty()
        {
            return Err(format!(
                "case {id}: answer, must_include and must_not_claim are required"
            ));
        }
        for (name, field) in &case.answer {
            if field.equals.is_none()
                && field.one_of.is_none()
                && field.not_one_of.is_none()
                && field.includes.is_none()
                && field.excludes.is_none()
            {
                return Err(format!("case {id}: field {name} has no expectation"));
            }
        }
        if case.required_tools.is_empty() || case.required_tools.iter().any(Vec::is_empty) {
            return Err(format!("case {id}: required_tools must name an MCP call"));
        }
        for wanted in case.required_tools.iter().flatten() {
            let tool = wanted.tool();
            if !TOOLS.contains(&tool) && !tool.starts_with("oss://") {
                return Err(format!("case {id}: unknown tool {tool}"));
            }
        }
        let source = case.evidence_source.split_whitespace().next();
        if !source.is_some_and(|file| root.join(&suite.fixture).join(file).is_file()) {
            return Err(format!(
                "case {id}: evidence_source names no fixture file: {}",
                case.evidence_source
            ));
        }
    }
    if suite.cases.is_empty() {
        return Err("no cases defined".into());
    }
    Ok(Loaded {
        cases_hash: fnv1a(raw.as_bytes()),
        assets_hash: fnv1a(format!("{skill}\0{contract}").as_bytes()),
        suite,
        skill,
        contract,
    })
}

impl Loaded {
    pub fn prompt(&self, case: &Case) -> String {
        let fields: String = case
            .answer
            .iter()
            .map(|(name, field)| format!("- \"{name}\": {}\n", field.ask))
            .collect();
        format!(
            "You are being evaluated on a portfolio analysis. The openforge-portfolio MCP server \
             is your only data source; do not use other tools.\n\n<skill>\n{}\n</skill>\n\n\
             <task-contract>\n{}\n</task-contract>\n\n# Task\n\n{}\n\n# Answer format\n\n\
             Keep the report under 200 words. End the reply with exactly one fenced ```json code \
             block holding a single object with these keys:\n{fields}",
            self.skill, self.contract, case.prompt
        )
    }
}
