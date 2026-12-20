#!/usr/bin/env python3
"""Report which lowest workspace crate starts each compile cascade, from the compiler-cache event log.

Events come from `events.jsonl` and the rotated `events.jsonl.archive/*.zst` files in the cache
directory that `build_cache.cache_directory` names. Archives need `zstd` and are skipped without it.

Only compiles that ran count: results `miss` and `passthrough` of a workspace crate, with
`elapsed_ms` as the time spent. A hit restores output, so its `compile_time_ms` (time saved) is
ignored. Events of other crates, such as dependencies and build scripts, are not counted.

Events group by `session_id`. The lowest crate of a session is the compiled workspace crate whose
transitive workspace dependents, with itself, hold the most compile hours of that session. A depth
alone is not enough: a crate with no workspace dependencies, such as one only `kuluu` uses, cannot
start a cascade in `kuluu-render-windows`. Ties go to the least dependency depth, then the first
name in sort order. Depth is 0 for a crate without workspace dependencies, else one more than its
deepest workspace dependency. The graph comes from `cargo metadata --no-deps` path dependencies,
excluding dev-dependencies. `other` hours are compiles in the session that the lowest crate's
dependents do not hold. `multi-root` counts sessions with two or more compiled crates that have no
compiled workspace dependency. These are cold builds, such as a new worktree, or separate edits.
They are not one cascade, so read their row as a build total, not a cascade cost.

Known limit: one session can span several Cargo runs, so a cascade from an earlier run can be
attributed to a lower crate that a later run compiled.
"""

import argparse
from collections import defaultdict
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import shutil
import subprocess
import sys

from build_cache import cache_directory

COUNTED = ("miss", "passthrough")
REPORTED = ("kuluu", "kuluu-render-windows")


def parse_time(text):
    value = datetime.fromisoformat(text.replace("Z", "+00:00"))
    return value if value.tzinfo else value.replace(tzinfo=timezone.utc)


def workspace_edges(metadata):
    """Map each workspace package name to its sorted workspace dependencies, without dev-dependencies."""
    members = {package["name"]: package for package in metadata["packages"]}
    return {
        name: sorted({dep["name"] for dep in package["dependencies"]
                      if dep.get("path") and dep["name"] in members and dep.get("kind") != "dev"} - {name})
        for name, package in members.items()
    }


def workspace_dependents(metadata):
    """Map each workspace package name to the set of workspace packages that depend on it transitively."""
    edges = workspace_edges(metadata)
    direct = defaultdict(set)
    for name, deps in edges.items():
        for dep in deps:
            direct[dep].add(name)
    out = {}
    for name in edges:
        seen, todo = set(), list(direct[name])
        while todo:
            user = todo.pop()
            if user not in seen:
                seen.add(user)
                todo.extend(direct[user])
        out[name] = seen - {name}
    return out


def workspace_depths(metadata):
    """Map each workspace package name to its dependency depth among workspace packages."""
    edges = workspace_edges(metadata)
    depths, active = {}, set()

    def depth(name):
        if name in depths:
            return depths[name]
        if name in active:  # a cycle only through odd manifests; do not recurse forever
            return 0
        active.add(name)
        depths[name] = 1 + max((depth(dep) for dep in edges[name]), default=-1)
        active.discard(name)
        return depths[name]

    for name in edges:
        depth(name)
    return depths


def archive_events(path, since):
    if shutil.which("zstd") is None:
        return
    if datetime.fromtimestamp(path.stat().st_mtime, timezone.utc) < since:
        return
    done = subprocess.run(["zstd", "-dc", str(path)], capture_output=True, text=True, check=False)
    yield from done.stdout.splitlines()


def read_events(cache, since, until):
    """Yield counted compile events inside the window as dicts."""
    lines = []
    archive = cache / "events.jsonl.archive"
    if archive.is_dir():
        for path in sorted(archive.glob("*.zst")):
            lines.append(archive_events(path, since))
    live = cache / "events.jsonl"
    if live.is_file():
        lines.append(live.open(errors="replace"))
    for source in lines:
        for line in source:
            try:
                event = json.loads(line)
                stamp = parse_time(event["ts"])
            except (ValueError, KeyError, TypeError):
                continue
            if event.get("result") in COUNTED and since <= stamp < until:
                yield event


def lowest_crate(crates, depths, dependents):
    """Return the crate of `crates` (name to hours) whose dependents and itself hold the most hours."""
    def held(name):
        return sum(hours for other, hours in crates.items() if other == name or other in dependents[name])
    return min(crates, key=lambda name: (-held(name), depths[name], name))


def summarize(events, depths, dependents, worktrees_only=False):
    """Return the per-lowest-crate rows and the totals, in hours."""
    sessions = defaultdict(lambda: defaultdict(float))
    for event in events:
        crate = str(event.get("crate_name", "")).replace("_", "-")
        if crate not in depths or not event.get("session_id"):
            continue
        if worktrees_only and "/.claude/worktrees/" not in str(event.get("root", "")) + "/":
            continue
        sessions[event["session_id"]][crate] += event.get("elapsed_ms", 0) / 3_600_000
    rows = defaultdict(lambda: {"sessions": 0, "multi_root": 0, "hours": 0.0, "other": 0.0,
                                **{name: 0.0 for name in REPORTED}})
    for crates in sessions.values():
        lowest = lowest_crate(crates, depths, dependents)
        roots = [name for name in crates if not any(name in dependents[other] for other in crates)]
        row = rows[lowest]
        row["sessions"] += 1
        row["multi_root"] += len(roots) > 1
        row["hours"] += sum(crates.values())
        row["other"] += sum(hours for name, hours in crates.items() if name != lowest and name not in dependents[lowest])
        for name in REPORTED:
            row[name] += crates.get(name, 0.0)
    total = {"sessions": sum(row["sessions"] for row in rows.values()),
             "multi_root": sum(row["multi_root"] for row in rows.values()),
             "hours": sum(row["hours"] for row in rows.values()),
             "other": sum(row["other"] for row in rows.values()),
             **{name: sum(row[name] for row in rows.values()) for name in REPORTED}}
    ordered = sorted(rows.items(), key=lambda item: -item[1]["hours"])
    return [{"lowest_crate": name, "depth": depths[name], **row} for name, row in ordered], total


def share(part, whole):
    return f"{100 * part / whole:.1f}%" if whole else "-"


def render(rows, total):
    head = ["lowest crate", "depth", "sessions", "multi-root", "ws hours", "other h", "kuluu h", "render-windows h", "share"]
    table = [head]
    for row in rows:
        table.append([row["lowest_crate"], str(row["depth"]), str(row["sessions"]), str(row["multi_root"]),
                      f"{row['hours']:.2f}", f"{row['other']:.2f}", f"{row['kuluu']:.2f}", f"{row['kuluu-render-windows']:.2f}", share(row["hours"], total["hours"])])
    table.append(["total", "", str(total["sessions"]), str(total["multi_root"]), f"{total['hours']:.2f}", f"{total['other']:.2f}", f"{total['kuluu']:.2f}",
                  f"{total['kuluu-render-windows']:.2f}", "100.0%" if total["hours"] else "-"])
    table.append(["share of total", "", "", "", "", share(total["other"], total["hours"]), share(total["kuluu"], total["hours"]),
                  share(total["kuluu-render-windows"], total["hours"]), ""])
    widths = [max(len(line[i]) for line in table) for i in range(len(head))]
    return "\n".join("  ".join(cell.ljust(widths[i]) if i == 0 else cell.rjust(widths[i])
                               for i, cell in enumerate(line)) for line in table)


def load_metadata():
    done = subprocess.run([sys.executable, str(Path(__file__).with_name("cargo.py")), "metadata", "--no-deps",
                           "--format-version", "1"], capture_output=True, text=True, check=True)
    return json.loads(done.stdout)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--since", help="ISO time; default 24 hours before --until")
    parser.add_argument("--until", help="ISO time; default now")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--worktrees-only", action="store_true", help="only events whose root is under .claude/worktrees")
    parser.add_argument("--cache-dir", type=Path, help="default: the kache directory of build_cache.py")
    args = parser.parse_args(argv)
    until = parse_time(args.until) if args.until else datetime.now(timezone.utc)
    since = parse_time(args.since) if args.since else until - timedelta(hours=24)
    cache = args.cache_dir or cache_directory({})
    metadata = load_metadata()
    depths, dependents = workspace_depths(metadata), workspace_dependents(metadata)
    rows, total = summarize(read_events(cache, since, until), depths, dependents, args.worktrees_only)
    if args.json:
        print(json.dumps({"since": since.isoformat(), "until": until.isoformat(), "counted_results": COUNTED,
                          "rows": rows, "total": total}, indent=2))
    else:
        print(f"window {since:%Y-%m-%d %H:%M} to {until:%Y-%m-%d %H:%M} UTC; counted results: {', '.join(COUNTED)}")
        print(render(rows, total))
    return 0


if __name__ == "__main__":
    sys.exit(main())
