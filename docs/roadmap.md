# Roadmap

## M0 — Foundations (complete)
- [x] Provider-neutral repository structure, Apache-2.0 license, prompts, skill, schemas, CI validation, and client integration guidance.

## M1 — OpenForge contract discovery (complete for MCP v1 scope)
- [x] Inspect canonical portfolio sources and document observed versions, fields, and exposure boundaries.
- [x] Exclude legacy evidence and raw agent audit until dedicated privacy review.

## M2 — Read-only ontology MCP (implemented; validation in CI)
- [x] Local-first source loading, fixed source allowlist, path containment, size limits, deterministic tools/resources.
- [x] Evidence provenance/freshness and explicit interpretation semantics.
- [x] Claude Code/Codex stdio setup guidance.

## M3 — Evaluation and compatibility
- [x] Sanitized contract fixtures and deterministic reader tests.
- [ ] Validate live Claude Code and Codex clients; record exact tested versions.
- [ ] Confirm AGY skill/MCP interface before publishing integration instructions.
- [ ] Add repeatable agent output evaluation harness; requires client-side execution.

## M4 — Maintainer Workbench
- [ ] Define workflows and access controls distinct from the public portfolio dashboard.
- [ ] Prototype evidence review and ontology proposal approval; no silent canonical writes.

## Non-goals for initial releases
- Write-capable MCP tools.
- Model-provider API integration in the server.
- A replacement for OpenForge registry or public portfolio dashboards.
- A generic issue/PR dashboard.
