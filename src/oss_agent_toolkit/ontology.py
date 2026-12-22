"""Safe, read-only access to the OpenForge portfolio contract."""
from __future__ import annotations

import json
import os
from urllib.parse import urlsplit
from datetime import date
from pathlib import Path
from typing import Any

SOURCE_FILES = {
    "projects": "portfolio/projects.json",
    "relationships": "portfolio/relationships.json",
    "milestones": "portfolio/milestones.json",
    "maintenance": "portfolio/maintenance.json",
    "capabilities": "portfolio/capability-ownership.json",
}
MAX_SOURCE_BYTES = 10 * 1024 * 1024
DEFAULT_FRESHNESS_DAYS = 180


class OntologyError(RuntimeError):
    """Raised when the configured OpenForge source is unavailable or invalid."""


class OpenForgeOntology:
    def __init__(self, root: str | Path | None = None, freshness_days: int = DEFAULT_FRESHNESS_DAYS):
        configured = root or os.environ.get("OPENFORGE_REPO_PATH")
        if not configured:
            raise OntologyError("Set OPENFORGE_REPO_PATH to a local OpenForge checkout.")
        self.root = Path(configured).expanduser().resolve(strict=True)
        if not self.root.is_dir():
            raise OntologyError("OPENFORGE_REPO_PATH must point to a directory.")
        if freshness_days < 1:
            raise ValueError("freshness_days must be positive")
        self.freshness_days = freshness_days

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
        return value

    @staticmethod
    def _freshness(updated_at: str | None, max_age_days: int) -> dict[str, Any]:
        if not updated_at:
            return {"status": "unknown", "updated_at": None, "age_days": None, "max_age_days": max_age_days}
        try:
            age = (date.today() - date.fromisoformat(updated_at[:10])).days
        except ValueError:
            return {"status": "unknown", "updated_at": updated_at, "age_days": None, "max_age_days": max_age_days}
        return {"status": "stale" if age > max_age_days else "current", "updated_at": updated_at, "age_days": age, "max_age_days": max_age_days}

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
        return value

    @staticmethod
    def _public_project(project: dict[str, Any]) -> dict[str, Any]:
        allowed = ("id", "repository", "name", "category", "archetype", "development_status", "adoption_percent", "role", "domains")
        result = {key: project[key] for key in allowed if key in project}
        status = project.get("status")
        if isinstance(status, dict):
            safe_status = {key: status[key] for key in ("revision", "updated_at", "milestone", "progress_percent") if key in status}
            caps = status.get("capabilities", {})
            if isinstance(caps, dict):
                safe_status["capabilities"] = {
                    key: {k: v for k, v in value.items() if k in ("status", "standard", "verification")}
                    for key, value in caps.items() if isinstance(value, dict)
                }
            ev = status.get("evidence", {})
            if isinstance(ev, dict):
                safe_status["evidence"] = {key: ev[key] for key in ("issue", "pull_request", "commit", "ci", "security", "runtime") if key in ev}
                workflow = OpenForgeOntology._public_github_url(ev.get("workflow"))
                if workflow:
                    safe_status["evidence"]["workflow"] = workflow
            result["status"] = safe_status
        return result

    def overview(self) -> dict[str, Any]:
        projects = self.load("projects")
        relationships = self.load("relationships")
        milestones = self.load("milestones")
        maintenance = self.load("maintenance")
        caps = self.load("capabilities")
        project_items = projects.get("projects", [])
        return {
            "source": "OpenForge canonical portfolio",
            "versions": {key: value.get("version") for key, value in (("projects", projects), ("relationships", relationships), ("milestones", milestones), ("maintenance", maintenance), ("capabilities", caps))},
            "updated_at": projects.get("updated_at"),
            "freshness": self._freshness(projects.get("updated_at"), self.freshness_days),
            "portfolio": projects.get("portfolio", {}),
            "counts": {
                "projects": len(project_items),
                "relationships": len(relationships.get("relationships", [])),
                "milestones": len(milestones.get("milestones", [])),
                "capabilities": len(caps.get("capabilities", [])),
                "maintenance_records": len(maintenance.get("projects", [])),
            },
        }

    def list_projects(self, status: str | None = None, category: str | None = None, role: str | None = None) -> list[dict[str, Any]]:
        items = self.load("projects").get("projects", [])
        if not isinstance(items, list):
            raise OntologyError("OpenForge projects field must be an array.")
        selected = []
        for project in items:
            if not isinstance(project, dict):
                continue
            if status and project.get("development_status") != status:
                continue
            if category and project.get("category", "").casefold() != category.casefold():
                continue
            if role and project.get("role") != role:
                continue
            selected.append(self._public_project(project))
        return selected

    def get_project(self, project_id: str) -> dict[str, Any] | None:
        for project in self.load("projects").get("projects", []):
            if isinstance(project, dict) and project.get("id") == project_id:
                return self._public_project(project)
        return None

    def project_relationships(self, project_id: str | None = None) -> dict[str, Any]:
        data = self.load("relationships")
        items = data.get("relationships", [])
        if project_id:
            items = [item for item in items if isinstance(item, dict) and (item.get("source") == project_id or item.get("target") == project_id)]
        safe_items = []
        for item in items:
            if not isinstance(item, dict):
                continue
            safe = {key: item[key] for key in ("source", "target", "type", "impact", "scope", "status") if key in item}
            evidence_url = self._public_github_url(item.get("evidence"))
            if evidence_url:
                safe["evidence"] = evidence_url
            safe_items.append(safe)
        return {
            "version": data.get("version"),
            "updated_at": data.get("updated_at"),
            "freshness": self._freshness(data.get("updated_at"), self.freshness_days),
            "relationship_types": data.get("relationship_types", []),
            "relationship_statuses": data.get("relationship_statuses", []),
            "relationships": safe_items,
        }

    def capability_ownership(self) -> dict[str, Any]:
        data = self.load("capabilities")
        return {
            "version": data.get("version"),
            "updated_at": data.get("updated_at"),
            "freshness": self._freshness(data.get("updated_at"), self.freshness_days),
            "policy": data.get("policy", {}),
            "capabilities": data.get("capabilities", []),
        }

    def project_evidence(self, project_id: str) -> dict[str, Any] | None:
        project = self.get_project(project_id)
        if project is None:
            return None
        status = project.get("status", {})
        evidence = status.get("evidence", {}) if isinstance(status, dict) else {}
        capabilities = status.get("capabilities", {}) if isinstance(status, dict) else {}
        verification = []
        for capability_id, capability in capabilities.items():
            if isinstance(capability, dict):
                verification.append({
                    "capability": capability_id,
                    "implementation_status": capability.get("status"),
                    "standard": capability.get("standard"),
                    "verification": capability.get("verification", {}),
                })
        updated_at = status.get("updated_at") if isinstance(status, dict) else None
        return {
            "project_id": project_id,
            "source_file": SOURCE_FILES["projects"],
            "source_revision": status.get("revision") if isinstance(status, dict) else None,
            "updated_at": updated_at,
            "freshness": self._freshness(updated_at, self.freshness_days),
            "evidence": evidence,
            "capability_verification": verification,
            "interpretation": {
                "ci_pass": "source records a passing CI result; this is not proof of runtime behavior",
                "runtime_pass": "source records runtime verification as passing",
                "not_run": "verification has not been run; do not infer success",
                "missing": "no evidence is recorded in the source; status is unknown, not failed",
            },
        }

    def capability_gaps(self) -> dict[str, Any]:
        data = self.load("capabilities")
        known = {p.get("id") for p in self.load("projects").get("projects", []) if isinstance(p, dict)}
        gaps = []
        for item in data.get("capabilities", []):
            if not isinstance(item, dict):
                continue
            owner = item.get("owner")
            invalid_consumers = [consumer for consumer in item.get("consumers", []) if consumer not in known]
            if not owner or owner not in known or invalid_consumers:
                gaps.append({
                    "capability": item.get("id"),
                    "owner": owner,
                    "owner_valid": owner in known if owner else False,
                    "invalid_consumers": invalid_consumers,
                    "finding": "missing_or_unresolved_ownership_reference",
                })
        return {
            "source_file": SOURCE_FILES["capabilities"],
            "known_project_count": len(known),
            "capability_count": len(data.get("capabilities", [])),
            "gaps": gaps,
            "limitations": "The source has ownership and consumer references but no per-capability evidence field; evidence sufficiency is not inferred.",
        }

    def milestones(self) -> dict[str, Any]:
        data = self.load("milestones")
        return {"version": data.get("version"), "updated_at": data.get("updated_at"), "freshness": self._freshness(data.get("updated_at"), self.freshness_days), "milestones": data.get("milestones", []), "allowed_statuses": data.get("allowed_statuses", [])}

    def maintenance(self) -> dict[str, Any]:
        data = self.load("maintenance")
        safe_projects = []
        for item in data.get("projects", []):
            if isinstance(item, dict):
                safe_projects.append({key: item[key] for key in ("project", "maintenance_status", "strategic_role", "blast_radius", "exit_path_status", "review_cadence") if key in item})
        return {"version": data.get("version"), "updated_at": data.get("updated_at"), "freshness": self._freshness(data.get("updated_at"), self.freshness_days), "review_cadence_default": data.get("review_cadence_default"), "projects": safe_projects}
