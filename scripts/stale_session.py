#!/usr/bin/env python3
"""Wait out a stale server session before a trial client logs in.

A client that exits without /shutdown leaves its session on the LSB map server, bound to the dead
client's UDP port, and its `accounts_sessions` row. Until the map server times the session out
(about 65 s after the last packet), the next login on the account fails with
FFXI-3201 ("already logged in"). The timeout deletes the row, so a missing row means a clean login.
`run-client.py` and `run-reference.py` call `prepare_login` before they launch:

- A local slot whose database lacks the account: stop with exit 2. The sign-in would fail after the
  launch.
- A local slot that loads a zone list does not load the character's saved zone: stop with exit 2.
  The login would hang before zone-in and leave a session row that blocks the next try.
- No row: log in.
- A client on this host runs on the account: stop with exit 2. Send it /shutdown first.
- Otherwise wait for the server to drop the row, and exit 75 (queue) if it stays.

Never delete the row to skip the wait. The lobby then accepts the login, but the map server ignores
the new client's 0x00A while it holds the old session, and its timeout then removes the new
pending session too: the client hangs before zone-in.

  python3 scripts/stale_session.py --credentials FILE [--server-ports AUTH,...]   # report only
  python3 scripts/stale_session.py --credentials FILE --wait                      # act as a launcher does
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import host_capacity  # noqa: E402

EXIT_ATTACHED = 2
EXIT_UNLOADED_ZONE = 2
EXIT_NO_ACCOUNT = 2
EXIT_QUEUE = 75
SHARED_AUTH_PORT = 58431
# synthetic_provider.py local slots: slot N publishes auth on 57431 + 10 * N.
LOCAL_AUTH_PORT, LOCAL_PORT_STEP, LOCAL_SLOTS = 57431, 10, 8
# A `synthetic_provider.py local acquire --zones` hold points every other zone at this port.
UNUSED_ZONE_PORT = 1
MARIADB = 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" -N {database}'
ACCOUNT_NAME = re.compile(r"^[A-Za-z0-9_]{1,16}$")
CREDENTIALS_ENV = re.compile(r"\bKULUU_CREDENTIALS_FILE=(\S+)")
CHARACTER_ARG = re.compile(r"\s--character\s+(\S+)")
USER_ARG = re.compile(r"\s--user\s+(\S+)")


def server_for(auth_port):
    """The database command for the server on `auth_port`, or None for an unknown server."""
    if auth_port == SHARED_AUTH_PORT:
        return {"name": "xi-trial",
                "sql": ["docker", "--context", "xi-trial", "exec", "-i", "xi-trial-database-1", "sh", "-c",
                        MARIADB.format(database='"$MARIADB_DATABASE"')]}
    slot, offset = divmod(auth_port - LOCAL_AUTH_PORT, LOCAL_PORT_STEP)
    if offset == 0 and 0 <= slot < LOCAL_SLOTS:
        suffix = f"-{slot}" if slot else ""
        return {"name": f"local slot {slot}",
                "sql": ["docker", "exec", "-i", f"xi-local{suffix}-database-1", "sh", "-c",
                        MARIADB.format(database="xidb")]}
    return None


def run_sql(server, statement):
    result = subprocess.run(server["sql"], input=statement, capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"exit {result.returncode}")
    return [line.split("\t") for line in result.stdout.splitlines() if line.strip()]


def session_rows(server, user, sql=run_sql):
    """[(charid, charname)] for every session row of the account."""
    return [tuple(row[:2]) for row in sql(server, (
        "SELECT s.charid, IFNULL(c.charname, '') FROM accounts_sessions s JOIN accounts a ON a.id = s.accid "
        f"LEFT JOIN chars c ON c.charid = s.charid WHERE a.login = '{user}';"))]


def account_missing(server, user, sql=run_sql):
    """Whether the server's database has no such login. An answer that is not a zero count is not."""
    return [row[:1] for row in sql(server, f"SELECT COUNT(*) FROM accounts WHERE login = '{user}';")] == [["0"]]


def unloaded_zone_characters(server, user, character=None, sql=run_sql):
    """[(charname, zone)] for the account's characters saved in a zone that the local hold does not load."""
    named = f" AND c.charname = '{character}'" if character and character.isalpha() else ""
    return [tuple(row[:2]) for row in sql(server, (
        "SELECT c.charname, c.pos_zone FROM chars c JOIN accounts a ON a.id = c.accid "
        "JOIN zone_settings z ON z.zoneid = c.pos_zone "
        f"WHERE a.login = '{user}' AND z.zoneport = {UNUSED_ZONE_PORT}{named};"))]


def credentials_user(path):
    try:
        return json.loads(Path(path).read_text()).get("user")
    except (OSError, ValueError, AttributeError):
        return None


def process_text(pid, environment=False):
    """The command line of `pid`, with its environment appended when asked (same user only)."""
    flags = ["-E"] if environment else []
    result = subprocess.run(["ps", *flags, "-ww", "-o", "command=", "-p", str(pid)], capture_output=True, text=True)
    return result.stdout.strip()


def attached_clients(user, names, clients=host_capacity.running_clients, text=process_text):
    """Pids of clients on this host that run on `user`, or might: an unreadable client counts."""
    names = {name.lower() for name in names if name}
    found = []
    for pid, kind in clients().items():
        if kind == "reference":
            match = USER_ARG.search(text(pid))
            if match is None or match.group(1) == user:
                found.append(pid)
            continue
        command = text(pid, environment=True)
        credentials = CREDENTIALS_ENV.search(command)
        owner = credentials_user(credentials.group(1)) if credentials else None
        character = CHARACTER_ARG.search(command)
        if owner == user or (owner is None and (character is None or character.group(1).lower() in names)):
            found.append(pid)
    return found


def prepare_login(auth_port, user, environment=os.environ, *, character=None, sql=run_sql,
                  attached=attached_clients, sleep=time.sleep, clock=time.monotonic, stream=sys.stderr, wait=None):
    """Return when the account has no session row. Exit 2 when a local client holds it, a local slot lacks
    it or does not load the character's saved zone, 75 on timeout."""
    server = server_for(auth_port)
    if server is None or not user or not ACCOUNT_NAME.match(user):
        return "skipped"
    if environment.get("KULUU_SESSION_CHECK", "").lower() in ("off", "0", "no"):
        return "skipped"
    wait = float(environment.get("KULUU_SESSION_WAIT", 150)) if wait is None else wait
    started = clock()
    say = lambda text: print(f"session: {text}", file=stream, flush=True)  # noqa: E731
    if server["name"].startswith("local"):
        try:
            absent = account_missing(server, user, sql)
        except (OSError, RuntimeError, subprocess.TimeoutExpired):
            absent = False
        if absent:
            slot = server["name"].split()[-1]
            say(f"{server['name']} has no account {user}: its database is older than the account or the "
                f"credential file names the shared login. Write the slot's file with `synthetic_provider.py "
                f"local {slot} creds SOURCE OUT`; for a newer account, reseed the slot (`local {slot} down`, "
                f"then `local {slot} seed --force`).")
            raise SystemExit(EXIT_NO_ACCOUNT)
        try:
            outside = unloaded_zone_characters(server, user, character, sql)
        except (OSError, RuntimeError, subprocess.TimeoutExpired):
            outside = []
        if outside:
            places = ", ".join(f"{name} in zone {zone}" for name, zone in outside)
            say(f"{places}: {server['name']} does not load that zone (its --zones list), so the login would "
                "hang and leave a stale session. Move the character offline into a loaded zone "
                "(synthetic_provider.py local N place FIXTURE NAME), or acquire again with the zone in --zones.")
            raise SystemExit(EXIT_UNLOADED_ZONE)
    reported = False
    while True:
        try:
            rows = session_rows(server, user, sql)
        except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
            say(f"cannot read sessions on {server['name']} ({error}); launching unchecked")
            return "unchecked"
        if not rows:
            if reported:
                record("session-wait", clock() - started, environment, server=server["name"])
                say(f"{user} has no session on {server['name']} after {clock() - started:.0f} s")
            return "clear"
        names = [name for _, name in rows]
        pids = attached(user, names)
        if pids:
            say(f"{user} ({', '.join(names)}) is logged in on {server['name']} by client pid "
                f"{', '.join(map(str, pids))} on this host. Send it /shutdown and wait for the pid to exit.")
            raise SystemExit(EXIT_ATTACHED)
        if clock() - started >= wait:
            record("session-wait", clock() - started, environment, server=server["name"], outcome="timeout")
            say(f"{user} ({', '.join(names)}) still has a session on {server['name']} after {wait:.0f} s. "
                "A client on another host may hold it. Queue and try again later.")
            raise SystemExit(EXIT_QUEUE)
        if not reported:
            say(f"{user} ({', '.join(names)}) has a session on {server['name']} and no client on this host "
                f"runs on it; waiting up to {wait:.0f} s for the server to time it out")
            reported = True
        sleep(5)


def record(phase, seconds, environment, **fields):
    try:
        import trial_timing
    except ImportError:
        return
    trial_timing.record(phase, seconds, environment, **fields)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--credentials", type=Path, required=True)
    parser.add_argument("--server-ports", default=f"{SHARED_AUTH_PORT}")
    parser.add_argument("--wait", action="store_true", help="wait or refuse as a launcher does")
    args = parser.parse_args(argv)
    user = credentials_user(args.credentials)
    server = server_for(int(args.server_ports.split(",")[0]))
    if server is None or not user:
        print("unknown server or credentials")
        return 1
    if args.wait:
        print(prepare_login(int(args.server_ports.split(",")[0]), user))
        return 0
    rows = session_rows(server, user)
    pids = attached_clients(user, [name for _, name in rows]) if rows else []
    print(json.dumps({"server": server["name"], "user": user, "sessions": rows, "attached_pids": pids}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
