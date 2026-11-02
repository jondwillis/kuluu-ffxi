#!/usr/bin/env python3
"""Run conformance against registered installs and explicit DAT roots."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from target_hygiene import managed_session

ROOT = Path(__file__).resolve().parents[1]


def install_roots(explicit):
    print("Discover registered installs", flush=True)
    listing = subprocess.run(
        ["cargo", "run", "--quiet", "--locked", "-p", "ffxi-dat",
         "--example", "dat-installs", "--", "--roots"],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8",
    )
    roots = []
    for raw in [*listing.stdout.splitlines(), *explicit]:
        root = Path(raw).resolve(strict=True)
        if not (root / "VTABLE.DAT").is_file() or not (root / "ROM").is_dir():
            raise SystemExit(f"Invalid FFXI install: {root} (VTABLE.DAT or ROM/ missing)")
        if root not in roots:
            roots.append(root)
    return roots


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", action="append", default=[], help="Additional FFXI DAT root")
    parser.add_argument("--require-install", action="store_true", help="Fail instead of skipping without assets")
    args = parser.parse_args()
    explicit = list(args.root)
    if os.environ.get("FFXI_DAT_PATH"):
        explicit.append(os.environ["FFXI_DAT_PATH"])
    roots = install_roots(explicit)
    if not roots:
        message = "Install conformance: no registered installs or explicit roots."
        if args.require_install:
            raise SystemExit(message)
        print(message + " Skipping.")
        return
    environment = os.environ.copy()
    environment.pop("FFXI_DAT_OVERLAYS", None)
    suites = [
        ["-p", "ffxi-dat"],
        ["-p", "kuluu-session", "--test", "install_conformance"],
        ["-p", "kuluu-render", "--test", "install_conformance", "--test", "fishing_pose_clips"],
    ]
    for root in roots:
        print(f"Install conformance: {root}", flush=True)
        environment["FFXI_DAT_PATH"] = str(root)
        for suite in suites:
            subprocess.run(
                ["cargo", "test", "--locked", *suite, "--", "--nocapture"],
                cwd=ROOT, env=environment, check=True,
            )


if __name__ == "__main__":
    with managed_session(enabled=not any(arg in ("--help", "-h") for arg in sys.argv[1:])):
        main()
