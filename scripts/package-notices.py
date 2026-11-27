#!/usr/bin/env python3
"""Stage the reviewed notices for one Kuluu release feature profile."""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
INVENTORY_PATH = ROOT / "docs/build-input-provenance.json"
LEGAL_PATH = ROOT / "LEGAL.md"


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_inventory() -> dict:
    return json.loads(INVENTORY_PATH.read_text(encoding="utf-8"))


def safe_source(relative: str) -> Path:
    path = Path(relative)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError(f"unsafe inventory path: {relative}")
    return ROOT / path


def stage(destination: Path, profile: str) -> None:
    inventory = load_inventory()
    scope = inventory["package_scope"]["release_artifact_notice_profiles"]
    selected = scope[profile]
    retained = {item["path"]: item["sha256"] for item in inventory["retained_local_notices"]}
    font_notices = {item["notice"] for item in inventory["embedded_fonts"]}
    selected_paths = selected["notices"]

    if len(selected_paths) != len(set(selected_paths)):
        raise ValueError(f"duplicate notice path in {profile} profile")
    if not font_notices.issubset(selected_paths):
        raise ValueError(f"{profile} profile omits an embedded font notice")
    if any(path.startswith("reference/") for path in selected_paths):
        raise ValueError("Kuluu release packages must not include reference notices")
    if not destination.is_absolute():
        destination = Path.cwd() / destination
    if destination.exists() and any(destination.iterdir()):
        raise FileExistsError(f"notice destination is not empty: {destination}")
    destination.mkdir(parents=True, exist_ok=True)

    font_assets = inventory["embedded_fonts"]
    for font in font_assets:
        source = safe_source(font["asset"]["path"])
        if not source.is_file() or sha256(source.read_bytes()) != font["asset"]["sha256"]:
            raise ValueError(f"embedded font does not match inventory: {font['asset']['path']}")

    manifest_files: list[dict[str, str]] = []
    for relative in selected_paths:
        expected_hash = retained.get(relative)
        if expected_hash is None:
            raise ValueError(f"notice is absent from retained_local_notices: {relative}")
        source = safe_source(relative)
        data = source.read_bytes()
        if sha256(data) != expected_hash:
            raise ValueError(f"notice does not match inventory: {relative}")
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        if target.read_bytes() != data:
            raise ValueError(f"notice bytes changed while staging: {relative}")
        manifest_files.append({
            "source_path": relative,
            "artifact_path": relative,
            "sha256": expected_hash,
        })

    legal_data = LEGAL_PATH.read_bytes()
    legal_hash = sha256(legal_data)
    shutil.copyfile(LEGAL_PATH, destination / "LEGAL.md")
    manifest_files.append({
        "source_path": "LEGAL.md",
        "artifact_path": "LEGAL.md",
        "sha256": legal_hash,
    })

    manifest = {
        "schema_version": 1,
        "profile": profile,
        "feature_selection": selected["features"],
        "targets": selected["targets"],
        "exclusions": selected["exclusions"],
        "files": manifest_files,
    }
    manifest_data = (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    (destination / "NOTICE_MANIFEST.json").write_bytes(manifest_data)
    readme = (
        "# Kuluu release notices\n\n"
        f"Profile: `{profile}`.\n\n"
        f"Selected build features: {selected['features']}\n\n"
        "Scope notes:\n"
        + "".join(f"- {note}\n" for note in selected["exclusions"])
        + "\n"
        "This directory preserves the notice files selected from the repository's "
        "build-input provenance inventory. `NOTICE_MANIFEST.json` records each "
        "source path and SHA-256 digest. `LEGAL.md` records known provenance and "
        "rights limits. This bundle is not a complete transitive dependency audit "
        "or a statement of legal clearance.\n"
    )
    (destination / "README.md").write_text(readme, encoding="utf-8", newline="\n")


def main() -> int:
    profiles = load_inventory()["package_scope"]["release_artifact_notice_profiles"]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("profile", choices=sorted(profiles))
    args = parser.parse_args()
    try:
        stage(args.destination, args.profile)
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(f"package notices: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
