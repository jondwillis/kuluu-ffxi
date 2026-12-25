#!/usr/bin/env python3
"""Split new hub commits into review units and choose a review depth for each one.

The triage costs no model tokens. It reads git only.

  python3 scripts/review_triage.py [--base SHA] [--head REF] [--ledger PATH] [--day-cap USD] [--week-cap USD]
                                   [--runs-left N]

A unit is the commits of one worker merge, or the commits that name one Bead, or one other commit.
The depth of a unit is `none`, `quick` or `deep`, by the rules in REVIEW.md.
The ledger is read from the `review-ledger` branch (scripts/review_ledger.py) unless --ledger names a file.
Without --base, the review starts after the newest `head` in the ledger.
A unit's `doc_splits` lists places where it added or removed code right after a kept `///` doc comment,
for the reviewer to check that each doc still sits on its own item.
A unit that has a `quick` or `deep` row in the ledger is already reviewed, and the output leaves it out.
A day is a Pacific calendar day. A run gets an equal share of what is left of the day: the day
budget left, divided by the runs left in the day (this run and the later RUN_SLOTS).
Units that do not fit the run's share are `deferred`; deep units go first.
Write a new `head` row only when no unit is deferred, so that deferred units stay in the next range.
The output is one JSON object on standard output.
"""
import argparse
import datetime
import json
from pathlib import Path
import re
import subprocess
import sys
from zoneinfo import ZoneInfo

import review_ledger

# Estimated model cost of one review in US dollars. Replace them with measured values from the ledger.
COST = {"none": 0.0, "quick": 0.45, "deep": 3.50}
# The budget day is a calendar day in this zone, where the reviews are scheduled.
BUDGET_ZONE = ZoneInfo("America/Los_Angeles")
# The start times (hour, minute) in BUDGET_ZONE of the scheduled review runs.
RUN_SLOTS = ((9, 43), (14, 43), (20, 43))
# A unit with more changed Rust lines than this gets a deep review.
DEEP_RUST_LINES = 800
# A Rust change smaller than this, outside the high-risk paths, gets no model review.
TRIVIAL_RUST_LINES = 3

HIGH_RISK = re.compile(
    r"^(ffxi-proto/|ffxi-event/|lsb-scrape/|kuluu-session/src/(session/|state\.rs|map_client\.rs|wire_translate\.rs|event_dialog\.rs)"
    r"|scripts/(hub_push|cargo|cargo_provenance|build_storage)\.py$|\.githooks/|\.github/|reference/)"
    r"|(^|/)build\.rs$"
)
# Paths that hold data, records or prose. A unit that changes only these gets no model review.
DATA_ONLY = re.compile(r"\.(json|jsonl|csv|tsv|md|txt|png|svg|toml\.lock)$|^(artifacts|docs|\.beads)/|(^|/)Cargo\.lock$")
TEST_PATH = re.compile(r"(^|/)tests?(/|\.rs$)|_tests?\.rs$|(^|/)test_[^/]*\.py$")
BEAD = re.compile(r"^Bead:\s*(\S+)\s*$", re.M)
BEAD_IN_TEXT = re.compile(r"\b(kuluu-next-[a-z0-9]+(?:\.[0-9]+)*)\b")
WORKER_MERGE = re.compile(r"^Merge branch '(worktree-agent-[0-9a-f]+|[A-Za-z][\w.-]*-w\d+)'")
UNSAFE = re.compile(r"^\+.*\bunsafe\b")
OUTER_DOC = re.compile(r"^\s*///")
# A line that is not code: blank, a comment or an attribute.
NOT_CODE = re.compile(r"^\s*($|//|#!?\[)")
HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)")


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def commits(base, head):
    """Non-merge commits in base..head, oldest first."""
    return git("rev-list", "--reverse", "--no-merges", f"{base}..{head}").split()


def worker_owner(base, head):
    """Map each commit to the worker merge that brought it in."""
    owner = {}
    for line in git("log", "--merges", "--format=%H %P%x09%s", f"{base}..{head}").splitlines():
        heads, subject = line.split("\t", 1)
        merge, *parents = heads.split()
        found = WORKER_MERGE.match(subject)
        if not found or len(parents) < 2:
            continue
        for sha in git("rev-list", "--no-merges", f"{parents[0]}..{parents[1]}").split():
            owner.setdefault(sha, found.group(1))
    return owner


def bead_of(message):
    trailer = BEAD.findall(message)
    if trailer:
        return trailer[0]
    found = BEAD_IN_TEXT.search(message)
    return found.group(1) if found else None


def numstat(sha):
    files = []
    for line in git("show", "--format=", "--numstat", sha).splitlines():
        added, deleted, path = line.split("\t", 2)
        lines = 0 if added == "-" else int(added) + int(deleted)
        files.append((path, lines))
    return files


def doc_splits(diff):
    """Places where a diff adds or removes code right after a kept `///` doc comment.

    Code added there sits between the doc and the item it documented; code removed there leaves the doc on the item
    that follows. Either way the doc may now describe the wrong item. Returns "path:line what" strings.
    """
    found, path, line = [], None, 0
    rows = diff.splitlines()
    for i, row in enumerate(rows):
        if row.startswith("+++ "):
            path = row[6:] if row.startswith("+++ b/") else None
            continue
        hunk = HUNK.match(row)
        if hunk:
            line = int(hunk.group(1))
            continue
        if row.startswith(" ") and path and path.endswith(".rs") and OUTER_DOC.match(row[1:]):
            run = []
            for after in rows[i + 1:]:
                if after[:1] not in ("+", "-") or after.startswith(("+++ ", "--- ")):
                    break
                run.append(after)
            kinds = {after[0] for after in run}
            code = [after[1:].strip() for after in run if not NOT_CODE.match(after[1:])]
            if len(kinds) == 1 and code:
                what = "code added" if kinds == {"+"} else "code removed"
                found.append(f"{path}:{line + 1} {what} after a doc comment: {code[0][:60]}")
        if row.startswith((" ", "+")) and not row.startswith("+++ "):
            line += 1
    return found


def classify(files, unsafe_added):
    """Depth and reasons for a unit, from its (path, changed lines) list."""
    code = [(p, n) for p, n in files if not DATA_ONLY.search(p)]
    rust = sum(n for p, n in code if p.endswith(".rs"))
    risky = sorted({p for p, _ in code if HIGH_RISK.search(p) and not TEST_PATH.search(p)})
    reasons = []
    if risky:
        reasons.append("high-risk paths: " + ", ".join(risky[:5]))
    if unsafe_added:
        reasons.append("adds unsafe")
    if rust > DEEP_RUST_LINES:
        reasons.append(f"{rust} Rust lines")
    if reasons:
        return "deep", reasons, rust
    if not code:
        return "none", ["data, records or prose only"], rust
    if all(TEST_PATH.search(p) for p, _ in code):
        return "quick" if rust > TRIVIAL_RUST_LINES * 10 else "none", ["tests only"], rust
    if rust < TRIVIAL_RUST_LINES and not any(p.endswith(".py") for p, _ in code):
        return "none", [f"{rust} Rust lines"], rust
    return "quick", [f"{rust} Rust lines"], rust


def units(base, head):
    owner = worker_owner(base, head)
    grouped = {}
    for sha in commits(base, head):
        message = git("show", "-s", "--format=%B", sha)
        key = owner.get(sha) or bead_of(message) or sha
        unit = grouped.setdefault(key, {"key": key, "commits": [], "names": [], "files": {}, "unsafe": False,
                                        "doc_splits": []})
        unit["commits"].append(sha)
        # Every key the commit can have had: its worker, its Bead, or itself.
        unit["names"].append(sorted({n for n in (owner.get(sha), bead_of(message), sha) if n}))
        for path, lines in numstat(sha):
            unit["files"][path] = unit["files"].get(path, 0) + lines
        diff = git("show", "--format=", sha)
        unit["unsafe"] = unit["unsafe"] or any(UNSAFE.match(l) for l in diff.splitlines())
        unit["doc_splits"] += doc_splits(diff)
    result = []
    for unit in grouped.values():
        depth, reasons, rust = classify(list(unit["files"].items()), unit["unsafe"])
        result.append({"key": unit["key"], "commits": unit["commits"], "names": unit["names"],
                       "depth": depth, "reasons": reasons, "rust_lines": rust,
                       "files": len(unit["files"]), "doc_splits": unit["doc_splits"][:5]})
    return result


def reviewed(text):
    """Keys and commits of the units that have a quick or deep review row in the ledger."""
    done = set()
    for row in review_ledger.rows(text):
        if row.get("depth") in ("quick", "deep") and row.get("unit"):
            done.add(row["unit"])
            done.update(row.get("commits", []))
    return done


def is_reviewed(unit, done):
    """True when each commit of the unit was reviewed under one of its keys.

    The grouping rules can change, so a commit counts as reviewed when its worker,
    its Bead or its own hash names a reviewed unit.
    """
    return unit["key"] in done or all(any(n in done for n in names) for names in unit["names"])


def spent(text, now):
    """Estimated spend today and in the last seven days, from the ledger text."""
    day = week = 0.0
    for entry in review_ledger.rows(text):
        when = datetime.datetime.fromisoformat(entry["time"])
        if when.tzinfo is None:
            when = when.replace(tzinfo=datetime.timezone.utc)
        cost = float(entry.get("cost_usd", 0))
        if now - when < datetime.timedelta(days=7):
            week += cost
        if when.astimezone(BUDGET_ZONE).date() == now.astimezone(BUDGET_ZONE).date():
            day += cost
    return day, week


def runs_left(now):
    """This run and the scheduled runs later in the same budget day."""
    local = now.astimezone(BUDGET_ZONE)
    return 1 + sum(1 for hour, minute in RUN_SLOTS if (hour, minute) > (local.hour, local.minute))


def budget(found, day_left, week_left, runs=1):
    room = min(day_left / max(runs, 1), week_left)
    order = sorted(found, key=lambda u: (u["depth"] != "deep", -u["rust_lines"]))
    for unit in order:
        cost = COST[unit["depth"]]
        if cost and cost > room:
            unit["deferred_from"] = unit["depth"]
            unit["depth"] = "deferred"
            continue
        room -= cost
    return room


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--base", help="the last reviewed commit; default: the newest head in the ledger")
    parser.add_argument("--head", default="origin/kuluu-main")
    parser.add_argument("--ledger", type=Path, help="a ledger file; default: the review-ledger branch")
    parser.add_argument("--day-cap", type=float, default=75.0)
    parser.add_argument("--week-cap", type=float, default=500.0)
    parser.add_argument("--runs-left", type=int, help="runs left today, this one included; default: from RUN_SLOTS")
    args = parser.parse_args()
    now = datetime.datetime.now(datetime.timezone.utc)
    if args.ledger:
        text = args.ledger.read_text() if args.ledger.exists() else ""
    else:
        review_ledger.fetch()
        text = review_ledger.read()
    base = args.base or review_ledger.last_head(text)
    done = reviewed(text)
    every = units(base, args.head)
    found = [unit for unit in every if not is_reviewed(unit, done)]
    for unit in found:
        del unit["names"]
    day, week = spent(text, now)
    runs = args.runs_left or runs_left(now)
    left = budget(found, args.day_cap - day, args.week_cap - week, runs)
    head = git("rev-parse", args.head).strip()
    json.dump({"base": base, "head": head, "spent_today_usd": round(day, 2),
               "spent_week_usd": round(week, 2), "runs_left_today": runs,
               "budget_left_after_usd": round(left, 2),
               "already_reviewed": len(every) - len(found), "units": found}, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
