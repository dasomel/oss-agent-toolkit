# Agent Instructions

## Project intent

Build a provider-neutral toolkit that connects versioned prompts, reusable skills, and MCP interfaces to authoritative OSS portfolio knowledge.

## Source-of-truth boundaries

- OpenForge owns canonical portfolio ontology, project registry, relationships, capabilities, milestones, and governance records.
- This repository owns prompt/skill conventions, MCP integration contracts, client adapters, and validation of those assets.
- Never copy OpenForge registry data into this repository as a second editable source of truth.
- Generated fixtures must be clearly marked as synthetic or snapshots and include provenance.

## Evidence discipline

When describing project state, distinguish:
- declared: stated in registry, roadmap, or documentation;
- observed: found in source code, configuration, or CI;
- verified: demonstrated by a defined test or runtime check;
- proposed: inferred or suggested by an AI agent and awaiting maintainer review.

Do not claim runtime behavior based only on README text, unit tests, mocks, or planned milestones.

Every evidence record should preserve, when available:
- source repository and path or URI;
- source revision;
- observed timestamp;
- evidence type;
- verification status.

## Prompt and skill conventions

- Prompts define a task, not a long-lived source of domain truth.
- Skills define repeatable procedures and quality criteria.
- MCP tools provide data access; do not simulate external data access in prompts.
- Keep prompts portable and avoid provider-specific syntax unless isolated under `integrations/`.
- Declare required inputs, referenced skills, required MCP tools, and output expectations.
- Make missing context and uncertainty explicit.

## Implementation conventions

- Python 3.11+ for the initial server and validation tooling.
- Type hints for public Python interfaces.
- Prefer small modules and explicit schemas.
- Keep the MCP server read-only in the initial milestone.
- Do not add model-provider API dependencies to the MCP server.
- Do not add write tools until an approval workflow and audit trail are designed.
- Add tests for every schema, prompt reference, and MCP contract change.

## Before submitting changes

Run:

```bash
python scripts/validate_assets.py
pytest
```

Update documentation when public contracts or client setup change.
