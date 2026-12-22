"""Safe, schema-validated, read-only access to a local OpenForge checkout."""
from __future__ import annotations

import json
import os
import re
import subprocess
from datetime import date
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

SOURCE_FILES = {
    "projects": "portfolio/projects.json",
    "relationships": "portfolio/relationships.json",
    "milestones": "portfolio/milestones.json",
    "maintenance": "portfolio/maintenance.json",
    "capabilities": "portfolio/capability-ownership.json",
}
SOURCE_VERSIONS = {
    "projects": "openforge-portfolio/v1",
    "relationships": "openforge-relationships/v1",
    "milestones": "openforge-milestones/v1",
    "maintenance": "openforge-maintenance/v1",
    "capabilities": "openforge-capability-ownership/v1",
}
MAX_SOURCE_BYTES = 10 * 1024 * 1024
DEFAULT_FRESHNESS_DAYS = 180
ID_PATTERN = re.compile(r"^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,127}$")


class OntologyError(RuntimeError):
    """Raised when the configured OpenForge source is unavailable or invalid."""


class OpenForgeOntology:
    def __init__(self, root: str | Path | None = None, freshness_days: int = DEFAULT_FRESHNESS_DAYS):
        configured = root or os.environ.get("OPENFORGE_REPO_PATH")
        if not configured:
            raise OntologyError("Set OPENFORGE_REPO_PATH to a local OpenForge checkout.")
        try:
            self.root = Path(configured).expanduser().resolve(strict=True)
        except (OSError, RuntimeError) as exc:
            raise OntologyError("OPENFORGE_REPO_PATH does not resolve to an accessible directory.") from exc
        if not self.root.is_dir():
            raise OntologyError("OPENFORGE_REPO_PATH must point to a directory.")
        if not isinstance(freshness_days, int) or isinstance(freshness_days, bool) or freshness_days < 1:
            raise ValueError("freshness_days must be a positive integer")
        self.freshness_days = freshness_days
        self._provenance_cache: dict[str, Any] | None = None

    @staticmethod
    def _require(condition: bool, source: str, detail: str) -> None:
        if not condition:
            raise OntologyError(f"Invalid OpenForge {source} contract: {detail}")

    @staticmethod
    def _valid_date(value: Any) -> bool:
        if not isinstance(value, str):
            return False
        try:
            date.fromisoformat(value)
            return True
        except ValueError:
            return False

    def _validate_source(self, name: str, value: dict[str, Any]) -> None:
        expected_version = SOURCE_VERSIONS[name]
        self._require(value.get("version") == expected_version, name,
                      f"version must be {expected_version!r}; got {value.get('version')!r}")
        self._require(self._valid_date(value.get("updated_at")), name,
                      "updated_at must be an ISO-8601 calendar date (YYYY-MM-DD)")

        array_fields = {
            "projects": ("projects",),
            "relationships": ("relationships", "relationship_types", "relationship_statuses"),
            "milestones": ("milestones", "allowed_statuses"),
            "maintenance": ("projects",),
            "capabilities": ("capabilities",),
        }[name]
        for field in array_fields:
            self._require(isinstance(value.get(field), list), name, f"{field} must be an array")

        if name == "projects":
            self._require(isinstance(value.get("portfolio"), dict), name, "portfolio must be an object")
            for index, item in enumerate(value["projects"]):
                self._require(isinstance(item, dict), name, f"projects[{index}] must be an object")
                for field in ("id", "repository", "name", "category", "development_status", "role", "domains"):
                    self._require(field in item and item[field] is not None, name,
                                  f"projects[{index}].{field} is required and cannot be null")
                self._require(isinstance(item["id"], str) and bool(ID_PATTERN.fullmatch(item["id"])),
                              name, f"projects[{index}].id must be a non-empty identifier")
                self._require(isinstance(item["category"], str) and bool(item["category"].strip()),
                              name, f"projects[{index}].category must be a non-empty string")
                self._require(isinstance(item["domains"], list) and all(isinstance(x, str) for x in item["domains"]),
                              name, f"projects[{index}].domains must be an array of strings")
                if "status" in item:
                    status = item["status"]
                    self._require(isinstance(status, dict), name, f"projects[{index}].status must be an object")
                    if "updated_at" in status:
                        self._require(self._valid_date(status["updated_at"]), name,
                                      f"projects[{index}].status.updated_at must be YYYY-MM-DD")
                    if "capabilities" in status:
                        self._require(isinstance(status["capabilities"], dict), name,
                                      f"projects[{index}].status.capabilities must be an object")
                    if "evidence" in status:
                        self._require(isinstance(status["evidence"], dict), name,
                                      f"projects[{index}].status.evidence must be an object")
        elif name == "relationships":
            for index, item in enumerate(value["relationships"]):
                self._require(isinstance(item, dict), name, f"relationships[{index}] must be an object")
                for field in ("source", "target", "type", "status"):
                    self._require(isinstance(item.get(field), str) and bool(item[field]), name,
                                  f"relationships[{index}].{field} must be a non-empty string")
        elif name == "milestones":
            for index, item in enumerate(value["milestones"]):
                self._require(isinstance(item, dict), name, f"milestones[{index}] must be an object")
                for field in ("id", "name", "status"):
                    self._require(isinstance(item.get(field), str) and bool(item[field]), name,
                                  f"milestones[{index}].{field} must be a non-empty string")
        elif name == "maintenance":
            for index, item in enumerate(value["projects"]):
                self._require(isinstance(item, dict), name, f"projects[{index}] must be an object")
                for field in ("project", "maintenance_status"):
                    self._require(isinstance(item.get(field), str) and bool(item[field]), name,
                                  f"projects[{index}].{field} must be a non-empty string")
        elif name == "capabilities":
            self._require(isinstance(value.get("policy"), dict), name, "policy must be an object")
            for index, item in enumerate(value["capabilities"]):
                self._require(isinstance(item, dict), name, f"capabilities[{index}] must be an object")
                self._require(isinstance(item.get("id"), str) and bool(item["id"]), name,
                              f"capabilities[{index}].id must be a non-empty string")
                self._require(isinstance(item.get("owner"), str) and bool(item["owner"]), name,
                              f"capabilities[{index}].owner must be a non-empty string")
                self._require(isinstance(item.get("consumers"), list) and
                              all(isinstance(x, str) and bool(x) for x in item["consumers"]), name,
                              f"capabilities[{index}].consumers must be an array of strings")

    def load(self, name: str) -> dict[str, Any]:
        if name not in SOURCE_FILES:
            raise OntologyError(f"Unsupported OpenForge source: {name}")
        path = (self.root / SOURCE_FILES[name]).resolve()
        if not path.is_relative_to(self.root):
            raise OntologyError("Source path escapes the configured OpenForge root.")
        if not path.is_file():
            raise OntologyError(f"Required OpenForge source is missing: {SOURCE_FILES[name]}")
        if path.stat().st_size > MAX_SOURCE_BYTES:
            raise OntologyError(f"OpenForge source exceeds the {MAX_SOURCE_BYTES}-byte safety limit: {SOURCE_FILES[name]}")
        try:
            value = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeError, json.JSONDecodeError) as exc:
            raise OntologyError(f"Unable to read valid JSON from {SOURCE_FILES[name]}: {type(exc).__name__}") from exc
        if not isinstance(value, dict):
            raise OntologyError(f"OpenForge source must contain a JSON object: {SOURCE_FILES[name]}")
        self._validate_source(name, value)
        return value

    @staticmethod
    def _freshness(updated_at: str, max_age_days: int) -> dict[str, Any]:
        age = (date.today() - date.fromisoformat(updated_at)).days
        if age < 0:
            status = "future-dated"
        elif age > max_age_days:
            status = "stale"
        else:
            status = "current"
        return {"status": status, "updated_at": updated_at, "age_days": age, "max_age_days": max_age_days}

    def source_provenance(self) -> dict[str, Any]:
        """Identify the exact local checkout used for this response; never contact a remote."""
        if self._provenance_cache is not None:
            return dict(self._provenance_cache)
        result: dict[str, Any] = {
            "repository": "dasomel/openforge",
            "commit": None,
            "branch": None,
            "working_tree": "unknown",
            "revision_status": "unavailable",
        }
        git_dir = self.root / ".git"
        if not git_dir.exists():
            result["revision_status"] = "not-a-git-checkout"
            self._provenance_cache = result
            return dict(result)

        def git(*args: str) -> str | None:
            try:
                completed = subprocess.run(
                    ["git", "-C", str(self.root), *args],
                    check=True, capture_output=True, text=True, timeout=3,
                    env={**os.environ, "GIT_OPTIONAL_LOCKS": "0"},
                )
                return completed.stdout.strip()
            except (OSError, subprocess.SubprocessError):
                return None

        result["commit"] = git("rev-parse", "HEAD") or None
        result["branch"] = git("branch", "--show-current") or None
        status = git("status", "--porcelain")
        if status is not None:
            result["working_tree"] = "clean" if not status else "modified"
        result["revision_status"] = "identified" if result["commit"] else "unavailable"
        self._provenance_cache = result
        return dict(result)

    def _source_metadata(self, name: str, data: dict[str, Any]) -> dict[str, Any]:
        return {
            "file": SOURCE_FILES[name],
            "version": data["version"],
            "updated_at": data["updated_at"],
            "freshness": self._freshness(data["updated_at"], self.freshness_days),
            "checkout": self.source_provenance(),
        }

    @staticmethod
    def _public_github_url(value: Any) -> str | None:
        if not isinstance(value, str):
            return None
        try:
            parsed = urlsplit(value)
            port = parsed.port
        except ValueError:
            return None
        if parsed.scheme != "https" or parsed.hostname != "github.com" or parsed.username or parsed.password or port:
            return None
        return parsed._replace(query="", fragment="").geturl()

    @classmethod
    def _safe_evidence(cls, evidence: dict[str, Any]) -> dict[str, Any]:
        allowed = ("ci", "commit", "issue", "pull_request", "security", "runtime")
        result: dict[str, Any] = {}
        for key in allowed:
            value = evidence.get(key)
            if isinstance(value, str):
                if key in ("issue", "pull_request"):
                    safe_url = cls._public_github_url(value)
                    if safe_url:
                        result[key] = safe_url
                    elif re.fullmatch(r"(?:#)?[0-9]{1,12}", value):
                        result[key] = value
                elif key == "commit":
                    if re.fullmatch(r"[0-9a-fA-F]{7,64}", value):
                        result[key] = value
                elif value in ("pass", "fail", "partial", "not-run", "not-applicable", "unknown"):
                    result[key] = value
        workflow = cls._public_github_url(evidence.get("workflow"))
        if workflow:
            result["workflow"] = workflow
        return result

    @classmethod
    def _public_project(cls, project: dict[str, Any]) -> dict[str, Any]:
        allowed = ("id", "repository", "name", "category", "archetype", "development_status", "adoption_percent", "role", "domains")
        result = {key: project[key] for key in allowed if key in project}
        status = project.get("status")
        if isinstance(status, dict):
            safe_status = {key: status[key] for key in ("revision", "updated_at", "milestone", "progress_percent") if key in status and isinstance(status[key], (str, int, float)) and not isinstance(status[key], bool)}
            caps = status.get("capabilities", {})
            if isinstance(caps, dict):
                safe_status["capabilities"] = {}
                for key, value in caps.items():
                    if not isinstance(key, str) or not isinstance(value, dict):
                        continue
                    safe_capability = {}
                    if isinstance(value.get("status"), str):
                        safe_capability["status"] = value["status"]
                    if isinstance(value.get("standard"), str):
                        safe_capability["standard"] = value["standard"]
                    checks = value.get("verification")
                    if isinstance(checks, dict):
                        safe_capability["verification"] = {
                            check: outcome for check, outcome in checks.items()
                            if isinstance(check, str) and re.fullmatch(r"[a-zA-Z0-9._-]{1,64}", check)
                            and outcome in ("pass", "fail", "partial", "not-run", "not-applicable")
                        }
                    safe_status["capabilities"][key] = safe_capability
            evidence = status.get("evidence", {})
            if isinstance(evidence, dict):
                safe_status["evidence"] = cls._safe_evidence(evidence)
            result["status"] = safe_status
        return result

    @staticmethod
    def _safe_portfolio(value: dict[str, Any]) -> dict[str, Any]:
        allowed = ("standard_metrics", "standard_maturity_percent", "adoption_percent",
                   "adoption_target_percent", "adr_count", "project_count", "active_count")
        return {key: value[key] for key in allowed if key in value and
                (isinstance(value[key], (int, float)) and not isinstance(value[key], bool))}

    def overview(self) -> dict[str, Any]:
        data = {key: self.load(key) for key in SOURCE_FILES}
        projects, relationships, milestones, maintenance, caps = (
            data["projects"], data["relationships"], data["milestones"], data["maintenance"], data["capabilities"]
        )
        project_items = projects["projects"]
        return {
            "source": "OpenForge local checkout",
            "sources": {key: self._source_metadata(key, value) for key, value in data.items()},
            "portfolio": self._safe_portfolio(projects["portfolio"]),
            "counts": {
                "projects": len(project_items),
                "relationships": len(relationships["relationships"]),
                "milestones": len(milestones["milestones"]),
                "capabilities": len(caps["capabilities"]),
                "maintenance_records": len(maintenance["projects"]),
            },
        }

    def list_projects(self, status: str | None = None, category: str | None = None, role: str | None = None) -> list[dict[str, Any]]:
        data = self.load("projects")
        items = data["projects"]
        selected = []
        for project in items:
            if status and project.get("development_status") != status:
                continue
            if category and project["category"].casefold() != category.casefold():
                continue
            if role and project.get("role") != role:
                continue
            selected.append(self._public_project(project))
        return selected

    def get_project(self, project_id: str) -> dict[str, Any] | None:
        data = self.load("projects")
        for project in data["projects"]:
            if project["id"] == project_id:
                return {"source": self._source_metadata("projects", data), "project": self._public_project(project)}
        return None

    def project_relationships(self, project_id: str | None = None) -> dict[str, Any]:
        data = self.load("relationships")
        items = data["relationships"]
        if project_id:
            items = [item for item in items if item["source"] == project_id or item["target"] == project_id]
        safe_items = []
        for item in items:
            safe = {key: item[key] for key in ("source", "target", "type", "impact", "scope", "status") if key in item}
            evidence_url = self._public_github_url(item.get("evidence"))
            if evidence_url:
                safe["evidence"] = evidence_url
            safe_items.append(safe)
        return {
            "source": self._source_metadata("relationships", data),
            "relationship_types": [x for x in data["relationship_types"] if isinstance(x, str)],
            "relationship_statuses": [x for x in data["relationship_statuses"] if isinstance(x, str)],
            "relationships": safe_items,
        }

    def capability_ownership(self) -> dict[str, Any]:
        data = self.load("capabilities")
        policy = data["policy"]
        safe_policy = {key: policy[key] for key in ("single_source_of_truth", "single_owner", "ownership_policy")
                       if key in policy and isinstance(policy[key], (str, bool))}
        capabilities = []
        for item in data["capabilities"]:
            capabilities.append({
                "id": item["id"],
                "owner": item["owner"],
                "consumers": list(item["consumers"]),
                **({"scope": item["scope"]} if isinstance(item.get("scope"), str) else {}),
            })
        return {"source": self._source_metadata("capabilities", data),
                "policy": safe_policy, "capabilities": capabilities}

    def project_evidence(self, project_id: str) -> dict[str, Any] | None:
        project_record = self.get_project(project_id)
        if project_record is None:
            return None
        project = project_record["project"]
        status = project.get("status", {})
        evidence = status.get("evidence", {}) if isinstance(status, dict) else {}
        capabilities = status.get("capabilities", {}) if isinstance(status, dict) else {}
        verification = []
        for capability_id, capability in capabilities.items():
            if isinstance(capability, dict):
                checks = capability.get("verification", {})
                safe_checks = {key: value for key, value in checks.items()
                               if isinstance(key, str) and value in ("pass", "fail", "partial", "not-run", "not-applicable")}
                verification.append({
                    "capability": capability_id,
                    "implementation_status": capability.get("status"),
                    "standard": capability.get("standard"),
                    "verification": safe_checks,
                })
        updated_at = status.get("updated_at") if isinstance(status, dict) else None
        result = {
            "project_id": project_id,
            "source": project_record["source"],
            "project_updated_at": updated_at,
            "freshness": self._freshness(updated_at, self.freshness_days) if updated_at else {"status": "unknown", "updated_at": None, "age_days": None, "max_age_days": self.freshness_days},
            "evidence": self._safe_evidence(evidence),
            "capability_verification": verification,
            "interpretation": {
                "ci_pass": "source records a passing CI result; this is not proof of runtime behavior",
                "runtime_pass": "source records runtime verification as passing",
                "not_run": "verification has not been run; do not infer success",
                "missing": "no evidence is recorded in the source; status is unknown, not failed",
            },
        }
        return result

    def capability_gaps(self) -> dict[str, Any]:
        data = self.load("capabilities")
        known = {p["id"] for p in self.load("projects")["projects"]}
        gaps = []
        for item in data["capabilities"]:
            owner = item["owner"]
            invalid_consumers = [consumer for consumer in item["consumers"] if consumer not in known]
            if owner not in known or invalid_consumers:
                gaps.append({
                    "capability": item["id"], "owner": owner, "owner_valid": owner in known,
                    "invalid_consumers": invalid_consumers,
                    "finding": "missing_or_unresolved_ownership_reference",
                })
        return {
            "source": self._source_metadata("capabilities", data),
            "known_project_count": len(known), "capability_count": len(data["capabilities"]),
            "gaps": gaps,
            "limitations": "The source has ownership and consumer references but no per-capability evidence field; evidence sufficiency is not inferred.",
        }

    def milestones(self) -> dict[str, Any]:
        data = self.load("milestones")
        milestones = []
        for item in data["milestones"]:
            milestones.append({key: item[key] for key in ("id", "name", "status", "target_date", "description", "project")
                                if key in item and isinstance(item[key], (str, int, float, bool))})
        return {"source": self._source_metadata("milestones", data), "milestones": milestones,
                "allowed_statuses": [x for x in data["allowed_statuses"] if isinstance(x, str)]}

    def maintenance(self) -> dict[str, Any]:
        data = self.load("maintenance")
        safe_projects = []
        for item in data["projects"]:
            safe_projects.append({key: item[key] for key in
                                  ("project", "maintenance_status", "strategic_role", "blast_radius",
                                   "exit_path_status", "review_cadence")
                                  if key in item and isinstance(item[key], (str, int, float, bool))})
        return {"source": self._source_metadata("maintenance", data),
                "review_cadence_default": data.get("review_cadence_default")
                if isinstance(data.get("review_cadence_default"), str) else None,
                "projects": safe_projects}
