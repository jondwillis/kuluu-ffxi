#!/usr/bin/env python3
"""Print the Cargo package arguments for the crates a batch changed.

Usage: python3 scripts/changed_crates.py [<base>]     (default base: origin/kuluu-main)
Pass the printed arguments to `python3 scripts/cargo.py test`.

The output is `-p <crate>` for each workspace crate with a changed file in `<base>..HEAD`, then `--lib`.
The batch pass runs unit tests only: building every integration test binary took most of its 12 minutes,
and hub CI and the wrap-up pass run those tests.
It is `--workspace --lib` when the change can alter other crates' test results: a workspace manifest,
the lock file, a vendored crate, or a crate in WIDE. It is empty, with exit 3, when no crate changed.
A changed render layer crate also adds the crates that use it, read from the "may_use" table of
scripts/render-layers.json, and kuluu-render, which composes them all.
No batch pass runs the full `test --workspace`: hub CI is green and runs it on each push.
"""

import json
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BASE = "origin/kuluu-main"
# Most crates' tests depend on these crates' wire and snapshot layouts.
WIDE = {"kuluu-snapshot", "ffxi-proto"}
WORKSPACE_FILES = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml"}
NO_CHANGE = 3
LAYER_MAP = "scripts/render-layers.json"
RENDER_TOP = "kuluu-render"


def members(root=ROOT):
    return tomllib.loads((Path(root) / "Cargo.toml").read_text())["workspace"]["members"]


def changed_files(base, root=ROOT):
    result = subprocess.run(["git", "diff", "--name-only", f"{base}...HEAD"],
                            capture_output=True, text=True, cwd=root, check=True)
    return [line for line in result.stdout.splitlines() if line]


def render_dependents(root=ROOT):
    """Return {layer crate: the render crates that use it}, from the may_use table of the layer map."""
    path = Path(root) / LAYER_MAP
    if not path.is_file():
        return {}
    layers = json.loads(path.read_text())["layers"]
    package = {name: entry["package"] for name, entry in layers.items()}
    out = {entry["package"]: {RENDER_TOP} for entry in layers.values()}
    for name, entry in layers.items():
        for used in entry["may_use"]:
            out[package[used]].add(entry["package"])
    return out


def arguments(files, crates, dependents=None):
    """Return the Cargo arguments for the changed `files`, given the workspace `crates`.

    `dependents` maps a render layer crate to the crates that use it; the default reads the layer map.
    """
    dependents = render_dependents() if dependents is None else dependents
    changed = set()
    for name in files:
        top = name.split("/", 1)[0]
        if name in WORKSPACE_FILES or top == "vendor":
            return ["--workspace", "--lib"]
        if top in crates and "/" in name:
            changed.add(top)
    if changed & WIDE:
        return ["--workspace", "--lib"]
    for crate in sorted(changed):
        changed |= dependents.get(crate, set()) & crates
    packages = [part for crate in sorted(changed) for part in ("-p", crate)]
    return packages + ["--lib"] if packages else []


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if argv and argv[0] in ("-h", "--help"):
        print(__doc__.strip())
        return 0
    try:
        found = arguments(changed_files(argv[0] if argv else DEFAULT_BASE), set(members()))
    except subprocess.CalledProcessError as error:
        print(f"changed_crates: {error.stderr.strip()}", file=sys.stderr)
        return 2
    if not found:
        print("changed_crates: no crate changed; skip the batch test", file=sys.stderr)
        return NO_CHANGE
    print(" ".join(found))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
