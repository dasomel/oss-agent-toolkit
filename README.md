# OSS Agent Toolkit

**A provider-neutral integration toolkit for OSS knowledge and AI agents.**

OSS Agent Toolkit packages reusable prompts, skills, and a read-only Model Context Protocol (MCP) server. It lets Claude Code, Codex, and other MCP-compatible clients query the canonical OSS portfolio ontology without binding the project to a model-provider API.

## Architecture

| Layer | Responsibility |
| --- | --- |
| [OpenForge](https://github.com/dasomel/openforge) | Canonical portfolio ontology, project registry, relationships, capabilities, milestones, maintenance, and governance |
| Prompts | Task contract: objective, inputs, constraints, expected output |
| Skills | Procedure: reusable domain knowledge and quality criteria |
| MCP server | Data access: read-only tools/resources over a local OpenForge checkout |
| Maintainer Workbench (future) | Internal evidence review and ontology proposal approval; not a replacement dashboard |

OpenForge remains the single source of truth. This toolkit never silently writes back to OpenForge.

## Design principles

1. Local-first; no implicit network fetches at runtime.
2. Provider-neutral; no Anthropic/OpenAI/Gemini API calls or API keys.
3. Evidence before inference; CI pass is not runtime verification.
4. Explicit provenance and freshness metadata.
5. Allowlist-based data exposure; legacy evidence and raw agent audit are excluded from MCP v1 pending privacy review.
6. Human approval for every canonical ontology change.

## Install and run

Python 3.11+ is required. Clone both repositories locally:

~~~bash
git clone https://github.com/dasomel/oss-agent-toolkit.git
git clone https://github.com/dasomel/openforge.git
cd oss-agent-toolkit
python -m venv .venv
source .venv/bin/activate
python -m pip install -e ".[mcp]"
export OPENFORGE_REPO_PATH="/absolute/path/to/openforge"
oss-agent-toolkit-mcp
~~~

The server uses stdio transport. Keep stdout reserved for MCP protocol messages; diagnostics are written to stderr. The source checkout must contain the supported portfolio JSON files.

## MCP interface

### Tools

- get_portfolio_overview
- list_projects(status?, category?, role?)
- get_project(project_id)
- get_project_relationships(project_id?)
- get_capability_ownership
- get_project_evidence(project_id)
- find_capability_gaps

### Resources

- oss://portfolio/overview
- oss://portfolio/projects
- oss://ontology/relationships
- oss://capabilities/catalog
- oss://portfolio/milestones
- oss://portfolio/maintenance

The observed source contract and exposure decisions are documented in [docs/openforge-contract.md](docs/openforge-contract.md).

## Client configuration

See [Claude Code](integrations/claude/README.md) and [Codex](integrations/codex/README.md). AGY integration remains unverified; no compatibility claim is made until tested against its documented interface.

## Development and tests

~~~bash
python -m pip install -e ".[dev,mcp]"
pytest
python scripts/validate_assets.py
~~~

Tests use sanitized fixtures and do not require network access, API keys, or a full OpenForge checkout.

## Roadmap

See [docs/roadmap.md](docs/roadmap.md). Workbench scope is tracked separately and intentionally avoids duplicating the public portfolio dashboard.

## License

Apache-2.0. See [LICENSE](LICENSE).
