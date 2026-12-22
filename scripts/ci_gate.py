#!/usr/bin/env python3
"""Run the CI checks of .github/workflows/ci.yml before a push reaches the hub branch.

usage: ci_gate.py [--commit REV] [--full]
       ci_gate.py --stage NAME
       ci_gate.py --list
       ci_gate.py --for-diff [BASE]

CI calls each stage with --stage, so this file is the one definition of the commands that CI runs.

  (no mode)     check REV (default HEAD) in a clean gate worktree and stamp each stage that passes
  --full        also run the CI test stages; the batch test pass uses this
  --stage NAME  run one stage in this worktree, as CI does; no stamp
  --list        print each stage, whether the gate runs it, and its commands
  --for-diff    print the stages that the diff BASE...HEAD (default origin/kuluu-main) needs, with commands

A stamp records the inputs of a stage that passed. A later check whose stage inputs are the same,
such as a push after a merge that brought only docs/ or .beads/ changes, skips that stage.
The gate worktree is `<git common dir>/ci-gate/tree`. It keeps its own target directory, so a check
does not see uncommitted edits in another worktree and does not wait for that worktree's builds.

scripts/hub_push.py runs the gate on each push to kuluu-main or main, after its safety scan.
KULUU_PUSH_GATE=0 skips the gate for one push. Use it only when the user asks for it.
"""
import argparse
import fcntl
import functools
import hashlib
import json
import os
from pathlib import Path
import posixpath
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
GATED_REFS = ("refs/heads/kuluu-main", "refs/heads/main")
FEATURES = ["--no-default-features", "--features", "native-window"]
CLIPPY_ARGS = ["--", "-D", "warnings", "-A", "clippy::disallowed_methods"]
# Paths that no Rust build or Rust lint reads, apart from the files that `include_str!` or
# `include_bytes!` name. docs/ and .beads/ take most hub commits, so a merge of those skips the checks.
NOT_COMPILED = {".agents", ".beads", ".claude", ".codex", ".github", ".pi", "artifacts", "build",
                "docs", "reference", "target"}
INCLUDE = re.compile(r'include_(?:str|bytes)!\(\s*"([^"]+)"')


def cargo(*args):
    return [sys.executable, "scripts/cargo.py", *args]


def enhanced_features(root):
    """Every enhanced-* feature of the kuluu package except the DLSS-dependent neural uplift."""
    names = re.findall(r"^(enhanced-[a-z0-9-]+)", (root / "kuluu/Cargo.toml").read_text(), re.M)
    names = [n for n in dict.fromkeys(names) if n != "enhanced-neural-uplift"]
    if not names:
        raise SystemExit("ci_gate: kuluu/Cargo.toml names no enhanced-* feature")
    return ["--no-default-features", "--features", ",".join(["native-window", *names])]


def stages(root):
    """Return (name, runs in the gate, scripts/ is an input, commands) in CI order."""
    enhanced = enhanced_features(root)
    return [
        ("fmt", True, False, [["cargo", "fmt", "--all", "--check"]]),
        ("shape", True, True, [[sys.executable, "scripts/check-source-shape.py"]]),
        ("blocking", True, True, [[sys.executable, "scripts/check-blocking-policy.py"]]),
        ("render-layers", True, True, [[sys.executable, "scripts/render_layers.py", "--zero"]]),
        ("protocol", True, True, [[sys.executable, "scripts/check_protocol_version.py"]]),
        ("clippy", True, False, [cargo("clippy", "--workspace", "--all-targets", "--locked", *FEATURES, *CLIPPY_ARGS)]),
        ("wasm", True, False, [cargo("check", "-p", "kuluu-viewer-wasm", "--locked", "--target", "wasm32-unknown-unknown")]),
        ("enhanced-clippy", True, False,
         [cargo("clippy", "--workspace", "--all-targets", "--locked", *enhanced, *CLIPPY_ARGS)]),
        ("contracts", False, True, [[sys.executable, "scripts/check-contracts.py"]]),
        ("test", False, True, [cargo("test", "--workspace", "--locked", *FEATURES)]),
        ("enhanced-test", False, True, [cargo("test", "--workspace", "--locked", *enhanced)]),
    ]


WASM_PACKAGE = "kuluu-viewer-wasm"
WASM_TARGET = "wasm32-unknown-unknown"
DEFAULT_BASE = "origin/kuluu-main"


def wasm_closure(root):
    """Return the workspace packages that the wasm viewer build depends on, itself included.

    Cargo metadata resolves the graph for the wasm target, so a cfg-gated dependency is counted right.
    It reads the local registry first. A machine without the crates there, such as a fresh CI runner, fetches them.
    """
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", WASM_TARGET]
    out = subprocess.run([*command, "--offline"], cwd=root, text=True, capture_output=True)
    if out.returncode:
        out = subprocess.run(command, cwd=root, text=True, capture_output=True)
    if out.returncode:
        raise SystemExit(f"ci_gate: cargo metadata failed:\n{out.stderr.strip()}")
    meta = json.loads(out.stdout)
    nodes = {n["id"]: [d["pkg"] for d in n["deps"]] for n in meta["resolve"]["nodes"]}
    names = {p["id"]: p["name"] for p in meta["packages"]}
    start = next(i for i, n in names.items() if n == WASM_PACKAGE)
    seen, todo = set(), [start]
    while todo:
        node = todo.pop()
        if node not in seen:
            seen.add(node)
            todo.extend(nodes.get(node, []))
    return {names[i] for i in seen}


def stages_for_diff(files, crates, closure):
    """Return the names of the stages that the changed `files` need, given the workspace `crates`.

    `closure` is the wasm viewer's dependency closure. A manifest, lock file or vendored change
    counts as a change of every crate.
    """
    import changed_crates
    names = ["protocol"] if any(f.startswith("kuluu-snapshot/") or f.startswith("scripts/") for f in files) else []
    wide = any(f in changed_crates.WORKSPACE_FILES or f.startswith("vendor/") for f in files)
    touched = set(crates) if wide else {f.split("/", 1)[0] for f in files if "/" in f} & set(crates)
    rust = wide or any(f.endswith((".rs", ".toml")) and f.split("/", 1)[0] in crates for f in files)
    out = []
    if any(f.endswith(".rs") for f in files):
        out.append("fmt")
    if rust:
        out.append("clippy")
    if touched & closure:
        out.append("wasm")
    return out + names


def for_diff(base, root=ROOT):
    sys.path.insert(0, str(root / "scripts"))
    import changed_crates
    files = changed_crates.changed_files(base, root)
    crates = set(changed_crates.members(root))
    needed = stages_for_diff(files, crates, wasm_closure(root))
    table = {n: c for n, _, _, c in stages(root)}
    print(f"ci_gate: {len(files)} files changed against {base}")
    if not needed:
        print("ci_gate: no gate stage is needed")
    for name in needed:
        print(f"{name}: " + " && ".join(" ".join(["python3", *c[1:]] if c[0] == sys.executable else c) for c in table[name]))
    return 0


def git(*args, cwd=None, check=True):
    result = subprocess.run(["git", *args], cwd=cwd, text=True, capture_output=True)
    if check and result.returncode:
        raise SystemExit(f"git {' '.join(args)} failed:\n{result.stderr.strip()}")
    return result.stdout


@functools.lru_cache(maxsize=None)
def included_paths(rev):
    """Paths under NOT_COMPILED that a Rust source of rev reads with include_str! or include_bytes!."""
    found = set()
    listing = git("grep", "-z", "-A2", "-E", r"include_(str|bytes)!", rev, "--", "*.rs", check=False)
    blocks = {}
    for row in listing.split("\n"):
        parts = row.split("\0")
        if len(parts) >= 2:
            blocks.setdefault(parts[0].split(":", 1)[1], []).append(parts[-1])
    for path, lines in blocks.items():
        for literal in INCLUDE.findall("\n".join(lines)):
            target = posixpath.normpath(posixpath.join(posixpath.dirname(path), literal))
            if target.split("/", 1)[0] in NOT_COMPILED:
                found.add(target)
    return sorted(found)


def stage_key(rev, name, commands, scripts_input):
    """Hash of the stage commands and of every file of rev that the stage can read."""
    digest = hashlib.sha256(f"{name}\0{commands!r}\0".encode())
    digest.update(git("rev-parse", f"{rev}:scripts/ci_gate.py").encode())
    skipped = set(NOT_COMPILED) if scripts_input else NOT_COMPILED | {"scripts"}
    if name in ("contracts", "test", "enhanced-test"):
        skipped = set()
    for row in git("ls-tree", rev).splitlines():
        meta, path = row.split("\t", 1)
        if path not in skipped:
            digest.update(f"{path}\0{meta}\0".encode())
    for path in included_paths(rev) if skipped else []:
        digest.update(f"{path}\0{git('rev-parse', f'{rev}:{path}', check=False)}\0".encode())
    return digest.hexdigest()


def gate_dir():
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir").strip()
    path = Path(common) / "ci-gate"
    (path / "stamps").mkdir(parents=True, exist_ok=True)
    return path


def prepare_tree(base, sha):
    """Check out sha in the gate worktree. Create and lock the worktree on first use."""
    tree = base / "tree"
    if not (tree / ".git").exists():
        git("worktree", "prune")
        git("worktree", "add", "--detach", "-q", str(tree), sha)
        git("worktree", "lock", "--reason", "scripts/ci_gate.py checks pushes here", str(tree), check=False)
    else:
        git("checkout", "--detach", "-q", "-f", sha, cwd=tree)
    return tree


def run_stage(name, commands, cwd, show=True):
    started = time.monotonic()
    for command in commands:
        if show:
            print(f"ci_gate: {name}: {' '.join(command[1:] if command[0] == sys.executable else command)}", flush=True)
        if subprocess.call(command, cwd=cwd):
            return False, time.monotonic() - started
    return True, time.monotonic() - started


def check(rev="HEAD", full=False):
    """Check rev in the gate worktree with rev's own stage commands. Return 0 when all selected stages pass."""
    sha = git("rev-parse", "--verify", f"{rev}^{{commit}}").strip()
    if subprocess.run(["git", "cat-file", "-e", f"{sha}:scripts/ci_gate.py"], capture_output=True).returncode:
        print(f"ci_gate: {sha[:10]} has no scripts/ci_gate.py; nothing to check")
        return 0
    base = gate_dir()
    with open(base / "lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("ci_gate: another check holds the gate worktree; waiting", flush=True)
            fcntl.flock(lock, fcntl.LOCK_EX)
        tree = None
        started = time.monotonic()
        for name, gated, scripts_input, commands in stages(ROOT):
            if not (gated or full):
                continue
            stamp = base / "stamps" / f"{name}-{stage_key(sha, name, commands, scripts_input)}"
            if stamp.exists():
                print(f"ci_gate: {name}: these inputs passed before; skipped", flush=True)
                continue
            tree = tree or prepare_tree(base, sha)
            ok, seconds = run_stage(name, [[sys.executable, "scripts/ci_gate.py", "--stage", name]], tree, show=False)
            if not ok:
                print(f"ci_gate: {name} failed at {sha[:10]} after {seconds:.0f} s; CI fails the same way",
                      file=sys.stderr)
                return 1
            stamp.touch()
            print(f"ci_gate: {name}: passed in {seconds:.0f} s", flush=True)
        print(f"ci_gate: {sha[:10]} passed in {time.monotonic() - started:.0f} s", flush=True)
        return 0


def gate(rev):
    """check(rev), unless KULUU_PUSH_GATE=0 skips it."""
    if os.environ.get("KULUU_PUSH_GATE") == "0":
        print("ci_gate: skipped for this push (KULUU_PUSH_GATE=0)", file=sys.stderr)
        return 0
    return check(rev)


def pre_push(lines):
    """Gate each pushed commit that goes to a gated ref. Lines are Git's pre-push input."""
    for line in lines:
        fields = line.split()
        if len(fields) == 4 and fields[2] in GATED_REFS and set(fields[1]) != {"0"} and gate(fields[1]):
            print("ci_gate: not pushing. Fix the failure above, commit, and push again.", file=sys.stderr)
            return 1
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--stage", metavar="NAME", help="Run one stage in this worktree, as CI does.")
    mode.add_argument("--list", action="store_true", help="Print the stages and their commands.")
    mode.add_argument("--for-diff", nargs="?", const=DEFAULT_BASE, metavar="BASE",
                      help="Print the stages the diff BASE...HEAD needs (default origin/kuluu-main).")
    parser.add_argument("--commit", default="HEAD", metavar="REV", help="The commit to check (default HEAD).")
    parser.add_argument("--full", action="store_true", help="Also run the CI test stages.")
    args = parser.parse_args(argv)
    table = stages(ROOT)
    if args.list:
        for name, gated, _, commands in table:
            print(f"{name} ({'gate' if gated else 'CI and --full only'})")
            for command in commands:
                print("  " + " ".join(command))
        return 0
    if args.for_diff:
        return for_diff(args.for_diff)
    if args.stage:
        found = [c for n, _, _, c in table if n == args.stage]
        if not found:
            raise SystemExit(f"ci_gate: unknown stage {args.stage}; --list names them")
        return 0 if run_stage(args.stage, found[0], ROOT)[0] else 1
    return check(args.commit, args.full)


if __name__ == "__main__":
    sys.exit(main())
