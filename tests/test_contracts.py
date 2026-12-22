import json
from pathlib import Path

from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[1]


def test_evidence_schema_accepts_valid_record():
    schema = json.loads((ROOT / "schemas/evidence.schema.json").read_text())
    record = {
        "project_id": "sample-project",
        "evidence_type": "ci",
        "verification_status": "observed",
        "source_revision": "abc123",
        "source_uri": "https://github.com/example/project/actions/runs/1",
        "observed_at": "2026-12-23T00:00:00Z",
        "freshness": "current",
        "claim": "CI workflow passed",
        "details": "Synthetic test fixture"
    }
    Draft202012Validator(schema).validate(record)


def test_mcp_registry_matches_schema():
    schema = json.loads((ROOT / "schemas/mcp-tool-registry.schema.json").read_text())
    registry = json.loads((ROOT / "mcp/tool-registry.json").read_text())
    Draft202012Validator(schema).validate(registry)
    assert registry["status"] == "implementation"
    assert all(item["status"] == "implemented" for item in registry["tools"])
    assert all(item["status"] == "implemented" for item in registry["resources"])


def test_evaluation_cases_have_expected_evidence_rules():
    cases = json.loads((ROOT / "evaluations/portfolio-analysis/cases.json").read_text())
    assert cases["cases"]
    for case in cases["cases"]:
        assert case["id"] and case["prompt"] and case["must_not_claim"]
