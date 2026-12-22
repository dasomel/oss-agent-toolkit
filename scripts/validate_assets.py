#!/usr/bin/env python3
"""Validate prompt/skill references against the local asset and MCP registries."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import yaml
from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[1]


def load_front_matter(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    match = re.match(r"^---\s*\n(.*?)\n---\s*(?:\n|$)", text, re.DOTALL)
    if not match:
        raise ValueError(f"{path}: missing YAML front matter")
    data = yaml.safe_load(match.group(1))
    if not isinstance(data, dict):
        raise ValueError(f"{path}: front matter must be a YAML mapping")
    return data


def main() -> int:
    errors: list[str] = []
    skill_dirs = {
        path.name for path in (ROOT / "skills").glob("*/")
        if (path / "SKILL.md").is_file()
    }

    registry_path = ROOT / "mcp/tool-registry.json"
    registry = json.loads(registry_path.read_text(encoding="utf-8"))
    schema = json.loads((ROOT / "schemas/mcp-tool-registry.schema.json").read_text(encoding="utf-8"))
    errors.extend(
        f"{registry_path}: {'; '.join(error.message for error in Draft202012Validator(schema).iter_errors(registry))}"
        if list(Draft202012Validator(schema).iter_errors(registry)) else ""
        for _ in [0]
    )
    errors = [error for error in errors if error]
    tool_names = {tool["name"] for tool in registry.get("tools", [])}

    prompt_ids: set[str] = set()
    for path in sorted((ROOT / "prompts").rglob("*.md")):
        try:
            meta = load_front_matter(path)
            for key in ("id", "name", "description", "version", "inputs", "integrations", "output"):
                if key not in meta:
                    errors.append(f"{path}: missing metadata field '{key}'")
            prompt_id = meta.get("id")
            if prompt_id in prompt_ids:
                errors.append(f"{path}: duplicate prompt id '{prompt_id}'")
            if prompt_id:
                prompt_ids.add(prompt_id)
            integrations = meta.get("integrations", {})
            for skill in integrations.get("skills", []):
                if skill not in skill_dirs:
                    errors.append(f"{path}: unknown skill '{skill}'")
            for tool in integrations.get("mcp", {}).get("tools", []):
                if tool not in tool_names:
                    errors.append(f"{path}: unknown MCP tool '{tool}'")
        except Exception as exc:  # report all invalid assets in one run
            errors.append(f"{path}: {exc}")

    for path in sorted((ROOT / "skills").glob("*/SKILL.md")):
        try:
            meta = load_front_matter(path)
            for key in ("name", "description"):
                if key not in meta:
                    errors.append(f"{path}: missing metadata field '{key}'")
            if meta.get("name") != path.parent.name:
                errors.append(f"{path}: skill name must match directory '{path.parent.name}'")
        except Exception as exc:
            errors.append(f"{path}: {exc}")

    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Validated {len(prompt_ids)} prompt(s), {len(skill_dirs)} skill(s), and {len(tool_names)} MCP tool contract(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
