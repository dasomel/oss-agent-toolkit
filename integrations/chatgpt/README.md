# ChatGPT Project Prompt

## Configure a ChatGPT Project

1. Create or open a ChatGPT Project for the target OSS repository or portfolio.
2. Copy the contents of [gpt-project.md](../../prompts/clients/gpt-project.md) into the Project instructions.
3. Add [oss-project-engineering.md](../../prompts/project/oss-project-engineering.md) and the target repository's relevant guidance as Project files when useful.
4. Connect GitHub or other tools only when needed, and verify that the required repository and actions are actually available.
5. Keep canonical OpenForge changes behind maintainer-reviewed pull requests.

## Operating notes

- Project instructions are the persistent entry point; the shared prompt contains the detailed workflow.
- Do not assume ChatGPT has local filesystem, shell, GitHub write, or OpenForge MCP access unless those capabilities are connected and confirmed.
- A generated patch or proposed command is not evidence that it was applied or executed.
- No model-provider API key is required by the local OSS Agent Toolkit MCP server.
