# Prompt and Skill Conventions

## Prompt assets

Each prompt is a Markdown file with YAML front matter.

Required metadata:
- `id`: stable kebab-case identifier;
- `name`: human-readable title;
- `description`: one-line purpose;
- `version`: semantic version;
- `inputs`: required and optional inputs;
- `integrations.skills`: skills to load;
- `integrations.mcp`: MCP tools/resources required or recommended;
- `output`: expected format and evidence requirements.

Prompt body sections should normally include:
1. Objective
2. Inputs
3. Context and constraints
4. Procedure
5. Evidence requirements
6. Output format
7. Completion criteria

A prompt must remain useful when MCP is unavailable. It should identify which requested analysis cannot be completed without missing authoritative data.

## Skill assets

Use a directory per skill with a `SKILL.md` entrypoint. Keep the entrypoint concise and put detailed references or templates in adjacent files when needed.

A skill should explain:
- when to use it;
- required inputs;
- procedure;
- quality and safety constraints;
- MCP capabilities it can use;
- expected output;
- failure and uncertainty handling.

## MCP references

Reference MCP capabilities by stable tool or resource identifiers, not natural-language guesses. Validation should detect missing references.

## Portability

Keep the canonical prompt and skill content in Markdown. Add client-specific wrappers or installation instructions under `integrations/<client>/`; avoid maintaining divergent copies of the same instructions.
