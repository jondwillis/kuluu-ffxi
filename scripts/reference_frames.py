#!/usr/bin/env python3
"""Find and record the stored reference frame of each UI surface.

The index is docs/reference-frames-index.json:

    {"surfaces": {"<surface>": [<entry>, ...]}}

Surfaces are sorted by name and each entry is one line, so a change is a small
diff. An entry has these keys: path (below artifacts/), pin, game, settings,
date, record (a file below docs/, or "none"), note (what the frame shows).
Use "unrecorded" for a pin, game or settings value that no record states.

Only reference frames belong in the index. Frames stay in artifacts/; the
index holds paths and text. The tool reads no network and no shared volume.
A frame that this host does not have is a warning, because hosts hold
different artifacts.

    reference_frames.py find lobby title
    reference_frames.py add --surface lobby/title --path artifacts/<actor>/t.png \\
        --pin 4cb22de1 --game 30261102_0 --settings "baseline, 1280x720" \\
        --date 2026-12-25 --record docs/<record>.json --note "Cursor on Config"
    reference_frames.py check
    reference_frames.py merge    # during a Git merge that conflicts in the index
"""
import argparse
import datetime
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys

REPO = Path(__file__).resolve().parents[1]
DEFAULT_INDEX = REPO / "docs" / "reference-frames-index.json"
FIELDS = ("path", "pin", "game", "settings", "date", "record", "note")


class IndexError_(Exception):
    """A refused entry or an unreadable index."""


def main_checkout():
    """Return the checkout that holds artifacts/, also from a linked worktree."""
    try:
        common = subprocess.run(
            ["git", "-C", str(REPO), "rev-parse", "--path-format=absolute", "--git-common-dir"],
            capture_output=True, text=True, check=True, timeout=30,
        ).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return REPO
    return Path(common).parent if common else REPO


def load(index):
    if not index.exists():
        return {}
    try:
        return json.loads(index.read_text(encoding="utf-8"))["surfaces"]
    except (ValueError, KeyError, TypeError) as error:
        raise IndexError_(f"cannot read {index}: {error}") from error


def dump(surfaces):
    blocks = []
    for name in sorted(surfaces):
        rows = ",\n".join(
            "   " + json.dumps({key: entry[key] for key in FIELDS}, ensure_ascii=False)
            for entry in surfaces[name]
        )
        blocks.append(f"  {json.dumps(name)}: [\n{rows}\n  ]")
    body = ",\n".join(blocks)
    return '{\n "surfaces": {\n' + body + ("\n" if body else "") + " }\n}\n"


def check_path(path):
    parts = PurePosixPath(path).parts
    if "build" in parts or ".claude" in parts:
        raise IndexError_(f"refused: {path} is a build/ or .claude/worktrees/ path")
    if len(parts) < 2 or parts[0] != "artifacts" or ".." in parts:
        raise IndexError_(f"refused: {path} is not a relative path below artifacts/")
    return "/".join(parts)


def add_entry(surfaces, surface, entry):
    surface = surface.strip().lower()
    if not surface:
        raise IndexError_("refused: the surface name is empty")
    missing = [key for key in FIELDS if not str(entry.get(key, "")).strip()]
    if missing:
        raise IndexError_(f"refused: empty field {', '.join(missing)}")
    entry = dict(entry, path=check_path(entry["path"]))
    try:
        datetime.date.fromisoformat(entry["date"])
    except ValueError as error:
        raise IndexError_(f"refused: date {entry['date']} is not YYYY-MM-DD") from error
    record = entry["record"]
    if record != "none" and not record.startswith("docs/"):
        raise IndexError_(f'refused: record {record} is not below docs/ and not "none"')
    rows = surfaces.setdefault(surface, [])
    if any(row["path"] == entry["path"] for row in rows):
        raise IndexError_(f"refused: {surface} already has {entry['path']}")
    rows.append(entry)


def find(surfaces, words):
    """Return (surface, entry) pairs. Each word must occur in the name or note.

    A match on surface names wins, so that a surface name does not also list
    the frames that only mention it in a note.
    """
    words = [part for word in words for part in word.lower().split()]
    named = [
        (name, entry)
        for name in sorted(surfaces) if all(word in name for word in words)
        for entry in surfaces[name]
    ]
    if named:
        return named
    return [
        (name, entry)
        for name in sorted(surfaces)
        for entry in surfaces[name]
        if all(word in f"{name} {entry['note']}".lower() for word in words)
    ]


def check(surfaces, root):
    """Return one warning for each entry whose frame this host does not have."""
    return [
        f"warning: {name}: {entry['path']} is not on this host"
        for name in sorted(surfaces)
        for entry in surfaces[name]
        if not (root / entry["path"]).is_file()
    ]


def merge(ours, theirs):
    """Return ours plus each frame that only theirs lists under a surface.

    When both sides list a frame, ours stays. A frame that one side removed comes back.
    """
    merged = {name: list(rows) for name, rows in ours.items()}
    for name, rows in theirs.items():
        kept = merged.setdefault(name, [])
        known = {row["path"] for row in kept}
        kept.extend(row for row in rows if row["path"] not in known)
    return merged


def merge_sides(index):
    """Read both sides of an unresolved index from the Git stages."""
    sides = []
    for stage in (2, 3):
        result = subprocess.run(
            ["git", "-C", str(index.parent), "show", f":{stage}:./{index.name}"],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if result.returncode != 0:
            raise IndexError_(f"{index} has no merge conflict: {result.stderr.strip()}")
        sides.append(json.loads(result.stdout)["surfaces"])
    return sides


def parse_args(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--index", type=Path, default=DEFAULT_INDEX, help="index file")
    verbs = parser.add_subparsers(dest="verb", required=True)
    finder = verbs.add_parser("find", help="print the frames of a surface or word")
    finder.add_argument("words", nargs="+", help="surface name or words; all must match")
    adder = verbs.add_parser("add", help="add one reference frame")
    adder.add_argument("--surface", required=True, help="for example lobby/title")
    for key in FIELDS:
        adder.add_argument(f"--{key}", required=True)
    checker = verbs.add_parser("check", help="warn about frames that this host does not have")
    checker.add_argument("--root", type=Path, help="checkout that holds artifacts/ (default: the main checkout)")
    verbs.add_parser("merge", help="keep the frames of both sides of a conflicting Git merge")
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    try:
        if args.verb == "merge":
            surfaces = merge(*merge_sides(args.index.resolve()))
            args.index.write_text(dump(surfaces), encoding="utf-8")
            print(f"resolved: {args.index.name} - stage it and commit")
            return 0
        surfaces = load(args.index)
        if args.verb == "find":
            found = find(surfaces, args.words)
            if not found:
                print("none stored")
            for name, entry in found:
                print(f"{name}: {entry['path']}\n  {entry['note']}\n  {entry['date']}, pin {entry['pin']}, "
                      f"game {entry['game']}, {entry['settings']}; record {entry['record']}")
        elif args.verb == "add":
            add_entry(surfaces, args.surface, {key: getattr(args, key) for key in FIELDS})
            args.index.write_text(dump(surfaces), encoding="utf-8")
            print(f"added {args.path} to {args.surface}")
        else:
            warnings = check(surfaces, args.root or main_checkout())
            for line in warnings:
                print(line)
            total = sum(len(rows) for rows in surfaces.values())
            print(f"{total} entries, {len(surfaces)} surfaces, {len(warnings)} not on this host")
    except IndexError_ as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
