#!/usr/bin/env python3
"""Check notice files inside a Kuluu release archive against source bytes."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tarfile
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def archive_files(path: Path) -> dict[str, bytes]:
    if zipfile.is_zipfile(path):
        files: dict[str, bytes] = {}
        with zipfile.ZipFile(path) as archive:
            for name in archive.namelist():
                if name.endswith("/"):
                    continue
                if name in files:
                    raise ValueError(f"duplicate archive entry: {name}")
                files[name] = archive.read(name)
        return files
    if tarfile.is_tarfile(path):
        files = {}
        with tarfile.open(path, "r:*") as archive:
            for member in archive.getmembers():
                if not member.isfile():
                    continue
                if member.name in files:
                    raise ValueError(f"duplicate archive entry: {member.name}")
                source = archive.extractfile(member)
                if source is None:
                    raise ValueError(f"archive entry cannot be read: {member.name}")
                files[member.name] = source.read()
        return files
    raise ValueError(f"unsupported archive: {path}")


def inventory() -> dict:
    return json.loads((ROOT / "docs/build-input-provenance.json").read_text(encoding="utf-8"))


def expected_manifest(profile: str) -> dict:
    source = inventory()
    selected = source["package_scope"]["release_artifact_notice_profiles"][profile]
    retained = {item["path"]: item["sha256"] for item in source["retained_local_notices"]}
    files = [
        {"source_path": path, "artifact_path": path, "sha256": retained[path]}
        for path in selected["notices"]
    ]
    legal = (ROOT / "LEGAL.md").read_bytes()
    files.append({"source_path": "LEGAL.md", "artifact_path": "LEGAL.md", "sha256": sha256(legal)})
    return {
        "schema_version": 1,
        "profile": profile,
        "feature_selection": selected["features"],
        "targets": selected["targets"],
        "exclusions": selected["exclusions"],
        "files": files,
    }


def check(path: Path, profile: str, layout: str) -> None:
    files = archive_files(path)
    manifest = expected_manifest(profile)
    expected_paths = {"README.md", "NOTICE_MANIFEST.json"}
    expected_paths.update(item["artifact_path"] for item in manifest["files"])
    roots = ["THIRD_PARTY_NOTICES/"]
    if layout == "macos":
        roots.append("Kuluu.app/Contents/Resources/ThirdPartyNotices/")

    for root in roots:
        prefix = root.rstrip("/") + "/"
        actual_paths = {name[len(prefix):] for name in files if name.startswith(prefix)}
        if actual_paths != expected_paths:
            missing = sorted(expected_paths - actual_paths)
            unexpected = sorted(actual_paths - expected_paths)
            raise ValueError(f"{root} entries differ; missing={missing}, unexpected={unexpected}")
        actual_manifest = json.loads(files[prefix + "NOTICE_MANIFEST.json"])
        if actual_manifest != manifest:
            raise ValueError(f"{prefix}NOTICE_MANIFEST.json differs from the current source inventory")
        for row in manifest["files"]:
            artifact_path = prefix + row["artifact_path"]
            source_path = ROOT / row["source_path"]
            expected_bytes = source_path.read_bytes()
            actual_bytes = files[artifact_path]
            if actual_bytes != expected_bytes or sha256(actual_bytes) != row["sha256"]:
                raise ValueError(f"notice bytes differ: {artifact_path}")
        readme = files[prefix + "README.md"].decode("utf-8")
        if f"Profile: `{profile}`." not in readme or "not a complete transitive dependency audit" not in readme:
            raise ValueError(f"{prefix}README.md is missing the profile or scope statement")


def main() -> int:
    profiles = inventory()["package_scope"]["release_artifact_notice_profiles"]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--profile", required=True, choices=sorted(profiles))
    parser.add_argument("--layout", choices=("root", "macos"), default="root")
    args = parser.parse_args()
    try:
        check(args.archive, args.profile, args.layout)
    except (OSError, ValueError, KeyError, json.JSONDecodeError, tarfile.TarError, zipfile.BadZipFile) as error:
        print(f"package notice check: {error}", file=sys.stderr)
        return 1
    print(f"package notices verified: {args.archive} ({args.profile})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
