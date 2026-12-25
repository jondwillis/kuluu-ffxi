#!/usr/bin/env python3
"""Report, and optionally repair, stale shared state left by agent sessions.

Checks:
  stale claims     in_progress Beads with no update within --stale-hours whose
                   assignee holds no active lease. --apply resets them to open.
                   Open Beads that keep such an assignee count too: next_batch.py
                   skips a Bead that another actor holds. --apply clears the assignee.
  blocked, free    Beads with status blocked whose `blocks` dependencies are all
                   closed. Parent and `relates-to` links do not block, so they
                   are ignored. Report only; the agent decides what to do.
  closure text     open Beads whose acceptance forbids closure before a paired run.
                   A Bead closes on its tests and a Kuluu check; the re-trial pass
                   scores its rows later. Report only; the owner rewrites the text.
  merged worktrees registered worktrees with no commits ahead of main, no local
                   changes, no lock, and no process using them as its working
                   directory. --apply runs `claim_reap.py worktrees --prune-merged`,
                   which archives their ignored files first; branches stay.
  missing worktrees registrations whose directory is gone, such as removed /tmp
                   worktrees. --apply runs `git worktree prune`.

Run it at the start of a survey or implement session. Closing Beads that look
finished needs judgment, so the script never closes anything.
"""

import argparse
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import lease  # noqa: E402
import lsof_deadline  # noqa: E402


PAIRED = r"(?:paired|re-?trial|both clients|frames? match)"
# "Do not close until the paired frames match" and "Close only after a fresh paired run".
# "Close after tests and a Kuluu check; the re-trial scores the row" is the rule and does not match.
CLOSURE_CONFLICT = re.compile(
    rf"(?:do not|don't|never|must not|cannot) close\b[^.;\n]{{0,80}}\b{PAIRED}"
    rf"|\bclose only (?:after|once|when)\b[^.;\n]{{0,120}}\b{PAIRED}", re.IGNORECASE)


def closure_conflict(issue):
    """Return the phrase that makes closure wait for a paired run, or None."""
    match = CLOSURE_CONFLICT.search(issue.get("acceptance_criteria") or "")
    return match.group(0) if match else None


def closure_conflicts():
    found = []
    for status in ("open", "in_progress"):
        for issue in beads("list", "--status", status, "--limit", "0"):
            phrase = closure_conflict(issue)
            if phrase:
                found.append((issue, phrase))
    return found


def run(*cmd, cwd=ROOT, check=True):
    return subprocess.run(cmd, cwd=cwd, check=check, capture_output=True, text=True).stdout


def beads(*args):
    return json.loads(run("bd", *args, "--json") or "[]")


def parse_time(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00"))


def lease_owners():
    """Owners with a live lease. lease.py drops a session lease once its launcher on this machine exits."""
    with lease.locked_state(lease.lease_dir(), write=False) as state:
        return {item["owner"] for item in state.values()}


def is_stale_claim(issue, owners, cutoff):
    """An in_progress Bead is a claim with or without an assignee. An open Bead is a claim only with one."""
    holder = issue.get("assignee")
    if issue.get("status") == "open" and not holder:
        return False
    return parse_time(issue["updated_at"]) < cutoff and holder not in owners


def stale_claims(hours):
    cutoff = datetime.now(timezone.utc) - timedelta(hours=hours)
    owners = lease_owners()
    listed = (beads("list", "--status", "in_progress", "--limit", "0")
              + beads("list", "--status", "open", "--brief", "--limit", "0"))
    return [issue for issue in listed if is_stale_claim(issue, owners, cutoff)]


def release_commands(issue):
    """Return the bd commands that give a stale claim back. An open Bead keeps its status and loses the assignee."""
    holder = issue.get("assignee")
    if issue.get("status") == "open":
        note = (f"Assignee {holder} cleared by backlog_hygiene.py: the Bead was open, "
                f"with no update since {issue['updated_at']} and no active lease.")
        # The guard writes nothing when another actor took the Bead after the list call.
        return [["bd", "update", issue["id"], "--if-assignee", holder, "--assignee", "", "--append-notes", note]]
    return [["bd", "update", issue["id"], "--status", "open", "--assignee", "", "--force"],
            ["bd", "note", issue["id"], f"Claim by {holder} reset to open by backlog_hygiene.py: "
                                        f"no update since {issue['updated_at']} and no active lease."]]


def free_blocked():
    """Blocked Beads whose every `blocks` dependency is closed, from two list calls."""
    states = {issue["id"]: issue["status"] for issue in beads("list", "--all", "--limit", "0")}
    return [issue for issue in beads("list", "--status", "blocked", "--limit", "0")
            if all(states.get(blocker) == "closed" for blocker in blockers_of(issue))]


def blockers_of(issue):
    return [link["depends_on_id"] for link in issue.get("dependencies") or []
            if link.get("type") == "blocks" and link.get("issue_id") == issue["id"]]


def process_cwds():
    """The cwd of each process, or None when `lsof` gives no answer."""
    try:
        output = lsof_deadline.lsof("-a", "-d", "cwd", "-Fn", wait=60.0).stdout
    except lsof_deadline.NoAnswer:
        return None
    return {os.path.realpath(line[1:]) for line in output.splitlines() if line.startswith("n")}


def merged_worktrees():
    """Merged clean worktrees that no process uses, or None when the use of a worktree is unknown."""
    entries, current = [], {}
    for line in run("git", "worktree", "list", "--porcelain").splitlines() + [""]:
        if not line:
            if current:
                entries.append(current)
            current = {}
            continue
        key, _, value = line.partition(" ")
        current[key] = value or True
    main = os.path.realpath(ROOT)
    busy = process_cwds()
    if busy is None:
        return None
    found = []
    for entry in entries:
        path = os.path.realpath(entry["worktree"])
        if path == main or "locked" in entry or "prunable" in entry or not os.path.isdir(path):
            continue
        if any(cwd == path or cwd.startswith(path + os.sep) for cwd in busy):
            continue
        ahead = run("git", "rev-list", "--count", f"main..{entry['HEAD']}").strip()
        dirty = run("git", "status", "--porcelain", cwd=path, check=False).strip()
        if ahead == "0" and not dirty:
            found.append(entry)
    return found


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--stale-hours", type=float, default=36)
    parser.add_argument("--apply", action="store_true", help="Reset stale claims, remove merged worktrees, and prune missing ones.")
    args = parser.parse_args(argv)

    claims = stale_claims(args.stale_hours)
    print(f"Stale claims (no update for {args.stale_hours:g} h, no active owner lease): {len(claims)}")
    for issue in claims:
        print(f"  {issue['id']}  {issue['status']}  {issue.get('assignee')}  {issue['updated_at']}  {issue['title'][:70]}")
        if args.apply:
            # The claim has no owner lease and no recent update, so it is abandoned.
            for command in release_commands(issue):
                run(*command, check=issue["status"] != "open")

    blocked = free_blocked()
    print(f"Blocked Beads with no open blocking dependency (review: reopen or close): {len(blocked)}")
    for issue in blocked:
        print(f"  {issue['id']}  {issue['updated_at']}  {issue['title'][:70]}")

    conflicts = closure_conflicts()
    print(f"Acceptance text that makes closure wait for a paired run (owner: move it to the re-trial scenario): "
          f"{len(conflicts)}")
    for issue, phrase in conflicts:
        print(f"  {issue['id']}  {issue.get('assignee') or '-'}  \"{' '.join(phrase.split())[:80]}\"")

    trees = merged_worktrees()
    if trees is None:
        print("Merged clean worktrees: unknown (lsof gave no answer); none is removed.")
        trees = []
    else:
        print(f"Merged clean worktrees: {len(trees)}")
    for entry in trees:
        print(f"  {entry['worktree']}  {entry.get('branch', 'detached')}")
    if args.apply and trees:
        # `git worktree remove` deletes ignored files, and worker scratch frames there may exist nowhere else.
        # claim_reap.py archives them first and keeps leased or recently used trees.
        print(run(sys.executable, str(ROOT / "scripts" / "claim_reap.py"), "worktrees", "--prune-merged",
                  check=False).rstrip())

    # `git worktree prune --dry-run --verbose` lists the registrations on stderr.
    listed = subprocess.run(["git", "worktree", "prune", "--dry-run", "--verbose"],
                            cwd=ROOT, capture_output=True, text=True).stderr
    missing = [line for line in listed.splitlines() if line.startswith("Removing ")]
    print(f"Registered worktrees whose directory is gone: {len(missing)}")
    if args.apply and missing:
        run("git", "worktree", "prune")
        print("  pruned with `git worktree prune`")

    print("Epics with all children closed: run `bd epic close-eligible` after review.")
    if not args.apply and (claims or trees or missing):
        print("Dry run. Re-run with --apply to reset the claims, remove the worktrees, and prune registrations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
