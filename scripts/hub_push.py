#!/usr/bin/env python3
"""Publish local `main` commits to the GitHub hub branch after a safety scan.

GitHub `origin` branch `kuluu-main` is the shared hub for every machine. Local `main` tracks it.
The repository is public, so every push publishes. Publishing:

  1. fetches the hub branch and merges it when both sides have new commits;
  2. scans the outgoing commits for credentials, large files, game or build output, merge conflict
     markers, and Rust files that are not in rustfmt layout (scripts/rust_format.py);
     It also warns, without stopping the push, where a commit adds or removes Rust code right after a kept
     `///` doc comment, since that leaves the doc on the wrong item (scripts/review_triage.py doc_splits);
  3. runs the CI checks of scripts/ci_gate.py on the merged `main`;
  4. pushes `main` to the hub, and retries the merge when another machine pushed first.

A push that lost that race takes a turn: the shared lease `hub:push` of scripts/lease.py, held until it ends.
While another actor holds it, a push waits before it merges and gates, and again before `git push`.
The pre-push hook takes no turn and never waits. KULUU_PUSH_TURN=off skips the turn.

It never force-pushes and never stashes. A merge that would conflict, or touch uncommitted files,
stops before it changes the tree, so concurrent sessions keep their working files.
A conflict only in scorecard shards merges row by row (scripts/scorecard_store.py), unless both sides changed one row.

  python3 scripts/hub_push.py           fetch, merge, scan, push
  python3 scripts/hub_push.py --check   fetch and scan only
  python3 scripts/hub_push.py --sync    fetch and merge the hub into main; do not push
  python3 scripts/hub_push.py --status  fetch and report how main and the hub differ; change nothing

`.githooks/pre-push` runs the same scan on every push through `--pre-push`, and the gate on a push to the hub.
Each run sets `core.hooksPath` to the main worktree's `.githooks`, so a new clone runs that hook.
"""
import argparse
import hashlib
import itertools
import json
import os
import re
from pathlib import Path
import signal
import socket
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_gate  # noqa: E402
import focus_cue  # noqa: E402
import review_triage  # noqa: E402
import rust_format  # noqa: E402
import scorecard_store  # noqa: E402

REMOTE, HUB, LOCAL = "origin", "kuluu-main", "main"
HUB_REF = f"{REMOTE}/{HUB}"
MAX_BYTES = 2_000_000
ATTEMPTS = 3
# Seconds that --status waits for the fetch. It runs from session-start hooks.
STATUS_FETCH_SECONDS = 10
# Seconds that a CI lookup waits for `gh`.
CI_SECONDS = 8

TURN = "hub:push"
TURN_OFF_ENV = "KULUU_PUSH_TURN"
# A gate takes 21 to 26 minutes, so the holder renews. A holder that died blocks others for at most the TTL.
TURN_TTL = "10m"
TURN_RENEW_SECONDS = 150
# A holder keeps the turn for up to two gates of 30 minutes each; the rest is margin.
TURN_WAIT_SECONDS = 75 * 60
TURN_POLL_SECONDS = 15
TURN_PRINT_SECONDS = 60
LEASE_CALL_SECONDS = 60

# Added lines that look like a credential. Variable names alone, without a value, do not match.
SECRET_LINES = [
    re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
    re.compile(r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
    re.compile(r"\bgh[opsu]_[A-Za-z0-9]{30,}"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    # A quoted literal assigned to a credential name, as in code, JSON, or YAML.
    re.compile(r"""(?i)\b(password|passwd|secret|api[_-]?key|token)\b["']?\s*[:=]\s*["'][^\s"'<>{}$]{6,}["']"""),
    # An unquoted INI or shell assignment that fills the whole line.
    re.compile(r"""(?i)^\+\s*(export\s+)?\w*(password|passwd|secret|api[_-]?key|token)\w*\s*=\s*[^\s()$]{6,}\s*$"""),
]
# Test fixtures and docs use these words in fake values; a line containing one is not a credential.
PLACEHOLDER = re.compile(r"(?i)synthetic|example|dummy|placeholder|fake|redacted|changeme|<[a-z_-]+>")
# Paths that hold game data, recompilation output, build output, recordings of the game, or local credentials.
BLOCKED_PATHS = re.compile(
    r"(^|/)(build|target(-[^/]*)?|generated|artifacts|reel)/"
    r"|\.(dat|DAT|dll|DLL|exe|EXE|spw|bin)$"
    r"|(^|/)\.beads/(embeddeddolt|dolt|credentials)"
    r"|(^|/)(local-login|credentials|\.env)[^/]*$"
)
# Spotlight marker files in the ignored build directories. They hold no content, so they may publish.
ALLOWED_MARKERS = re.compile(r"(build|target|artifacts|reel)/\.metadata_never_index")
# The workflow change log. Each host appends to its `changes` list, so sync joins the two lists.
CHANGE_LOG = ".agents/goals/trial.json"
# A merge that was committed unresolved. Markdown may quote such a line, so it is not scanned.
CONFLICT_MARKER = re.compile(r"^\+(<<<<<<<|>>>>>>>) ")
# Permissively licensed font files may publish when SOURCES.md beside them lists their SHA-256.
FONT_FILE = re.compile(r"kuluu-render/assets/fonts/[^/]+\.(ttf|otf)")
FONT_SOURCES = "kuluu-render/assets/fonts/SOURCES.md"
# Kuluu's own Steam library artwork, which the user approved for publication. Only these exact files may publish.
APPROVED_ART = {
    "kuluu/assets/branding/steam/hero.png": "c27032cc4e527521afdf1f55376a440b10f2440a6056ff995626264e623c8ef1",
    "kuluu/assets/branding/steam/logo.png": "2b579ebf93d11a72ff13d76adf0f94c8d274fe79150e2cddea8b2ead39da1e6f",
    "kuluu/assets/branding/steam/portrait.png": "b4e7590e73f5af5f8f7f44b42f39ab138012c38ccd2ccaaedf5adbf0ce376874",
    "kuluu/assets/branding/steam/wide.png": "3582708ccb3908fccb824f400d7d9e68137f42695f543b73443a8aba0ddd5fe2",
}


def font_listed(path, data, sources):
    """True when path is a font file whose SHA-256 the font SOURCES.md text records."""
    return bool(FONT_FILE.fullmatch(path) and data) and hashlib.sha256(data).hexdigest() in sources


def listed_font_at(tip, path):
    if not FONT_FILE.fullmatch(path):
        return False
    data = subprocess.run(["git", "cat-file", "blob", f"{tip}:{path}"], capture_output=True).stdout
    return font_listed(path, data, git("show", f"{tip}:{FONT_SOURCES}", check=False).stdout)


def art_approved(path, data):
    """True when path is an approved picture and data is the approved version of it."""
    return path in APPROVED_ART and hashlib.sha256(data).hexdigest() == APPROVED_ART[path]


def approved_art_at(tip, path):
    if path not in APPROVED_ART:
        return False
    return art_approved(path, subprocess.run(["git", "cat-file", "blob", f"{tip}:{path}"], capture_output=True).stdout)


def git(*args, check=True, timeout=None, env=None):
    result = subprocess.run(["git", *args], text=True, capture_output=True, timeout=timeout, env=env)
    if check and result.returncode:
        sys.exit(f"git {' '.join(args)} failed:\n{result.stderr.strip()}")
    return result


# A fetch that could not reach the hub at all. A refusal by the hub is not in this list.
UNREACHABLE = re.compile(r"(?i)operation timed out|connection (timed out|refused|reset)|could not resolve host"
                         r"|network is unreachable|kex_exchange_identification")
FETCH_WAITS = (5, 20)


def fetch_hub(wait=time.sleep):
    """Fetch the hub branch. Try again after a short wait when the network did not answer."""
    for delay in (*FETCH_WAITS, None):
        result = git("fetch", "-q", REMOTE, HUB, check=False)
        if not result.returncode:
            return
        if delay is None or not UNREACHABLE.search(result.stderr):
            sys.exit(f"git fetch -q {REMOTE} {HUB} failed:\n{result.stderr.strip()}")
        print(f"hub: the fetch did not reach {REMOTE}; trying again in {delay} s", file=sys.stderr)
        wait(delay)


def install_hooks():
    """Point this clone at the main worktree's .githooks, so a plain `git push` runs the scan and the CI gate."""
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir", check=False).stdout.strip()
    hooks = Path(common).parent / ".githooks"
    if common and (hooks / "pre-push").exists() and \
            git("config", "--get", "core.hooksPath", check=False).stdout.strip() != str(hooks):
        git("config", "core.hooksPath", str(hooks))
        print(f"hub: set core.hooksPath to {hooks}")


def is_ancestor(older, newer):
    return git("merge-base", "--is-ancestor", older, newer, check=False).returncode == 0


def passing_files(base, tip):
    """Return problems in files that one unpublished commit adds or changes and a later one removes.

    The push publishes every commit, so such a file stays readable in the history. A file that only a merge
    commit itself adds is not seen here."""
    log = git("log", "--no-merges", "--no-renames", "--diff-filter=AM", "--numstat", "-z", "--format=",
              f"{base}..{tip}").stdout
    kept = set(git("ls-tree", "-r", "-z", "--name-only", tip).stdout.split("\0"))
    problems = set()
    for row in filter(None, (row.strip("\n") for row in log.split("\0"))):
        added, _, path = row.split("\t", 2)
        if path in kept:
            continue
        if BLOCKED_PATHS.search(path) and not ALLOWED_MARKERS.fullmatch(path):
            problems.add(f"blocked path in an earlier commit: {path}")
        elif added == "-":
            problems.add(f"binary file in an earlier commit: {path}")
    return sorted(problems)


def scan(base, tip="HEAD"):
    """Return problems in the commits that tip adds since its merge base with base."""
    problems = passing_files(base, tip)
    since = git("merge-base", base, tip).stdout.strip()
    rows = git("diff", "--numstat", "-z", "--no-renames", since, tip).stdout.split("\0")
    for row in filter(None, rows):
        added, _, path = row.split("\t", 2)
        if BLOCKED_PATHS.search(path) and not ALLOWED_MARKERS.fullmatch(path):
            problems.append(f"blocked path: {path}")
        size = git("cat-file", "-s", f"{tip}:{path}", check=False).stdout.strip()
        # A deleted file has no blob at the tip, and the hub already holds what it contained.
        if added == "-" and size and not listed_font_at(tip, path) and not approved_art_at(tip, path):
            problems.append(f"binary file: {path}")
        if size.isdigit() and int(size) > MAX_BYTES:
            problems.append(f"file over {MAX_BYTES} bytes: {path}")
    path, unresolved = None, []
    for line in git("diff", "-U0", "--no-renames", since, tip).stdout.splitlines():
        if line.startswith("+++ "):
            path = line[6:]
        elif line.startswith("+") and any(p.search(line) for p in SECRET_LINES) and not PLACEHOLDER.search(line):
            problems.append(f"possible credential in {path}: {line[1:80].strip()}")
        elif CONFLICT_MARKER.match(line) and path not in unresolved and not str(path).endswith(".md"):
            unresolved.append(path)
    problems += [f"merge conflict marker in {path} (resolve the merge, then commit)" for path in unresolved]
    problems += [f"not in rustfmt layout: {path} (run `{rust_format.FIX_HINT} {path}`, then commit)"
                 for path in rust_format.unformatted(base, tip)]
    return problems


def doc_warnings(base, tip="HEAD"):
    """Places where the commits that tip adds since its merge base with base may leave a doc on the wrong item."""
    since = git("merge-base", base, tip).stdout.strip()
    return review_triage.doc_splits(git("diff", "--no-renames", since, tip, "--", "*.rs").stdout)


def print_doc_warnings(warnings, file=sys.stdout):
    if warnings:
        print("doc comment warning (not blocking): check that each doc still sits on its own item:\n  "
              + "\n  ".join(warnings), file=file)


def conflicts(theirs):
    """Return the paths that merging theirs into HEAD would conflict on, without touching the tree."""
    result = git("merge-tree", "--write-tree", "--name-only", "--no-messages", "HEAD", theirs, check=False)
    if result.returncode > 1:
        sys.exit(f"git merge-tree failed:\n{result.stderr.strip()}")
    # Exit status 1 means conflicts. The first output line is the tree; the rest are paths.
    return result.stdout.splitlines()[1:] if result.returncode == 1 else []


def integrate():
    """Merge the fetched hub into HEAD. Stop before any change that could lose work."""
    if is_ancestor(HUB_REF, "HEAD"):
        return
    clashes = conflicts(HUB_REF)
    if clashes and all(path.startswith(scorecard_store.SHARD_DIR + "/") or path == CHANGE_LOG for path in clashes):
        join_scorecard_rows(clashes)
        return
    if clashes:
        sys.exit(f"merging {HUB_REF} would conflict; resolve by hand:\n  " + "\n  ".join(clashes))
    fast = is_ancestor("HEAD", HUB_REF)
    merged = git("merge", "--ff-only" if fast else "--no-edit", "-q", HUB_REF, check=False)
    if merged.returncode:
        # Git refuses before it changes anything when the merge would touch uncommitted files.
        # Abort only a merge that actually started.
        if git("rev-parse", "-q", "--verify", "MERGE_HEAD", check=False).returncode == 0:
            git("merge", "--abort", check=False)
        sys.exit(f"merging {HUB_REF} failed; commit or move the files it names:\n"
                 f"{merged.stderr.strip() or merged.stdout.strip()}")
    print(f"{'fast-forwarded' if fast else 'merged'} {LOCAL} to include {HUB_REF}")


def join_change_log(top):
    """Resolve a conflict in the workflow change log by keeping the entries that each host appended.

    Both hosts append to the end of the `changes` list, so the same lines conflict on most merges.
    Returns False when the two sides differ outside that list, because a person must then compare them.
    """
    ours, theirs = (json.loads(git("show", f":{stage}:{CHANGE_LOG}").stdout) for stage in (2, 3))
    if {k: v for k, v in ours.items() if k != "changes"} != {k: v for k, v in theirs.items() if k != "changes"}:
        return False
    added = [entry for entry in ours["changes"] if entry not in theirs["changes"]]
    lines = git("show", f":3:{CHANGE_LOG}").stdout.split("\n")
    if added:
        last = max(i for i, line in enumerate(lines) if line.lstrip().startswith('{"date"'))
        indent = lines[last][:len(lines[last]) - len(lines[last].lstrip())]
        lines[last] = lines[last].rstrip().rstrip(",") + ","
        lines[last + 1:last + 1] = [indent + json.dumps(entry, ensure_ascii=False) + ("," if entry is not added[-1] else "")
                                    for entry in added]
    text = "\n".join(lines)
    if json.loads(text)["changes"] != theirs["changes"] + added:
        return False
    (top / CHANGE_LOG).write_text(text)
    git("add", "--", CHANGE_LOG)
    return True


def join_scorecard_rows(clashes):
    """Merge the hub when only scorecard shards or the change log conflict, joining rows and entries.

    Both hosts often add rows to the same shard. A row that both sides changed still stops the merge,
    because a person must compare the two versions.
    """
    # Joining writes every shard again from the two commits, which would drop an uncommitted row.
    changed = git("status", "--porcelain", "--untracked-files=all", "--", scorecard_store.SHARD_DIR).stdout
    unsaved = [line[3:] for line in changed.splitlines()]
    if unsaved:
        sys.exit(f"merging {HUB_REF} would lose uncommitted scorecard rows; commit them first:\n  " + "\n  ".join(unsaved))
    merged = git("merge", "--no-edit", "-q", HUB_REF, check=False)
    if git("rev-parse", "-q", "--verify", "MERGE_HEAD", check=False).returncode:
        sys.exit(f"merging {HUB_REF} failed; commit or move the files it names:\n"
                 f"{merged.stderr.strip() or merged.stdout.strip()}")
    top = Path(git("rev-parse", "--show-toplevel").stdout.strip())
    if CHANGE_LOG in clashes and not join_change_log(top):
        git("merge", "--abort", check=False)
        sys.exit(f"merging {HUB_REF} would conflict in {CHANGE_LOG} outside its `changes` list; resolve by hand")
    shards = [path for path in clashes if path != CHANGE_LOG]
    _, both = scorecard_store.resolve_merge(root=top) if shards else (None, [])
    if both:
        git("merge", "--abort", check=False)
        sys.exit(f"merging {HUB_REF} would change scorecard rows that both sides changed:\n  "
                 + "\n  ".join(f"[{family}] {scenario}" for family, scenario in both)
                 + "\nmerge by hand, then run `python3 scripts/scorecard_store.py merge --take ours` or `--take theirs`")
    if shards:
        git("add", "--", scorecard_store.SHARD_DIR)
    git("commit", "--no-edit", "-q")
    print(f"merged {LOCAL} to include {HUB_REF}; joined scorecard rows and change log entries in " + ", ".join(clashes))


def hub_moved(stderr):
    """Whether a failed push lost a race with another machine and a retry can succeed.

    A non-fast-forward refusal prints "[rejected]". A server policy refusal, such as GitHub GH007
    for a private author email, prints "[remote rejected]" and fails again on every retry.
    """
    if "[remote rejected]" in stderr:
        return False
    return "[rejected]" in stderr or "fetch first" in stderr


def lease_run(argv):
    """Run one scripts/lease.py command; return (exit status, stdout, stderr)."""
    try:
        result = subprocess.run(argv, capture_output=True, text=True, timeout=LEASE_CALL_SECONDS)
    except (OSError, subprocess.TimeoutExpired) as error:
        return 1, "", str(error)
    return result.returncode, result.stdout, result.stderr


class PushTurn:
    """The shared `hub:push` lease of one publish run. Leaving the with-block releases it.

    A lease store that cannot be reached turns this off for the run, because a push must not stall on it.
    """

    def __init__(self, runner=lease_run, sleep=time.sleep, clock=time.monotonic):
        self.runner, self.sleep, self.clock = runner, sleep, clock
        # Not the bare actor: build and cleanup commands renew or release every lease of the actor.
        self.owner = f"{os.environ.get('BEADS_ACTOR') or 'hub-push'}@{socket.gethostname().split('.')[0]}/push"
        self.off = os.environ.get(TURN_OFF_ENV) == "off"
        self.held = self.claimed = False
        self.stop = threading.Event()
        self.renewer = None
        self.previous = {}

    def __enter__(self):
        return self

    def __exit__(self, *_error):
        self.stop.set()
        if self.renewer:
            self.renewer.join(2 * LEASE_CALL_SECONDS)
        if self.claimed and self.call("release")[0] not in (0, focus_cue.EXIT_HELD):
            print(f"hub: could not release {TURN}; it expires within {TURN_TTL}", file=sys.stderr, flush=True)
        for signum, handler in self.previous.items():
            signal.signal(signum, handler)

    def call(self, action):
        note = "hub_push.py lost a push race"
        command = focus_cue.lease_command(action, TURN, TURN_TTL, note)
        return self.runner(command + ["--owner", self.owner])

    def unreachable(self, detail):
        self.off = True
        last = detail.strip().splitlines()[-1:]
        print(f"hub: the lease store did not answer ({' '.join(last) or 'no detail'}); pushing without a turn",
              file=sys.stderr, flush=True)

    def holder(self):
        """The lease of another actor on the turn, or None."""
        code, out, err = self.runner(focus_cue.lease_command("list", "--json"))
        try:
            # lease.py lists the local leases and exits 0 when the shared store is down.
            if code or "shared leases unavailable" in err:
                raise ValueError
            lease = json.loads(out).get(TURN)
        except ValueError:
            self.unreachable(err)
            return None
        return lease if lease and lease["owner"] != self.owner else None

    def wait(self, take=False):
        """Wait while another actor holds the turn; with `take`, then hold it.

        Return True when the hub may have moved since the call: after a wait, or after taking the turn.
        """
        changed, printed = False, None
        deadline = self.clock() + TURN_WAIT_SECONDS
        while not (self.off or self.held):
            holder = self.holder()
            if holder is None:
                if self.off or not take:
                    break
                if self.acquire():
                    return True
                if self.off:
                    break
                holder = self.holder()
            now = self.clock()
            if now >= deadline:
                self.off = True
                print(f"hub: {TURN} is still held after {TURN_WAIT_SECONDS // 60} min; pushing without a turn",
                      flush=True)
                break
            if holder and (printed is None or now - printed >= TURN_PRINT_SECONDS):
                since = time.strftime("%H:%M:%S", time.localtime(holder.get("acquired", 0)))
                print(f"hub: waiting for {TURN}; {holder['owner']} holds it since {since}", flush=True)
                printed = now
            self.sleep(TURN_POLL_SECONDS)
            changed = True
        return changed

    def acquire(self):
        # Set before the call, so an interrupt during it still releases.
        self.claimed = True
        self.catch_signals()
        code, _, err = self.call("acquire")
        if code == 0:
            self.held = True
            print(f"hub: holding {TURN} until this push ends", flush=True)
            self.renewer = threading.Thread(target=self.renew, daemon=True)
            self.renewer.start()
        elif code != focus_cue.EXIT_HELD:
            self.unreachable(err)
        return self.held

    def renew(self):
        while not self.stop.wait(TURN_RENEW_SECONDS):
            # A sleeping host can let the lease expire, and then only acquire takes it back.
            if self.call("renew")[0] and self.call("acquire")[0]:
                print(f"hub: could not renew {TURN}", file=sys.stderr, flush=True)

    def catch_signals(self):
        """Make SIGTERM and SIGHUP unwind the run, so the with-block releases the turn."""
        def terminate(signum, _frame):
            raise SystemExit(128 + signum)

        if self.previous or threading.current_thread() is not threading.main_thread():
            return
        for signum in (signal.SIGTERM, signal.SIGHUP):
            if signal.getsignal(signum) != signal.SIG_IGN:
                self.previous[signum] = signal.signal(signum, terminate)


def require_main():
    branch = git("rev-parse", "--abbrev-ref", "HEAD").stdout.strip()
    if branch != LOCAL:
        sys.exit(f"on {branch}; check out {LOCAL} in the main worktree first. "
                 f"Merge worktree branches into {LOCAL} there.")


def publish(check_only, turn=None):
    require_main()
    rust_format.install_driver()
    install_hooks()
    with turn or PushTurn() as turn:
        for attempt in range(ATTEMPTS):
            fetch_hub()
            # Wait before the merge, so the gate checks the final tree once. A lost race takes the turn.
            if not check_only and not is_ancestor("HEAD", HUB_REF) and turn.wait(take=attempt > 0):
                fetch_hub()
            if is_ancestor("HEAD", HUB_REF):
                print(f"{LOCAL} has nothing to publish; {HUB_REF} contains it")
                if not check_only:
                    integrate()
                return
            problems = scan(HUB_REF)
            if problems:
                sys.exit("not pushing; fix or remove these commits first:\n  " + "\n  ".join(problems))
            print_doc_warnings(doc_warnings(HUB_REF))
            if check_only:
                print(f"scan clean: {git('rev-list', '--count', f'{HUB_REF}..HEAD').stdout.strip()} commits to publish")
                return
            integrate()
            # Check before the push, so the gate prints its progress; the pre-push hook then finds its stamps.
            if ci_gate.gate("HEAD"):
                sys.exit("not pushing; scripts/ci_gate.py failed on the merged main")
            # Another push can take the turn during the gate. A push now would make its holder lose again.
            turn.wait()
            pushed = git("push", "-q", REMOTE, f"HEAD:refs/heads/{HUB}", check=False)
            if pushed.returncode == 0:
                print(f"pushed {LOCAL} to {HUB_REF}")
                report_ci()
                return
            if not hub_moved(pushed.stderr):
                sys.exit(f"push failed:\n{pushed.stderr.strip()}")
            print(f"{HUB_REF} moved during the push; retrying ({attempt + 1}/{ATTEMPTS})")
        sys.exit(f"gave up after {ATTEMPTS} attempts; another machine keeps pushing")


def sync():
    require_main()
    rust_format.install_driver()
    install_hooks()
    fetch_hub()
    if is_ancestor(HUB_REF, "HEAD"):
        print(f"{LOCAL} already includes {HUB_REF}")
        return
    integrate()


def ci_line(runs):
    """Say how many of the newest finished CI runs failed, or None when the newest one passed.

    A cancelled run has no result; a newer push replaced it.
    """
    finished = [r for r in runs if r["status"] == "completed" and r["conclusion"] not in ("cancelled", "skipped")]
    failed = list(itertools.takewhile(lambda r: r["conclusion"] != "success", finished))
    if not failed:
        return None
    newest = failed[0]
    return (f"hub: CI failed on the newest {len(failed)} finished run(s) of {HUB}, last at {newest['headSha'][:9]}. "
            f"Fix it before new work: `gh run view {newest['databaseId']} --log-failed`.")


def report_ci():
    """Print the hub CI failure, if any. The local gate skips the CI test stages, so only this shows them."""
    try:
        listed = subprocess.run(
            ["gh", "run", "list", "--workflow", "CI", "--branch", HUB, "--limit", "20",
             "--json", "status,conclusion,headSha,databaseId"],
            text=True, capture_output=True, timeout=CI_SECONDS)
        line = ci_line(json.loads(listed.stdout)) if listed.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired, ValueError):
        return
    if line:
        print(line)


def status():
    """Print where main stands against the hub, and turn on the hooks. Always exit 0; hooks run this."""
    install_hooks()
    lines = []
    # Without a terminal, an SSH prompt would hang the hook until its timeout.
    env = {**os.environ, "GIT_TERMINAL_PROMPT": "0",
           "GIT_SSH_COMMAND": os.environ.get("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=5")}
    try:
        fetched = git("fetch", "-q", REMOTE, HUB, check=False, timeout=STATUS_FETCH_SECONDS, env=env)
        failure = fetched.stderr.strip().splitlines()[-1:] if fetched.returncode else None
    except subprocess.TimeoutExpired:
        failure = [f"no answer in {STATUS_FETCH_SECONDS}s"]
    if failure is not None:
        lines.append(f"hub: fetch failed ({' '.join(failure) or 'unknown error'}); counts use the last fetch.")
    if git("rev-parse", "-q", "--verify", HUB_REF, check=False).returncode:
        print("\n".join(lines + [f"hub: {HUB_REF} is unknown here."]))
        return
    counts = git("rev-list", "--left-right", "--count", f"{LOCAL}...{HUB_REF}", check=False).stdout.split()
    ahead, behind = (int(n) for n in counts) if len(counts) == 2 else (0, 0)
    lines.append(f"hub: {LOCAL} is {behind} behind and {ahead} ahead of {HUB_REF}.")
    if behind:
        lines.append("hub: run `python3 scripts/hub_push.py --sync` in the main worktree before you build or verify.")
    if ahead:
        lines.append(f"hub: {LOCAL} has unpublished commits; `python3 scripts/hub_push.py` publishes them.")
    top = git("rev-parse", "--show-toplevel").stdout.strip()
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir").stdout.strip()
    branch = git("rev-parse", "--abbrev-ref", "HEAD").stdout.strip()
    if os.path.realpath(os.path.dirname(common)) == os.path.realpath(top):
        if branch != LOCAL:
            lines.append(f"hub: the main worktree is on {branch}, not {LOCAL}; hub_push.py publishes only {LOCAL}.")
    else:
        lines.append(f"hub: this worktree is on {branch}; merge it into {LOCAL} in the main worktree to publish.")
    print("\n".join(lines))
    report_ci()


def pre_push(lines):
    """Scan each ref of a push, then run scripts/ci_gate.py on a push to the hub.

    Git passes `<local ref> <sha> <remote ref> <sha>` lines.
    """
    lines = list(lines)
    problems = []
    for line in lines:
        fields = line.split()
        if len(fields) != 4:
            continue
        _, local_sha, remote_ref, remote_sha = fields
        if set(local_sha) == {"0"}:
            continue  # a deletion sends no content
        known = set(remote_sha) != {"0"} and git("cat-file", "-e", remote_sha, check=False).returncode == 0
        base = remote_sha if known else HUB_REF
        problems += [f"{remote_ref}: {problem}" for problem in scan(base, local_sha)]
        print_doc_warnings([f"{remote_ref}: {w}" for w in doc_warnings(base, local_sha)], file=sys.stderr)
    if problems:
        print("pre-push scan: not pushing; fix or remove these commits first:\n  " + "\n  ".join(problems),
              file=sys.stderr)
        return 1
    return ci_gate.pre_push(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Fetch and scan only; do not merge or push.")
    mode.add_argument("--sync", action="store_true", help="Fetch and merge the hub into main; do not push.")
    mode.add_argument("--status", action="store_true", help="Fetch and report main against the hub.")
    mode.add_argument("--pre-push", metavar="REMOTE", help="Scan a push; .githooks/pre-push calls this.")
    args = parser.parse_args()
    if args.pre_push is not None:
        sys.exit(pre_push(sys.stdin))
    if args.status:
        status()
    elif args.sync:
        sync()
    else:
        publish(args.check)


if __name__ == "__main__":
    main()
