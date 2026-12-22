def test_mcp_server_module_imports_when_optional_extra_is_installed():
    from oss_agent_toolkit.server import main

    assert callable(main)
