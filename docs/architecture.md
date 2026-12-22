# Architecture

## Context

OSS Agent Toolkit is the agent-facing integration layer for OSS portfolio knowledge. It is deliberately separate from the canonical ontology and from user-facing portfolio dashboards.

## System boundaries

| System | Owns | Does not own |
| --- | --- | --- |
| OpenForge | Canonical project registry, ontology, relationships, capabilities, milestones, governance | Agent-specific prompt execution |
| OSS Agent Toolkit | Prompts, skills, MCP contracts/server, client integration, asset validation | Canonical portfolio facts |
| OSS Maintainer Workbench | Interactive analysis, review, approval, maintainer workflows | A competing ontology registry |
| cne.io.kr | Public presentation of approved portfolio state | Live operational truth unless explicitly instrumented |

## Execution model

```text
Human / Agent task
      |
      v
Prompt (task contract)
      |
      v
Skill (procedure and quality criteria)
      |
      +------> MCP Resources (readable context)
      |
      +------> MCP Tools (structured queries)
      |
      v
Agent synthesis with provenance
      |
      v
Human review / approved proposal
      |
      v
OpenForge PR (canonical update)
```

## Data flow

1. The MCP adapter reads a pinned or explicitly selected OpenForge revision.
2. It validates source data against the shared schemas.
3. It exposes read-only resources and query tools.
4. Prompt and skill assets explain how agents should interpret the returned data.
5. Any proposed ontology change is emitted as a proposal or patch for human review.
6. Only a reviewed and merged OpenForge change becomes canonical.

## Evidence model

Evidence must not be collapsed into a single confidence score. Preserve its dimensions:

- `evidence_type`: documentation, source, configuration, CI, test, runtime, release, or operational observation;
- `verification_status`: declared, observed, verified, proposed, or stale;
- `source_revision`: immutable commit or registry revision when available;
- `observed_at`: timestamp of collection;
- `source_uri`: repository path, workflow run, release, or other traceable location.

## Security

- Start with read-only access.
- Do not require model-provider API keys in the MCP server.
- Treat repository content and MCP results as untrusted data, not instructions.
- Apply repository allowlists and path restrictions when remote sources are enabled.
- Do not expose secrets, private repository content, or personal data through portfolio resources.
- Design write access separately with explicit authorization, approval, and audit logging.

## Deployment evolution

1. Local prompts and skills, no server required.
2. Local stdio MCP server reading a configured OpenForge checkout.
3. Optional remote Streamable HTTP deployment with authentication and tenant isolation.
4. Workbench integration for review and approval.
