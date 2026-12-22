//! Read-only access to a local OpenForge checkout and the MCP server over it.

mod contract;
mod error;
mod files;
mod git;
mod ontology;
mod projection;
mod provenance;
mod server;

pub use error::OntologyError;
pub use ontology::Ontology;
pub use server::{ListProjectsArgs, ProjectArgs, RelationshipsArgs, ToolkitServer};
