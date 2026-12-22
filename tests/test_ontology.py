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
    assert project["project"]["status"]["evidence"]["ci"] == "pass"
    assert "proposed_relationships" not in project["project"]["status"]
    assert project["source"]["checkout"]["revision_status"] == "not-a-git-checkout"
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


def test_source_version_mismatch_fails_closed(tmp_path):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/projects.json"
    data = json.loads(path.read_text())
    data["version"] = "openforge-portfolio/v9"
    path.write_text(json.dumps(data))
    with pytest.raises(OntologyError, match="version must be"):
        OpenForgeOntology(root).list_projects()


@pytest.mark.parametrize("field,value", [
    ("projects", None),
    ("projects", {}),
    ("updated_at", 20991231),
    ("updated_at", "not-a-date"),
])
def test_invalid_required_structure_and_date_fail_closed(tmp_path, field, value):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/projects.json"
    data = json.loads(path.read_text())
    data[field] = value
    path.write_text(json.dumps(data))
    with pytest.raises(OntologyError):
        OpenForgeOntology(root).overview()


def test_null_category_fails_as_ontology_error(tmp_path):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/projects.json"
    data = json.loads(path.read_text())
    data["projects"][0]["category"] = None
    path.write_text(json.dumps(data))
    with pytest.raises(OntologyError, match="category"):
        OpenForgeOntology(root).list_projects()


def test_capability_and_milestone_outputs_are_allowlisted(tmp_path):
    root = copy_fixture(tmp_path)
    cap_path = root / "portfolio/capability-ownership.json"
    caps = json.loads(cap_path.read_text())
    caps["policy"]["owner_email"] = "private@example.invalid"
    caps["policy"]["internal_url"] = "https://internal.example.invalid"
    caps["capabilities"][0]["owner_email"] = "private@example.invalid"
    cap_path.write_text(json.dumps(caps))
    milestone_path = root / "portfolio/milestones.json"
    milestones = json.loads(milestone_path.read_text())
    milestones["internal_notes"] = "do not expose"
    milestones["milestones"][0]["private_url"] = "https://internal.example.invalid"
    milestone_path.write_text(json.dumps(milestones))
    source = OpenForgeOntology(root)
    exposed = json.dumps({"capabilities": source.capability_ownership(), "milestones": source.milestones()})
    assert "private@example.invalid" not in exposed
    assert "internal.example.invalid" not in exposed
    assert "do not expose" not in exposed


def test_future_dates_are_not_current(tmp_path):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/projects.json"
    data = json.loads(path.read_text())
    data["updated_at"] = "2099-01-01"
    path.write_text(json.dumps(data))
    freshness = OpenForgeOntology(root).overview()["sources"]["projects"]["freshness"]
    assert freshness["status"] == "future-dated"
    assert freshness["age_days"] < 0


def test_source_provenance_identifies_checkout_without_absolute_path(tmp_path):
    import subprocess
    root = copy_fixture(tmp_path)
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.email", "test@example.invalid"], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.name", "Fixture"], check=True)
    subprocess.run(["git", "-C", str(root), "add", "."], check=True)
    subprocess.run(["git", "-C", str(root), "commit", "-qm", "fixture"], check=True)
    provenance = OpenForgeOntology(root).source_provenance()
    assert provenance["commit"]
    assert provenance["branch"]
    assert provenance["working_tree"] == "clean"
    assert "checkout_path" not in provenance


def test_nested_project_fields_and_evidence_urls_are_filtered(tmp_path):
    root = copy_fixture(tmp_path)
    path = root / "portfolio/projects.json"
    data = json.loads(path.read_text())
    status = data["projects"][0]["status"]
    status["owner_email"] = "private@example.invalid"
    status["capabilities"]["sample-api"]["verification"]["private_url"] = "https://internal.example.invalid"
    status["evidence"]["issue"] = "https://internal.example.invalid/issue/1"
    status["evidence"]["pull_request"] = "https://github.com/example/sample-platform/pull/2"
    path.write_text(json.dumps(data))
    source = OpenForgeOntology(root)
    exposed = json.dumps(source.get_project("sample-platform"))
    assert "private@example.invalid" not in exposed
    assert "internal.example.invalid" not in exposed
    assert "private_url" not in exposed
    assert "https://github.com/example/sample-platform/pull/2" in exposed


def test_source_metadata_tracks_dirty_checkout(tmp_path):
    import subprocess
    root = copy_fixture(tmp_path)
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.email", "test@example.invalid"], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.name", "Fixture"], check=True)
    subprocess.run(["git", "-C", str(root), "add", "."], check=True)
    subprocess.run(["git", "-C", str(root), "commit", "-qm", "fixture"], check=True)
    (root / "untracked.txt").write_text("local change")
    provenance = OpenForgeOntology(root).source_provenance()
    assert provenance["working_tree"] == "modified"
