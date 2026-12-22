---
name: oss-portfolio-analysis
description: Analyze an OSS portfolio using canonical ontology, project relationships, capability ownership, and traceable implementation evidence. Use when an agent needs to assess portfolio direction, project roles, capability gaps, or maintainer priorities.
---

# OSS Portfolio Analysis

## When to use

Use this skill for portfolio-level questions spanning multiple repositories or projects. For a single repository code review, use a repository-specific review procedure instead.

## Required context

- Portfolio registry and ontology revision.
- Project records and relationship records.
- Capability ownership records.
- Evidence records, when available.
- Analysis focus or decision to support.

Use the OSS Ontology MCP when configured. Do not fabricate missing registry records.

## Procedure

1. **Establish the snapshot.** Record source revision, retrieval time, and the scope of projects included.
2. **Map project roles.** Summarize each project's declared purpose and lifecycle state.
3. **Map relationships.** Classify links using the source vocabulary. Do not reinterpret a conceptual association as a runtime dependency.
4. **Map capabilities.** Identify owners, shared capabilities, concentration, and unowned capabilities.
5. **Assess evidence.** Separate documentation, source/configuration, CI/test, runtime, and release evidence.
6. **Find inconsistencies.** Compare declared status with observed evidence and note stale or missing proof.
7. **Prioritize.** Rank actions by portfolio impact, risk reduction, maintenance cost, and evidence strength.
8. **Report uncertainty.** Mark inferred conclusions and proposed ontology changes explicitly.

## Evidence vocabulary

| Status | Meaning |
| --- | --- |
| declared | Present in canonical registry or project documentation |
| observed | Found in source, configuration, or CI |
| verified | Supported by a defined successful test or runtime check |
| proposed | Agent inference awaiting maintainer review |
| stale | Evidence is older than its freshness policy or source revision |

Do not upgrade evidence status based on wording alone.

## Output structure

- Scope and snapshot
- Portfolio map
- Project roles and relationships
- Capability ownership and gaps
- Evidence assessment
- Risks and inconsistencies
- Prioritized actions
- Open questions

Each factual claim should carry a source reference when one is available.

## Safety and approval

This skill is read-only. It may recommend an ontology change but must not directly mutate canonical records or merge a change. Changes require a maintainer-reviewed proposal and an OpenForge pull request.
