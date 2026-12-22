# OpenForge Portfolio Contract (Observed)

This document records the source contract inspected in `dasomel/openforge` on 2026-12-23. OpenForge remains the sole canonical source of truth. The toolkit reads only a fixed allowlist of files and fields.

## Source inventory

| Source | Version | Shape | Use |
| --- | --- | --- | --- |
| `portfolio/projects.json` | `openforge-portfolio/v1` | `portfolio` summary + 13 `projects` | Project registry, lifecycle, adoption, status, verification |
| `portfolio/relationships.json` | `openforge-relationships/v1` | type/status vocabularies, 23 relationships, standards | Directed project relationships |
| `portfolio/milestones.json` | `openforge-milestones/v1` | 3 milestones + allowed statuses | Portfolio milestone view |
| `portfolio/maintenance.json` | `openforge-maintenance/v1` | cadence, allowed vocabularies, 13 project records | Maintenance posture |
| `portfolio/capability-ownership.json` | `openforge-capability-ownership/v1` | policy + 10 capabilities | Single owner and consumer mapping |
| `portfolio/agent-audit.json` | `openforge-agent-audit/v1` | priority repositories + repository audit records | Not exposed in initial MCP due broad operational detail |
| `portfolio/legacy-evidence-catalog.json` | `openforge-legacy-evidence-catalog/v1` | 204 evidence entries + pending repositories | Not exposed: entries include `secret-check-required` and `exclude` privacy classifications |

## Observed field contracts

- Project: `id`, `repository`, `name`, `category`, `archetype`, `development_status`, `adoption_percent`, `role`, `domains`; optional `status`.
- Project status: `revision`, `updated_at`, `milestone`, `progress_percent`, `capabilities`, `evidence`; some records also contain proposed relationships, which are not exposed.
- Capability status: dynamic capability keys containing `status`, optional `standard`, and `verification` map. Verification values include `pass`, `fail`, `partial`, `not-run`, and `not-applicable`.
- Project evidence: source records include CI, commit, optional workflow URL, and sometimes issue/PR/security/runtime fields. A recorded CI pass is not interpreted as runtime verification.
- Relationship: `source`, `target`, `type`, `impact`, `scope`, `status`, optional `evidence`.
- Milestone: `id`, `name`, `status`, optionally `metric`, `current`, `target`, `unit`, or `projects` (project id to status string).
- Capability ownership: `id`, `owner`, `consumers`, `scope`; policy: `single_source_of_truth`, `duplicate_issue_rule`, `allowed_relationships`. Source policy prohibits duplicating implementation issues for capabilities already owned elsewhere.
- Maintenance: `project`, `maintenance_status`, `strategic_role`, `blast_radius`, `exit_path_status`, `review_cadence`; owner identity is intentionally omitted from MCP responses.

## Exposure classification

| Data | Classification | MCP policy |
| --- | --- | --- |
| Project identity/category/role/domains | Public portfolio metadata | Allowlist |
| Commit SHA and public GitHub Actions URL | Public provenance | Allowlist |
| CI/security/runtime verification values | Evidence claims from source | Expose with interpretation caveat |
| Proposed relationships | Proposal, not canonical edge | Omit from canonical relationship API |
| Maintenance owner identity | Maintainer metadata | Omit |
| Agent audit details | Operational detail | Defer pending field-level review |
| Legacy evidence entries | Mixed/privacy-review-required | Do not expose in v1 |
| Secrets, tokens, private URLs, customer data | Prohibited | Never expose |

## Exposed fields

These are the only source fields in MCP responses. A value whose JSON type differs from the one listed is omitted. `null` is omitted except where noted. Required identifiers and names of the wrong type fail the whole load instead.

| Output | Fields |
| --- | --- |
| Overview `portfolio` | numbers: `standard_metrics`, `standard_maturity_percent`, `adoption_percent`, `adoption_target_percent`, `adr_count`, `project_count`, `active_count` |
| Project | strings: `id`, `repository`, `name`, `category`, `archetype`, `development_status`, `role`; `domains` (string array); `adoption_percent` (number or `null`) |
| Project `status` | strings: `revision`, `updated_at`, `milestone`; `progress_percent` (number) |
| `status.capabilities.<id>` | strings: `status`, `standard`; `verification.<check>`: `pass`, `fail`, `partial`, `not-run`, `not-applicable` |
| `status.evidence` | `ci`, `security`, `runtime` (the outcomes above or `unknown`); `commit` (7-64 hex); `issue`, `pull_request` (positive integer, numeric string such as `#12`, or github.com URL); `workflow` (github.com URL) |
| Relationship | strings: `source`, `target`, `type`, `impact`, `scope`, `status`; `evidence` (github.com URL only) |
| Relationship envelope | `relationship_types`, `relationship_statuses` (string arrays) |
| Milestone | strings: `id`, `name`, `status`, `metric`, `unit`; numbers: `current`, `target`; `projects` (project id to string) |
| Milestone envelope | `allowed_statuses` (string array) |
| Maintenance record | strings: `project`, `maintenance_status`, `strategic_role`, `blast_radius`, `exit_path_status`, `review_cadence` |
| Maintenance envelope | `review_cadence_default` (string) |
| Capability | strings: `id`, `owner`, `scope`; `consumers` (string array) |
| Capability `policy` | `single_source_of_truth` (boolean), `single_owner` (boolean or string), `ownership_policy`, `duplicate_issue_rule` (strings), `allowed_relationships` (string array) |

Each source's `version` and `updated_at` appear in its `source` metadata. `project_evidence` additionally reports `capability_verification` entries, where an unrecorded `implementation_status` or `standard` is `null`.

Intentionally not exposed: `status.proposed_relationships`, `maintenance_owner`, the relationships `standards` list, and the maintenance `allowed` vocabularies.

## Input handling

A leading `~/` in `OPENFORGE_REPO_PATH` is expanded. Empty-string `status`, `category`, `role`, and `project_id` filters mean no filter. Source dates must be exactly `YYYY-MM-DD`.

## Errors

A tool failure returns `isError: true` with a JSON body: `{"error": "project_not_found", "project_id", "source"}` for an unknown project (including `get_project_relationships`), or `{"error": "ontology_error", "message"}` for configuration and source contract failures. Resource read failures are JSON-RPC errors.

## Freshness and evidence semantics

- Each source's `updated_at` is reported with its age; default stale threshold is 180 days in the Rust reader.
- `ci=pass` means the canonical record reports CI pass; it does not imply runtime success.
- `runtime=pass` is the only source value treated as runtime verification.
- `not-run` remains unverified; absent evidence is unknown, not failed.
- Capability ownership data contains no per-capability verification record. Gap detection therefore checks unresolved owner/consumer references only and explicitly does not claim evidence sufficiency.
- Source revisions are retained when present. The toolkit does not infer a current remote revision or silently refresh the source.

## Source-to-MCP mapping

| MCP interface | Source |
| --- | --- |
| `get_portfolio_overview` / `oss://portfolio/overview` | projects, relationships, milestones, maintenance, capabilities |
| `list_projects`, `get_project` / `oss://portfolio/projects` | projects |
| `get_project_relationships` / `oss://ontology/relationships` | relationships |
| `get_capability_ownership` / `oss://capabilities/catalog` | capability-ownership |
| `get_project_evidence` | projects.status.evidence and status.capabilities.*.verification |
| `find_capability_gaps` | capability-ownership + projects identifiers |
| `oss://portfolio/milestones` | milestones |
| `oss://portfolio/maintenance` | maintenance |

The toolkit does not serve the raw legacy evidence catalog or agent audit data in this release.

## Enforced source validation and checkout provenance

At load time, the reader checks each file against its exact supported v1 identifier:

- openforge-portfolio/v1
- openforge-relationships/v1
- openforge-milestones/v1
- openforge-maintenance/v1
- openforge-capability-ownership/v1

It validates required top-level arrays/objects, required record fields, non-null project category, identifier shape, and ISO calendar dates. Unsupported versions or malformed required structures fail closed with OntologyError; they are not converted into empty collections. This is an explicit runtime validator for the currently supported contract, not a claim that all optional fields are exhaustively represented by JSON Schema.

Every MCP tool/resource result that returns source data carries checkout provenance: local OpenForge commit SHA, current branch, and working-tree state (including untracked files).

Provenance runs `git` against a temporary git directory that contains the toolkit's own config and symlinks to the checkout's objects and refs, so the checkout's `.git/config` is not read. Inherited `GIT_*` variables are removed, lazy fetch, remote protocols, and terminal prompts are disabled, and only the configured directory's own `.git` is used (no parent search). Tested: checkout-configured fsmonitor, clean filter (including a non-UTF-8 driver name), and partial-clone `ext::` remote programs are not launched. That is what is tested, not a proof that no other path exists.

All git calls of one request share a 3-second deadline; on expiry the unfinished values are `unknown`/`null` and source data is still returned.

Limits:
- The user's global and system git config still apply, so a checkout's `.gitattributes` can select a filter the user defined there (for example Git LFS), which then runs on checkout content.
- Repository settings are not applied (`core.autocrlf`, `core.filemode`, `core.excludesFile`, content filters, and so on), so `working_tree` can differ from `git status` in that checkout.
- SHA-256 and reftable repositories report `unavailable`; split-index repositories report `working_tree: unknown`. These are not tested.
- Uncommitted changes inside submodules are not reported.

Source files are read through a handle that is checked for type and size, and each path component is opened without following symlinks after containment is resolved. Not covered: replacement of the root's parent directories, and hard links or mounts that expose outside content inside the root.


## Rust runtime

The MCP runtime is implemented in Rust (1.100) with the official `rmcp` SDK. It exposes the seven registered tools and six read-only resources over stdio. Source validation, path containment, the 10 MiB file limit, allowlist projection, freshness, and Git checkout provenance are implemented in the Rust library. The runtime has no Python interpreter, provider SDK, API key, or network-fetch requirement. The Python implementation and packaging metadata have been removed.
