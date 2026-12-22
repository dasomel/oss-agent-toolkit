# Agent Client Integration

The repository is the canonical authoring location for shared prompts and skills. Client-specific setup should reference these files rather than maintain independent copies.

## Recommended local workflow

1. Clone this repository to a stable local path.
2. Open the repository or target OSS project in your agent client.
3. Reference prompt files directly from the repository.
4. Install or link selected skill directories using the client-specific instructions.
5. Configure the Ontology MCP server only after its local implementation is available.

## Portability rules

- Keep task instructions in `prompts/`.
- Keep reusable procedures in `skills/<skill-name>/SKILL.md`.
- Keep client-specific configuration examples under `integrations/<client>/`.
- Do not put credentials or machine-specific absolute paths in committed files.
- Do not assume an MCP server is available just because a prompt lists its tool contract.

See [Claude Code](claude/README.md) and [Codex](codex/README.md).
