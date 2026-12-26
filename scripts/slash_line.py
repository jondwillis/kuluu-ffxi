#!/usr/bin/env python3
"""Send one slash line to a reference or a Kuluu client (kuluu-next-vtd2).

  slash_line.py reference --port 54300 '/item "Flarelet" <me>'
  slash_line.py kuluu --key-drive 9538 '/ja "Warcry" <me>'

Reference: the control `chat_send` command runs the line as typed, then `chat_log` returns the
lines it printed. Kuluu: a key-drive `text` that starts with `/` opens the chat line, and Enter
submits it. `Enter` first would open the command menu, so the tool never sends it first.
Quote item and ability names. Reference GM lines (`!...`) work too: the tool waits for an empty chat input and 2 s since its last line.
"""
import argparse, json, os, socket, sys, tempfile, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import client_pacing
import key_drive_reply  # noqa: E402
import world_state_guard  # noqa: E402

# Seconds between two lines to one reference; a GM line sent sooner is dropped.
GM_GAP = 2.0


def kuluu_steps(line):
    """Key-drive lines for one slash line: the text, a typing pause, then Enter."""
    if not line.startswith("/"):
        raise ValueError("a Kuluu slash line must start with '/'; send GM lines with the agent chat command")
    return [{"text": line}], max(0.5, 0.06 * len(line)), [{"key": "Enter"}]


def reference_new_lines(log, since):
    return [(x["seq"], x["text"]) for x in log["lines"] if x["seq"] > since]


def ask(sock, buf, msg, key):
    sock.sendall((json.dumps(msg) + "\n").encode())
    while True:
        while b"\n" in buf[0]:
            line, buf[0] = buf[0].split(b"\n", 1)
            reply = json.loads(line)
            if key_drive_reply.refusal(reply):
                raise RuntimeError(f"key-drive: {key_drive_reply.refusal(reply)}")
            if reply.get("id") == key or "query" in reply and key == "query":
                return reply
        data = sock.recv(1 << 20)
        if not data:
            raise ConnectionError("socket closed")
        buf[0] += data


def checked(reply, cmd):
    """The result of an `ok` reply. A refused command raises instead of passing as a silent no-op."""
    if not reply.get("ok"):
        raise RuntimeError(f"reference {cmd} failed: {reply}")
    return reply.get("result")


def pace_path(port):
    return Path(tempfile.gettempdir()) / f"slash_line_{port}.stamp"


def pace(port, now=time.time, sleep=time.sleep):
    """Wait until GM_GAP seconds passed since the last line this tool sent to `port`.
    The GM server drops a line that follows another too closely, with no reply."""
    path = pace_path(port)
    try:
        wait = float(path.read_text()) + GM_GAP - now()
    except (OSError, ValueError):
        wait = 0.0
    if wait > 0:
        sleep(wait)


def stamp(port, now=time.time):
    try:
        pace_path(port).write_text(repr(now()))
    except OSError:
        pass


def wait_chat_idle(sock, buf, timeout=5.0, sleep=time.sleep):
    """The previous line may still sit in the chat input; chat_send then appends to it and fails."""
    waited = 0.0
    while True:
        state = checked(ask(sock, buf, {"id": 10, "cmd": "state", "args": {}}, 10), "state")
        state = state if isinstance(state, dict) else {}
        if not (state.get("chat_input") or "").strip():
            return True
        if waited >= timeout:
            raise RuntimeError(f"chat input still holds {state['chat_input']!r}; a previous line did not submit")
        sleep(0.25)
        waited += 0.25


def run_reference(port, line, wait, character=None):
    world_state_guard.check(line, port)
    pace(port)
    sock = socket.create_connection(("127.0.0.1", port), timeout=30)
    buf = [b""]
    with sock:
        if character:
            state = checked(ask(sock, buf, {"id": 11, "cmd": "state", "args": {}}, 11), "state")
            refusal = client_pacing.character_refusal(state, port, character)
            if refusal:
                raise RuntimeError(refusal)
        log = checked(ask(sock, buf, {"id": 1, "cmd": "chat_log", "args": {"since": 0, "limit": 1}}, 1), "chat_log")
        since = log["last"]
        wait_chat_idle(sock, buf)
        checked(ask(sock, buf, {"id": 2, "cmd": "chat_send", "args": {"line": line}}, 2), "chat_send")
        stamp(port)
        time.sleep(wait)
        log = checked(ask(sock, buf, {"id": 3, "cmd": "chat_log", "args": {"since": since, "limit": 50}}, 3), "chat_log")
    return reference_new_lines(log, since)


def run_kuluu(port, line, wait):
    world_state_guard.check(line, port)
    first, pause, last = kuluu_steps(line)
    sock = socket.create_connection(("127.0.0.1", port), timeout=10)
    for msg in first:
        sock.sendall((json.dumps(msg) + "\n").encode())
    time.sleep(pause)
    mode = ask(sock, [b""], {"query": "world_input"}, "query")["input_mode"]
    if mode != "chat":
        raise RuntimeError(f"chat line did not open (input_mode {mode}); close menus and clear the target")
    for msg in last:
        sock.sendall((json.dumps(msg) + "\n").encode())
    time.sleep(wait)
    return ask(sock, [b""], {"query": "world_input"}, "query")["input_mode"]


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="side", required=True)
    r = sub.add_parser("reference")
    r.add_argument("--port", type=int, required=True, help="control port you own")
    r.add_argument("--character", default=os.environ.get("XI_CONTROL_CHARACTER"),
                   help="refuse unless that reference is in zone as this character [XI_CONTROL_CHARACTER]")
    k = sub.add_parser("kuluu")
    k.add_argument("--key-drive", type=int, required=True, help="FFXI_KEY_DRIVE port you own")
    for s in (r, k):
        s.add_argument("--wait", type=float, default=3.0, help="seconds to wait after submit")
        s.add_argument("line")
        s.add_argument(world_state_guard.OVERRIDE_FLAG, action="store_true", help="send world-state GM lines to a client on shared xi-trial")
    a = p.parse_args(argv)
    if a.allow_shared_world_state:
        world_state_guard.allow_shared_world_state()
    try:
        return send(a)
    except world_state_guard.WorldStateRefused as err:
        sys.exit(str(err))


def send(a):
    if a.side == "reference":
        for seq, text in run_reference(a.port, a.line, a.wait, a.character):
            print(seq, text.replace("\n", " | "))
    else:
        print("input_mode after submit:", run_kuluu(a.key_drive, a.line, a.wait))
    return 0


if __name__ == "__main__":
    sys.exit(main())
