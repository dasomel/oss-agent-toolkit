# Codex Setup

## Install the skill

Codex supports repository-scoped skills in .agents/skills/ and user-scoped skills in ~/.agents/skills/.

~~~bash
mkdir -p ~/.agents/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis ~/.agents/skills/oss-portfolio-analysis
~~~

## Configure the local MCP server

Build the Rust MCP server:

~~~bash
cd /absolute/path/to/oss-agent-toolkit
cargo build --release
~~~

Add the following to ~/.codex/config.toml (or the project .codex/config.toml if supported by your Codex version):

~~~toml
[mcp_servers.openforge-portfolio]
command = "/absolute/path/to/oss-agent-toolkit/target/release/oss-agent-toolkit-mcp"
args = []
env = { OPENFORGE_REPO_PATH = "/absolute/path/to/openforge" }
~~~

Use absolute paths. Restart Codex and confirm the seven tools and six resources are discoverable. No model-provider API key is required by the local server.

## Prompts

Use prompts/portfolio/analyze-portfolio.md as the task contract and load the oss-portfolio-analysis skill. Keep shared assets client-neutral.

## Compatibility

codex-cli 0.179.0 discovered all seven tools and six resources with this configuration (2026-12-23). A model run has not been verified yet; see [client status](../README.md#client-status). Do not infer AGY compatibility from MCP support alone.
