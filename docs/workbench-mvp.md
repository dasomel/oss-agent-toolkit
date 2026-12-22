# OSS Maintainer Workbench — MVP Boundary

## Purpose

Provide an internal decision workspace for maintaining and improving an OSS portfolio. It is not another public portfolio dashboard and must not duplicate the project presentation already available through cne.io.kr.

## System ownership

- **OpenForge:** canonical facts, ontology, project registry, evidence references, ownership and governance policy.
- **Public portfolio site:** curated presentation and discovery.
- **OSS Agent Toolkit:** provider-neutral prompts, skills, MCP data access, and evaluation contracts.
- **Maintainer Workbench:** private analysis, evidence review, prioritization, and human approval workflow.

## MVP workflows

1. **Portfolio health review:** show project status, source freshness, missing evidence, and ownership references.
2. **Evidence triage:** compare declared implementation status with CI, test, security, and runtime evidence without collapsing them into a single score.
3. **Capability coverage:** identify missing owners, unresolved consumer references, concentration, and integration opportunities.
4. **Ontology proposal review:** display proposed changes as a diff with supporting evidence, reviewer decision, and a link to the eventual OpenForge PR.
5. **Maintenance planning:** surface review cadence and exit-path review requirements.

## Non-goals

- Public-facing project catalog or dashboard replacement.
- Generic issue/PR tracker.
- Autonomous changes to OpenForge.
- Agent execution or remediation against project infrastructure.
- Model-provider-specific orchestration in the canonical data path.

## Data and security boundary

- Consume only allowlisted MCP resources/tools in the initial phase.
- Treat agent output as untrusted proposals.
- Keep internal notes and reviewer decisions separate from OpenForge canonical records until an approved PR is merged.
- Require authentication and role-based access before any multi-user or remote deployment.
- Audit proposal creation, review, rejection, and promotion.

## MVP acceptance criteria

- Every displayed factual claim links to a canonical source and revision.
- Stale and missing evidence are visually distinct from failing evidence.
- Proposed relationship changes are never displayed as implemented relationships.
- A maintainer can approve/reject a proposal and produce a reviewable OpenForge PR; no direct MCP write endpoint exists.
- Public dashboard functions are not reimplemented without a documented gap.

## Deferred decisions

Storage backend, identity provider, deployment topology, and PR creation mechanism should be decided only after workflow validation. Start with a local single-maintainer prototype if the MVP is pursued.
