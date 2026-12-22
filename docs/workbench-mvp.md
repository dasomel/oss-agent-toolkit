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

## Local prototype

`oss-workbench` is a single-maintainer CLI. It has no server, UI, network, or GitHub access, and never writes into OpenForge. See [ADR 0002](decisions/0002-workbench-approval-workflow.md) (Accepted).

```bash
export OPENFORGE_REPO_PATH=../openforge
export OSS_WORKBENCH_STATE_DIR="$HOME/.local/state/oss-workbench"   # must be outside OpenForge
cargo run --bin oss-workbench -- review --project narwhal
cargo run --bin oss-workbench -- propose --file proposal.json
cargo run --bin oss-workbench -- list
cargo run --bin oss-workbench -- show p-1
cargo run --bin oss-workbench -- decide p-1 --approve --reviewer NAME --reason TEXT
cargo run --bin oss-workbench -- export p-1 > p-1.patch
git -C "$OPENFORGE_REPO_PATH" apply --check "$PWD/p-1.patch"
```

A proposal file for a new relationship (`kind` is `add` or `status`):

```json
{
  "kind": "add",
  "source": "kairos",
  "target": "narwhal",
  "type": "consumes",
  "status": "proposed",
  "impact": "low",
  "scope": "example only",
  "rationale": "why the change is correct",
  "evidence": ["https://github.com/OWNER/REPO/pull/1"]
}
```

A `status` change omits `impact` and `scope`. `impact` is `high`, `medium`, or `low`; a project cannot relate to itself. `implemented` and `tested` require an `https://github.com/` evidence URL, and other statuses drop the `evidence` field. The URL form is checked, not whether the repository is public. Both kinds require a rationale and at least one evidence reference. Unknown projects, types or statuses outside the source vocabulary, and duplicates are refused.

| Workflow | Public portfolio dashboard | Workbench |
| --- | --- | --- |
| Present approved state | Yes | No |
| Triage missing and unverified evidence | No | `review` |
| Propose, approve, or reject a change | No | `propose`, `decide` |
| Produce a canonical change | No | `export` prints a patch for a human-opened pull request |

`review` reports CI, tests, security, runtime, freshness, and missing dimensions separately per project, with the source file and commit; there is no score. `unknown` means no record, not failure.

Access control is filesystem permissions only, and the reviewer name is self-asserted. Before multi-user use it needs authentication, roles, and author/reviewer separation.

Not yet covered: capability coverage, maintenance planning, ownership references in `review`, per-claim revision links beyond the source commit and recorded evidence URLs, and the link to the resulting OpenForge pull request.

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
