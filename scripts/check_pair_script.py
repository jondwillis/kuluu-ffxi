#!/usr/bin/env python3
"""Check pair_drive JSON-line script files offline. Usage: check_pair_script.py FILE...

Parses every step, resolves each key on both sides, compiles wait and compare paths, and checks
chat line length. It never attaches to a client. Exit 0 when every file is clean, 1 otherwise.
"""
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pair_drive as pd  # noqa: E402

VERBS = {"key", "chat", "text", "reset", "sleep", "state", "wait", "capture", "compare", "golden",
         "menu_goto", "font_color_set", "walk", "note"}
# State paths that do not exist live. Use zone.id or zone_id, and player.position or published_self_pose.pos.
# Kuluu chat comes from the agent event stream, so chat_log is not a key-drive path.
NONEXISTENT = re.compile(r"\bplayer\.zone\b|\bplayer\.pos\b|\bchat_log\b")
NEEDS = {"key": "keys", "chat": "line", "text": "text", "sleep": "s", "state": None, "wait": "expr",
         "capture": "name", "compare": "paths", "golden": "name", "menu_goto": "label"}


def check_step(step):
    verb = step["do"]
    if verb not in VERBS:
        raise ValueError(f"unknown verb {verb!r}")
    if step.get("side", "both") not in ("ref", "kuluu", "both"):
        raise ValueError("bad side")
    need = NEEDS.get(verb)
    if need and need not in step:
        raise ValueError(f"{verb} needs {need!r}")
    side = step.get("side", "both")
    for key in step.get("keys", []):
        if side != "kuluu":
            pd.ref_key(key)
        if side != "ref":
            pd.kuluu_key(key)
    if verb == "chat":
        pd.check_line(step["line"])
    if verb == "wait":
        pd.predicate(step["expr"])
        float(step["timeout"])
    if verb == "state" and step.get("path"):
        pd.predicate(step["path"])
    if verb == "compare":
        for spec in step["paths"]:
            pd.parse_path_spec(spec)
    if verb == "sleep":
        float(step["s"])


def check_file(path):
    problems, steps = [], 0
    for number, raw in enumerate(Path(path).read_text().splitlines(), 1):
        raw = raw.strip()
        if not raw or raw.startswith("#"):
            continue
        steps += 1
        for match in NONEXISTENT.finditer(raw):
            problems.append(f"{path}:{number}: nonexistent state path {match.group(0)!r}")
        try:
            check_step(json.loads(raw))
        except (ValueError, KeyError, TypeError, pd.DriveError) as err:
            problems.append(f"{path}:{number}: {err!r}")
    return steps, problems


def main(argv):
    bad = 0
    for path in argv:
        steps, problems = check_file(path)
        print(f"{path}: {steps} steps, {len(problems)} problems")
        for line in problems:
            print("  " + line)
        bad += len(problems)
    return 1 if bad or not argv else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
