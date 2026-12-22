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
- Capability ownership: `id`, `owner`, `consumers`, `scope`. Source policy prohibits duplicating implementation issues for capabilities already owned elsewhere.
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

Every MCP tool/resource result that returns source data carries checkout provenance: local OpenForge commit SHA, current branch, and working-tree state (including untracked files). No remote fetch or canonical-branch assumption is made. If the configured directory is not a Git checkout, provenance says so rather than inventing a revision. Absolute local filesystem paths are not exposed. Public GitHub evidence URLs are accepted only on the exact github.com host and query/fragment components are removed.


## Rust runtime

The MCP runtime is implemented in Rust with the official `rmcp` SDK. It exposes the seven registered tools and six read-only resources over stdio. Source validation, path containment, the 10 MiB file limit, allowlist projection, freshness, and Git checkout provenance are implemented in the Rust library. The runtime has no Python interpreter, provider SDK, API key, or network-fetch requirement. The Python implementation and packaging metadata have been removed.
