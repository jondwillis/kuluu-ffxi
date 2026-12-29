#!/usr/bin/env python3
"""Keep committed Rust files in rustfmt layout.

usage: rust_format.py --fix [PATH...] [--all]
       rust_format.py --check [BASE [TIP]]
       rust_format.py --pre-commit
       rust_format.py --merge-driver BASE OURS THEIRS PATH

The layout is the output of the pinned toolchain's `rustfmt --edition 2021` with default options.
Files under vendor/ are patched copies of other projects and keep their own layout.

  --fix           format working files: the named paths, or the Rust files that differ from the hub branch
                  --all takes every tracked Rust file outside vendor/. It starts rustfmt once for each file,
                  which stalls a live client on the same host for about 20 s.
  --check         list the Rust files that TIP changes since BASE and that are not formatted at TIP
                  (default: origin/kuluu-main and HEAD); exit 1 when it lists any
  --pre-commit    format the staged Rust files in the index; .githooks/pre-commit calls this
  --merge-driver  format the three sides of a Rust merge, then merge them; Git calls this

Three layers enforce the layout:
  1. The pre-commit hook formats what a commit stages, so a commit needs no manual step.
  2. scripts/hub_push.py refuses to publish a changed Rust file that is not formatted.
     This layer also covers merge commits and commits made with --no-verify.
  3. The merge driver lets a branch from before a format change merge without layout conflicts.
     `.gitattributes` names it, and `install_driver` defines it in each clone's Git configuration.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import shutil
import subprocess
import sys

EDITION = "2021"
SKIPPED = ("vendor/",)
DRIVER = "rustfmt"
FIX_HINT = "python3 scripts/rust_format.py --fix"


def git(*args, data=None, check=True):
    result = subprocess.run(["git", *args], input=data, capture_output=True)
    if check and result.returncode:
        sys.exit(f"git {' '.join(args)} failed:\n{result.stderr.decode(errors='replace').strip()}")
    return result


def rustfmt_path():
    return shutil.which("rustfmt") or next(
        (str(path) for path in [Path.home() / ".cargo" / "bin" / "rustfmt"] if path.exists()), None)


def formatted(source):
    """Return the rustfmt layout of Rust source bytes, or None when rustfmt cannot parse them."""
    tool = rustfmt_path()
    if not tool:
        sys.exit("rustfmt not found; install it with `rustup component add rustfmt`")
    result = subprocess.run([tool, "--edition", EDITION], input=source, capture_output=True)
    return result.stdout if result.returncode == 0 else None


def wanted(path):
    return path.endswith(".rs") and not path.startswith(SKIPPED)


def names(output):
    return [path for path in output.decode().split("\0") if path and wanted(path)]


def changed_paths(base="origin/kuluu-main"):
    """Return the Rust files that the branch or the working tree changes since its merge base with base.

    Return every tracked Rust file when the clone has no such base.
    """
    since = git("merge-base", base, "HEAD", check=False)
    if since.returncode:
        return names(git("ls-files", "-z", "--", "*.rs").stdout)
    found = git("diff", "--name-only", "--diff-filter=ACMR", "--no-renames", "--relative", "-z",
                since.stdout.decode().strip(), "--", "*.rs").stdout
    return sorted({*names(found), *names(git("ls-files", "-o", "--exclude-standard", "-z", "--", "*.rs").stdout)})


def fix(paths, every=False):
    """Format working files in place. Return the paths that changed."""
    if paths:
        paths = [path for path in paths if wanted(path)]
    else:
        paths = names(git("ls-files", "-z", "--", "*.rs").stdout) if every else changed_paths()

    def one(path):
        try:
            source = Path(path).read_bytes()
        except OSError:
            return None
        layout = formatted(source)
        if layout is None or layout == source:
            return None
        Path(path).write_bytes(layout)
        return path

    with ThreadPoolExecutor(max_workers=8) as pool:
        return [path for path in pool.map(one, paths) if path]


def unformatted(base, tip="HEAD"):
    """Return the Rust files that tip changes since its merge base with base and that are not formatted at tip."""
    since = git("merge-base", base, tip).stdout.decode().strip()
    changed = names(git("diff", "--name-only", "--diff-filter=ACMR", "--no-renames", "-z", since, tip, "--", "*.rs").stdout)

    def one(path):
        source = git("cat-file", "blob", f"{tip}:{path}", check=False)
        layout = formatted(source.stdout) if source.returncode == 0 else None
        return path if layout is not None and layout != source.stdout else None

    with ThreadPoolExecutor(max_workers=8) as pool:
        return [path for path in pool.map(one, changed) if path]


def pre_commit():
    """Replace each staged Rust blob with its rustfmt layout, and the working file when it has no other edits."""
    staged = names(git("diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z", "--", "*.rs").stdout)
    # `git commit -- PATH` commits from a temporary index. An edit there reaches the commit but not the real index,
    # which would then show the old layout as a staged change. Format the working files and ask for a second run.
    temporary = os.path.basename(os.environ.get("GIT_INDEX_FILE", "")).startswith("next-index")
    changed = []
    for path in staged:
        entry = git("ls-files", "-s", "-z", "--", path).stdout.decode().split("\0")[0]
        if not entry:
            continue
        mode, blob, _ = entry.split("\t")[0].split()
        source = git("cat-file", "blob", blob).stdout
        layout = formatted(source)
        if layout is None or layout == source:
            continue
        changed.append(path)
        work = Path(path)
        if work.is_file() and work.read_bytes() == source:
            work.write_bytes(layout)
        if not temporary:
            new = git("hash-object", "-w", "--stdin", data=layout).stdout.decode().strip()
            git("update-index", "--cacheinfo", f"{mode},{new},{path}")
    if changed and temporary:
        print(f"rustfmt: formatted {len(changed)} Rust working files; run the commit again to include the layout",
              file=sys.stderr)
        return 1
    if changed:
        print(f"rustfmt: formatted {len(changed)} staged Rust files", file=sys.stderr)
    return 0


def merge_driver(base, ours, theirs, path):
    """Merge three versions of one file into `ours`. Return 0 for a clean merge and 1 for conflicts."""
    try:
        if wanted(path):
            for side in (base, ours, theirs):
                source = Path(side).read_bytes()
                layout = formatted(source)
                if layout is not None and layout != source:
                    Path(side).write_bytes(layout)
    except (OSError, SystemExit):
        pass  # merge the sides as they are; a layout conflict is better than a failed merge
    merged = subprocess.run(["git", "merge-file", "-L", "ours", "-L", "base", "-L", "theirs", ours, base, theirs])
    return 1 if merged.returncode else 0


def install_driver():
    """Define the merge driver in this clone's Git configuration. Every worktree of the clone shares it."""
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir", check=False).stdout.decode().strip()
    script = Path(common).parent / "scripts" / "rust_format.py"
    if not common or not script.exists():
        return
    command = f'python3 "{script}" --merge-driver %O %A %B %P'
    if git("config", "--get", f"merge.{DRIVER}.driver", check=False).stdout.decode().strip() != command:
        git("config", f"merge.{DRIVER}.name", "three-way merge of rustfmt layouts")
        git("config", f"merge.{DRIVER}.driver", command)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--fix", nargs="*", metavar="PATH")
    mode.add_argument("--check", nargs="*", metavar="REF")
    mode.add_argument("--pre-commit", action="store_true")
    mode.add_argument("--merge-driver", nargs=4, metavar=("BASE", "OURS", "THEIRS", "PATH"))
    parser.add_argument("--all", action="store_true")
    args = parser.parse_args(argv)
    if args.merge_driver:
        return merge_driver(*args.merge_driver)
    if args.pre_commit:
        install_driver()
        return pre_commit()
    if args.fix is not None:
        changed = fix(args.fix, args.all)
        print(f"rustfmt: formatted {len(changed)} files" + "".join(f"\n  {path}" for path in changed))
        return 0
    if len(args.check) > 2:
        parser.error("--check takes at most BASE and TIP")
    found = unformatted(*(args.check or ["origin/kuluu-main"]))
    if found:
        print(f"not in rustfmt layout; run `{FIX_HINT}`, then commit:" + "".join(f"\n  {path}" for path in found))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
