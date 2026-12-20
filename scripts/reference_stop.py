"""Bounded stop for an owned reference client, and the SQL that clears a stale disconnect flag.

Cause (kuluu-next-zu1w): the pinned port unloads addons, including the control addon, before the
original parser accepts `/shutdown`. A rejected or unfinished shutdown then leaves a live process with
no control connection and nothing left to retry through. `scripts/reference-patches/addon-shutdown-lifecycle.patch`
removes that early unload; the pin does not carry it.
Safe stop: send `/shutdown` once, wait with a deadline, then SIGTERM only the PID the runner started.
A forced exit leaves `char_flags.disconnecting=1`, so `reset_disconnecting_sql` runs before account reuse.
"""

import argparse
import json
import os
import signal
import socket
import sys
import time

DEFAULT_WAIT = 90.0
TERM_WAIT = 10.0


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def send_shutdown(port, timeout=5.0):
    """Send `/shutdown` through control `chat_send`. A refused or closed connection is not an error."""
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=timeout) as sock:
            sock.sendall((json.dumps({"id": 1, "cmd": "chat_send", "args": {"line": "/shutdown"}}) + "\n").encode())
            sock.recv(1 << 16)
        return True
    except OSError:
        return False


def stop_reference(pid, send, *, wait=DEFAULT_WAIT, term_wait=TERM_WAIT, alive=pid_alive,
                   kill=os.kill, clock=time.monotonic, sleep=time.sleep):
    """Return 'exited', 'terminated' or 'stuck'. Signals go to `pid` only, never to a group."""
    if type(pid) is not int or pid <= 1:
        raise ValueError(f"Refusing to signal PID {pid!r}")
    if not alive(pid):
        return "exited"
    send()
    for limit, outcome, action in ((wait, "exited", None), (term_wait, "terminated", signal.SIGTERM)):
        if action is not None:
            try:
                kill(pid, action)
            except ProcessLookupError:
                return outcome
        deadline = clock() + limit
        while clock() < deadline:
            if not alive(pid):
                return outcome
            sleep(0.5)
    return "stuck" if alive(pid) else "terminated"


def reset_disconnecting_sql(char_id):
    """UPDATE for one leased character. Run it only after the process is gone and accounts_sessions is empty."""
    if isinstance(char_id, bool) or not isinstance(char_id, int) or char_id <= 0:
        raise ValueError(f"char id must be a positive integer, got {char_id!r}")
    return [f"UPDATE char_flags SET disconnecting=0 WHERE charid={char_id};",
            f"SELECT charid,disconnecting FROM char_flags WHERE charid={char_id};"]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="mode", required=True)
    stop = sub.add_parser("stop", help="Stop the owned reference PID with a bounded wait.")
    stop.add_argument("--pid", type=int, required=True)
    stop.add_argument("--port", type=int, default=os.environ.get("XI_CONTROL_PORT"), required=not os.environ.get("XI_CONTROL_PORT"),
                     help="reference control port [XI_CONTROL_PORT]; there is no default, since run-reference.py may pick another")
    stop.add_argument("--wait", type=float, default=DEFAULT_WAIT)
    sql = sub.add_parser("reset-sql", help="Print the disconnecting reset for one char id; connects to nothing.")
    sql.add_argument("--char-id", type=int, required=True)
    args = ap.parse_args(argv)
    if args.mode == "reset-sql":
        print("\n".join(reset_disconnecting_sql(args.char_id)))
        return 0
    result = stop_reference(args.pid, lambda: send_shutdown(args.port), wait=args.wait)
    print(f"reference pid {args.pid}: {result}")
    if result == "terminated":
        print("forced exit: reset char_flags.disconnecting and check accounts_sessions before reuse", file=sys.stderr)
    return 1 if result == "stuck" else 0


if __name__ == "__main__":
    sys.exit(main())
