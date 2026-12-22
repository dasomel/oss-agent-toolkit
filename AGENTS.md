# Agent Instructions

## Project intent
Build a provider-neutral toolkit that connects versioned prompts, reusable skills, and a read-only MCP interface to authoritative OSS portfolio knowledge.

## Source-of-truth boundaries
- OpenForge owns canonical portfolio ontology, project registry, relationships, capabilities, milestones, and governance records.
- This repository owns prompt/skill conventions, MCP integration contracts, client adapters, and validation of those assets.
- Never copy OpenForge registry data into this repository as a second editable source of truth.
- Generated fixtures must be clearly marked as synthetic or snapshots and include provenance.

## Evidence discipline
Distinguish declared, observed, verified, proposed, unknown/not-run, and stale claims. Do not claim runtime behavior based only on documentation, unit tests, mocks, or CI. Preserve source repository/path, revision, timestamp, evidence type, and result when available.

## Prompt and skill conventions
- Prompts define tasks; skills define repeatable procedures; MCP tools provide data access.
- Keep prompts portable and isolate provider-specific behavior under prompts/clients or integrations.
- Make missing context and uncertainty explicit.
- Never imply AGY compatibility without a verified client test.

## Implementation conventions
- Rust 1.100 (`rust-toolchain.toml` pins 1.100.1) for the MCP server and runtime.
- Use the official Rust MCP SDK (rmcp), serde/serde_json, and explicit source-contract validation.
- Keep the MCP server local-first and read-only.
- No model-provider API dependencies or API keys in the runtime.
- Never add write tools without an approved human-review and audit design.
- Keep stdout reserved for MCP protocol messages; diagnostics go to stderr.
- Tool failures return `isError: true`; output fields are allowlisted and type-checked (docs/openforge-contract.md).
- Add regression tests for source contracts, privacy allowlists, provenance, tools, resources, and prompt/registry consistency.

## Security boundaries
- Resolve the configured OpenForge root and canonicalize every source path before reading.
- Enforce a strict file allowlist, size limit, version/shape checks, and field-level output allowlists.
- Do not expose absolute filesystem paths, private URLs, email addresses, or raw audit data.
- Do not perform remote fetches or modify OpenForge.

## Before submitting changes
Run:
```bash
make verify              # fmt check, clippy -D warnings, tests, release build (all --locked)
make supply-chain-check  # cargo-deny advisories and sources; needs cargo-deny and network
```

The Makefile is the only definition of the gate; CI calls these targets.

Update documentation and Claude/Codex setup instructions when the runtime or public MCP contract changes.
