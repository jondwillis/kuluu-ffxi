#!/usr/bin/env python3
"""Frame-stamped incoming-packet tap for a running reference client (kuluu-next-trc2).

It installs a read-only packet_in/frame listener through the control port's `lua` command.
Each record has the packet id, size, a frame counter, and the host clock in seconds converted to
the time.monotonic() clock that scripts/capture_windows.py writes as t_mono.
The reference's xi.clock() is CLOCK_MONOTONIC, which counts sleep; time.monotonic() on macOS does
not. The control JSON keeps only six significant digits, so times travel as strings.
The tool measures the offset around one control round trip and reports its error bound.

  reference_packet_tap.py --port 54300 install [--direction s2c|c2s] [--ids 0x028,0x02A [--payload]]
  reference_packet_tap.py --port 54300 read [--clear] [--out tap.json]
  reference_packet_tap.py --port 54300 remove

Install is idempotent. `read` is cheap: one control call returns the whole ring (at most 4096
records), so the 50 to 70 ms per-call cost of polling xi.packets does not enter the timestamps.
The stamp is taken in the packet_in handler, not when the packet reached the socket.
`--payload` is opt-in and needs `--ids`. It adds `hex`, the lowercase full inbound payload, to the
selected records only. It shrinks the ring to 512 records, so keep the id list narrow.
`--direction c2s` (kuluu-next-8nus) listens to the addon host's `packet_out` event instead: the plain
buffer the game sends, before encryption. The tap holds one direction at a time; install again to switch.
Each record carries `dir`. Run the c2s tap in a build whose host wraps the packet encrypt hook.
"""
import argparse, json, socket, sys, time

TAP = "kuluu_packet_tap"
MAX_RECORDS = 4096
EVENTS = {"s2c": "packet_in", "c2s": "packet_out"}
MAX_PAYLOAD_RECORDS = 512
HEX_LINE = "  if type(e.data) == 'string' then r.hex = (e.data:gsub('.', function(c) return string.format('%02x', c:byte()) end)) end\n"

INSTALL = r"""
local T = rawget(_G, '@TAP@')
if T and T.remove then T.remove() end
T = { ring = {}, n = 0, frame = 0, dir = '@DIR@', ids = @IDS@, max = @MAX@ }
_G.@TAP@ = T
T.h1 = xi.events.on('@EVENT@', function(e)
  if T.ids and not T.ids[e.id] then return end
  T.n = T.n + 1
  local r = { seq = T.n, t = string.format('%.6f', xi.clock()), frame = string.format('%d', T.frame), id = e.id, dir = '@DIR@', size = e.size or #(e.data or '') }
@HEX@  T.ring[#T.ring + 1] = r
  if #T.ring > T.max then table.remove(T.ring, 1) end
end, '@TAP@.in')
T.h2 = xi.events.on('frame', function() T.frame = T.frame + 1 end, '@TAP@.frame')
T.remove = function()
  pcall(xi.events.off, '@EVENT@', '@TAP@.in')
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  _G.@TAP@ = nil
end
return { installed = true, clock = string.format('%.6f', xi.clock()) }
"""

READ = r"""
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, clock = string.format('%.6f', xi.clock()), frame = string.format('%d', T.frame), total = T.n, records = T.ring }
if @CLEAR@ then T.ring = {} end
return out
"""

REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"


class Control:
    def __init__(self, port, timeout=10.0):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=timeout)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.buf, self.rid = b"", 0

    def lua(self, code):
        return self.request("lua", {"code": code})

    def request(self, cmd, args):
        """One control command; its result, or RuntimeError when the control refuses it."""
        self.rid += 1
        self.sock.sendall((json.dumps({"id": self.rid, "cmd": cmd, "args": args}) + "\n").encode())
        while True:
            while b"\n" in self.buf:
                line, self.buf = self.buf.split(b"\n", 1)
                if not line.strip():
                    continue
                msg = json.loads(line)
                if msg.get("id") != self.rid:
                    continue
                if not msg.get("ok"):
                    raise RuntimeError(msg.get("error") or "control refused")
                return msg.get("result")
            data = self.sock.recv(1 << 20)
            if not data:
                raise ConnectionError("control port closed")
            self.buf += data


def lua_ids(ids):
    return "nil" if not ids else "{" + ",".join(f"[{i}]=true" for i in ids) + "}"


def install_code(ids, payload=False, direction="s2c"):
    """Return the install Lua; refuse `payload` without a non-empty id filter.

    `direction` is `s2c` (event packet_in) or `c2s` (event packet_out, the buffer the game sends).
    """
    if direction not in EVENTS:
        raise ValueError("--direction must be s2c or c2s")
    if payload and not ids:
        raise ValueError("--payload requires --ids")
    code = INSTALL.replace("@EVENT@", EVENTS[direction]).replace("@DIR@", direction).replace("@TAP@", TAP).replace("@IDS@", lua_ids(ids))
    code = code.replace("@MAX@", str(MAX_PAYLOAD_RECORDS if payload else MAX_RECORDS))
    return code.replace("@HEX@", HEX_LINE if payload else "")


def clock_offset(ctl, rounds=9):
    """Return (offset, error): xi_clock - time.monotonic(), from the tightest of several round trips."""
    best = None
    for _ in range(rounds):
        a = time.monotonic()
        c = float(ctl.lua("return string.format('%.6f', xi.clock())"))
        b = time.monotonic()
        if best is None or b - a < best[1]:
            best = (c - (a + b) / 2, (b - a) / 2)
    return best


def to_monotonic(doc, offset):
    for r in doc.get("records", []):
        r["t"], r["frame"] = float(r["t"]), int(r["frame"])
        r["t_mono"] = r["t"] - offset
    for k in ("clock",):
        if k in doc:
            doc[k] = float(doc[k])
    if "frame" in doc:
        doc["frame"] = int(doc["frame"])
    return doc


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, required=True, help="reference control port you own")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("install")
    p.add_argument("--ids", default="", help="comma list of packet ids to keep (default: all)")
    p.add_argument("--direction", choices=sorted(EVENTS), default="s2c", help="s2c (packet_in) or c2s (packet_out)")
    p.add_argument("--payload", action="store_true", help="also store full payload hex (needs --ids)")
    p = sub.add_parser("read")
    p.add_argument("--clear", action="store_true")
    p.add_argument("--out")
    sub.add_parser("remove")
    args = ap.parse_args(argv)
    if args.cmd == "install":
        ids = [int(x, 0) for x in args.ids.split(",") if x]
        try:
            code = install_code(ids, args.payload, args.direction)
        except ValueError as err:
            ap.error(str(err))
    ctl = Control(args.port)
    if args.cmd == "install":
        print(json.dumps(ctl.lua(code)))
    elif args.cmd == "read":
        offset, err = clock_offset(ctl)
        doc = ctl.lua(READ.replace("@TAP@", TAP).replace("@CLEAR@", "true" if args.clear else "false"))
        to_monotonic(doc, offset)
        doc["clock_offset"] = {"xi_minus_monotonic_s": offset, "error_s": err}
        text = json.dumps(doc, indent=1)
        if args.out:
            open(args.out, "w").write(text + "\n")
            print(f"{len(doc.get('records', []))} records -> {args.out}")
        else:
            print(text)
    else:
        print(json.dumps(ctl.lua(REMOVE.replace("@TAP@", TAP))))


if __name__ == "__main__":
    sys.exit(main())
