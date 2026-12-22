# Agent Client Integration

The repository is the canonical authoring location for shared prompts and skills. Client-specific setup should reference these files rather than maintain independent copies.

## Project prompts

- Shared engineering contract: [prompts/project/oss-project-engineering.md](../prompts/project/oss-project-engineering.md)
- Claude Code: [prompt](../prompts/clients/claude-project.md) · [setup](claude/README.md)
- AGY: [prompt](../prompts/clients/agy-project.md) · [usage](agy/README.md)
- GPT / ChatGPT Projects: [prompt](../prompts/clients/gpt-project.md) · [setup](chatgpt/README.md)
- Codex: [setup](codex/README.md); the shared project prompt can be used as its task contract.

## Recommended local workflow

1. Clone this repository to a stable local path.
2. Open the target OSS project in the selected agent client.
3. Apply the client-specific prompt as a thin entry point.
4. Make the shared engineering prompt and relevant project instructions available.
5. Install or link selected skill directories using the client-specific instructions.
6. Build the Rust MCP server with `cargo build --release`, then configure its binary path and `OPENFORGE_REPO_PATH`.
7. Verify client capabilities and MCP discovery in the actual client before claiming integration support.

## Portability rules

- Keep task instructions in `prompts/`.
- Keep reusable procedures in `skills/<skill-name>/SKILL.md`.
- Keep client-specific configuration examples under `integrations/<client>/`.
- Do not put credentials or machine-specific absolute paths in committed files.
- Do not assume an MCP server is available just because a prompt lists its tool contract.
- Do not fork shared engineering/security/evidence policy by model. Client prompts are adapters, not separate policy sources.

## Client status

Observed on 2026-12-23, macOS arm64. Discovery means the client listed the seven tools and six resources. A model run means the agent called tools and answered from their results.

| Client | Version | Discovery | Model run |
| --- | --- | --- | --- |
| Claude Code | 2.1.355 | Tools confirmed | Confirmed, model claude-sonnet-5-6 |
| Codex | codex-cli 0.179.0 | Confirmed through `codex app-server` | Not run: account usage limit |
| AGY | 1.6.2 | Not tested | Not run: quota exhausted |

Repeat the check with the [evaluation harness](../evaluations/README.md) when a client or the tool contract changes.
