#!/usr/bin/env python3
"""Read and append the automated review ledger on its own branch.

The ledger is `ledger.jsonl` on branch `review-ledger` of `origin`. That branch holds only the
ledger, so ledger commits do not touch kuluu-main, CI or the triage. A fresh clone can use it.

  python3 scripts/review_ledger.py show            print the ledger
  python3 scripts/review_ledger.py last-head       print the newest reviewed commit
  python3 scripts/review_ledger.py append < rows   append JSON rows (one per line) and push

Each row is a JSON object with at least `time` (ISO 8601 with offset) and `cost_usd`.
A row with `head` moves the reviewed position. `append` never force-pushes: when another run
pushed first, it fetches the new ledger, appends again and retries.
"""
import argparse
import datetime
import json
import subprocess
import sys

REMOTE, BRANCH, FILE = "origin", "review-ledger", "ledger.jsonl"
REF = f"refs/remotes/{REMOTE}/{BRANCH}"
ATTEMPTS = 5
AUTHOR = ["-c", "user.name=Claude", "-c", "user.email=noreply@anthropic.com"]


def git(*args, stdin=None, check=True):
    return subprocess.run(["git", *AUTHOR, *args], input=stdin, check=check, capture_output=True, text=True)


def fetch():
    git("fetch", "-q", REMOTE, f"+refs/heads/{BRANCH}:{REF}")


def read():
    """The ledger text at the fetched branch tip."""
    return git("show", f"{REF}:{FILE}").stdout


def rows(text):
    return [json.loads(line) for line in text.splitlines() if line.strip()]


def last_head(text):
    for row in reversed(rows(text)):
        if row.get("head"):
            return row["head"]
    sys.exit("the ledger has no row with a head")


def last_review_time(text):
    """The `time` of the newest row, as ISO 8601 text, or None for an empty ledger.

    `last_head` moves only when a run defers no unit, so it can lie many runs back.
    """
    return max((row["time"] for row in rows(text)), key=datetime.datetime.fromisoformat, default=None)


def validate(line):
    row = json.loads(line)
    if not isinstance(row, dict):
        raise ValueError(f"not a JSON object: {line}")
    if datetime.datetime.fromisoformat(row["time"]).tzinfo is None:
        raise ValueError(f"time has no UTC offset: {row['time']}")
    float(row["cost_usd"])
    return json.dumps(row, separators=(",", ":"))


def commit(text, parent, message):
    blob = git("hash-object", "-w", "--stdin", stdin=text).stdout.strip()
    tree = git("mktree", stdin=f"100644 blob {blob}\t{FILE}\n").stdout.strip()
    return git("commit-tree", tree, "-p", parent, "-m", message).stdout.strip()


def append(new_lines):
    new = "".join(validate(line) + "\n" for line in new_lines if line.strip())
    if not new:
        sys.exit("no rows on standard input")
    for _ in range(ATTEMPTS):
        fetch()
        parent = git("rev-parse", REF).stdout.strip()
        text = read()
        if text and not text.endswith("\n"):
            text += "\n"
        count = new.count("\n")
        sha = commit(text + new, parent, f"Ledger: add {count} review row{'s' if count != 1 else ''}")
        pushed = git("push", "-q", REMOTE, f"{sha}:refs/heads/{BRANCH}", check=False)
        if pushed.returncode == 0:
            print(f"appended {count} row{'s' if count != 1 else ''}; {BRANCH} is at {sha[:12]}")
            return
        if "[rejected]" not in pushed.stderr and "fetch first" not in pushed.stderr:
            sys.exit(f"push failed:\n{pushed.stderr.strip()}")
    sys.exit(f"gave up after {ATTEMPTS} attempts; other runs keep pushing the ledger")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["show", "last-head", "append"])
    args = parser.parse_args()
    if args.command == "append":
        append(sys.stdin.read().splitlines())
        return
    fetch()
    text = read()
    print(last_head(text) if args.command == "last-head" else text, end="" if args.command == "show" else "\n")


if __name__ == "__main__":
    main()
