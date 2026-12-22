import json
import shutil
from pathlib import Path

import pytest

from oss_agent_toolkit.ontology import OpenForgeOntology, OntologyError

FIXTURE = Path(__file__).parent / "fixtures" / "openforge"


def copy_fixture(tmp_path):
    root = tmp_path / "openforge"
    shutil.copytree(FIXTURE, root)
    return root


def test_reads_actual_contract_and_summarizes(tmp_path):
    source = OpenForgeOntology(copy_fixture(tmp_path))
    overview = source.overview()
    assert overview["counts"] == {"projects": 2, "relationships": 1, "milestones": 1, "capabilities": 1, "maintenance_records": 1}


def test_project_allowlist_omits_unapproved_fields(tmp_path):
    source = OpenForgeOntology(copy_fixture(tmp_path))
    project = source.get_project("sample-platform")
    assert project["status"]["evidence"]["ci"] == "pass"
    assert "proposed_relationships" not in project["status"]
    assert source.get_project("unknown") is None


def test_filters_projects(tmp_path):
    source = OpenForgeOntology(copy_fixture(tmp_path))
    assert [p["id"] for p in source.list_projects(status="active")] == ["sample-platform"]
    assert [p["id"] for p in source.list_projects(category="tools")] == ["sample-consumer"]


def test_relationship_filter_and_capability_gap_logic(tmp_path):
    source = OpenForgeOntology(copy_fixture(tmp_path))
    assert len(source.project_relationships("sample-platform")["relationships"]) == 1
    assert source.capability_gaps()["gaps"] == []


def test_unresolved_capability_owner_is_reported(tmp_path):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/capability-ownership.json"
    data = json.loads(path.read_text())
    data["capabilities"][0]["owner"] = "missing-project"
    path.write_text(json.dumps(data))
    assert OpenForgeOntology(root).capability_gaps()["gaps"][0]["owner_valid"] is False


def test_missing_source_fails_closed(tmp_path):
    root = copy_fixture(tmp_path)
    (root / "portfolio/milestones.json").unlink()
    with pytest.raises(OntologyError, match="missing"):
        OpenForgeOntology(root).milestones()


def test_malformed_json_fails_closed(tmp_path):
    root = copy_fixture(tmp_path)
    (root / "portfolio/projects.json").write_text("{broken")
    with pytest.raises(OntologyError, match="valid JSON"):
        OpenForgeOntology(root).overview()


def test_path_escape_is_rejected(tmp_path):
    root = copy_fixture(tmp_path)
    outside = tmp_path / "outside.json"
    outside.write_text("{}")
    (root / "portfolio/projects.json").unlink()
    (root / "portfolio/projects.json").symlink_to(outside)
    with pytest.raises(OntologyError, match="escapes"):
        OpenForgeOntology(root).list_projects()


def test_sensitive_fields_and_non_public_urls_are_not_exposed(tmp_path):
    root = copy_fixture(tmp_path)
    relationships = root / "portfolio/relationships.json"
    data = json.loads(relationships.read_text())
    data["relationships"][0]["evidence"] = "https://internal.example/private"
    relationships.write_text(json.dumps(data))
    source = OpenForgeOntology(root)
    edge = source.project_relationships()["relationships"][0]
    assert "evidence" not in edge
    maintenance = source.maintenance()["projects"][0]
    assert "maintenance_owner" not in maintenance
