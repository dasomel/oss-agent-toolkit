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
- [x] Validate a live Claude Code client: 2.1.355 (see [client status](../integrations/README.md#client-status)).
- [ ] Validate a live Codex client. Tool and resource discovery is confirmed on 0.179.0; a model run is still pending.
- [ ] Confirm the AGY interface. The MCP registration format is confirmed on 1.6.2; tool calls and skill loading are not.
- [x] Add a repeatable agent output evaluation harness ([evaluations](../evaluations/README.md)).
- [ ] Run the evaluation cases on Codex and AGY, and complete the human-review rubric.

## M4 — Maintainer Workbench
- [x] Define workflows and access controls distinct from the public portfolio dashboard ([ADR 0002](decisions/0002-workbench-approval-workflow.md), accepted).
- [x] Prototype evidence review and ontology proposal approval as a local CLI; no silent canonical writes.
- [ ] Validate the workflow in real maintainer use before choosing storage, identity, or deployment.

## Non-goals for initial releases
- Write-capable MCP tools.
- Model-provider API integration in the server.
- A replacement for OpenForge registry or public portfolio dashboards.
- A generic issue/PR dashboard.
