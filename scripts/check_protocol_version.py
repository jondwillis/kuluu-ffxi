#!/usr/bin/env python3
"""Check the kuluu-snapshot PROTOCOL_VERSION bookkeeping without a build.

usage: check_protocol_version.py                       check the working tree
       check_protocol_version.py --branches BASE TIP... report tips that each changed the version, or reuse BASE's

The tree check needs three agreeing facts in kuluu-snapshot/src/lib.rs:
exactly one `// vN:` history comment names PROTOCOL_VERSION, none is higher,
and the pin test's `const VERSION` equals PROTOCOL_VERSION.
Two parallel branches that both bump the version leave a repeated N after a hand-resolved merge.
This check finds that in a second. The pin test finds it after a long compile.

The merge rule: the coordinator runs `--branches` before merging a batch. When two or more tips changed
the version, merge them one at a time. After each merge after the first, renumber the later
branch's `// vN:` line, PROTOCOL_VERSION, and the pin test `VERSION` to the next free number.
Workers still bump the version for a layout change. The coordinator renumbers on collision.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = "kuluu-snapshot/src/lib.rs"
CONST = re.compile(r"^pub const PROTOCOL_VERSION: u32 = (\d+);", re.M)
HISTORY = re.compile(r"^// v(\d+):", re.M)
PIN_LOOSE = re.compile(r"const VERSION: u32 = (\d+);(?:(?!\n    }\n).)*?assert_eq!\(PROTOCOL_VERSION, VERSION\)", re.S)


def version_of(text):
    found = CONST.search(text)
    return int(found.group(1)) if found else None


def problems(text):
    """Return the inconsistencies of one lib.rs text."""
    current = version_of(text)
    if current is None:
        return [f"{SOURCE} has no PROTOCOL_VERSION constant"]
    out = []
    numbers = list(map(int, HISTORY.findall(text)))
    # v49 repeats in old history, so only the newest numbers are held to uniqueness.
    if numbers.count(current) != 1:
        out.append(f"the history has {numbers.count(current)} `// v{current}:` comments, not one")
    if numbers and max(numbers) > current:
        out.append(f"history comment v{max(numbers)} is above PROTOCOL_VERSION {current}")
    pin = PIN_LOOSE.search(text)
    if pin is None:
        out.append("pin test with `assert_eq!(PROTOCOL_VERSION, VERSION)` not found")
    elif int(pin.group(1)) != current:
        out.append(f"pin test VERSION is {pin.group(1)} but PROTOCOL_VERSION is {current}")
    return out


def git_text(rev, root=ROOT):
    result = subprocess.run(["git", "show", f"{rev}:{SOURCE}"], cwd=root, capture_output=True, text=True)
    return result.stdout if result.returncode == 0 else ""


def merge_base(base, tip, root=ROOT):
    result = subprocess.run(["git", "merge-base", base, tip], cwd=root, capture_output=True, text=True, check=True)
    return result.stdout.strip()


def bumpers(base, tips, root=ROOT):
    """Return {tip: version} for each tip whose PROTOCOL_VERSION differs from its merge base with base."""
    out = {}
    for tip in tips:
        before = version_of(git_text(merge_base(base, tip, root), root))
        after = version_of(git_text(tip, root))
        if after != before:
            out[tip] = after
    return out


def behind_base(base, changed, root=ROOT):
    """Return the tips in `changed` whose new version is not above the version `base` has now.

    Such a tip forked before the base's own bump, so it collides with the base, not with another tip.
    """
    current = version_of(git_text(base, root))
    if current is None:
        return []
    return [tip for tip, number in changed.items() if number is not None and number <= current]


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if argv and argv[0] == "--branches":
        if len(argv) < 3:
            print("usage: check_protocol_version.py --branches BASE TIP...", file=sys.stderr)
            return 2
        changed = bumpers(argv[1], argv[2:])
        for tip, number in changed.items():
            print(f"{tip}: PROTOCOL_VERSION {number}")
        if len(changed) > 1:
            print("protocol collision: merge these tips one at a time and renumber each later one", file=sys.stderr)
            return 1
        stale = behind_base(argv[1], changed)
        if stale:
            print(f"protocol collision: {', '.join(stale)} bumped to a number that {argv[1]} already uses; "
                  "renumber after the merge", file=sys.stderr)
            return 1
        return 0
    found = problems((ROOT / SOURCE).read_text())
    for line in found:
        print(f"check_protocol_version: {line}", file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
