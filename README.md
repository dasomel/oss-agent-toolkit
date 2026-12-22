# OSS Agent Toolkit

**A reusable integration toolkit for OSS knowledge and AI agents.**

OSS Agent Toolkit manages prompts, skills, and MCP integrations as versioned, testable assets. It helps AI clients such as Claude, Codex, and other MCP-compatible agents reason about an OSS portfolio using consistent instructions and traceable evidence.

## Why this project

An OSS portfolio is more than a list of repositories. Projects have roles, capabilities, relationships, lifecycle states, milestones, and implementation evidence. AI agents need a consistent way to understand that context without embedding project-specific assumptions in every prompt.

This repository separates three concerns:

| Layer | Responsibility |
| --- | --- |
| Prompts | Define the task, inputs, constraints, and expected output |
| Skills | Provide reusable procedures, domain knowledge, and quality criteria |
| MCP | Expose authoritative knowledge and tools to compatible AI clients |

OpenForge remains the canonical source of portfolio ontology and governance data. This repository consumes that knowledge and defines how agents use it; it does not create a competing source of truth.

## Design principles

1. **Local-first authoring** — prompts and skills are plain, version-controlled files.
2. **Provider-neutral** — core assets do not require a specific model or hosted AI API.
3. **Evidence before inference** — distinguish declared state, observed implementation, and verified runtime behavior.
4. **Explicit provenance** — retain source revision, observation time, evidence type, and verification status.
5. **Human approval** — AI-generated ontology changes are proposals, never silently promoted to canonical data.
6. **Composable interfaces** — prompts can reference skills; skills can declare required MCP capabilities.
7. **Validate contracts** — references to skills, tools, schemas, and prompt inputs should be machine-checkable.

## Repository layout

```text
prompts/       Task definitions and reusable prompt templates
skills/        Agent skills and procedural guidance
mcp/           MCP server implementation and protocol contracts
schemas/       JSON Schemas for shared data contracts
integrations/  Client setup examples and compatibility notes
examples/      End-to-end usage examples
scripts/       Local validation utilities
tests/         Contract and repository validation tests
docs/          Architecture, conventions, and roadmap
```

## Initial workflow

1. Choose a prompt from `prompts/` and supply its required inputs.
2. Load the referenced skill instructions.
3. Connect the MCP server when the task requires authoritative portfolio context.
4. Execute the task with an MCP-compatible agent.
5. Review evidence and proposed changes before updating OpenForge.

Prompts and skills remain useful without MCP. In that mode, the agent must clearly state which context is unavailable rather than inventing portfolio facts.

## Status

The repository is in its foundation phase. The first milestone establishes conventions, schemas, examples, and validation. The MCP server will be implemented against the validated OpenForge data contract in a subsequent milestone.

## Development

Requirements: Python 3.11+.

```bash
python -m pip install -e ".[dev]"
pytest
python scripts/validate_assets.py
```

## Related project

- [OpenForge](https://github.com/dasomel/openforge) — canonical OSS portfolio ontology and engineering governance.

## License

Apache-2.0. See [LICENSE](LICENSE).
