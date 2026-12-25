#!/usr/bin/env python3
"""Refuse world-state GM lines sent to a client that is logged in to shared xi-trial (kuluu-next-xajx).

`!addtime`, `!setweather`, `!weather`, and `!exec` lines with SetTimeOffset or setWeather change server time or
weather for every player. They belong on a local or lock server (docs/trial-server-gm-notes.md).

The server comes from the client process: the port's listener PID, then its `--auth-port` (Kuluu) or `--authport`
(reference) argument, classified by flow_report.server_class. A client whose server is unknown is refused too.
`--allow-shared-world-state` (or `allow_shared_world_state(True)`) lifts the refusal; no script sets it by itself.
"""
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import flow_report  # noqa: E402
import lsof_deadline  # noqa: E402

OVERRIDE_FLAG = "--allow-shared-world-state"
_DIRECT = re.compile(r"^\s*!(addtime|setweather|weather)\b", re.IGNORECASE)
_EXEC = re.compile(r"^\s*!exec\b.*(SetTimeOffset|setWeather)", re.IGNORECASE)
_AUTH_PORT = re.compile(r"--auth-?port[= ]+(\d+)")
_allowed = False


class WorldStateRefused(Exception):
    pass


def allow_shared_world_state(value=True):
    """Set the explicit override. Only a command-line flag may call this."""
    global _allowed
    _allowed = bool(value)


def is_world_state_line(line):
    return isinstance(line, str) and bool(_DIRECT.match(line) or _EXEC.match(line))


def _listener(port):
    """The PID behind `port`. Without an `lsof` answer the launch record names it; else None, and `check` refuses."""
    try:
        text = lsof_deadline.lsof("-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t").stdout
    except lsof_deadline.NoAnswer:
        import stop_client
        return stop_client.recorded_client(port)
    pids = [int(x) for x in text.split() if x.isdigit()]
    return pids[0] if pids else None


def _command(pid):
    try:
        return subprocess.run(["ps", "-o", "args=", "-p", str(pid)], capture_output=True, text=True).stdout
    except OSError:
        return ""


def server_of(port, listener=_listener, command=_command):
    """`shared`, `lock`, `local`, `other`, or None when the client behind `port` cannot be read."""
    if not port:
        return None
    pid = listener(port)
    found = _AUTH_PORT.search(command(pid) or "") if pid else None
    return flow_report.server_class(found.group(1)) if found else None


def check(line, port, server=server_of):
    """Raise WorldStateRefused when `line` is a world-state line and `port`'s client is not known to be off xi-trial."""
    if _allowed or not is_world_state_line(line):
        return
    where = server(port)
    if where in ("lock", "local", "other"):
        return
    kind = "weather" if re.search(r"weather", line, re.IGNORECASE) else "time"
    why = "is logged in to shared xi-trial" if where == "shared" else f"has an unknown server (port {port})"
    raise WorldStateRefused(
        f"refused {line.split()[0]!r}: the client {why}, and this line changes world state for every player. "
        f"Run it on your own server: `BEADS_ACTOR=<actor> python3 scripts/synthetic_provider.py local any lock acquire --why {kind}`, "
        f"then launch the client against it. To send it here anyway, pass {OVERRIDE_FLAG}.")
