# ADR 0002: Local Workbench approval workflow

- Status: Accepted
- Date: 2026-12-23

## Context

ADR 0001 keeps OpenForge as the only canonical source. The Workbench MVP needs to show that a maintainer can triage evidence and approve or reject an ontology change without any silent canonical write, before storage, identity, or deployment choices are made.

The public portfolio dashboard presents approved state to anyone. The Workbench is private: it shows unverified and missing evidence, holds proposals that are not facts, and records reviewer decisions.

## Decision

Add `oss-workbench`, a local single-maintainer CLI. No server, UI, network call, or GitHub call.

- D1. The append-only `audit.jsonl` log is also the only record store. State is derived by replaying it under an exclusive file lock. An unterminated final line is an uncommitted write and is discarded; any other malformed line fails closed. Cost: full replay on every command. Escape hatch: a transactional store.
- D2. `export` edits the source text rather than re-serialising it, so unrelated formatting is unchanged. Cost: a small JSON span scanner.
- D3. The `evidence` field follows OpenForge's validator (`templates/scripts/generate-portfolio.py`): `implemented` and `tested` require it, every other status must not carry it, so a status change may add, replace, or remove it. The value is the first `https://github.com/<path>` reference in the proposal, without userinfo, port, query, or fragment. The tool only checks the URL form; it cannot know whether the repository is public, so the reviewer must. Any other `://` reference is refused.
- D6. `impact` is limited to `high`, `medium`, `low` (`ALLOWED_IMPACT` in the same validator). Self edges are refused because every relation in OpenForge `ontology/relations.json` is `irreflexive`. These rules are copied, not read at runtime; escape hatch: read them from the source once the reader exposes them.
- D4. The base of a proposal is an exact copy of `portfolio/relationships.json` plus the checkout commit. Any byte difference makes it stale: approval and export are refused, rejection is still allowed, and it no longer blocks a new proposal. Cost: unrelated edits to that file force a new proposal.
- D5. Lifecycle is `proposed` to `approved` or `rejected`. Decisions are final. Export does not change the state and may be repeated.
- The MVP supports relationship addition and relationship status change only.
- The Workbench never writes into the OpenForge checkout. It prints a patch; the maintainer applies it and opens the pull request. The OpenForge review remains the canonical gate.
- The MCP server gains no write tool or resource.

## Access-control model

| Actor | Public dashboard | Workbench |
| --- | --- | --- |
| Anonymous visitor | Reads approved state | No access |
| Maintainer with local filesystem access | Reads approved state | Review, propose, decide, export |
| Agent through the MCP server | Not applicable | No Workbench write path through MCP |

- Filesystem permissions are the only access control. The state directory is created with mode `0700` and the log with `0600`; permissions of an existing directory are not changed or checked.
- The reviewer name is self-asserted and unauthenticated. It is a note, not proof of identity.
- Anyone who can run the CLI, including an agent with shell access, can approve. Anyone who can write the state directory can rewrite the log; it is append-only by convention of this program, not tamper-evident.
- The state directory must resolve outside the OpenForge root, and the log must be a regular file with no hard links.
- Control and bidirectional formatting characters are refused in all input.

Before any multi-user or remote use, all of these are required: authentication, role-based authorization, enforced separation of author and reviewer, identity taken from the authenticated session, and tamper-evident audit storage.

## Consequences

- The workflow is testable end to end with no service to operate.
- Approval here is a local record only; it does not make anything canonical.
- `export` does not update the source `updated_at`; the maintainer decides that in the pull request.
- An approved proposal that has gone stale must be proposed and decided again.
- Unix only: the containment check and file modes use Unix filesystem metadata.

## Still deferred

- Storage backend.
- Identity provider.
- Deployment topology.
- Automated pull request creation and linking a proposal to its pull request.
