#!/usr/bin/env python3
"""Send one slash line to a reference or a Kuluu client (kuluu-next-vtd2).

  slash_line.py reference --port 54300 '/item "Flarelet" <me>'
  slash_line.py kuluu --key-drive 9538 '/ja "Warcry" <me>'

Reference: the control `chat_send` command runs the line as typed, then `chat_log` returns the
lines it printed. Kuluu: a key-drive `text` that starts with `/` opens the chat line, and Enter
submits it. `Enter` first would open the command menu, so the tool never sends it first.
Quote item and ability names. GM lines (`!...`) go through the agent `chat` command instead.
"""
import argparse, json, socket, sys, time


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
            if reply.get("id") == key or "query" in reply and key == "query":
                return reply
        data = sock.recv(1 << 20)
        if not data:
            raise ConnectionError("socket closed")
        buf[0] += data


def run_reference(port, line, wait):
    sock = socket.create_connection(("127.0.0.1", port), timeout=30)
    buf = [b""]
    log = ask(sock, buf, {"id": 1, "cmd": "chat_log", "args": {"since": 0, "limit": 1}}, 1)
    since = log["result"]["last"]
    ask(sock, buf, {"id": 2, "cmd": "chat_send", "args": {"line": line}}, 2)
    time.sleep(wait)
    log = ask(sock, buf, {"id": 3, "cmd": "chat_log", "args": {"since": since, "limit": 50}}, 3)
    return reference_new_lines(log["result"], since)


def run_kuluu(port, line, wait):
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
    k = sub.add_parser("kuluu")
    k.add_argument("--key-drive", type=int, required=True, help="FFXI_KEY_DRIVE port you own")
    for s in (r, k):
        s.add_argument("--wait", type=float, default=3.0, help="seconds to wait after submit")
        s.add_argument("line")
    a = p.parse_args(argv)
    if a.side == "reference":
        for seq, text in run_reference(a.port, a.line, a.wait):
            print(seq, text.replace("\n", " | "))
    else:
        print("input_mode after submit:", run_kuluu(a.key_drive, a.line, a.wait))
    return 0


if __name__ == "__main__":
    sys.exit(main())
