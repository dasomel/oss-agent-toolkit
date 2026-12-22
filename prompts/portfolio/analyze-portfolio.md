---
id: analyze-portfolio
name: OSS Portfolio Analysis
description: Analyze portfolio structure, roles, capabilities, relationships, and evidence-backed priorities.
version: 0.1.0
inputs:
  - name: focus
    required: false
    description: Optional portfolio area or strategic question to focus on.
  - name: as_of
    required: false
    description: Registry revision or date to analyze, if specified.
integrations:
  skills:
    - oss-portfolio-analysis
  mcp:
    tools:
      - get_portfolio_overview
      - list_projects
      - get_project_relationships
      - get_capability_ownership
      - get_project_evidence
      - find_capability_gaps
output:
  format: markdown
  include_evidence: true
  distinguish_proposals: true
---

# Objective

Produce an evidence-based analysis of the OSS portfolio. Explain how projects fit together, where capabilities are concentrated or missing, and which areas deserve maintainer attention.

# Inputs

- Focus: `{{focus}}`
- As-of revision/date: `{{as_of}}`

# Procedure

1. Retrieve the portfolio overview and project registry from the configured ontology source.
2. Identify each project's declared role, lifecycle state, and owned capabilities.
3. Retrieve relationships and explain whether each relationship represents dependency, integration, shared capability, or conceptual association.
4. Compare declared project status with available implementation and verification evidence.
5. Identify stale, missing, conflicting, or weak evidence.
6. Identify capability gaps, overlaps, and maintenance concentration.
7. Recommend a small number of actionable next steps, each tied to evidence and expected impact.

# Evidence requirements

- Cite source repository, path, and revision whenever available.
- Distinguish declared, observed, verified, proposed, and stale information.
- Do not infer runtime readiness from documentation or unit tests alone.
- Do not treat conceptual relationships as mandatory runtime dependencies.
- If MCP data is unavailable, state which conclusions cannot be supported.

# Output

1. Executive summary
2. Portfolio structure and project roles
3. Capability distribution and gaps
4. Relationship and dependency observations
5. Evidence quality and freshness
6. Risks and inconsistencies
7. Prioritized maintainer actions

For every recommendation include rationale, supporting evidence, uncertainty, and a suggested validation step.

# Completion criteria

The report must distinguish facts from interpretation and proposals. No ontology mutation is performed by this prompt.
