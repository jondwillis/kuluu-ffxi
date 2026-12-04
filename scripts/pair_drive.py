#!/usr/bin/env python3
"""Drive one reference client and one Kuluu client with a single vocabulary.

Use this instead of a per-worker driver script. It attaches to clients you already
launched with run-reference.py and run-client.py. It never launches, stops, or leases anything.

Connections (flags, or the environment variable in brackets):
  --ref-port PORT      reference control port [XI_CONTROL_PORT]. There is no default port.
  --agent PATH         Kuluu agent socket, a Unix path of 103 bytes or less [FFXI_AGENT_LISTEN]
  --key-drive PORT     Kuluu key-drive TCP port [FFXI_KEY_DRIVE]

Verbs (--side ref|kuluu|both, default both):
  key KEY...           tap keys; --hold S holds each one
  chat LINE            send a chat or GM line by the route that works on that side
  text TEXT            type literal text into an open text field
  state [--path P]     print the side state as JSON
  wait EXPR            wait until a state predicate holds, with a required --timeout
  capture              capture a matched pair of frames and check they are fresh
  reset                release held keys
  norm KEY...          show how each side spells a key
  script FILE|-        run JSON-line steps on one or both sides
  trade|burst|windows|keydrive|motion ARGS...   run the existing tool unchanged

Keys use one set of names. Case does not matter. Aliases resolve per side:
  up down left right enter escape tab space backspace delete home end pageup pagedown
  numpad0..numpad9 numpad- numpad+ numpadenter f1..f12, single characters, ctrl+KEY chords.
  ArrowDown, Return, Esc, minus, subtract, NumpadSubtract, add and NumpadAdd are accepted.
  "minus" is the main-row "-". "subtract" and "menu" are the numpad minus key that opens the menu.
  A key a side cannot take raises an error. The Kuluu driver drops unknown names without one.

Predicates for wait: PATH, !PATH, PATH==V, PATH!=V, PATH~=REGEX, PATH>=N, PATH<=N, PATH>N, PATH<N.
PATH is dotted with [i] indexes, for example menu or player.zone. V is JSON or a bare string.

Script steps are JSON lines. A line starting with # is a comment. Each step has "do" and
optional "side". Fields by verb:
  {"do":"key","keys":["down","enter"],"hold":0.08,"gap":0.12}
  {"do":"chat","line":"!pos 0 0 0 230","ref_line":"...","kuluu_line":"...","route":"auto"}
  {"do":"text","text":"abc"}   {"do":"reset"}   {"do":"sleep","s":1.5}
  {"do":"state","path":"menu"}   {"do":"wait","expr":"menu==handover","timeout":20}
  {"do":"capture","name":"a1","out":"DIR","expect_change":true}
  {"do":"note","text":"free text for the log"}
Add "optional":true to a step to continue after its failure. Each step prints one result line.

Exit codes: 0 ok, 1 drive error, 2 usage, 3 wait timeout, 4 producer died, 5 capture not fresh.
"""
import argparse
import hashlib
import json
import os
import re
import socket
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import reference_text  # noqa: E402
import slash_line  # noqa: E402
import wait_for  # noqa: E402

EXIT_OK, EXIT_ERROR, EXIT_USAGE, EXIT_TIMEOUT, EXIT_DEAD, EXIT_STALE = 0, 1, 2, wait_for.EXIT_TIMEOUT, wait_for.EXIT_DEAD, 5

# The GM server rejects a line of 129 bytes and takes 115, so longer lines are refused here.
MAX_LINE_BYTES = 115
# A Unix socket path of 104 bytes or more does not fit sockaddr_un on macOS.
MAX_SOCKET_PATH = 103
# A capture after a send can show the previous state for about 0.3 s, so wait longer than that.
SETTLE_AFTER_SEND = 0.6
MAX_PAIR_SKEW = 0.3
# Mean luma under this value (0 to 255) is a dark frame, not a scene.
DARK_LUMA = 6.0
# Reference commands the control chat action ignores; they work as typed key events.
KEY_ONLY_COMMANDS = ("/trade",)

PASSTHROUGH = {
    "trade": "reference_trade.py",
    "burst": "burst_capture.py",
    "windows": "capture_windows.py",
    "keydrive": "capture_keydrive.py",
    "motion": "motion_pair.py",
}


class DriveError(Exception):
    pass


class WaitTimeout(DriveError):
    pass


class ProducerDied(DriveError):
    pass


class CaptureNotFresh(DriveError):
    pass


# --- key names ---------------------------------------------------------------------------------

ALIASES = {
    "arrowup": "up", "arrowdown": "down", "arrowleft": "left", "arrowright": "right",
    "return": "enter", "esc": "escape", "del": "delete", "pgup": "pageup", "pgdn": "pagedown",
    "prior": "pageup", "next": "pagedown", "back": "backspace", "minus": "-", "dash": "-",
    "subtract": "numpad-", "numpadsubtract": "numpad-", "numpadminus": "numpad-", "menu": "numpad-",
    "add": "numpad+", "plus": "numpad+", "+": "numpad+", "numpadadd": "numpad+", "numpadplus": "numpad+",
    "slash": "/", "period": ".", "comma": ",",
}
MODIFIERS = {"ctrl": "ctrl", "control": "ctrl", "shift": "shift", "alt": "alt", "cmd": "cmd", "win": "cmd"}
COMMON = (["enter", "escape", "tab", "space", "backspace", "delete", "home", "end", "pageup", "pagedown",
           "up", "down", "left", "right", "numpadenter", "numpad-", "numpad+"]
          + [f"numpad{i}" for i in range(10)] + [f"f{i}" for i in range(1, 13)])
KULUU_NAMES = set(COMMON) | {"printscreen"}
KULUU_CHARS = set("abcdefghijklmnopqrstuvwxyz0123456789/,.-[]")
REF_NAMES = set(COMMON) | {"insert", "numpad.", "numpad/", "numpad*", "printscreen"}
REF_CHARS = KULUU_CHARS | set("=;'`\\")
# Source: the key-drive resolver and the reference key table. Reference chords split on "+",
# so numpad+ is spelled "add" there.
KULUU_SPELLING = {"numpad-": "NumpadSubtract", "numpad+": "NumpadAdd", "numpadenter": "NumpadEnter"}
REF_SPELLING = {"numpad+": "add"}


def parse_key(name):
    """Return (modifiers, canonical key) for one key spec such as "ArrowDown" or "ctrl+a"."""
    text = str(name).strip().lower()
    if not text:
        raise DriveError("empty key name")
    if text in ALIASES:
        return [], ALIASES[text]
    parts = text.split("+") if "+" in text[:-1] else [text]
    mods = []
    for part in parts[:-1]:
        if part not in MODIFIERS:
            raise DriveError(f"unknown modifier {part!r} in key {name!r}")
        mods.append(MODIFIERS[part])
    key = parts[-1]
    return mods, ALIASES.get(key, key)


def kuluu_key(name):
    """Return (key-drive name, modifiers) for `name`, or raise DriveError when Kuluu cannot take it."""
    mods, key = parse_key(name)
    if key not in KULUU_NAMES and key not in KULUU_CHARS:
        raise DriveError(f"Kuluu key-drive has no key {name!r}; it drops unknown names silently")
    return KULUU_SPELLING.get(key, key), mods


def ref_key(name):
    """Return the reference `keys` spelling for `name`, or raise DriveError when it has none."""
    mods, key = parse_key(name)
    if key not in REF_NAMES and key not in REF_CHARS:
        raise DriveError(f"the reference has no key {name!r}")
    return "+".join(mods + [REF_SPELLING.get(key, key)])


def normalise(name):
    out = {"input": name}
    for side, fn in (("ref", ref_key), ("kuluu", lambda n: (lambda k, m: {"key": k, "modifiers": m} if m else k)(*kuluu_key(n)))):
        try:
            out[side] = fn(name)
        except DriveError as err:
            out[side] = None
            out[side + "_error"] = str(err)
    return out


# --- state predicates --------------------------------------------------------------------------

MISSING = object()
PREDICATE = re.compile(r"^\s*(?P<neg>!)?(?P<path>[A-Za-z_][\w.\[\]]*)\s*(?:(?P<op>==|!=|~=|>=|<=|>|<)\s*(?P<val>.*?))?\s*$")


def lookup(state, path):
    """Follow a dotted path with [i] indexes; MISSING when any step is absent."""
    cur = state
    for part in path.split("."):
        m = re.match(r"^([^\[]*)((?:\[\d+\])*)$", part)
        if not m:
            return MISSING
        if m[1]:
            if not isinstance(cur, dict) or m[1] not in cur:
                return MISSING
            cur = cur[m[1]]
        for idx in re.findall(r"\d+", m[2]):
            if not isinstance(cur, list) or int(idx) >= len(cur):
                return MISSING
            cur = cur[int(idx)]
    return cur


def parse_value(text):
    try:
        return json.loads(text)
    except ValueError:
        return text


def predicate(expr):
    """Compile a wait expression into a function from a state dict to (met, observed value)."""
    m = PREDICATE.match(expr)
    if not m:
        raise DriveError(f"bad predicate {expr!r}")
    path, op, neg = m["path"], m["op"], bool(m["neg"])
    want = parse_value(m["val"]) if op else None
    if op == "~=":
        try:
            rx = re.compile(m["val"])
        except re.error as err:
            raise DriveError(f"bad regex in predicate: {err}")

    def check(state):
        got = lookup(state, path)
        if op is None:
            return (got is not MISSING and bool(got)) != neg, got
        if got is MISSING:
            return op == "!=", None
        if op == "==":
            return got == want or str(got) == m["val"], got
        if op == "!=":
            return not (got == want or str(got) == m["val"]), got
        if op == "~=":
            return bool(rx.search(str(got))), got
        try:
            a, b = float(got), float(want)
        except (TypeError, ValueError):
            return False, got
        return {">=": a >= b, "<=": a <= b, ">": a > b, "<": a < b}[op], got

    return check


def wait_until(getter, expr, timeout, interval=0.5, pids=(), clock=time.monotonic, sleep=time.sleep):
    """Poll `getter()` until `expr` holds. Raise WaitTimeout, or ProducerDied when a pid exits."""
    if timeout <= 0:
        raise DriveError("--timeout must be positive")
    check = predicate(expr)
    start = clock()
    last = None
    while True:
        try:
            met, last = check(getter())
        except (OSError, DriveError) as err:
            met, last = False, f"unreadable: {err}"
        if met:
            return {"expr": expr, "value": last, "elapsed_s": round(clock() - start, 3)}
        for pid in pids:
            if not wait_for.pid_alive(pid):
                raise ProducerDied(f"pid {pid} is no longer alive")
        left = timeout - (clock() - start)
        if left <= 0:
            raise WaitTimeout(f"timeout after {timeout:g}s waiting for {expr!r}; last value {last!r}")
        sleep(min(interval, left))


# --- frames ------------------------------------------------------------------------------------

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}


def _unfilter(kind, line, prev, ch):
    row = bytearray(line)
    if kind == 0:
        return row
    if kind == 2:
        return bytearray((a + b) & 255 for a, b in zip(row, prev))
    for i in range(len(row)):
        left = row[i - ch] if i >= ch else 0
        up = prev[i]
        if kind == 1:
            row[i] = (row[i] + left) & 255
        elif kind == 3:
            row[i] = (row[i] + (left + up) // 2) & 255
        elif kind == 4:
            ul = prev[i - ch] if i >= ch else 0
            p = left + up - ul
            pa, pb, pc = abs(p - left), abs(p - up), abs(p - ul)
            pred = left if pa <= pb and pa <= pc else up if pb <= pc else ul
            row[i] = (row[i] + pred) & 255
        else:
            raise DriveError(f"bad PNG filter {kind}")
    return row


def png_stats(data, col_step=8, row_step=4):
    """Return width, height, mean luma and luma spread of an 8-bit non-interlaced PNG, by sampling."""
    if data[:8] != PNG_MAGIC:
        raise DriveError("not a PNG file")
    pos, idat, head = 8, [], None
    while pos + 8 <= len(data):
        size, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + size]
        pos += 12 + size
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if head is None or not idat:
        raise DriveError("truncated PNG")
    width, height, depth, ctype, _, _, interlace = head
    if depth != 8 or interlace or ctype not in CHANNELS:
        raise DriveError("PNG format not handled (needs 8-bit, not interlaced)")
    ch = CHANNELS[ctype]
    stride = width * ch
    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error as err:
        raise DriveError(f"truncated PNG data: {err}")
    if len(raw) < height * (stride + 1):
        raise DriveError("truncated PNG data")
    prev = bytearray(stride)
    total = count = 0
    low, high = 255.0, 0.0
    for y in range(height):
        base = y * (stride + 1)
        prev = _unfilter(raw[base], raw[base + 1:base + 1 + stride], prev, ch)
        if y % row_step:
            continue
        for x in range(0, width, col_step):
            px = prev[x * ch:x * ch + ch]
            v = px[0] if ch < 3 else (299 * px[0] + 587 * px[1] + 114 * px[2]) / 1000
            total += v
            count += 1
            low, high = min(low, v), max(high, v)
    return {"width": width, "height": height, "mean_luma": total / count if count else 0.0,
            "spread": high - low if count else 0.0}


def find_xi_mcp():
    """Import the reference host's frame converter; it needs only the standard library."""
    roots = [os.environ.get("XI_REFERENCE_ROOT"), ROOT / "reference/xi-on-anything"]
    parts = ROOT.parts
    if ".claude" in parts and "worktrees" in parts:
        roots.append(Path(*parts[:parts.index(".claude")]) / "reference/xi-on-anything")
    for root in roots:
        tools = Path(root) / "tools" if root else None
        if tools and (tools / "xi_mcp.py").is_file():
            sys.path.insert(0, str(tools))
            import xi_mcp
            return xi_mcp
    raise DriveError("reference tools/xi_mcp.py not found; set XI_REFERENCE_ROOT to the reference checkout")


def xif_to_png(xif_path, png_path):
    png = find_xi_mcp().frame_png(str(xif_path), 0)[0]
    Path(png_path).write_bytes(png)


def inspect_frame(path):
    data = Path(path).read_bytes()
    info = png_stats(data)
    info["sha1"] = hashlib.sha1(data).hexdigest()
    info["bytes"] = len(data)
    return info


# --- clients -----------------------------------------------------------------------------------

def _json_lines(buf):
    out = []
    for line in buf.split(b"\n"):
        try:
            out.append(json.loads(line))
        except ValueError:
            continue
    return out


class Reference:
    """The reference control port: one JSON line per request, one connection per call."""

    def __init__(self, port, timeout=30.0):
        self.port, self.timeout = int(port), timeout

    def call(self, cmd, args=None):
        try:
            with socket.create_connection(("127.0.0.1", self.port), timeout=self.timeout) as s:
                s.sendall((json.dumps({"id": 1, "cmd": cmd, "args": args or {}}) + "\n").encode())
                buf = b""
                while b"\n" not in buf:
                    chunk = s.recv(1 << 22)
                    if not chunk:
                        break
                    buf += chunk
        except OSError as err:
            raise DriveError(f"reference control port {self.port}: {err}")
        replies = _json_lines(buf.split(b"\n")[0])
        if not replies or not replies[0].get("ok"):
            raise DriveError(f"reference {cmd} failed: {replies[0] if replies else 'no reply'}")
        return replies[0].get("result")

    def state(self):
        return self.call("state")

    def keys(self, names, hold=0.08, gap=0.12):
        self.call("keys", {"keys": [ref_key(n) for n in names], "hold_ms": int(hold * 1000), "gap_ms": int(gap * 1000)})

    def reset(self):
        self.call("release_keys")

    def chat(self, line, route="auto", sleep=time.sleep):
        """Send `line`. `send` is the control chat_send; `input` sets the chat line then presses Enter;
        `type` pushes key events, which the closed chat line needs for commands chat_send ignores."""
        check_line(line)
        if route == "auto":
            route = "type" if line.split(" ")[0].lower() in KEY_ONLY_COMMANDS else "send"
        if route == "send":
            self.call("chat_send", {"line": line})
        elif route == "input":
            self.call("chat_input", {"text": line})
            self.keys(["enter"])
        elif route == "type":
            self._push("text", line, True)
            shown = (self.state() or {}).get("chat_input") or ""
            if line.strip() not in shown:
                raise DriveError(f"chat line did not open with the typed text; chat_input is {shown!r}")
            self._push("keys", ["enter"])
        else:
            raise DriveError(f"unknown reference chat route {route!r}")
        return route

    def text(self, text):
        for i in range(0, len(text), reference_text.MAX_TEXT):
            self._push("text", text[i:i + reference_text.MAX_TEXT])

    def _push(self, mode, payload, with_keys=False):
        """Push SDL text or key events through reference_text, which owns the Lua template."""
        try:
            items = (reference_text.text_items if mode == "text" else reference_text.key_items)(payload)
            reference_text.run(self.port, mode, items, with_keys)
        except (reference_text.TextError, RuntimeError, OSError) as err:
            raise DriveError(f"reference {mode} push: {err}")

    def screenshot(self, png_path, keep_raw=False):
        raw = Path(str(png_path) + ".xif")
        self.call("capture", {"path": str(raw)})
        xif_to_png(raw, png_path)
        if not keep_raw:
            raw.unlink(missing_ok=True)
        return png_path


class Kuluu:
    """A Kuluu client: the agent Unix socket and the key-drive TCP port (either may be absent)."""

    def __init__(self, agent=None, key_port=None, timeout=10.0):
        if agent and len(os.fsencode(agent)) > MAX_SOCKET_PATH:
            raise DriveError(f"agent socket path is {len(os.fsencode(agent))} bytes; the limit is {MAX_SOCKET_PATH}. Use a short path")
        self.agent, self.key_port, self.timeout = agent, key_port and int(key_port), timeout

    def agent_send(self, msg, read=0.0, sleep=time.sleep):
        """Send one agent command on a fresh connection and return the JSON lines read for `read` seconds.
        The socket serves one peer at a time, so the connection closes before this returns."""
        if not self.agent:
            raise DriveError("no Kuluu agent socket (--agent or FFXI_AGENT_LISTEN)")
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(self.timeout)
        try:
            s.connect(self.agent)
            s.sendall((json.dumps(msg) + "\n").encode())
            if not read:
                sleep(0.05)
                return []
            end, buf = time.monotonic() + read, b""
            s.settimeout(0.2)
            while time.monotonic() < end:
                try:
                    data = s.recv(1 << 20)
                except socket.timeout:
                    continue
                if not data:
                    break
                buf += data
            return _json_lines(buf)
        except OSError as err:
            raise DriveError(f"Kuluu agent socket {self.agent}: {err}")
        finally:
            s.close()

    def drive(self, msgs, pause=0.05, read=0.0, sleep=time.sleep):
        """Send key-drive lines on ONE connection, so held keys release when it closes."""
        if not self.key_port:
            raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
        try:
            with socket.create_connection(("127.0.0.1", self.key_port), timeout=self.timeout) as s:
                for m in msgs:
                    if isinstance(m, (int, float)):
                        sleep(m)
                        continue
                    s.sendall((json.dumps(m) + "\n").encode())
                    sleep(pause)
                if not read:
                    return []
                s.settimeout(read)
                try:
                    return _json_lines(s.recv(1 << 20))
                except socket.timeout:
                    return []
        except OSError as err:
            raise DriveError(f"Kuluu key-drive port {self.key_port}: {err}")

    def query(self, name):
        for reply in self.drive([{"query": name}], read=self.timeout):
            if reply.get("query") == name:
                return reply
        raise DriveError(f"no reply to key-drive query {name!r}")

    def state(self):
        if self.key_port:
            return self.query("world_input")
        for ev in self.agent_send({"cmd": "snapshot"}, read=2.0):
            if ev.get("type") == "snapshot":
                return ev
        raise DriveError("no snapshot event from the agent socket")

    def require(self, op, line="", route="auto"):
        """Raise before any send when this side lacks the connection `op` needs."""
        if op == "chat":
            typed = route == "type" or (route == "auto" and line.startswith("/") and self.key_port)
            if typed and not self.key_port:
                raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
            if not typed and not self.agent:
                raise DriveError("no Kuluu agent socket (--agent or FFXI_AGENT_LISTEN)")
        elif not self.key_port:
            raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")

    def keys(self, names, hold=0.0, gap=0.12, sleep=time.sleep):
        msgs = []
        for n in names:
            key, mods = kuluu_key(n)
            base = {"key": key, **({"modifiers": mods} if mods else {})}
            if hold:
                msgs += [dict(base, down=True), hold, dict(base, up=True), gap]
            else:
                msgs += [base, gap]
        self.drive(msgs, sleep=sleep)

    def reset(self):
        self.drive([{"reset": True}])

    def chat(self, line, route="auto", sleep=time.sleep):
        """Send `line`. GM and plain lines go through the agent `chat` action: typed `!` text acts as hotkeys.
        A `/` line is typed through key-drive, which opens the chat line itself."""
        check_line(line)
        if route == "auto":
            route = "type" if line.startswith("/") and self.key_port else "agent"
        if route == "agent":
            self.agent_send({"cmd": "chat", "kind": 0, "text": line})
        elif route == "type":
            first, pause, last = slash_line.kuluu_steps(line)
            self.drive(first)
            sleep(pause)
            mode = self.query("world_input").get("input_mode")
            if mode != "chat":
                raise DriveError(f"chat line did not open (input_mode {mode}); close menus and clear the target")
            self.drive(last)
        else:
            raise DriveError(f"unknown Kuluu chat route {route!r}")
        return route

    def text(self, text, sleep=time.sleep):
        self.drive([{"text": text}])
        sleep(max(0.2, 0.06 * len(text)))

    def screenshot(self, png_path, wait=8.0, clock=time.monotonic, sleep=time.sleep):
        """Request a key-drive screenshot and wait for a complete new file. This is the fallback
        for dark or blank ScreenCaptureKit windows. The client limits the rate to about 12 fps."""
        path = Path(png_path).absolute()
        path.unlink(missing_ok=True)
        self.drive([{"screenshot": str(path)}])
        end, size = clock() + wait, -1
        while clock() < end:
            now = path.stat().st_size if path.exists() else 0
            if now and now == size:
                return png_path
            size = now
            sleep(0.15)
        raise DriveError(f"no screenshot file at {path} after {wait:g}s")


def check_line(line, limit=MAX_LINE_BYTES):
    if not isinstance(line, str) or not line:
        raise DriveError("chat line must be a non-empty string")
    size = len(line.encode())
    if size > limit:
        raise DriveError(f"chat line is {size} bytes; the GM server rejects 129 and takes 115. Split the line")


# --- the pair ----------------------------------------------------------------------------------

class Pair:
    def __init__(self, ref=None, kuluu=None, clock=time.monotonic, sleep=time.sleep):
        self.ref, self.kuluu, self.clock, self.sleep = ref, kuluu, clock, sleep
        self.last_send = float("-inf")
        self.last_hash = {}

    def sides(self, side="both"):
        if side not in ("both", "ref", "kuluu"):
            raise DriveError(f"side must be ref, kuluu or both, not {side!r}")
        picked = [(n, c) for n, c in (("ref", self.ref), ("kuluu", self.kuluu)) if c and side in ("both", n)]
        if not picked or (side != "both" and len(picked) != 1):
            raise DriveError(f"side {side!r} is not attached")
        return picked

    def key(self, names, side="both", hold=0.0, gap=0.12):
        for n in names:  # validate every name on every side first, so one side never moves alone
            for name, _ in self.sides(side):
                (ref_key if name == "ref" else kuluu_key)(n)
        self._require(side, "key")
        for name, client in self.sides(side):
            if name == "ref":
                client.keys(names, hold or 0.08, gap)
            else:
                client.keys(names, hold, gap, sleep=self.sleep)
        self.last_send = self.clock()

    def _require(self, side, op, line="", route="auto"):
        if self.kuluu and side in ("both", "kuluu"):
            self.kuluu.require(op, line, route)

    def chat(self, line, side="both", ref_line=None, kuluu_line=None, route="auto"):
        self._require(side, "chat", kuluu_line or line, route)
        used = {}
        for name, client in self.sides(side):
            used[name] = client.chat((ref_line if name == "ref" else kuluu_line) or line, route, sleep=self.sleep)
        self.last_send = self.clock()
        return used

    def text(self, text, side="both"):
        self.sides(side)
        self._require(side, "text")
        for _, client in self.sides(side):
            client.text(text)
        self.last_send = self.clock()

    def reset(self, side="both"):
        self.sides(side)
        self._require(side, "reset")
        for _, client in self.sides(side):
            client.reset()

    def state(self, side="both"):
        return {name: client.state() for name, client in self.sides(side)}

    def wait(self, expr, side="both", timeout=30.0, interval=0.5, pids=()):
        """Wait on each side in turn under one shared deadline."""
        end = self.clock() + timeout
        out = {}
        for name, client in self.sides(side):
            out[name] = wait_until(client.state, expr, max(0.001, end - self.clock()), interval, pids, self.clock, self.sleep)
        return out

    def capture(self, out_dir, name, settle=None, expect_change=False, min_luma=DARK_LUMA, max_skew=MAX_PAIR_SKEW, retries=2):
        """Capture one frame from each attached side, then check both are usable.

        It waits until `settle` seconds (default 0.6) after the last send. It retries when a frame is
        dark, flat, identical to the previous one (with expect_change), or the two frames are more than
        `max_skew` seconds apart. Kuluu comes from key-drive screenshots, the reference from its control capture.
        """
        Path(out_dir).mkdir(parents=True, exist_ok=True)
        delay = self.last_send + (SETTLE_AFTER_SEND if settle is None else settle) - self.clock()
        if delay > 0:
            self.sleep(delay)
        report = {"name": name, "attempts": 0, "sides": {}}
        for attempt in range(retries + 1):
            report["attempts"] = attempt + 1
            problems, times = [], {}
            for side, client in self.sides("both"):
                png = str(Path(out_dir) / f"{name}_{side}.png")
                t0 = self.clock()
                client.screenshot(png) if side == "ref" else client.screenshot(png, clock=self.clock, sleep=self.sleep)
                t1 = self.clock()
                info = inspect_frame(png)
                times[side] = (t0 + t1) / 2
                info.update(path=png, t_start=t0, t_done=t1)
                if info["mean_luma"] < min_luma:
                    problems.append(f"{side} frame is dark (mean luma {info['mean_luma']:.1f})")
                elif info["spread"] == 0:
                    problems.append(f"{side} frame is flat")
                if expect_change and self.last_hash.get(side) == info["sha1"]:
                    problems.append(f"{side} frame is identical to the previous capture (stale)")
                self.last_hash[side] = info["sha1"]
                report["sides"][side] = info
            if len(times) == 2 and abs(times["ref"] - times["kuluu"]) > max_skew:
                problems.append(f"frames are {abs(times['ref'] - times['kuluu']):.2f}s apart (limit {max_skew})")
            report["problems"] = problems
            report["ok"] = not problems
            if not problems:
                break
        return report


# --- script mode -------------------------------------------------------------------------------

def run_step(pair, step):
    verb, side = step.get("do"), step.get("side", "both")
    if verb == "key":
        pair.key(step["keys"], side, step.get("hold", 0.0), step.get("gap", 0.12))
    elif verb == "chat":
        return {"routes": pair.chat(step["line"], side, step.get("ref_line"), step.get("kuluu_line"), step.get("route", "auto"))}
    elif verb == "text":
        pair.text(step["text"], side)
    elif verb == "reset":
        pair.reset(side)
    elif verb == "sleep":
        pair.sleep(float(step["s"]))
    elif verb == "state":
        state = pair.state(side)
        if step.get("path"):
            state = {k: (None if (v := lookup(s, step["path"])) is MISSING else v) for k, s in state.items()}
        return {"state": state}
    elif verb == "wait":
        return {"met": pair.wait(step["expr"], side, float(step.get("timeout", 30)), float(step.get("interval", 0.5)))}
    elif verb == "capture":
        report = pair.capture(step.get("out", "."), step["name"], step.get("settle"), step.get("expect_change", False))
        if not report["ok"]:
            raise CaptureNotFresh("; ".join(report["problems"]))
        return {"capture": report}
    elif verb == "note":
        pass
    else:
        raise DriveError(f"unknown step verb {verb!r}")
    return {}


def error_code(err):
    return {WaitTimeout: EXIT_TIMEOUT, ProducerDied: EXIT_DEAD, CaptureNotFresh: EXIT_STALE}.get(type(err), EXIT_ERROR)


def run_script(pair, lines, emit=print):
    """Run JSON-line steps in order. Return 0, or the exit code of the first failed required step."""
    code = EXIT_OK
    for number, raw in enumerate(lines, 1):
        raw = raw.strip()
        if not raw or raw.startswith("#"):
            continue
        try:
            step = json.loads(raw)
            result = {"step": number, "do": step.get("do"), "ok": True, **run_step(pair, step)}
        except (ValueError, KeyError, TypeError, AttributeError) as err:
            step, result = {}, {"step": number, "ok": False, "error": f"bad step: {err!r}"}
            code = EXIT_USAGE
        except DriveError as err:
            result = {"step": number, "do": step.get("do"), "ok": False, "error": str(err)}
            code = error_code(err)
        emit(json.dumps(result))
        if not result["ok"] and not step.get("optional"):
            return code
        if not result["ok"]:
            code = EXIT_OK
    return code


# --- command line ------------------------------------------------------------------------------

def build_pair(args):
    ref_port = args.ref_port or os.environ.get("XI_CONTROL_PORT")
    agent = args.agent or os.environ.get("FFXI_AGENT_LISTEN")
    key_port = args.key_drive or os.environ.get("FFXI_KEY_DRIVE")
    if agent == "auto":
        agent = None
    ref = Reference(ref_port) if ref_port else None
    kuluu = Kuluu(agent, key_port) if (agent or key_port) else None
    return Pair(ref, kuluu)


def build_parser():
    # The connection flags work before or after the verb; SUPPRESS keeps a value given first.
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--ref-port", type=int, default=argparse.SUPPRESS)
    common.add_argument("--agent", default=argparse.SUPPRESS)
    common.add_argument("--key-drive", type=int, default=argparse.SUPPRESS)
    common.add_argument("--side", choices=("ref", "kuluu", "both"), default=argparse.SUPPRESS)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter, parents=[common])
    sub = p.add_subparsers(dest="verb", required=True)
    k = sub.add_parser("key", parents=[common])
    k.add_argument("keys", nargs="+")
    k.add_argument("--hold", type=float, default=0.0)
    k.add_argument("--gap", type=float, default=0.12)
    c = sub.add_parser("chat", parents=[common])
    c.add_argument("line")
    c.add_argument("--ref-line")
    c.add_argument("--kuluu-line")
    c.add_argument("--route", default="auto")
    sub.add_parser("text", parents=[common]).add_argument("text")
    s = sub.add_parser("state", parents=[common])
    s.add_argument("--path")
    w = sub.add_parser("wait", parents=[common])
    w.add_argument("expr")
    w.add_argument("--timeout", type=float, required=True)
    w.add_argument("--interval", type=float, default=0.5)
    w.add_argument("--pid", type=int, action="append", default=[])
    cp = sub.add_parser("capture", parents=[common])
    cp.add_argument("--out", required=True)
    cp.add_argument("--name", default="pair")
    cp.add_argument("--settle", type=float)
    cp.add_argument("--expect-change", action="store_true")
    sub.add_parser("reset", parents=[common])
    sub.add_parser("norm", parents=[common]).add_argument("keys", nargs="+")
    sc = sub.add_parser("script", parents=[common])
    sc.add_argument("file", help="JSON-lines step file, or - for stdin")
    return p


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if argv and argv[0] in PASSTHROUGH:
        return subprocess.call([sys.executable, str(HERE / PASSTHROUGH[argv[0]]), *argv[1:]])
    try:
        args = build_parser().parse_args(argv)
    except SystemExit as exc:
        return EXIT_USAGE if exc.code else 0
    for name, default in (("ref_port", None), ("agent", None), ("key_drive", None), ("side", "both")):
        setattr(args, name, getattr(args, name, default))
    if args.verb == "norm":
        for name in args.keys:
            print(json.dumps(normalise(name)))
        return EXIT_OK
    try:
        pair = build_pair(args)
        if args.verb == "key":
            pair.key(args.keys, args.side, args.hold, args.gap)
        elif args.verb == "chat":
            print(json.dumps(pair.chat(args.line, args.side, args.ref_line, args.kuluu_line, args.route)))
        elif args.verb == "text":
            pair.text(args.text, args.side)
        elif args.verb == "state":
            state = pair.state(args.side)
            if args.path:
                state = {k: (None if (v := lookup(s, args.path)) is MISSING else v) for k, s in state.items()}
            print(json.dumps(state))
        elif args.verb == "wait":
            print(json.dumps(pair.wait(args.expr, args.side, args.timeout, args.interval, args.pid)))
        elif args.verb == "capture":
            report = pair.capture(args.out, args.name, args.settle, args.expect_change)
            print(json.dumps(report))
            if not report["ok"]:
                print("pair_drive: " + "; ".join(report["problems"]), file=sys.stderr)
                return EXIT_STALE
        elif args.verb == "reset":
            pair.reset(args.side)
        elif args.verb == "script":
            lines = sys.stdin if args.file == "-" else Path(args.file).read_text().splitlines()
            return run_script(pair, lines)
    except DriveError as err:
        print(f"pair_drive: {err}", file=sys.stderr)
        return error_code(err)
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main())
