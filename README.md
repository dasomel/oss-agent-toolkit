# OSS Agent Toolkit

**A provider-neutral integration toolkit for OSS knowledge and AI agents.**

OSS Agent Toolkit packages reusable prompts, skills, and a read-only Model Context Protocol (MCP) server. It lets Claude Code, Codex, ChatGPT Projects, AGY (prompt only; client compatibility unverified), and other MCP-compatible clients query the canonical OSS portfolio ontology without binding the project to a model-provider API.

## Architecture

| Layer | Responsibility |
| --- | --- |
| [OpenForge](https://github.com/dasomel/openforge) | Canonical portfolio ontology, project registry, relationships, capabilities, milestones, maintenance, and governance |
| Prompts | Task contract: objective, inputs, constraints, expected output; shared OSS project engineering prompt plus client entry prompts |
| Skills | Procedure: reusable domain knowledge and quality criteria |
| MCP server | Data access: read-only tools/resources over a local OpenForge checkout |
| Maintainer Workbench (prototype) | Local `oss-workbench` CLI for evidence review and ontology proposal approval; prints patches, never writes to OpenForge |

OpenForge remains the single source of truth. This toolkit never silently writes back to OpenForge.

## Project prompts

The project prompt set is designed for the existing `dasomel` OSS portfolio and its different repository archetypes (OpenForge, Narwhal, KubeMetal, Beluga, ldapium, NFS Quota Agent, Kube Ready Box, and others).

- [Shared OSS Project Engineering prompt](prompts/project/oss-project-engineering.md) — issue-first implementation, architecture/compatibility, security, SBOM/license, verification, evidence, and approval boundaries.
- [Claude Code prompt](prompts/clients/claude-project.md) — uses repository `AGENTS.md` / `CLAUDE.md` and Claude Code capabilities without duplicating shared policy.
- [AGY prompt](prompts/clients/agy-project.md) — portable entry prompt; AGY-specific integration remains unverified.
- [GPT / ChatGPT Project prompt](prompts/clients/gpt-project.md) — persistent Project instruction entry point.
- [Integration setup guides](integrations/README.md).

## Design principles

1. Local-first; no implicit network fetches at runtime.
2. Provider-neutral; no Anthropic/OpenAI/Gemini API calls or API keys.
3. Evidence before inference; CI pass is not runtime verification.
4. Explicit provenance and freshness metadata.
5. Allowlist-based data exposure; legacy evidence and raw agent audit are excluded from MCP v1 pending privacy review.
6. Human approval for every canonical ontology change.

## Install and run

Rust 1.100 and Cargo are required; with rustup, `rust-toolchain.toml` selects 1.100.1. The MCP runtime uses the official `rmcp` SDK. Clone both repositories locally:

~~~bash
git clone https://github.com/dasomel/oss-agent-toolkit.git
git clone https://github.com/dasomel/openforge.git
cd oss-agent-toolkit
cargo build --release
export OPENFORGE_REPO_PATH="/absolute/path/to/openforge"
./target/release/oss-agent-toolkit-mcp
~~~

The server uses stdio transport. Keep stdout reserved for MCP protocol messages; diagnostics are written to stderr. The source checkout must contain all five supported portfolio JSON files. Startup exits with code 2 and writes a diagnostic to stderr when `OPENFORGE_REPO_PATH` is missing, inaccessible, or does not satisfy the source contract.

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

See [Claude Code](integrations/claude/README.md), [Codex](integrations/codex/README.md), [AGY](integrations/agy/README.md), and [ChatGPT Projects](integrations/chatgpt/README.md). AGY client compatibility remains unverified; no compatibility claim is made until tested against its documented interface.

## Development and tests

~~~bash
make verify              # fmt check, clippy -D warnings, tests, release build (all --locked)
make supply-chain-check  # cargo-deny advisories and sources; needs cargo-deny and network
~~~

Rust tests use synthetic fixtures and do not require network access, API keys, or a full OpenForge checkout. The MCP runtime is Rust-only; no Python package or interpreter is required.

## Companion CLIs

- `oss-agent-eval` runs the evaluation cases through an installed agent client and scores the replies. See [evaluations](evaluations/README.md).
- `oss-workbench` triages evidence and records proposal decisions locally. See [the Workbench boundary](docs/workbench-mvp.md).

## Roadmap

See [docs/roadmap.md](docs/roadmap.md). Workbench scope is tracked separately and intentionally avoids duplicating the public portfolio dashboard.

## License

Apache-2.0. See [LICENSE](LICENSE).
