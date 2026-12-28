#!/usr/bin/env python3
"""Return stale Bead claims of dead workers to open, and report stranded worktrees.

`claims` lists in_progress Beads whose assignee is a worker actor and shows no life:
  - no lease of the actor is alive (TTL and heartbeat rules of lease_reap.py),
  - no client of the actor runs, and no process names the actor,
  - the Bead has no update or heartbeat within `--grace` (default 2 h).
`--apply` sets each one to open and unassigned. The note keeps the old assignee, the reason, and
the last `Next check:` text. A guard on the old assignee stops the write when another actor
claimed the Bead in between.

A worker actor ends in `-w<digits>`, for example survey-5ef9-w25. A human or a session actor is
never reaped, unless `--owner` or `--owner-prefix` names it. An address with `@` never is.
A claim with no assignee is only listed; `--include-unassigned` reopens it.

`worktrees` lists git worktrees whose branch holds commits that main lacks, with an owner hint,
the last commit date, and whether the tree is clean. `--prune-merged` removes each worktree that
is clean, unlocked, unused, and fully merged into main. It first moves the worktree's ignored files to
build/worktree-archive/<branch> in the main checkout. It never forces and never deletes a branch.

`tidy` runs `worktrees --prune-merged --include-equivalent --retire-unmerged-after 7d` at most once an hour per host.
The goal loop in scripts/goal and the hourly storage LaunchAgent both call it, so the manual run is a fallback.
It writes build/flow/worktree-prune.log. `--include-equivalent` also prunes worktrees whose commits main holds as equal patches.
`--retire-unmerged-after` removes a clean, unlocked, unused worktree with unmerged commits after that idle time. It keeps
the branch, skips a detached HEAD, and appends a note to the Bead named in the last commit subject.
`--prune-merged` also keeps a worktree whose path or branch names the owner of a live lease, and one with
activity within `--min-age` (default 2 h): the newest of the directory, HEAD, and index mtimes and the last reflog entry.
A merged worktree that made commits of its own has done its work, so 1 h without activity is enough for it.

Run both as a dry run first. Run `claims` where `bd` reaches the Beads database; a linked
worktree may not, so pass `--bd-dir <main checkout>` there.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import lsof_deadline  # noqa: E402

WORKER = re.compile(r"-w\d+\Z")
NEXT_CHECK = re.compile(r"Next check:\s*(.+)", re.IGNORECASE)
BEAD_ID = re.compile(r"\bkuluu-next-[\w.]+")
DEFAULT_GRACE = 2 * 3600
# A new worktree has no commits ahead and is clean, and an agent's shell cwd resets, so lsof misses it.
DEFAULT_MIN_AGE = 2 * 3600
# A merged worktree with commits of its own is finished, not new.
WORKED_MIN_AGE = 3600
TIDY_MINUTES = 60
TIDY_ARGS = ["worktrees", "--prune-merged", "--include-equivalent", "--retire-unmerged-after", "7d"]


def run(cmd, cwd=ROOT):
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)


def parse_time(text):
    if not text:
        return None
    try:
        return datetime.fromisoformat(text.replace("Z", "+00:00")).astimezone(timezone.utc).timestamp()
    except ValueError:
        return None


def last_sign(issue):
    return max(filter(None, (parse_time(issue.get("updated_at")), parse_time(issue.get("heartbeat_at")))), default=0)


def is_worker(actor):
    return bool(actor) and "@" not in actor and bool(WORKER.search(actor))


def selected(actor, args):
    """Whether the filters let this actor be reaped. An explicit owner or prefix widens the actor kinds."""
    if not actor or "@" in actor:
        return False
    if args.owner or args.owner_prefix:
        return actor == args.owner or bool(args.owner_prefix and actor.startswith(args.owner_prefix))
    return is_worker(actor)


def last_next_check(notes):
    found = NEXT_CHECK.findall(notes or "")
    if not found:
        return None
    text = " ".join(found[-1].split())
    if len(text) <= 300:
        return text.rstrip(".")
    return text[:300].rsplit(" ", 1)[0].rstrip(".,;:") + " [...]"


def live_signs(issue, actor, now, grace, leases, clients, processes):
    """Reasons why the claim is alive; an empty list means dead."""
    signs = []
    last = last_sign(issue)
    if now - last < grace:
        signs.append(f"Bead updated {(now - last) / 60:.0f} min ago")
    expires = parse_time(issue.get("lease_expires_at"))
    if expires and expires > now:
        signs.append("Bead lease not expired")
    if actor in leases:
        signs.append(f"live lease {leases[actor][0]}")
    if actor in clients:
        signs.append(f"client pid {clients[actor]}")
    if any(actor in line for line in processes):
        signs.append("a process names the actor")
    return signs


def live_leases(L, grace, now):
    """{owner: [lease names]} for leases that show life under the reaper's rules."""
    import lease_reap
    live = {}
    with L.locked_state(L.lease_dir(), write=False) as state:
        for name, lease in state.items():
            if not lease_reap.lease_dead(name, lease, grace, now) and not L.launcher_gone(name, lease):
                live.setdefault(lease.get("owner", ""), []).append(name)
    return live


def registered_clients():
    import host_capacity
    running = host_capacity.running_clients()
    found = {}
    for pid, record in host_capacity.registered_clients(host_capacity.registry_directory()).items():
        if running.get(pid) == record.get("kind") and record.get("actor"):
            found[record["actor"]] = pid
    return found


def process_lines():
    return run(["ps", "-axo", "command="]).stdout.splitlines()


def claim_plan(issues, args, now, leases, clients, processes):
    """Split in_progress Beads into dead claims and kept claims with the reason for each."""
    dead, kept = [], []
    for issue in issues:
        actor = issue.get("assignee") or ""
        if not actor:
            if args.include_unassigned and now - last_sign(issue) >= args.grace:
                dead.append({"issue": issue, "actor": "", "reason": "no assignee and no update within the grace"})
            else:
                kept.append((issue, "no assignee; report only"))
            continue
        if not selected(actor, args):
            kept.append((issue, "not a worker actor" if not (args.owner or args.owner_prefix) else "outside the filter"))
            continue
        signs = live_signs(issue, actor, now, args.grace, leases, clients, processes)
        if signs:
            kept.append((issue, "; ".join(signs)))
        else:
            reason = (f"no live lease, client, or process for {actor}; "
                      f"no Bead update for {(now - last_sign(issue)) / 3600:.1f} h (last {issue.get('updated_at')})")
            dead.append({"issue": issue, "actor": actor, "reason": reason})
    return dead, kept


def reopen_command(item, today):
    issue, actor = item["issue"], item["actor"]
    note = (f"Claim by {actor or 'nobody'} returned to open by claim_reap.py on {today}: {item['reason']}. "
            f"Last next check: {last_next_check(issue.get('notes')) or 'none recorded'}.")
    command = ["bd", "update", issue["id"]]
    if actor:
        command += ["--if-assignee", actor]
    return command + ["--status", "open", "--assignee", "", "--append-notes", note]


def shell_word(word):
    return json.dumps(word) if word == "" or re.search(r"[^\w@%+=:,./-]", word) else word


def claims_command(args, *, runner=run, now=None, leases=None, clients=None, processes=None, out=print):
    now = time.time() if now is None else now
    cwd = args.bd_dir or ROOT
    result = runner(["bd", "list", "--status", "in_progress", "--limit", "0", "--json"], cwd=cwd)
    if result.returncode:
        out(f"bd list failed (exit {result.returncode}): {(result.stderr or '').strip()[-300:]}")
        return 4
    text = result.stdout
    issues = json.loads(text[text.find("["):] or "[]")
    if leases is None:
        import lease
        leases = live_leases(lease, args.grace, now)
    clients = registered_clients() if clients is None else clients
    processes = process_lines() if processes is None else processes
    dead, kept = claim_plan(issues, args, now, leases, clients, processes)
    out(f"In-progress claims: {len(issues)}; dead: {len(dead)}; kept: {len(kept)}")
    for issue, why in kept:
        out(f"  keep {issue['id']}  {issue.get('assignee') or '-'}: {why}")
    today = datetime.fromtimestamp(now, timezone.utc).strftime("%Y-%m-%d")
    failed = 0
    for item in dead:
        command = reopen_command(item, today)
        issue = item["issue"]
        out(f"  dead {issue['id']}  {item['actor'] or '-'}: {item['reason']}")
        out(f"    next check: {last_next_check(issue.get('notes')) or 'none recorded'}")
        if not args.apply:
            out("    would run: " + " ".join(shell_word(w) for w in command))
            continue
        done = runner(command, cwd=cwd)
        if done.returncode:
            failed += 1
            out(f"    failed (exit {done.returncode}; 13 means the assignee changed): {(done.stderr or '').strip()[-200:]}")
        else:
            out("    returned to open")
    if dead and not args.apply:
        out("Dry run. Re-run with --apply to return the dead claims to open.")
    return 3 if failed else 0


def parse_worktrees(text):
    entries, current = [], {}
    for line in text.splitlines() + [""]:
        if not line:
            if current:
                entries.append(current)
            current = {}
            continue
        key, _, value = line.partition(" ")
        current[key] = value or True
    return entries


# Ignored paths that hold no evidence. A name matches any component of a path; a path matches from the worktree root.
IGNORED_NOISE_NAMES = ("__pycache__", ".DS_Store", ".pytest_cache")
IGNORED_NOISE_PATHS = ("target", ".beads.gate.lock", ".beads/.local_version", ".beads/redirect", ".beads/last-touched")
ARCHIVE = "build/worktree-archive"
# Storage hygiene deletes an idle worktree's whole target/, with this tracked marker inside it.
TARGET_MARKER = "target/.metadata_never_index"
# Without optional locks, status does not rewrite the index, whose mtime counts as activity.
STATUS_COMMAND = ["git", "--no-optional-locks", "status", "--porcelain=v1", "-z", "--ignored"]


def ignored_noise(path):
    """Report whether an ignored path is build or tool noise rather than possible evidence."""
    path = path.rstrip("/")
    if any(part in IGNORED_NOISE_NAMES for part in path.split("/")):
        return True
    return any(path == noise or path.startswith(noise + "/") for noise in IGNORED_NOISE_PATHS)


def worktree_state(status):
    """Split the output of STATUS_COMMAND into (dirty, ignored paths that may hold evidence).

    Each entry is `XY <path>` ended by NUL. A rename or copy entry is followed by its source path.
    """
    dirty, kept = False, []
    fields = iter(status.split("\0"))
    for entry in fields:
        if not entry:
            continue
        code, path = entry[:2], entry[3:]
        if code[0] in "RC":
            next(fields, None)
        if code == "!!":
            if not ignored_noise(path):
                kept.append(path)
        elif entry != f" D {TARGET_MARKER}":
            dirty = True
    return dirty, kept


def inspect_worktrees(root, runner, busy):
    rows = []
    entries = parse_worktrees(runner(["git", "worktree", "list", "--porcelain"], cwd=root).stdout)
    main = os.path.realpath(root)
    for entry in entries:
        path = os.path.realpath(entry["worktree"])
        if path == main or "prunable" in entry or not os.path.isdir(path):
            continue
        head = entry.get("HEAD", "HEAD")
        ahead = int(runner(["git", "rev-list", "--count", f"main..{head}"], cwd=root).stdout.strip() or 0)
        # `git cherry` marks a commit whose patch main already holds with "-".
        cherry = runner(["git", "cherry", "main", head], cwd=root).stdout.splitlines()
        log = runner(["git", "log", "-1", "--format=%cI%x09%s", head], cwd=root).stdout.strip()
        date, _, subject = log.partition("\t")
        branch = entry.get("branch", "").removeprefix("refs/heads/") or "detached"
        dirty, ignored = worktree_state(runner(STATUS_COMMAND, cwd=path).stdout)
        rows.append({
            "path": entry["worktree"], "branch": branch, "ahead": ahead,
            "unique": sum(1 for line in cherry if line.startswith("+")), "date": date[:10],
            "clean": not dirty, "ignored": ignored,
            "locked": "locked" in entry,
            "busy": busy is None or any(cwd == path or cwd.startswith(path + os.sep) for cwd in busy),
            "hint": " ".join([branch] + sorted(set(BEAD_ID.findall(subject)))), "subject": subject[:80],
        })
    return rows


def archive_ignored(row, root):
    """Move a worktree's ignored files to build/worktree-archive/<branch> in the main checkout. Return the count.

    Scratch frames and logs may exist nowhere else, so the prune keeps them. Links to shared resources are not copied.
    """
    tree = Path(row["path"])
    try:
        import trial_timing
        trial_timing.migrate_strays(trial_timing.log_dir(), tree.parent)
    except Exception:  # timing rows that stay are archived with the rest
        pass
    target = Path(root) / ARCHIVE / row["branch"].replace("/", "_")
    moved = 0
    for name in row["ignored"]:
        source = tree / name.rstrip("/")
        if source.is_symlink() or not source.exists():
            continue
        place = target / name.rstrip("/")
        if place.exists():
            place = place.with_name(f"{place.name}.{int(time.time())}")
        place.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(source), str(place))
        moved += 1
    return moved


def running_executables(lines):
    """The path of each running program that was started by an absolute path.

    A client launched from a worktree's build runs with another cwd, so the cwd test alone misses it.
    """
    firsts = (line.split(None, 1)[0] for line in lines if line.strip())
    return {os.path.realpath(first) for first in firsts if first.startswith("/")}


def busy_directories():
    """The cwd and the program path of each process, or None when `lsof` gives no answer. None keeps every worktree."""
    try:
        output = lsof_deadline.lsof("-a", "-d", "cwd", "-Fn", wait=60.0).stdout
    except lsof_deadline.NoAnswer as error:
        print(f"claim_reap: {error}; every worktree counts as busy", file=sys.stderr)
        return None
    return ({os.path.realpath(line[1:]) for line in output.splitlines() if line.startswith("n")}
            | running_executables(process_lines()))


def head_reflog(git_dir):
    """The lines of a worktree's HEAD reflog, or none when it is unreadable."""
    try:
        return Path(git_dir, "logs", "HEAD").read_text(errors="replace").splitlines()
    except OSError:
        return []


def git_dir_of(path):
    try:
        return subprocess.run(["git", "rev-parse", "--absolute-git-dir"], cwd=path, capture_output=True,
                              text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def last_activity(path, clock=time.time):
    """Newest of the mtimes of the worktree directory, HEAD, and index and the time of the last HEAD reflog entry.

    An unreadable worktree counts as active now. The mtime of `logs/HEAD` is no sign of use: a repository-wide
    reflog expiry, which `git gc` runs, rewrites that file in every worktree.
    """
    git_dir = git_dir_of(path)
    if git_dir is None:
        return clock()
    times = []
    for item in (path, f"{git_dir}/HEAD", f"{git_dir}/index"):
        try:
            times.append(os.stat(item).st_mtime)
        except OSError:
            continue
    entry = re.search(r"> (\d+) [+-]\d{4}\t", (head_reflog(git_dir) or [""])[-1])
    if entry:
        times.append(int(entry[1]))
    return max(times) if times else clock()


def made_commits(path):
    """Whether a commit was made in this worktree, by its HEAD reflog."""
    git_dir = git_dir_of(path)
    return git_dir is not None and any("\tcommit" in line for line in head_reflog(git_dir))


def lease_owner_names():
    """Owners of live leases on this host. A worktree that names one of them is in use."""
    try:
        import lease
        live = live_leases(lease, DEFAULT_GRACE, time.time())
    except Exception:  # without the lease store the guard cannot tell, so the caller keeps every worktree
        return None
    return {owner for owner in live if owner}


def leased_by(row, owners):
    """The live lease owner whose name appears in the worktree path or branch, or None.

    A coordinator's name does not hold its workers' worktrees: `implement-e684` does not match
    `implement-e684-w4`, and `implement-e684-w4` does not match `implement-e684-w43`.
    """
    text = f"{row['path']} {row['branch']}"
    return next((owner for owner in sorted(owners)
                 if re.search(re.escape(owner) + r"(?!\w|-[a-z]\d)", text)), None)


def worktrees_command(args, *, runner=run, root=ROOT, busy=None, out=print, owners=None, activity=last_activity,
                      clock=time.time, archive=archive_ignored, worked=made_commits):
    rows = inspect_worktrees(root, runner, busy_directories() if busy is None else busy)
    retire_after = getattr(args, "retire_unmerged_after", 0)
    # A dry run applies the same guards, so it lists only what a real run would remove.
    owners = lease_owner_names() if owners is None else owners
    min_age = getattr(args, "min_age", DEFAULT_MIN_AGE)
    for row in rows:
        # Unknown lease state (None) keeps every worktree rather than removing one a live session holds.
        row["leased"] = True if owners is None else bool(leased_by(row, owners))
        row["idle"] = clock() - activity(row["path"])
        limit = min(min_age, WORKED_MIN_AGE) if not row["ahead"] and worked(row["path"]) else min_age
        row["recent"] = limit > 0 and row["idle"] < limit
    merged = [r for r in rows if not r["ahead"]]
    # Commits ahead of main whose patches main holds, as after a cherry-pick or squash, strand no work.
    equivalent = [r for r in rows if r["ahead"] and not r["unique"]]
    stranded = [r for r in rows if r["ahead"] and r["unique"]]
    out(f"Worktrees: {len(rows)}; unmerged work: {len(stranded)}; commits only as equivalent patches in main: "
        f"{len(equivalent)}; merged: {len(merged)}")
    for row in sorted(stranded + (equivalent if args.verbose else []), key=lambda r: r["date"]):
        kind = "unmerged" if row["unique"] else "equivalent"
        out(f"  {kind} {row['path']}  [{row['branch']}]  ahead {row['ahead']}, {row['unique']} patches not in main  "
            f"last {row['date']}  {'clean' if row['clean'] else 'DIRTY'}{'  busy' if row['busy'] else ''}"
            f"{'  locked' if row['locked'] else ''}{'  ignored files: ' + ', '.join(row['ignored'][:3]) if row['ignored'] else ''}  owner {row['hint']}  \"{row['subject']}\"")
    candidates = merged + (equivalent if args.include_equivalent else [])
    removable = [r for r in candidates if r["clean"] and not r["locked"] and not r["busy"]
                 and not r.get("leased") and not r.get("recent")]
    held = [r for r in removable if r["ignored"]]
    if held:
        out(f"Ignored files move to {ARCHIVE}/<branch> before the removal: {len(held)}")
        for row in held:
            out(f"  ignored files {row['path']}: {', '.join(row['ignored'][:3])}")
    out(f"Clean, unlocked, unused, and merged{' or equivalent' if args.include_equivalent else ''}: {len(removable)}")
    failed = 0
    for row in removable:
        out(f"  {'removing' if args.prune_merged else 'would remove'} {row['path']}  [{row['branch']}]")
        if args.prune_merged:
            if row["ignored"]:
                try:
                    archive(row, root)
                except OSError as error:
                    failed += 1
                    out(f"    kept: archive failed: {error}")
                    continue
            runner(["git", "checkout", "--", TARGET_MARKER], cwd=row["path"])
            done = runner(["git", "worktree", "remove", row["path"]], cwd=root)
            if done.returncode:
                failed += 1
                out(f"    failed: {(done.stderr or '').strip()[-200:]}")
    if retire_after:
        failed += retire_unmerged(stranded, args, retire_after, runner, root, out, archive)
    if (removable or retire_after) and not args.prune_merged:
        out("Report only. Re-run with --prune-merged to remove these worktrees. Branches stay.")
    return 3 if failed else 0


def retire_unmerged(stranded, args, retire_after, runner, root, out, archive):
    """Remove each stale unmerged worktree and keep its branch. Return the number of failures.

    A detached HEAD has no branch to hold its commits, so that worktree stays.
    """
    stale = [r for r in stranded if r["branch"] != "detached" and r["clean"] and not r["locked"] and not r["busy"]
             and not r.get("leased") and r["idle"] >= retire_after]
    out(f"Clean, unlocked, unused, and idle {retire_after / 86400:.1f} days with unmerged work: {len(stale)}")
    failed = 0
    for row in stale:
        beads = BEAD_ID.findall(row["hint"])
        label = (f"[{row['branch']}], {row['ahead']} commits, "
                 f"{'Bead ' + ', '.join(beads) if beads else 'no Bead id'}; the branch stays")
        out(f"  {'retiring' if args.prune_merged else 'would retire'} {row['path']}  {label}")
        if not args.prune_merged:
            continue
        if row["ignored"]:
            try:
                archive(row, root)
            except OSError as error:
                failed += 1
                out(f"    kept: archive failed: {error}")
                continue
        runner(["git", "checkout", "--", TARGET_MARKER], cwd=row["path"])
        done = runner(["git", "worktree", "remove", row["path"]], cwd=root)
        if done.returncode:
            failed += 1
            out(f"    failed: {(done.stderr or '').strip()[-200:]}")
            continue
        note = (f"Worktree {row['path']} was retired by claim_reap.py after {row['idle'] / 86400:.0f} days idle. "
                f"Branch {row['branch']} keeps {row['ahead']} commits. Check it out again to continue.")
        for bead in beads:
            try:
                runner(["bd", "update", bead, "--append-notes", note], cwd=root)
            except OSError:  # the note is a courtesy; the prune goes on
                out(f"    no note on {bead}: bd not available")
    return failed


def tidy(root=None, *, command=worktrees_command):
    """Prune finished worktrees at most once an hour per host. Write the report to build/flow/worktree-prune.log."""
    import build_storage
    import stamp_due
    root = Path(root or build_storage.PRIMARY)
    flow = root / "build" / "flow"
    if not stamp_due.due(flow / ".worktree-prune", TIDY_MINUTES):
        return 0
    with open(flow / "worktree-prune.log", "w") as log:
        return command(build_parser().parse_args(TIDY_ARGS), root=root,
                       out=lambda line: print(line, file=log, flush=True))


def seconds(text):
    import lease_reap
    return lease_reap.seconds(text)


def build_parser():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="pass_name", required=True)
    claims = sub.add_parser("claims", help="Return dead workers' in_progress claims to open.")
    claims.add_argument("--grace", type=seconds, default=DEFAULT_GRACE,
                        help="A claim is dead after this long without a Bead update (default 2h).")
    claims.add_argument("--owner", help="Reap this exact actor, even if it is not a worker actor.")
    claims.add_argument("--owner-prefix", help="Reap every actor with this prefix, e.g. survey-5ef9-w.")
    claims.add_argument("--include-unassigned", action="store_true", help="Also reopen stale claims with no assignee.")
    claims.add_argument("--bd-dir", type=Path, help="Run bd from this checkout.")
    claims.add_argument("--apply", action="store_true", help="Run the bd writes. The default prints them.")
    trees = sub.add_parser("worktrees", help="Report stranded worktrees.")
    trees.add_argument("--prune-merged", action="store_true",
                       help="Remove clean worktrees that main fully contains, after archiving their ignored files. "
                            "Never forces, never deletes a branch.")
    trees.add_argument("--min-age", type=seconds, default=DEFAULT_MIN_AGE,
                       help="With --prune-merged, keep a worktree with activity within this time (default 2h).")
    trees.add_argument("--include-equivalent", action="store_true",
                       help="Also prune clean worktrees whose every commit has an equal patch in main. The branch stays.")
    trees.add_argument("--retire-unmerged-after", type=seconds, default=0,
                       help="Also remove clean, unlocked, unused worktrees with unmerged commits and no activity for this "
                            "long, for example 7d. The branch stays. 0 disables (default).")
    trees.add_argument("--verbose", action="store_true", help="List the worktrees with equivalent patches too.")
    sub.add_parser("tidy", help="Prune finished worktrees, at most once an hour per host.")
    return parser


def main(argv=None):
    args = build_parser().parse_args(argv)
    if args.pass_name == "tidy":
        return tidy()
    return claims_command(args) if args.pass_name == "claims" else worktrees_command(args)


if __name__ == "__main__":
    sys.exit(main())
