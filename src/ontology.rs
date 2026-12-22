//! Queries over the validated, allowlisted OpenForge sources.

use crate::{contract::Source, error::OntologyError, git, projection, provenance};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Ontology {
    root: PathBuf,
}

impl Ontology {
    pub fn from_env() -> Result<Self, OntologyError> {
        let configured = env::var_os("OPENFORGE_REPO_PATH").ok_or(OntologyError::Config(
            "Set OPENFORGE_REPO_PATH to a local OpenForge checkout.",
        ))?;
        let mut path = PathBuf::from(configured);
        if let (Ok(rest), Some(home)) = (path.strip_prefix("~"), env::var_os("HOME")) {
            path = Path::new(&home).join(rest);
        }
        Self::new(path)
    }

    pub fn new(root: impl AsRef<Path>) -> Result<Self, OntologyError> {
        let root = fs::canonicalize(root.as_ref()).map_err(|_| {
            OntologyError::Config(
                "OPENFORGE_REPO_PATH does not resolve to an accessible directory.",
            )
        })?;
        if !root.is_dir() {
            return Err(OntologyError::Config(
                "OPENFORGE_REPO_PATH must point to a directory.",
            ));
        }
        Ok(Self { root })
    }

    /// The resolved checkout directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn source_provenance(&self) -> Value {
        git::checkout(&self.root)
    }

    fn load(&self, source: Source) -> Result<Value, OntologyError> {
        source.load(&self.root)
    }

    fn metadata(&self, source: Source, data: &Value) -> Value {
        provenance::metadata(source, data, &self.source_provenance())
    }

    /// Records of `source` under `field`, projected through `allow`.
    fn projected(
        source: Source,
        data: &Value,
        field: &str,
        allow: fn(&Value) -> Value,
    ) -> Result<Vec<Value>, OntologyError> {
        Ok(source.array(data, field)?.iter().map(allow).collect())
    }

    fn known_projects(data: &Value) -> Result<HashSet<&str>, OntologyError> {
        Ok(Source::Projects
            .array(data, "projects")?
            .iter()
            .filter_map(|p| p["id"].as_str())
            .collect())
    }

    fn not_found(&self, id: &str, projects: &Value) -> OntologyError {
        OntologyError::ProjectNotFound {
            project_id: id.to_string(),
            source: Box::new(self.metadata(Source::Projects, projects)),
        }
    }

    pub fn overview(&self) -> Result<Value, OntologyError> {
        let checkout = self.source_provenance();
        let mut sources = Map::new();
        let mut counts = Map::new();
        let mut portfolio = Value::Null;
        for source in Source::ALL {
            let data = self.load(source)?;
            let (label, field) = match source {
                Source::Projects => ("projects", "projects"),
                Source::Relationships => ("relationships", "relationships"),
                Source::Milestones => ("milestones", "milestones"),
                Source::Maintenance => ("maintenance_records", "projects"),
                Source::Capabilities => ("capabilities", "capabilities"),
            };
            counts.insert(label.into(), source.array(&data, field)?.len().into());
            if matches!(source, Source::Projects) {
                portfolio = projection::portfolio(&data["portfolio"]);
            }
            sources.insert(
                source.name().into(),
                provenance::metadata(source, &data, &checkout),
            );
        }
        Ok(
            json!({"source": "OpenForge local checkout", "sources": sources,
            "portfolio": portfolio, "counts": counts}),
        )
    }

    pub fn list_projects(
        &self,
        status: Option<&str>,
        category: Option<&str>,
        role: Option<&str>,
    ) -> Result<Value, OntologyError> {
        // An empty string means "no filter".
        let [status, category, role] =
            [status, category, role].map(|f| f.filter(|s| !s.is_empty()));
        let data = self.load(Source::Projects)?;
        let selected: Vec<Value> = Source::Projects
            .array(&data, "projects")?
            .iter()
            .filter(|p| {
                status.is_none_or(|s| p["development_status"].as_str() == Some(s))
                    && category.is_none_or(|s| {
                        p["category"]
                            .as_str()
                            .is_some_and(|c| c.eq_ignore_ascii_case(s))
                    })
                    && role.is_none_or(|s| p["role"].as_str() == Some(s))
            })
            .map(projection::project)
            .collect();
        Ok(json!({"source": self.metadata(Source::Projects, &data), "projects": selected}))
    }

    pub fn get_project(&self, id: &str) -> Result<Value, OntologyError> {
        let data = self.load(Source::Projects)?;
        let project = Source::Projects
            .array(&data, "projects")?
            .iter()
            .find(|p| p["id"].as_str() == Some(id))
            .ok_or_else(|| self.not_found(id, &data))?;
        Ok(json!({"source": self.metadata(Source::Projects, &data),
            "project": projection::project(project)}))
    }

    pub fn relationships(&self, project_id: Option<&str>) -> Result<Value, OntologyError> {
        let project_id = project_id.filter(|id| !id.is_empty());
        let source = Source::Relationships;
        let data = self.load(source)?;
        if let Some(id) = project_id {
            let projects = self.load(Source::Projects)?;
            if !Self::known_projects(&projects)?.contains(id) {
                return Err(self.not_found(id, &projects));
            }
        }
        let relationships: Vec<Value> = source
            .array(&data, "relationships")?
            .iter()
            .filter(|item| {
                project_id.is_none_or(|id| {
                    item["source"].as_str() == Some(id) || item["target"].as_str() == Some(id)
                })
            })
            .map(projection::relationship)
            .collect();
        Ok(json!({"source": self.metadata(source, &data),
            "relationship_types": projection::text_list(source.array(&data, "relationship_types")?),
            "relationship_statuses": projection::text_list(source.array(&data, "relationship_statuses")?),
            "relationships": relationships}))
    }

    pub fn capability_ownership(&self) -> Result<Value, OntologyError> {
        let source = Source::Capabilities;
        let data = self.load(source)?;
        let capabilities = Self::projected(source, &data, "capabilities", projection::capability)?;
        Ok(json!({"source": self.metadata(source, &data),
            "policy": projection::policy(&data["policy"]), "capabilities": capabilities}))
    }

    pub fn project_evidence(&self, id: &str) -> Result<Value, OntologyError> {
        let record = self.get_project(id)?;
        let status = &record["project"]["status"];
        let evidence = match &status["evidence"] {
            Value::Null => json!({}),
            evidence => evidence.clone(),
        };
        let verification: Vec<Value> = status["capabilities"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(capability, value)| {
                let checks = match &value["verification"] {
                    Value::Null => json!({}),
                    checks => checks.clone(),
                };
                json!({"capability": capability, "implementation_status": value["status"],
                    "standard": value["standard"], "verification": checks})
            })
            .collect();
        let updated_at = status["updated_at"].as_str();
        Ok(json!({"project_id": id, "source": record["source"],
        "project_updated_at": updated_at,
        "freshness": provenance::freshness(updated_at),
        "evidence": evidence, "capability_verification": verification,
        "interpretation": {
            "ci_pass": "source records a passing CI result; this is not proof of runtime behavior",
            "runtime_pass": "source records runtime verification as passing",
            "not_run": "verification has not been run; do not infer success",
            "missing": "no evidence is recorded in the source; status is unknown, not failed"
        }}))
    }

    pub fn capability_gaps(&self) -> Result<Value, OntologyError> {
        let source = Source::Capabilities;
        let data = self.load(source)?;
        let projects = self.load(Source::Projects)?;
        let known = Self::known_projects(&projects)?;
        let capabilities = source.array(&data, "capabilities")?;
        let mut gaps = Vec::new();
        for item in capabilities {
            let owner = item["owner"].as_str().unwrap_or_default();
            let invalid: Vec<&str> = item["consumers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|v| !known.contains(v))
                .collect();
            if !known.contains(owner) || !invalid.is_empty() {
                gaps.push(json!({"capability": item["id"], "owner": owner,
                    "owner_valid": known.contains(owner), "invalid_consumers": invalid,
                    "finding": "missing_or_unresolved_ownership_reference"}));
            }
        }
        Ok(
            json!({"source": self.metadata(source, &data), "known_project_count": known.len(),
            "capability_count": capabilities.len(), "gaps": gaps,
            "limitations": "The source has ownership and consumer references but no per-capability evidence field; evidence sufficiency is not inferred."}),
        )
    }

    pub fn milestones(&self) -> Result<Value, OntologyError> {
        let source = Source::Milestones;
        let data = self.load(source)?;
        let milestones = Self::projected(source, &data, "milestones", projection::milestone)?;
        Ok(
            json!({"source": self.metadata(source, &data), "milestones": milestones,
            "allowed_statuses": projection::text_list(source.array(&data, "allowed_statuses")?)}),
        )
    }

    pub fn maintenance(&self) -> Result<Value, OntologyError> {
        let source = Source::Maintenance;
        let data = self.load(source)?;
        let projects = Self::projected(source, &data, "projects", projection::maintenance)?;
        Ok(json!({"source": self.metadata(source, &data),
            "review_cadence_default": data["review_cadence_default"].as_str(),
            "projects": projects}))
    }
}
