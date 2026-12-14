#!/usr/bin/env python3
"""End one owned Kuluu or reference client by PID, with a bounded wait.

  stop_client.py --pid 4242 --key-drive 9538        (Kuluu: type /shutdown on the chat line first)
  stop_client.py --pid 4243 --reference-port 54300  (reference: send /shutdown through control first)
  stop_client.py --pid 4242                         (no request; signal only)

The request is sent once. `/shutdown` alone is not a reliable stop: Kuluu sends it as say text during an event
and returns to the launcher without exiting, and the pinned reference can hang after its addons unload.
So the tool waits `--wait` seconds (default 20), sends SIGTERM to that PID, waits 10 s, then sends SIGKILL.
It signals only the given PID, and only when `ps` shows it as a Kuluu or reference client.

A forced exit leaves a server session for about 65 s; `run-client.py` and `run-reference.py` wait for it.
For a forced reference exit, also see `reference_stop.py reset-sql`.
Exit codes: 0 the process is gone; 1 it survived SIGKILL; 2 the PID is not a client.
"""

import argparse
import os
import signal
import subprocess
import sys
import time

import host_capacity
import reference_stop

DEFAULT_WAIT = 20.0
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


def main(argv=None, clients=host_capacity.running_clients):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--pid", type=int, required=True)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--key-drive", type=int, metavar="PORT", help="Kuluu key-drive port for the exit request.")
    group.add_argument("--reference-port", type=int, metavar="PORT", help="Reference control port for the exit request.")
    parser.add_argument("--wait", type=float, default=DEFAULT_WAIT, help="Seconds to wait before SIGTERM (default 20).")
    args = parser.parse_args(argv)
    if not alive(args.pid):
        print(f"client pid {args.pid}: exited")
        return 0
    kind = clients().get(args.pid)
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
