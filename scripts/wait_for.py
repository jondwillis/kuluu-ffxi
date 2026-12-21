#!/usr/bin/env python3
"""Wait for one condition with a required deadline and liveness checks.

Use this instead of hand-written until-loops. Usage:

    wait_for.py [--timeout SECONDS] [options] CONDITION

One call covers a whole build or test wait. It returns the moment the condition
holds and prints one final line, so a worker spends one turn per wait.
--timeout defaults to 170 s. Repeat the same call when it exits with 3.
Claude Code moves a worker's foreground command to the background after 180 s, whatever its Bash timeout.
A moved wait costs extra turns, so keep --timeout at or under 170 for a worker.

Conditions (exactly one):
    --file-exists PATH          PATH exists.
    --file-contains PATH REGEX  A line of PATH matches REGEX.
    --cmd COMMAND               Shell COMMAND exits 0.
    --port HOST:PORT            A TCP connection to HOST:PORT succeeds.
    --pid-exit PID              Process PID is no longer alive.
    --sleep SECONDS             SECONDS have passed. Use it instead of sleep; the guards still apply.

Guards:
    --pid PID       Fail with exit 4 when PID dies (repeatable).
    --fail-regex RE Fail with exit 5 when a line of the watched log matches RE.
    --log FILE      Watched log for --fail-regex. Defaults to the
                    --file-contains PATH.
    --from-start    Scan content already in the file. By default
                    --file-contains and --fail-regex scan only bytes
                    appended after wait_for starts, so a stale log line from
                    an earlier run cannot satisfy or fail the wait. A file
                    that shrinks or is replaced (new inode) is rescanned from
                    its start.

Exit codes:
    0  condition met; the matched line (or a summary) is printed to stdout
    2  usage error
    3  timeout
    4  producer died (a --pid process is no longer alive)
    5  failure regex matched

Progress lines are off by default. --heartbeat SECONDS prints elapsed time to stderr.

Known limit: --pid and --pid-exit trust the PID. If the OS reuses the PID for
another process, the original is still reported alive.
"""
import argparse
import os
import re
import socket
import subprocess
import sys
import time

DEFAULT_TIMEOUT = 170.0
EXIT_MET, EXIT_USAGE, EXIT_TIMEOUT, EXIT_DEAD, EXIT_FAIL = 0, 2, 3, 4, 5


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    try:
        # A zombie still answers signal 0; treat it as dead.
        out = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)],
                             capture_output=True, text=True).stdout.strip()
        if out.startswith("Z"):
            return False
    except OSError:
        pass
    return True


class LogScanner:
    """Find a matching line in the bytes appended to a file since the last scan."""

    def __init__(self, path, regex, from_start=False):
        self.path, self.regex = path, regex
        self.inode = None
        self.offset = 0
        if not from_start:
            try:
                st = os.stat(path)
                self.inode, self.offset = st.st_ino, st.st_size
            except OSError:
                pass
        self.skipped = self.offset

    def matched_before_start(self):
        """Return the first line in the bytes skipped at the start that matches, or None."""
        if not self.skipped:
            return None
        try:
            with open(self.path, "rb") as fh:
                if os.fstat(fh.fileno()).st_ino != self.inode:
                    return None
                data = fh.read(self.skipped)
        except OSError:
            return None
        for raw in data.splitlines():
            line = raw.decode(errors="replace")
            if self.regex.search(line):
                return line
        return None

    def find(self):
        try:
            with open(self.path, "rb") as fh:
                st = os.fstat(fh.fileno())
                if (self.inode is not None and st.st_ino != self.inode) or st.st_size < self.offset:
                    self.offset = 0
                self.inode = st.st_ino
                fh.seek(self.offset)
                data = fh.read()
        except OSError:
            return None
        consumed = 0
        for raw in data.splitlines(keepends=True):
            line = raw.decode(errors="replace")
            if self.regex.search(line):
                self.offset += consumed + len(raw)
                return line.rstrip("\r\n")
            if raw.endswith(b"\n"):
                consumed += len(raw)
            # An unterminated tail is rescanned once it is complete.
        self.offset += consumed
        return None


def port_open(spec):
    host, _, port = spec.rpartition(":")
    try:
        with socket.create_connection((host or "127.0.0.1", int(port)), timeout=1):
            return True
    except (OSError, ValueError):
        return False


def build_parser():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    p.add_argument("--interval", type=float, default=1.0)
    p.add_argument("--heartbeat", type=float, default=0.0)
    p.add_argument("--pid", type=int, action="append", default=[])
    p.add_argument("--fail-regex")
    p.add_argument("--log")
    p.add_argument("--from-start", action="store_true")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file-exists", metavar="PATH")
    g.add_argument("--file-contains", nargs=2, metavar=("PATH", "REGEX"))
    g.add_argument("--cmd")
    g.add_argument("--port", metavar="HOST:PORT")
    g.add_argument("--pid-exit", type=int, metavar="PID")
    g.add_argument("--sleep", type=float, metavar="SECONDS")
    return p


def main(argv=None):
    parser = build_parser()
    try:
        args = parser.parse_args(argv)
    except SystemExit as exc:
        if exc.code and "--pid" in (sys.argv[1:] if argv is None else argv):
            print("wait_for: --pid is a guard that fails the wait when PID dies. "
                  "To wait for a process to end, use --pid-exit PID.", file=sys.stderr)
        return EXIT_USAGE if exc.code else 0
    if args.timeout <= 0 or args.interval <= 0 or args.heartbeat < 0:
        print("wait_for: timing values must be positive", file=sys.stderr)
        return EXIT_USAGE
    try:
        fail_re = re.compile(args.fail_regex) if args.fail_regex else None
        match_re = re.compile(args.file_contains[1]) if args.file_contains else None
    except re.error as exc:
        print(f"wait_for: bad regex: {exc}", file=sys.stderr)
        return EXIT_USAGE
    if args.sleep is not None and args.sleep < 0:
        print("wait_for: --sleep must not be negative", file=sys.stderr)
        return EXIT_USAGE
    if args.port and not args.port.rpartition(":")[2].isdigit():
        print("wait_for: --port needs HOST:PORT", file=sys.stderr)
        return EXIT_USAGE
    log = args.log or (args.file_contains[0] if args.file_contains else None)
    if fail_re and not log:
        print("wait_for: --fail-regex needs --log or --file-contains", file=sys.stderr)
        return EXIT_USAGE

    match_scan = LogScanner(args.file_contains[0], match_re, args.from_start) if match_re else None
    fail_scan = LogScanner(log, fail_re, args.from_start) if fail_re else None
    start = time.monotonic()
    next_beat = start + args.heartbeat if args.heartbeat else None
    while True:
        met = None
        if args.file_exists:
            if os.path.exists(args.file_exists):
                met = f"exists: {args.file_exists}"
        elif args.file_contains:
            met = match_scan.find()
        elif args.cmd:
            rc = subprocess.run(args.cmd, shell=True, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL).returncode
            if rc == 0:
                met = f"command succeeded: {args.cmd}"
        elif args.port:
            if port_open(args.port):
                met = f"port open: {args.port}"
        elif args.sleep is not None:
            if time.monotonic() - start >= args.sleep:
                met = f"slept: {args.sleep:g}s"
        elif not pid_alive(args.pid_exit):
            met = f"pid exited: {args.pid_exit}"
        if met is not None:
            print(met)
            return EXIT_MET
        if fail_scan:
            line = fail_scan.find()
            if line is not None:
                print(line)
                print("wait_for: failure regex matched", file=sys.stderr)
                return EXIT_FAIL
        for pid in args.pid:
            if not pid_alive(pid):
                print(f"wait_for: pid {pid} is no longer alive", file=sys.stderr)
                return EXIT_DEAD
        now = time.monotonic()
        if now - start >= args.timeout:
            print(f"wait_for: timeout after {args.timeout:g}s", file=sys.stderr)
            early = match_scan.matched_before_start() if match_scan else None
            if early is not None:
                print(f"wait_for: a line written before the wait matches: {early!r}. "
                      "Pass --from-start to accept lines already in the file.", file=sys.stderr)
            return EXIT_TIMEOUT
        if next_beat is not None and now >= next_beat:
            print(f"wait_for: waiting, elapsed {now - start:.0f}s of {args.timeout:g}s",
                  file=sys.stderr, flush=True)
            next_beat = now + args.heartbeat
        time.sleep(min(args.interval, max(0.01, args.timeout - (now - start))))


if __name__ == "__main__":
    sys.exit(main())
