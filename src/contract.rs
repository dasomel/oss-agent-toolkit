//! The supported OpenForge v1 sources and their fail-closed validation.

use crate::{
    error::OntologyError,
    files::{ReadError, read_beneath},
    provenance::parse_date,
};
use serde_json::Value;
use std::path::Path;

const MAX_SOURCE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Source {
    Projects,
    Relationships,
    Milestones,
    Maintenance,
    Capabilities,
}

impl Source {
    pub(crate) const ALL: [Self; 5] = [
        Self::Projects,
        Self::Relationships,
        Self::Milestones,
        Self::Maintenance,
        Self::Capabilities,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Projects => "projects",
            Self::Relationships => "relationships",
            Self::Milestones => "milestones",
            Self::Maintenance => "maintenance",
            Self::Capabilities => "capabilities",
        }
    }

    pub(crate) fn file(self) -> &'static str {
        match self {
            Self::Projects => "portfolio/projects.json",
            Self::Relationships => "portfolio/relationships.json",
            Self::Milestones => "portfolio/milestones.json",
            Self::Maintenance => "portfolio/maintenance.json",
            Self::Capabilities => "portfolio/capability-ownership.json",
        }
    }

    fn version(self) -> &'static str {
        match self {
            Self::Projects => "openforge-portfolio/v1",
            Self::Relationships => "openforge-relationships/v1",
            Self::Milestones => "openforge-milestones/v1",
            Self::Maintenance => "openforge-maintenance/v1",
            Self::Capabilities => "openforge-capability-ownership/v1",
        }
    }

    fn require(
        self,
        condition: bool,
        detail: impl FnOnce() -> String,
    ) -> Result<(), OntologyError> {
        if condition {
            Ok(())
        } else {
            Err(OntologyError::Contract {
                source: self.name(),
                detail: detail(),
            })
        }
    }

    /// The array at `field`, or a contract error.
    pub(crate) fn array<'a>(
        self,
        data: &'a Value,
        field: &str,
    ) -> Result<&'a [Value], OntologyError> {
        data[field]
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| OntologyError::Contract {
                source: self.name(),
                detail: format!("{field} must be an array"),
            })
    }

    /// Read, contain, parse, and validate this source below the canonical `root`.
    pub(crate) fn load(self, root: &Path) -> Result<Value, OntologyError> {
        let relative = self.file();
        let fail = |message: String| OntologyError::Source(message);
        let bytes = read_beneath(root, relative, MAX_SOURCE_BYTES).map_err(|error| {
            fail(match error {
                ReadError::Missing => {
                    format!("Required OpenForge source is missing or inaccessible: {relative}")
                }
                ReadError::Escapes => {
                    format!("Source path escapes the configured OpenForge root: {relative}")
                }
                ReadError::NotFile => format!("OpenForge source is not a file: {relative}"),
                ReadError::TooLarge => format!(
                    "OpenForge source exceeds the {MAX_SOURCE_BYTES}-byte safety limit: {relative}"
                ),
                ReadError::Io(e) => format!("Unable to read {relative}: {e}"),
            })
        })?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|e| fail(format!("Unable to parse valid JSON from {relative}: {e}")))?;
        self.validate(&value)?;
        Ok(value)
    }

    fn validate(self, value: &Value) -> Result<(), OntologyError> {
        self.require(value.is_object(), || "source root must be an object".into())?;
        self.require(value["version"].as_str() == Some(self.version()), || {
            format!("version must be {:?}", self.version())
        })?;
        self.require(is_date(&value["updated_at"]), || {
            "updated_at must be an ISO-8601 calendar date (YYYY-MM-DD)".into()
        })?;

        match self {
            Self::Projects => {
                self.require(value["portfolio"].is_object(), || {
                    "portfolio must be an object".into()
                })?;
                self.records(
                    value,
                    "projects",
                    &[
                        "repository",
                        "name",
                        "category",
                        "development_status",
                        "role",
                    ],
                )?;
                for (i, item) in self.array(value, "projects")?.iter().enumerate() {
                    self.project(i, item)?;
                }
            }
            Self::Relationships => {
                self.array(value, "relationship_types")?;
                self.array(value, "relationship_statuses")?;
                self.records(
                    value,
                    "relationships",
                    &["source", "target", "type", "status"],
                )?;
            }
            Self::Milestones => {
                self.array(value, "allowed_statuses")?;
                self.records(value, "milestones", &["id", "name", "status"])?;
            }
            Self::Maintenance => {
                self.records(value, "projects", &["project", "maintenance_status"])?;
            }
            Self::Capabilities => {
                self.require(value["policy"].is_object(), || {
                    "policy must be an object".into()
                })?;
                self.records(value, "capabilities", &["id", "owner"])?;
                for (i, item) in self.array(value, "capabilities")?.iter().enumerate() {
                    let ok = item["consumers"].as_array().is_some_and(|a| {
                        a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty()))
                    });
                    self.require(ok, || {
                        format!("capabilities[{i}].consumers must be an array of strings")
                    })?;
                }
            }
        }
        Ok(())
    }

    /// Every element of `field` is an object with non-empty string `required` fields.
    fn records(self, value: &Value, field: &str, required: &[&str]) -> Result<(), OntologyError> {
        for (i, item) in self.array(value, field)?.iter().enumerate() {
            self.require(item.is_object(), || {
                format!("{field}[{i}] must be an object")
            })?;
            for key in required {
                self.require(
                    item[*key].as_str().is_some_and(|s| !s.trim().is_empty()),
                    || format!("{field}[{i}].{key} must be a non-empty string"),
                )?;
            }
        }
        Ok(())
    }

    fn project(self, i: usize, item: &Value) -> Result<(), OntologyError> {
        self.require(item["id"].as_str().is_some_and(is_project_id), || {
            format!("projects[{i}].id must be a valid identifier")
        })?;
        let domains = item["domains"]
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string));
        self.require(domains, || {
            format!("projects[{i}].domains must be an array of strings")
        })?;
        let Some(status) = item.get("status") else {
            return Ok(());
        };
        self.require(status.is_object(), || {
            format!("projects[{i}].status must be an object")
        })?;
        if let Some(updated) = status.get("updated_at") {
            self.require(is_date(updated), || {
                format!("projects[{i}].status.updated_at must be YYYY-MM-DD")
            })?;
        }
        for field in ["capabilities", "evidence"] {
            self.require(status.get(field).is_none_or(Value::is_object), || {
                format!("projects[{i}].status.{field} must be an object")
            })?;
        }
        Ok(())
    }
}

pub(crate) fn is_project_id(id: &str) -> bool {
    id.len() <= 128
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

fn is_date(value: &Value) -> bool {
    value.as_str().and_then(parse_date).is_some()
}
