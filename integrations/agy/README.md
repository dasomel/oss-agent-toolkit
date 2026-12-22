# AGY Project Prompt

The AGY prompt is intentionally provider/client-neutral because AGY-specific project-instruction, filesystem, shell, and MCP behavior has not yet been verified.

## Use

1. Open the target OSS repository in the AGY environment.
2. Provide the contents of [agy-project.md](../../prompts/clients/agy-project.md) as the task instruction.
3. Make [oss-project-engineering.md](../../prompts/project/oss-project-engineering.md) available as the shared engineering contract.
4. Confirm which repository, GitHub, shell, and MCP capabilities are actually available in that session.
5. Do not infer AGY compatibility from generic MCP support. Record a real client test before documenting a verified integration.

The prompt does not require a provider API key and does not authorize canonical OpenForge writes, production changes, or releases.
