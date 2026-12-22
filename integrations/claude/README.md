# Claude Code Setup

## Install the skill

Claude Code supports skills in .claude/skills/ and user-level ~/.claude/skills/.

~~~bash
mkdir -p ~/.claude/skills
ln -s /absolute/path/to/oss-agent-toolkit/skills/oss-portfolio-analysis ~/.claude/skills/oss-portfolio-analysis
~~~

## Configure the local MCP server

Build the Rust MCP server:

~~~bash
cd /absolute/path/to/oss-agent-toolkit
cargo build --release
~~~

Add the following to the project's .mcp.json (or use the equivalent user-level Claude Code MCP configuration):

~~~json
{
  "mcpServers": {
    "openforge-portfolio": {
      "command": "/absolute/path/to/oss-agent-toolkit/target/release/oss-agent-toolkit-mcp",
      "args": [],
      "env": {
        "OPENFORGE_REPO_PATH": "/absolute/path/to/openforge"
      }
    }
  }
}
~~~

Replace both paths with absolute local paths. Restart/reload Claude Code and confirm the openforge-portfolio server exposes the seven tools and six resources listed in the root README. This configuration uses local files only; no provider API key is required by the server.

## Prompts

Use prompts/portfolio/analyze-portfolio.md as the task contract and load the oss-portfolio-analysis skill. Keep shared assets client-neutral.

## Compatibility

Claude Code 2.1.355 connected to the server and called its tools on 2026-12-23; see [client status](../README.md#client-status).
