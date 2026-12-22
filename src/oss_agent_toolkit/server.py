"""Read-only MCP server for local OpenForge portfolio data."""
from __future__ import annotations

import json
import sys
from mcp.server.fastmcp import FastMCP
from .ontology import OpenForgeOntology, OntologyError

mcp = FastMCP("OSS Agent Toolkit — OpenForge Portfolio")


def _source() -> OpenForgeOntology:
    return OpenForgeOntology()


@mcp.tool()
def get_portfolio_overview() -> dict:
    """Return portfolio counts, summary metrics, source versions, and freshness."""
    return _source().overview()


@mcp.tool()
def list_projects(status: str | None = None, category: str | None = None, role: str | None = None) -> dict:
    """List projects with source checkout provenance, optionally filtered by status, category, or role."""
    source = _source()
    return {"source": source._source_metadata("projects", source.load("projects")),
            "projects": source.list_projects(status=status, category=category, role=role)}


@mcp.tool()
def get_project(project_id: str) -> dict:
    """Return one allowlisted project record. Returns an error object when not found."""
    source = _source()
    result = source.get_project(project_id)
    return result if result is not None else {"error": "project_not_found", "project_id": project_id,
                                            "source": source._source_metadata("projects", source.load("projects"))}


@mcp.tool()
def get_project_relationships(project_id: str | None = None) -> dict:
    """Return canonical relationships, optionally limited to one project."""
    return _source().project_relationships(project_id)


@mcp.tool()
def get_capability_ownership() -> dict:
    """Return capability owners, consumers, scopes, and ownership policy."""
    return _source().capability_ownership()


@mcp.tool()
def get_project_evidence(project_id: str) -> dict:
    """Return recorded project CI/security/runtime evidence and freshness; never infer unrecorded success."""
    source = _source()
    result = source.project_evidence(project_id)
    return result if result is not None else {"error": "project_not_found", "project_id": project_id,
                                            "source": source._source_metadata("projects", source.load("projects"))}


@mcp.tool()
def find_capability_gaps() -> dict:
    """Find missing or unresolved capability owner/consumer references in canonical data."""
    return _source().capability_gaps()


@mcp.resource("oss://portfolio/overview")
def portfolio_overview() -> str:
    return json.dumps(_source().overview(), ensure_ascii=False, indent=2)


@mcp.resource("oss://portfolio/projects")
def portfolio_projects() -> str:
    source = _source()
    return json.dumps({"source": source._source_metadata("projects", source.load("projects")),
                       "projects": source.list_projects()}, ensure_ascii=False, indent=2)


@mcp.resource("oss://ontology/relationships")
def ontology_relationships() -> str:
    return json.dumps(_source().project_relationships(), ensure_ascii=False, indent=2)


@mcp.resource("oss://capabilities/catalog")
def capabilities_catalog() -> str:
    return json.dumps(_source().capability_ownership(), ensure_ascii=False, indent=2)


@mcp.resource("oss://portfolio/milestones")
def portfolio_milestones() -> str:
    return json.dumps(_source().milestones(), ensure_ascii=False, indent=2)


@mcp.resource("oss://portfolio/maintenance")
def portfolio_maintenance() -> str:
    return json.dumps(_source().maintenance(), ensure_ascii=False, indent=2)


def main() -> None:
    try:
        # Validate configuration and required sources before advertising the server.
        source = _source()
        source.overview()
    except (OntologyError, OSError, ValueError) as exc:
        print(f"oss-agent-toolkit-mcp: {exc}", file=sys.stderr)
        raise SystemExit(2) from exc
    mcp.run(transport="stdio")


if __name__ == "__main__":
    main()
