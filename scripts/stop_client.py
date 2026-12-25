#!/usr/bin/env python3
"""End one owned Kuluu or reference client, with a bounded wait.

  stop_client.py --key-drive 9538        (Kuluu: type /shutdown on the chat line first)
  stop_client.py --reference-port 54300  (reference: send /shutdown through control first)
  stop_client.py --pid 4242              (no request; signal only)

A port names your client: the tool takes the PID from the process that listens on it. When `lsof` gives no answer,
it takes the PID that the launcher recorded for the port, if that process is still the same client.
Give `--pid` only when you launched the process and read its PID then. Never take a PID from a `ps` or `pgrep`
search: other sessions run clients on this host, and the search returns theirs. With both a port and `--pid`,
the two must agree.

The request is sent once. `/shutdown` alone is not a reliable stop: Kuluu sends it as say text during an event
and returns to the launcher without exiting, and the pinned reference can hang after its addons unload.
So the tool waits `--wait` seconds (default 20), sends SIGTERM to that PID, waits 10 s, then sends SIGKILL.
It signals only the given PID, and only when `ps` shows it as a Kuluu or reference client.
A Kuluu copy under any name starting with "kuluu" counts when the PID owns the `--key-drive` port.

A forced exit leaves a server session for about 65 s; `run-client.py` and `run-reference.py` wait for it.
For a forced reference exit, also see `reference_stop.py reset-sql`.
Exit codes: 0 the process is gone; 1 it survived SIGKILL; 2 the PID is not a client, or does not own the port;
3 the port lookup gave no answer and no launch record was usable, and nothing was signalled.
"""

import argparse
import functools
import os
import signal
import subprocess
import sys
import time

import client_pacing
import host_capacity
import reference_stop

DEFAULT_WAIT = 20.0
# lsof takes about 15 s on this host under load, and did not return in 6 minutes once (2026-12-24).
LOOKUP_WAIT = 90.0
# With a usable launch record there is a second route, so the tool does not wait as long.
RECORD_LOOKUP_WAIT = 20.0
TERM_WAIT = 10.0
KILL_WAIT = 5.0


def alive(pid):
    """Whether `pid` still runs. A zombie has ended and only waits for its parent, so it counts as gone."""
    if not reference_stop.pid_alive(pid):
        return False
    try:
        state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    except OSError:
        return True
    return not state.startswith("Z")


class LookupSlow(Exception):
    """`lsof` gave no answer for a port."""


def lsof_listener(port, wait):
    """The PID that listens on local TCP `port`, or None. Raises LookupSlow when `lsof` does not answer in `wait` s."""
    try:
        process = subprocess.Popen(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"],
                                   stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    except OSError:
        raise LookupSlow(port) from None
    try:
        text = process.communicate(timeout=wait)[0]
    except subprocess.TimeoutExpired:
        # No wait() after the kill: an lsof stuck in the kernel never ends, and subprocess.run would block on it.
        process.kill()
        process.stdout.close()
        raise LookupSlow(port) from None
    pids = [int(line) for line in text.split() if line.isdigit()]
    return pids[0] if pids else None


def recorded_client(port, clients=host_capacity.running_clients, started=client_pacing.started,
                    name_of=lambda pid: executable(pid)):
    """The PID the launcher recorded for `port`, when that process is still the same client, else None."""
    record = client_pacing.recorded_process(port)
    if record is None or started(record["pid"]) != record["started"]:
        return None
    pid = record["pid"]
    kind = clients().get(pid)
    if record["side"] == "reference":
        return pid if kind == "reference" else None
    if kind in ("kuluu", "headless"):
        return pid
    name = os.path.basename(name_of(pid))
    return pid if kind is None and name.startswith("kuluu") else None


def listener(port, lsof=lsof_listener, record=recorded_client):
    """The PID that listens on local TCP `port`, or None. Raises LookupSlow when neither route can tell.

    An unanswered lookup is not "no listener": the caller would report a running client as exited."""
    try:
        return lsof(port, RECORD_LOOKUP_WAIT if record(port) else LOOKUP_WAIT)
    except LookupSlow:
        pid = record(port)
        if pid is None:
            raise
        print(f"stop_client: lsof gave no answer for port {port}; using the launch record (pid {pid})",
              file=sys.stderr)
        return pid


def resolve(pid, port, listener=listener):
    """Return (pid, error). The port's listener is the client; a given `pid` must match it."""
    if port is None:
        return (pid, None) if pid is not None else (None, "give --key-drive, --reference-port, or --pid")
    owner = listener(port)
    if pid is None:
        return owner, None
    if owner is not None and owner != pid:
        return None, f"pid {pid} does not listen on port {port} (pid {owner} does); nothing signalled"
    return pid, None


def executable(pid):
    """The executable path of `pid` from `ps`, or an empty string."""
    try:
        return subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    except OSError:
        return ""


def kuluu_by_port(pid, port, listener=listener, executable=executable):
    """Whether `pid` owns the listening `port` and runs an executable whose name starts with "kuluu".

    This covers a renamed copy that the launch-argument match misses. The port finds the PID; no command-line search does.
    """
    if port is None or listener(port) != pid:
        return False
    return os.path.basename(executable(pid)).startswith("kuluu")


def request_kuluu(port):
    """Type `/shutdown` on the Kuluu chat line. A closed port or an unopened chat line is not an error."""
    try:
        import slash_line
        slash_line.run_kuluu(port, "/shutdown", 0.5)
        return True
    except Exception:  # The signals below end the client anyway.
        return False


def stop(pid, send, *, wait=DEFAULT_WAIT, alive=alive, kill=os.kill,
         clock=time.monotonic, sleep=time.sleep):
    """Return 'exited', 'terminated', 'killed' or 'stuck'. Signals go to `pid` only."""
    result = reference_stop.stop_reference(pid, send, wait=wait, term_wait=TERM_WAIT, alive=alive, kill=kill,
                                           clock=clock, sleep=sleep)
    if result != "stuck":
        return result
    try:
        kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        return "killed"
    deadline = clock() + KILL_WAIT
    while clock() < deadline:
        if not alive(pid):
            return "killed"
        sleep(0.5)
    return "stuck" if alive(pid) else "killed"


def main(argv=None, clients=host_capacity.running_clients, listener=None):
    if listener is None:
        listener = functools.partial(globals()["listener"], record=lambda port: recorded_client(port, clients))
    try:
        # One lookup per port and run: each unanswered lsof can stay behind as a stuck process.
        return run(argv, clients, functools.lru_cache(maxsize=None)(listener))
    except LookupSlow as slow:
        print(f"stop_client: lsof gave no answer for port {slow} and no launch record names a running client; "
              "nothing was signalled. Give --pid alone, with the PID you read at launch.", file=sys.stderr)
        return 3


def run(argv, clients, listener):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--pid", type=int, help="Only a PID you read at launch. A port alone is enough.")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--key-drive", type=int, metavar="PORT", help="Kuluu key-drive port for the exit request.")
    group.add_argument("--reference-port", type=int, metavar="PORT", help="Reference control port for the exit request.")
    parser.add_argument("--wait", type=float, default=DEFAULT_WAIT, help="Seconds to wait before SIGTERM (default 20).")
    args = parser.parse_args(argv)
    port = args.key_drive or args.reference_port
    args.pid, error = resolve(args.pid, port, listener)
    if error:
        print(f"stop_client: {error}", file=sys.stderr)
        return 2
    if args.pid is None:
        print(f"client on port {port}: exited (no listener)")
        return 0
    if not alive(args.pid):
        print(f"client pid {args.pid}: exited")
        return 0
    kind = clients().get(args.pid)
    if kind is None and args.key_drive and kuluu_by_port(args.pid, args.key_drive, listener):
        kind = "kuluu"
    if kind is None:
        print(f"stop_client: pid {args.pid} is not a Kuluu or reference client; nothing signalled", file=sys.stderr)
        return 2
    if args.key_drive:
        send = lambda: request_kuluu(args.key_drive)
    elif args.reference_port:
        send = lambda: reference_stop.send_shutdown(args.reference_port)
    else:
        send = lambda: False
    result = stop(args.pid, send, wait=args.wait)
    print(f"{kind} pid {args.pid}: {result}")
    if result != "exited" and kind == "reference":
        print("forced exit: reset char_flags.disconnecting before account reuse (reference_stop.py reset-sql)",
              file=sys.stderr)
    return 1 if result == "stuck" else 0


if __name__ == "__main__":
    sys.exit(main())
