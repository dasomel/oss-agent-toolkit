use serde_json::{Value, json};
use std::fmt;

/// Failure to answer a query. Messages never contain absolute filesystem paths.
#[derive(Debug)]
pub enum OntologyError {
    /// `OPENFORGE_REPO_PATH` is missing or unusable.
    Config(&'static str),
    /// A source file is missing, unreadable, oversized, outside the root, or not JSON.
    Source(String),
    /// A source file parsed but does not satisfy the supported contract.
    Contract {
        source: &'static str,
        detail: String,
    },
    /// The requested project is not in the registry.
    ProjectNotFound {
        project_id: String,
        source: Box<Value>,
    },
}

impl OntologyError {
    /// Structured body returned to MCP clients.
    pub fn body(&self) -> Value {
        match self {
            Self::ProjectNotFound { project_id, source } => {
                json!({"error": "project_not_found", "project_id": project_id, "source": source})
            }
            _ => json!({"error": "ontology_error", "message": self.to_string()}),
        }
    }
}

impl fmt::Display for OntologyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => f.write_str(message),
            Self::Source(message) => f.write_str(message),
            Self::Contract { source, detail } => {
                write!(f, "Invalid OpenForge {source} contract: {detail}")
            }
            Self::ProjectNotFound { project_id, .. } => {
                write!(f, "Project not found: {project_id}")
            }
        }
    }
}

impl std::error::Error for OntologyError {}
