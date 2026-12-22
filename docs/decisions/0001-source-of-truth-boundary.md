# ADR 0001: OpenForge Owns Canonical Portfolio Knowledge

- Status: Accepted
- Date: 2026-12-23

## Context

The OSS portfolio already has a canonical ontology and registry in OpenForge, along with a public presentation layer. OSS Agent Toolkit needs to make that knowledge usable by different AI clients without creating a competing data store.

## Decision

OpenForge remains the sole canonical source for project registry, ontology, relationships, capabilities, milestones, and governance data.

OSS Agent Toolkit owns:
- prompts and task contracts;
- reusable agent skills;
- MCP server implementation and public query contracts;
- client integration examples;
- validation and evaluation of agent assets.

The MCP server initially exposes read-only views over OpenForge data. AI-derived changes remain proposals until reviewed and merged through OpenForge.

## Consequences

- No independently editable copy of the portfolio registry is maintained here.
- MCP responses carry source revision and provenance where available.
- Workbench and public website consume canonical or derived outputs rather than defining new ontology truth.
- Client-specific instructions are adapters around shared prompt and skill assets.
