---
name: oss-portfolio-analysis
description: Analyze an OSS portfolio using OpenForge canonical ontology, relationships, capability ownership, and traceable implementation evidence.
---

# OSS Portfolio Analysis

## When to use

Use for questions spanning multiple repositories or projects. For a single-repository code review, use a repository-specific review procedure.

## Required context

- OpenForge source versions and freshness metadata.
- Project records and canonical relationship records.
- Capability ownership and consumer mappings.
- Project evidence and verification results.
- Analysis focus or decision to support.

When the OpenForge Portfolio MCP is configured, start with get_portfolio_overview. Use list_projects, get_project, get_project_relationships, get_capability_ownership, get_project_evidence, and find_capability_gaps as needed. If a tool is unavailable, state that limitation rather than inventing data.

## Procedure

1. Establish the snapshot: record source versions, updated_at, freshness, and project scope.
2. Map project roles and lifecycle states from the canonical registry.
3. Map relationships using the source vocabulary. Do not reinterpret conceptual associations as runtime dependencies.
4. Map capabilities, owners, and consumers. Respect OpenForge's single-owner policy; recommend integration/adapter work rather than duplicate implementation ownership.
5. Assess evidence by type and verification state. A CI pass does not establish runtime readiness.
6. Identify missing, stale, conflicting, or weak evidence. Missing evidence is unknown, not failed.
7. Prioritize actions by portfolio impact, risk reduction, maintenance cost, and evidence strength.
8. Separate facts, interpretations, and proposals in the report.

## Evidence semantics

| State | Meaning |
| --- | --- |
| declared | Present in canonical registry or documentation |
| observed | Recorded in source, configuration, or CI evidence |
| verified | Supported by a defined successful test or runtime check |
| proposed | Agent inference awaiting maintainer review |
| stale | Older than the source freshness policy |

Do not upgrade evidence status based on wording alone. Preserve explicit source values such as pass, fail, partial, not-run, and not-applicable.

## Output structure

- Scope and snapshot
- Portfolio map and project roles
- Relationships and capability ownership
- Evidence assessment and freshness
- Risks, gaps, and inconsistencies
- Prioritized maintainer actions
- Open questions and validation steps

Attach source references to factual claims when available. State confidence and limitations without inventing numeric confidence scores.

## Safety and approval

This skill is read-only. It may recommend an ontology change but must not directly mutate canonical records, open an automatic write operation, or merge a change. Canonical updates require a maintainer-reviewed proposal and an OpenForge pull request.
