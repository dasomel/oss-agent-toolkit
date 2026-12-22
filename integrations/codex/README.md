# Codex Setup

## Skills

Codex supports repository-scoped skills in `.agents/skills/<skill-name>/SKILL.md` and user-scoped skills in `~/.agents/skills/<skill-name>/SKILL.md`.

For a local checkout of this repository, link a skill into a target project:

```bash
mkdir -p .agents/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis \
  .agents/skills/oss-portfolio-analysis
```

Or install it for the current user:

```bash
mkdir -p ~/.agents/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis \
  ~/.agents/skills/oss-portfolio-analysis
```

Replace the example path with the actual checkout path. Keep the source of truth in this repository.

## Prompts

Use the prompt Markdown as the task specification and include it as context in the Codex task. Canonical prompts remain client-neutral.

## MCP

The Ontology MCP server is not implemented yet. Once the server entrypoint and configuration contract are stable, this guide will include a tested Codex MCP configuration. Do not configure a guessed command or path.
