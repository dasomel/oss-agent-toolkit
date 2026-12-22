//! The read-only MCP tools and resources.

use crate::{error::OntologyError, ontology::Ontology};
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler, handler::server::wrapper::Parameters,
    model::*, schemars::JsonSchema, service::RequestContext, tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::Value;

type Query = fn(&Ontology) -> Result<Value, OntologyError>;

const RESOURCES: [(&str, &str, Query); 6] = [
    ("oss://portfolio/overview", "Portfolio overview", |s| {
        s.overview()
    }),
    ("oss://portfolio/projects", "Portfolio projects", |s| {
        s.list_projects(None, None, None)
    }),
    (
        "oss://ontology/relationships",
        "Ontology relationships",
        |s| s.relationships(None),
    ),
    (
        "oss://capabilities/catalog",
        "Capability ownership catalog",
        |s| s.capability_ownership(),
    ),
    ("oss://portfolio/milestones", "Portfolio milestones", |s| {
        s.milestones()
    }),
    (
        "oss://portfolio/maintenance",
        "Portfolio maintenance",
        |s| s.maintenance(),
    ),
];

fn respond(query: impl FnOnce(&Ontology) -> Result<Value, OntologyError>) -> CallToolResult {
    match Ontology::from_env().and_then(|source| query(&source)) {
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(format!("{value:#}"))]),
        Err(error) => CallToolResult::structured_error(error.body()),
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListProjectsArgs {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProjectArgs {
    pub project_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RelationshipsArgs {
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ToolkitServer;

impl ToolkitServer {
    pub fn new() -> Self {
        Self
    }
}

#[tool_router]
impl ToolkitServer {
    #[tool(
        description = "Return portfolio counts, summary metrics, source revisions, and freshness."
    )]
    fn get_portfolio_overview(&self) -> CallToolResult {
        respond(Ontology::overview)
    }

    #[tool(
        description = "List allowlisted projects with source provenance; optional lifecycle, category, and role filters."
    )]
    fn list_projects(&self, Parameters(args): Parameters<ListProjectsArgs>) -> CallToolResult {
        respond(|s| {
            s.list_projects(
                args.status.as_deref(),
                args.category.as_deref(),
                args.role.as_deref(),
            )
        })
    }

    #[tool(
        description = "Return one allowlisted project record and its exact local source checkout provenance."
    )]
    fn get_project(&self, Parameters(args): Parameters<ProjectArgs>) -> CallToolResult {
        respond(|s| s.get_project(&args.project_id))
    }

    #[tool(
        description = "Return allowlisted canonical relationships, optionally filtered to a project ID."
    )]
    fn get_project_relationships(
        &self,
        Parameters(args): Parameters<RelationshipsArgs>,
    ) -> CallToolResult {
        respond(|s| s.relationships(args.project_id.as_deref()))
    }

    #[tool(
        description = "Return allowlisted capability owners, consumers, scopes, and ownership policy."
    )]
    fn get_capability_ownership(&self) -> CallToolResult {
        respond(Ontology::capability_ownership)
    }

    #[tool(
        description = "Return recorded project CI/security/runtime evidence and freshness; never infer unrecorded success."
    )]
    fn get_project_evidence(&self, Parameters(args): Parameters<ProjectArgs>) -> CallToolResult {
        respond(|s| s.project_evidence(&args.project_id))
    }

    #[tool(
        description = "Find unresolved capability owner and consumer references; does not infer evidence sufficiency."
    )]
    fn find_capability_gaps(&self) -> CallToolResult {
        respond(Ontology::capability_gaps)
    }
}

#[tool_handler]
impl ServerHandler for ToolkitServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new(
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION"),
        ))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(
            RESOURCES
                .iter()
                .map(|(uri, name, _)| Resource::new(*uri, *name))
                .collect(),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let (_, _, query) = RESOURCES
            .iter()
            .find(|(uri, _, _)| *uri == request.uri)
            .ok_or_else(|| McpError::resource_not_found("Unknown OpenForge resource", None))?;
        let value = Ontology::from_env()
            .and_then(|source| query(&source))
            .map_err(|e| McpError::internal_error(e.to_string(), Some(e.body())))?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(
            format!("{value:#}"),
            &request.uri,
        )])
        .into())
    }
}
