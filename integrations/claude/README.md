# Claude Code Setup

## Skills

Claude Code discovers project skills under `.claude/skills/<skill-name>/SKILL.md` and user-level skills under `~/.claude/skills/<skill-name>/SKILL.md`.

For a local checkout of this repository, link a skill into a project:

```bash
mkdir -p .claude/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis \
  .claude/skills/oss-portfolio-analysis
```

Or install it for the current user:

```bash
mkdir -p ~/.claude/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis \
  ~/.claude/skills/oss-portfolio-analysis
```

Replace the example path with the actual checkout path. Keep the source of truth in this repository.

## Prompts

Use the prompt Markdown as the task specification. You can open it in the editor and provide it to Claude Code as context. Prompt files are intentionally client-neutral; do not add Claude-only syntax to the canonical prompt unless it is clearly marked.

## MCP

The Ontology MCP server is not implemented yet. When available, its Claude Code configuration will be documented here. Do not add a placeholder command to your active MCP configuration.
