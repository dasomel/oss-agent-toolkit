        Ok(ListResourcesResult::with_all_items(vec![
            Resource::new("oss://portfolio/overview", "Portfolio overview"),
            Resource::new("oss://portfolio/projects", "Portfolio projects"),
            Resource::new("oss://ontology/relationships", "Ontology relationships"),
            Resource::new("oss://capabilities/catalog", "Capability ownership catalog"),
            Resource::new("oss://portfolio/milestones", "Portfolio milestones"),
            Resource::new("oss://portfolio/maintenance", "Portfolio maintenance"),
        ]))use chrono::{Local, NaiveDate};
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::wrapper::Parameters,
    model::*,
    schemars::JsonSchema,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    env,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use url::Url;

const MAX_SOURCE_BYTES: u64 = 10 * 1024 * 1024;
const FRESHNESS_DAYS: i64 = 180;
const SOURCE_FILES: [(&str, &str, &str); 5] = [
    ("projects", "portfolio/projects.json", "openforge-portfolio/v1"),
    ("relationships", "portfolio/relationships.json", "openforge-relationships/v1"),
    ("milestones", "portfolio/milestones.json", "openforge-milestones/v1"),
    ("maintenance", "portfolio/maintenance.json", "openforge-maintenance/v1"),
    ("capabilities", "portfolio/capability-ownership.json", "openforge-capability-ownership/v1"),
];

#[derive(Debug)]
pub struct Ontology {
    root: PathBuf,
}

impl Ontology {
    pub fn from_env() -> Result<Self, String> {
        let configured = env::var_os("OPENFORGE_REPO_PATH")
            .ok_or("Set OPENFORGE_REPO_PATH to a local OpenForge checkout.")?;
        Self::new(PathBuf::from(configured))
    }

    pub fn new(root: impl AsRef<Path>) -> Result<Self, String> {
        let root = fs::canonicalize(root.as_ref())
            .map_err(|_| "OPENFORGE_REPO_PATH does not resolve to an accessible directory.")?;
        if !root.is_dir() {
            return Err("OPENFORGE_REPO_PATH must point to a directory.".into());
        }
        Ok(Self { root })
    }

    fn source_def(name: &str) -> Result<(&'static str, &'static str), String> {
        SOURCE_FILES.iter().find(|(key, _, _)| *key == name)
            .map(|(_, path, version)| (*path, *version))
            .ok_or_else(|| format!("Unsupported OpenForge source: {name}"))
    }

    fn load(&self, name: &str) -> Result<Value, String> {
        let (relative, expected_version) = Self::source_def(name)?;
        let path = self.root.join(relative);
        let canonical = fs::canonicalize(&path)
            .map_err(|_| format!("Required OpenForge source is missing or inaccessible: {relative}"))?;
        if !canonical.starts_with(&self.root) {
            return Err("Source path escapes the configured OpenForge root.".into());
        }
        let metadata = fs::metadata(&canonical).map_err(|e| e.to_string())?;
        if !metadata.is_file() {
            return Err(format!("OpenForge source is not a file: {relative}"));
        }
        if metadata.len() > MAX_SOURCE_BYTES {
            return Err(format!("OpenForge source exceeds the {MAX_SOURCE_BYTES}-byte safety limit: {relative}"));
        }
        let bytes = fs::read(&canonical).map_err(|e| format!("Unable to read {relative}: {e}"))?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Unable to parse valid JSON from {relative}: {e}"))?;
        self.validate_source(name, &value, expected_version)?;
        Ok(value)
    }

    fn require(condition: bool, source: &str, detail: impl AsRef<str>) -> Result<(), String> {
        if condition { Ok(()) } else {
            Err(format!("Invalid OpenForge {source} contract: {}", detail.as_ref()))
        }
    }

    fn nonempty_string(value: Option<&Value>) -> bool {
        value.and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
    }

    fn valid_date(value: Option<&Value>) -> bool {
        value.and_then(Value::as_str)
            .is_some_and(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
    }

    fn validate_source(&self, name: &str, value: &Value, expected_version: &str) -> Result<(), String> {
        Self::require(value.is_object(), name, "source root must be an object")?;
        Self::require(value["version"].as_str() == Some(expected_version), name,
            format!("version must be {expected_version:?}; got {:?}", value["version"]))?;
        Self::require(Self::valid_date(value.get("updated_at")), name,
            "updated_at must be an ISO-8601 calendar date (YYYY-MM-DD)")?;

        let array_fields: &[&str] = match name {
            "projects" => &["projects"],
            "relationships" => &["relationships", "relationship_types", "relationship_statuses"],
            "milestones" => &["milestones", "allowed_statuses"],
            "maintenance" => &["projects"],
            "capabilities" => &["capabilities"],
            _ => unreachable!(),
        };
        for field in array_fields {
            Self::require(value[*field].is_array(), name, format!("{field} must be an array"))?;
        }

        match name {
            "projects" => {
                Self::require(value["portfolio"].is_object(), name, "portfolio must be an object")?;
                for (i, item) in value["projects"].as_array().unwrap().iter().enumerate() {
                    Self::require(item.is_object(), name, format!("projects[{i}] must be an object"))?;
                    for field in ["id", "repository", "name", "category", "development_status", "role", "domains"] {
                        Self::require(item.get(field).is_some_and(|v| !v.is_null()), name,
                            format!("projects[{i}].{field} is required and cannot be null"))?;
                    }
                    let id = item["id"].as_str().unwrap_or_default();
                    Self::require(!id.is_empty() && id.len() <= 128 &&
                        id.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c)) &&
                        id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()),
                        name, format!("projects[{i}].id must be a valid identifier"))?;
                    Self::require(Self::nonempty_string(item.get("category")), name,
                        format!("projects[{i}].category must be a non-empty string"))?;
                    Self::require(item["domains"].as_array().is_some_and(|a| a.iter().all(Value::is_string)),
                        name, format!("projects[{i}].domains must be an array of strings"))?;
                    if let Some(status) = item.get("status") {
                        Self::require(status.is_object(), name, format!("projects[{i}].status must be an object"))?;
                        if status.get("updated_at").is_some() {
                            Self::require(Self::valid_date(status.get("updated_at")), name,
                                format!("projects[{i}].status.updated_at must be YYYY-MM-DD"))?;
                        }
                        for field in ["capabilities", "evidence"] {
                            if status.get(field).is_some() {
                                Self::require(status[field].is_object(), name,
                                    format!("projects[{i}].status.{field} must be an object"))?;
                            }
                        }
                    }
                }
            }
            "relationships" => for (i, item) in value["relationships"].as_array().unwrap().iter().enumerate() {
                Self::require(item.is_object(), name, format!("relationships[{i}] must be an object"))?;
                for field in ["source", "target", "type", "status"] {
                    Self::require(Self::nonempty_string(item.get(field)), name,
                        format!("relationships[{i}].{field} must be a non-empty string"))?;
                }
            },
            "milestones" => for (i, item) in value["milestones"].as_array().unwrap().iter().enumerate() {
                Self::require(item.is_object(), name, format!("milestones[{i}] must be an object"))?;
                for field in ["id", "name", "status"] {
                    Self::require(Self::nonempty_string(item.get(field)), name,
                        format!("milestones[{i}].{field} must be a non-empty string"))?;
                }
            },
            "maintenance" => for (i, item) in value["projects"].as_array().unwrap().iter().enumerate() {
                Self::require(item.is_object(), name, format!("projects[{i}] must be an object"))?;
                for field in ["project", "maintenance_status"] {
                    Self::require(Self::nonempty_string(item.get(field)), name,
                        format!("projects[{i}].{field} must be a non-empty string"))?;
                }
            },
            "capabilities" => {
                Self::require(value["policy"].is_object(), name, "policy must be an object")?;
                for (i, item) in value["capabilities"].as_array().unwrap().iter().enumerate() {
                    Self::require(item.is_object(), name, format!("capabilities[{i}] must be an object"))?;
                    for field in ["id", "owner"] {
                        Self::require(Self::nonempty_string(item.get(field)), name,
                            format!("capabilities[{i}].{field} must be a non-empty string"))?;
                    }
                    Self::require(item["consumers"].as_array().is_some_and(|a|
                        a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty()))),
                        name, format!("capabilities[{i}].consumers must be an array of strings"))?;
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn git(&self, args: &[&str]) -> Option<String> {
        let output = Command::new("git").arg("-C").arg(&self.root).args(args)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
            .env("GIT_OPTIONAL_LOCKS", "0").output().ok()?;
        if !output.status.success() { return None; }
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn source_provenance(&self) -> Value {
        let git_dir = self.root.join(".git");
        if !git_dir.exists() {
            return json!({"repository":"dasomel/openforge","commit":null,"branch":null,
                "working_tree":"unknown","revision_status":"not-a-git-checkout"});
        }
        let commit = self.git(&["rev-parse", "HEAD"]).filter(|s| !s.is_empty());
        let branch = self.git(&["branch", "--show-current"]).filter(|s| !s.is_empty());
        let status = self.git(&["status", "--porcelain"]);
        json!({
            "repository":"dasomel/openforge",
            "commit":commit,
            "branch":branch,
            "working_tree":status.as_ref().map(|s| if s.is_empty() {"clean"} else {"modified"}).unwrap_or("unknown"),
            "revision_status":if commit.is_some() {"identified"} else {"unavailable"}
        })
    }

    fn freshness(updated_at: &str) -> Value {
        let parsed = NaiveDate::parse_from_str(updated_at, "%Y-%m-%d").ok();
        let today = Local::now().date_naive();
        let age = parsed.map(|d| (today - d).num_days());
        let status = match age {
            Some(days) if days < 0 => "future-dated",
            Some(days) if days > FRESHNESS_DAYS => "stale",
            Some(_) => "current",
            None => "unknown",
        };
        json!({"status":status,"updated_at":updated_at,"age_days":age,"max_age_days":FRESHNESS_DAYS})
    }

    fn metadata(&self, name: &str, data: &Value) -> Value {
        let (_, path, _) = SOURCE_FILES.iter().find(|(key, _, _)| *key == name).unwrap();
        let updated = data["updated_at"].as_str().unwrap_or_default();
        json!({"file":path,"version":data["version"],"updated_at":updated,
            "freshness":Self::freshness(updated),"checkout":self.source_provenance()})
    }

    fn public_github_url(value: &Value) -> Option<String> {
        let raw = value.as_str()?;
        let url = Url::parse(raw).ok()?;
        if url.scheme() != "https" || url.host_str() != Some("github.com") ||
            url.username() != "" || url.password().is_some() || url.port().is_some() {
            return None;
        }
        let mut safe = url;
        safe.set_query(None);
        safe.set_fragment(None);
        Some(safe.to_string())
    }

    fn safe_evidence(evidence: &Value) -> Value {
        let mut result = Map::new();
        for key in ["ci", "commit", "issue", "pull_request", "security", "runtime"] {
            let Some(raw) = evidence.get(key).and_then(Value::as_str) else { continue };
            match key {
                "issue" | "pull_request" => {
                    if let Some(url) = Self::public_github_url(&Value::String(raw.to_string())) {
                        result.insert(key.into(), Value::String(url));
                    } else if raw.trim_start_matches('#').chars().all(|c| c.is_ascii_digit()) &&
                        !raw.is_empty() && raw.len() <= 12 {
                        result.insert(key.into(), Value::String(raw.to_string()));
                    }
                }
                "commit" if raw.len() >= 7 && raw.len() <= 64 && raw.chars().all(|c| c.is_ascii_hexdigit()) =>
                    { result.insert(key.into(), Value::String(raw.to_string())); }
                _ if ["pass","fail","partial","not-run","not-applicable","unknown"].contains(&raw) =>
                    { result.insert(key.into(), Value::String(raw.to_string())); }
                _ => {}
            }
        }
        if let Some(url) = Self::public_github_url(&evidence["workflow"]) {
            result.insert("workflow".into(), Value::String(url));
        }
        Value::Object(result)
    }

    fn public_project(project: &Value) -> Value {
        let mut result = Map::new();
        for key in ["id","repository","name","category","archetype","development_status","adoption_percent","role","domains"] {
            if let Some(value) = project.get(key) { result.insert(key.into(), value.clone()); }
        }
        if let Some(status) = project.get("status").and_then(Value::as_object) {
            let mut safe = Map::new();
            for key in ["revision","updated_at","milestone","progress_percent"] {
                if let Some(v) = status.get(key).filter(|v| v.is_string() || v.is_number()) {
                    safe.insert(key.into(), v.clone());
                }
            }
            if let Some(caps) = status.get("capabilities").and_then(Value::as_object) {
                let mut safe_caps = Map::new();
                for (id, cap) in caps {
                    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) { continue; }
                    let Some(cap) = cap.as_object() else { continue };
                    let mut safe_cap = Map::new();
                    for key in ["status","standard"] {
                        if let Some(v) = cap.get(key).filter(|v| v.is_string()) {
                            safe_cap.insert(key.into(), v.clone());
                        }
                    }
                    if let Some(checks) = cap.get("verification").and_then(Value::as_object) {
                        let mut safe_checks = Map::new();
                        for (name, outcome) in checks {
                            if name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) &&
                                outcome.as_str().is_some_and(|s| ["pass","fail","partial","not-run","not-applicable"].contains(&s)) {
                                safe_checks.insert(name.clone(), outcome.clone());
                            }
                        }
                        safe_cap.insert("verification".into(), Value::Object(safe_checks));
                    }
                    safe_caps.insert(id.clone(), Value::Object(safe_cap));
                }
                safe.insert("capabilities".into(), Value::Object(safe_caps));
            }
            if let Some(evidence) = status.get("evidence").and_then(Value::as_object) {
                safe.insert("evidence".into(), Self::safe_evidence(&Value::Object(evidence.clone())));
            }
            result.insert("status".into(), Value::Object(safe));
        }
        Value::Object(result)
    }

    fn safe_portfolio(value: &Value) -> Value {
        let mut result = Map::new();
        for key in ["standard_metrics","standard_maturity_percent","adoption_percent",
            "adoption_target_percent","adr_count","project_count","active_count"] {
            if let Some(v) = value.get(key).filter(|v| v.is_number()) {
                result.insert(key.into(), v.clone());
            }
        }
        Value::Object(result)
    }

    pub fn overview(&self) -> Result<Value, String> {
        let mut data = Map::new();
        for (name, _, _) in SOURCE_FILES { data.insert(name.into(), self.load(name)?); }
        let projects = data["projects"]["projects"].as_array().unwrap();
        let relationships = data["relationships"]["relationships"].as_array().unwrap();
        let milestones = data["milestones"]["milestones"].as_array().unwrap();
        let maintenance = data["maintenance"]["projects"].as_array().unwrap();
        let capabilities = data["capabilities"]["capabilities"].as_array().unwrap();
        let mut sources = Map::new();
        for (name, value) in &data { sources.insert(name.clone(), self.metadata(name, value)); }
        Ok(json!({
            "source":"OpenForge local checkout","sources":sources,
            "portfolio":Self::safe_portfolio(&data["projects"]["portfolio"]),
            "counts":{"projects":projects.len(),"relationships":relationships.len(),"milestones":milestones.len(),
                "capabilities":capabilities.len(),"maintenance_records":maintenance.len()}
        }))
    }

    pub fn list_projects(&self, status: Option<&str>, category: Option<&str>, role: Option<&str>) -> Result<Value, String> {
        let data = self.load("projects")?;
        let selected: Vec<Value> = data["projects"].as_array().unwrap().iter().filter(|project| {
            status.is_none_or(|s| project["development_status"].as_str() == Some(s)) &&
            category.is_none_or(|s| project["category"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(s))) &&
            role.is_none_or(|s| project["role"].as_str() == Some(s))
        }).map(Self::public_project).collect();
        Ok(json!({"source":self.metadata("projects",&data),"projects":selected}))
    }

    pub fn get_project(&self, id: &str) -> Result<Value, String> {
        let data = self.load("projects")?;
        let Some(project) = data["projects"].as_array().unwrap().iter().find(|p| p["id"].as_str() == Some(id)) else {
            return Ok(json!({"error":"project_not_found","project_id":id,"source":self.metadata("projects",&data)}));
        };
        Ok(json!({"source":self.metadata("projects",&data),"project":Self::public_project(project)}))
    }

    pub fn relationships(&self, project_id: Option<&str>) -> Result<Value, String> {
        let data = self.load("relationships")?;
        let relationships: Vec<Value> = data["relationships"].as_array().unwrap().iter().filter(|item| {
            project_id.is_none_or(|id| item["source"].as_str()==Some(id) || item["target"].as_str()==Some(id))
        }).map(|item| {
            let mut safe = Map::new();
            for key in ["source","target","type","impact","scope","status"] {
                if let Some(v)=item.get(key) { safe.insert(key.into(),v.clone()); }
            }
            if let Some(url)=Self::public_github_url(&item["evidence"]) { safe.insert("evidence".into(),Value::String(url)); }
            Value::Object(safe)
        }).collect();
        Ok(json!({"source":self.metadata("relationships",&data),
            "relationship_types":data["relationship_types"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>(),"relationship_statuses":data["relationship_statuses"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>(),
            "relationships":relationships}))
    }

    pub fn capability_ownership(&self) -> Result<Value, String> {
        let data=self.load("capabilities")?;
        let mut policy=Map::new();
        for key in ["single_source_of_truth","single_owner","ownership_policy"] {
            if let Some(v)=data["policy"].get(key).filter(|v| v.is_string()||v.is_boolean()) { policy.insert(key.into(),v.clone()); }
        }
        let capabilities: Vec<Value>=data["capabilities"].as_array().unwrap().iter().map(|item| {
            let mut safe=json!({"id":item["id"],"owner":item["owner"],"consumers":item["consumers"]});
            if let Some(scope)=item.get("scope").filter(|v|v.is_string()) { safe["scope"]=scope.clone(); }
            safe
        }).collect();
        Ok(json!({"source":self.metadata("capabilities",&data),"policy":policy,"capabilities":capabilities}))
    }

    pub fn project_evidence(&self,id:&str)->Result<Value,String>{
        let record=self.get_project(id)?;
        if record["error"].is_string(){return Ok(record);}
        let project=&record["project"];
        let status=&project["status"];
        let evidence=Self::safe_evidence(&status["evidence"]);
        let mut verification=Vec::new();
        if let Some(caps)=status["capabilities"].as_object(){
            for (cap_id,cap) in caps {
                let mut checks=Map::new();
                if let Some(values)=cap["verification"].as_object(){
                    for (key,value) in values {
                        if value.as_str().is_some_and(|s|["pass","fail","partial","not-run","not-applicable"].contains(&s)){
                            checks.insert(key.clone(),value.clone());
                        }
                    }
                }
                verification.push(json!({"capability":cap_id,"implementation_status":cap["status"],
                    "standard":cap["standard"],"verification":checks}));
            }
        }
        let updated=status["updated_at"].as_str();
        Ok(json!({"project_id":id,"source":record["source"],
            "project_updated_at":updated,
            "freshness":updated.map(Self::freshness).unwrap_or(json!({"status":"unknown","updated_at":null,"age_days":null,"max_age_days":FRESHNESS_DAYS})),
            "evidence":evidence,"capability_verification":verification,
            "interpretation":{
                "ci_pass":"source records a passing CI result; this is not proof of runtime behavior",
                "runtime_pass":"source records runtime verification as passing",
                "not_run":"verification has not been run; do not infer success",
                "missing":"no evidence is recorded in the source; status is unknown, not failed"
            }}))
    }

    pub fn capability_gaps(&self)->Result<Value,String>{
        let caps=self.load("capabilities")?;
        let projects=self.load("projects")?;
        let known:HashSet<String>=projects["projects"].as_array().unwrap().iter()
            .filter_map(|p|p["id"].as_str().map(str::to_owned)).collect();
        let mut gaps=Vec::new();
        for item in caps["capabilities"].as_array().unwrap(){
            let owner=item["owner"].as_str().unwrap_or_default();
            let invalid:Vec<String>=item["consumers"].as_array().unwrap().iter()
                .filter_map(Value::as_str).filter(|v|!known.contains(*v)).map(str::to_owned).collect();
            if !known.contains(owner)||!invalid.is_empty(){
                gaps.push(json!({"capability":item["id"],"owner":owner,"owner_valid":known.contains(owner),
                    "invalid_consumers":invalid,"finding":"missing_or_unresolved_ownership_reference"}));
            }
        }
        Ok(json!({"source":self.metadata("capabilities",&caps),"known_project_count":known.len(),
            "capability_count":caps["capabilities"].as_array().unwrap().len(),"gaps":gaps,
            "limitations":"The source has ownership and consumer references but no per-capability evidence field; evidence sufficiency is not inferred."}))
    }

    pub fn milestones(&self)->Result<Value,String>{
        let data=self.load("milestones")?;
        let items:Vec<Value>=data["milestones"].as_array().unwrap().iter().map(|item|{
            let mut safe=Map::new();
            for key in ["id","name","status","target_date","description","project"]{
                if let Some(v)=item.get(key).filter(|v|v.is_string()||v.is_number()||v.is_boolean()){safe.insert(key.into(),v.clone());}
            }
            Value::Object(safe)
        }).collect();
        Ok(json!({"source":self.metadata("milestones",&data),"milestones":items,"allowed_statuses":data["allowed_statuses"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>()}))
    }

    pub fn maintenance(&self)->Result<Value,String>{
        let data=self.load("maintenance")?;
        let items:Vec<Value>=data["projects"].as_array().unwrap().iter().map(|item|{
            let mut safe=Map::new();
            for key in ["project","maintenance_status","strategic_role","blast_radius","exit_path_status","review_cadence"]{
                if let Some(v)=item.get(key).filter(|v|v.is_string()||v.is_number()||v.is_boolean()){safe.insert(key.into(),v.clone());}
            }
            Value::Object(safe)
        }).collect();
        Ok(json!({"source":self.metadata("maintenance",&data),
            "review_cadence_default":data["review_cadence_default"].as_str(),"projects":items}))
    }
}

fn output(result: Result<Value,String>) -> String {
    match result { Ok(value)=>serde_json::to_string_pretty(&value).unwrap_or_else(|e|format!(r#"{{"error":"serialization failed: {e}"}}"#)),
        Err(error)=>serde_json::to_string(&json!({"error":"ontology_error","message":error})).unwrap() }
}

#[derive(Debug,Deserialize,JsonSchema)]
pub struct ListProjectsArgs {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}
#[derive(Debug,Deserialize,JsonSchema)]
pub struct ProjectArgs { pub project_id: String }
#[derive(Debug,Deserialize,JsonSchema)]
pub struct RelationshipsArgs {
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Clone)]
pub struct ToolkitServer;
impl ToolkitServer { pub fn new()->Self { Self } fn source(&self)->Result<Ontology,String>{Ontology::from_env()} }

#[tool_router]
impl ToolkitServer {
    #[tool(description="Return portfolio counts, summary metrics, source revisions, and freshness.")]
    fn get_portfolio_overview(&self)->String {
        output(self.source().and_then(|s|s.overview()))
    }
    #[tool(description="List allowlisted projects with source provenance; optional lifecycle, category, and role filters.")]
    fn list_projects(&self,Parameters(args):Parameters<ListProjectsArgs>)->String{
        output(self.source().and_then(|s|s.list_projects(args.status.as_deref(),args.category.as_deref(),args.role.as_deref())))
    }
    #[tool(description="Return one allowlisted project record and its exact local source checkout provenance.")]
    fn get_project(&self,Parameters(args):Parameters<ProjectArgs>)->String{
        output(self.source().and_then(|s|s.get_project(&args.project_id)))
    }
    #[tool(description="Return allowlisted canonical relationships, optionally filtered to a project ID.")]
    fn get_project_relationships(&self,Parameters(args):Parameters<RelationshipsArgs>)->String{
        output(self.source().and_then(|s|s.relationships(args.project_id.as_deref())))
    }
    #[tool(description="Return allowlisted capability owners, consumers, scopes, and ownership policy.")]
    fn get_capability_ownership(&self)->String{
        output(self.source().and_then(|s|s.capability_ownership()))
    }
    #[tool(description="Return recorded project CI/security/runtime evidence and freshness; never infer unrecorded success.")]
    fn get_project_evidence(&self,Parameters(args):Parameters<ProjectArgs>)->String{
        output(self.source().and_then(|s|s.project_evidence(&args.project_id)))
    }
    #[tool(description="Find unresolved capability owner and consumer references; does not infer evidence sufficiency.")]
    fn find_capability_gaps(&self)->String{
        output(self.source().and_then(|s|s.capability_gaps()))
    }
}

#[tool_handler]
impl ServerHandler for ToolkitServer {
    fn get_info(&self)->ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_resources().build())
    }

    async fn list_resources(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>)
        -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(vec![
            Resource::new("oss://portfolio/overview", "Portfolio overview"),
            Resource::new("oss://portfolio/projects", "Portfolio projects"),
            Resource::new("oss://ontology/relationships", "Ontology relationships"),
            Resource::new("oss://capabilities/catalog", "Capability ownership catalog"),
            Resource::new("oss://portfolio/milestones", "Portfolio milestones"),
            Resource::new("oss://portfolio/maintenance", "Portfolio maintenance"),
        ]))
    }

    async fn read_resource(&self,request:ReadResourceRequestParams,_context:RequestContext<RoleServer>)
        ->Result<ReadResourceResponse,McpError>{
        let source=self.source().map_err(|e|McpError::internal_error(e,None))?;
        let result=match request.uri.as_str(){
            "oss://portfolio/overview"=>source.overview(),
            "oss://portfolio/projects"=>source.list_projects(None,None,None),
            "oss://ontology/relationships"=>source.relationships(None),
            "oss://capabilities/catalog"=>source.capability_ownership(),
            "oss://portfolio/milestones"=>source.milestones(),
            "oss://portfolio/maintenance"=>source.maintenance(),
            _=>return Err(McpError::resource_not_found("Unknown OpenForge resource",None)),
        }.map_err(|e|McpError::internal_error(e,None))?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(
            serde_json::to_string_pretty(&result).unwrap_or_default(), &request.uri
        )]).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};
    use tempfile::TempDir;

    fn fixture()->TempDir{
        let dir=TempDir::new().unwrap();
        let target=Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/openforge/portfolio");
        let dest=dir.path().join("portfolio");fs::create_dir_all(&dest).unwrap();
        for (_,file,_) in SOURCE_FILES {
            fs::copy(target.join(Path::new(file).file_name().unwrap()),dest.join(Path::new(file).file_name().unwrap())).unwrap();
        }
        dir
    }

    #[test]
    fn validates_all_sources_and_counts(){
        let dir=fixture();let source=Ontology::new(dir.path()).unwrap();
        let result=source.overview().unwrap();
        assert_eq!(result["counts"]["projects"],2);
        assert_eq!(result["counts"]["relationships"],1);
    }

    #[test]
    fn unsupported_version_fails_closed(){
        let dir=fixture();let path=dir.path().join("portfolio/projects.json");
        let mut value:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["version"]=json!("openforge-portfolio/v9");fs::write(path,serde_json::to_vec(&value).unwrap()).unwrap();
        let error=Ontology::new(dir.path()).unwrap().list_projects(None,None,None).unwrap_err();
        assert!(error.contains("version must be"));
    }

    #[test]
    fn malformed_date_fails_closed(){
        let dir=fixture();let path=dir.path().join("portfolio/projects.json");
        let mut value:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["updated_at"]=json!(20991231);fs::write(path,serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(Ontology::new(dir.path()).unwrap().overview().unwrap_err().contains("updated_at"));
    }

    #[test]
    fn null_category_fails_closed(){
        let dir=fixture();let path=dir.path().join("portfolio/projects.json");
        let mut value:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["projects"][0]["category"]=Value::Null;fs::write(path,serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(Ontology::new(dir.path()).unwrap().list_projects(None,None,None).unwrap_err().contains("category"));
    }

    #[test]
    fn sensitive_nested_fields_are_not_exposed(){
        let dir=fixture();let path=dir.path().join("portfolio/projects.json");
        let mut value:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["projects"][0]["status"]["owner_email"]=json!("private@example.invalid");
        value["projects"][0]["status"]["evidence"]["issue"]=json!("https://internal.example.invalid/issue/1");
        value["projects"][0]["status"]["evidence"]["pull_request"]=json!("https://github.com/example/repo/pull/1?token=secret");
        fs::write(path,serde_json::to_vec(&value).unwrap()).unwrap();
        let result=Ontology::new(dir.path()).unwrap().get_project("sample-platform").unwrap();
        let rendered=result.to_string();
        assert!(!rendered.contains("private@example.invalid"));
        assert!(!rendered.contains("internal.example.invalid"));
        assert!(!rendered.contains("token=secret"));
        assert!(rendered.contains("https://github.com/example/repo/pull/1"));
    }

    #[test]
    fn future_dates_are_not_current(){
        let freshness=Ontology::freshness("2099-01-01");
        assert_eq!(freshness["status"],"future-dated");
    }

    #[test]
    fn list_and_get_keep_expected_envelopes(){
        let dir=fixture();let source=Ontology::new(dir.path()).unwrap();
        assert_eq!(source.list_projects(None,None,None).unwrap()["projects"].as_array().unwrap().len(),2);
        assert_eq!(source.get_project("sample-platform").unwrap()["project"]["id"],"sample-platform");
    }

    #[test]
    fn non_git_checkout_is_explicit(){
        let dir=fixture();let provenance=Ontology::new(dir.path()).unwrap().source_provenance();
        assert_eq!(provenance["revision_status"],"not-a-git-checkout");
    }
}


#[cfg(test)]
mod asset_contract_tests {
    use serde_json::Value;
    use std::{collections::HashSet, fs, path::Path};

    #[test]
    fn registry_matches_the_rust_server_tool_and_resource_contract() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let registry: Value = serde_json::from_slice(
            &fs::read(root.join("mcp/tool-registry.json")).unwrap()
        ).unwrap();
        let expected_tools: HashSet<&str> = [
            "get_portfolio_overview", "list_projects", "get_project",
            "get_project_relationships", "get_capability_ownership",
            "get_project_evidence", "find_capability_gaps",
        ].into_iter().collect();
        let actual_tools: HashSet<&str> = registry["tools"].as_array().unwrap().iter()
            .map(|item| item["name"].as_str().unwrap()).collect();
        assert_eq!(actual_tools, expected_tools);
        let expected_resources: HashSet<&str> = [
            "oss://portfolio/overview", "oss://portfolio/projects",
            "oss://ontology/relationships", "oss://capabilities/catalog",
            "oss://portfolio/milestones", "oss://portfolio/maintenance",
        ].into_iter().collect();
        let actual_resources: HashSet<&str> = registry["resources"].as_array().unwrap().iter()
            .map(|item| item["uri"].as_str().unwrap()).collect();
        assert_eq!(actual_resources, expected_resources);
    }

    #[test]
    fn client_project_prompts_remain_provider_specific_assets() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in ["claude-project.md", "agy-project.md", "gpt-project.md"] {
            let path = root.join("prompts/clients").join(name);
            let content = fs::read_to_string(path).unwrap();
            assert!(content.starts_with("---"));
            assert!(content.contains("id:"));
            assert!(content.contains("# "));
        }
        assert!(root.join("prompts/project/oss-project-engineering.md").is_file());
    }
}
