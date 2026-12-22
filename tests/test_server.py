import asyncio
import os
import sys
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

FIXTURE = Path(__file__).parent / "fixtures" / "openforge"
EXPECTED_TOOLS = {
    "get_portfolio_overview", "list_projects", "get_project",
    "get_project_relationships", "get_capability_ownership",
    "get_project_evidence", "find_capability_gaps",
}
EXPECTED_RESOURCES = {
    "oss://portfolio/overview", "oss://portfolio/projects",
    "oss://ontology/relationships", "oss://capabilities/catalog",
    "oss://portfolio/milestones", "oss://portfolio/maintenance",
}


def test_stdio_mcp_server_handshake_and_discovery():
    async def run_client():
        params = StdioServerParameters(
            command=sys.executable,
            args=["-m", "oss_agent_toolkit.server"],
            env={**os.environ, "OPENFORGE_REPO_PATH": str(FIXTURE)},
        )
        async with stdio_client(params) as (read_stream, write_stream):
            async with ClientSession(read_stream, write_stream) as session:
                await session.initialize()
                tools = await session.list_tools()
                resources = await session.list_resources()
                assert {tool.name for tool in tools.tools} == EXPECTED_TOOLS
                assert {str(resource.uri) for resource in resources.resources} == EXPECTED_RESOURCES
                result = await session.call_tool("get_portfolio_overview", {})
                assert not result.isError

    asyncio.run(run_client())
