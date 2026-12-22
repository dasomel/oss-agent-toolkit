# Roadmap

## M0 — Foundations

- [x] Establish repository purpose and boundaries.
- [x] Define prompt and skill conventions.
- [x] Add a portfolio analysis prompt and skill.
- [x] Define an initial evidence contract.
- [ ] Add automated prompt/skill/MCP reference validation.
- [ ] Add CI for validation and tests.

## M1 — OpenForge contract discovery

- [ ] Inspect the current OpenForge portfolio schemas and representative records.
- [ ] Map projects, relationships, milestones, maintenance, capability ownership, and evidence.
- [ ] Define versioning and compatibility policy.
- [ ] Add sanitized fixtures based on the agreed contract.

## M2 — Read-only Ontology MCP

- [ ] Implement local stdio MCP server.
- [ ] Add resources for portfolio, projects, ontology, relationships, capabilities, milestones, and maintenance.
- [ ] Add read-only query tools.
- [ ] Add source revision and retrieval provenance to responses.
- [ ] Test with Claude and Codex clients.

## M3 — Agent assets and evaluation

- [ ] Add architecture review and ontology consistency prompts/skills.
- [ ] Add prompt metadata and reference validation.
- [ ] Create repeatable evaluation cases and expected evidence properties.
- [ ] Add client setup and packaging instructions.

## M4 — Maintainer workflow

- [ ] Connect Workbench to MCP query results.
- [ ] Present evidence freshness and confidence dimensions.
- [ ] Generate ontology change proposals.
- [ ] Add human-reviewed OpenForge PR workflow.

## Non-goals for initial releases

- Write-capable MCP tools.
- Model-provider API integration in the server.
- A replacement for OpenForge registry or public portfolio dashboards.
- A generic issue/PR dashboard.
