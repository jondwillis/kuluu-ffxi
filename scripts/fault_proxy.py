#!/usr/bin/env python3
"""Forward UDP and TCP between one client and one server, with controllable network faults.

  fault_proxy.py run --map udp:54300:127.0.0.1:54230 --map tcp:54301:127.0.0.1:54231 --log f.jsonl
  fault_proxy.py ctl --set s2c.loss=0.3
  fault_proxy.py ctl --blackhole s2c 18 [--after 5]
  fault_proxy.py ctl --clear | --status

Directions: c2s (client to server), s2c (server to client), both.
Faults per direction: delay_ms, jitter_ms, loss (0..1), and a timed blackhole.
TCP loss and blackhole drop whole chunks, so they corrupt the stream. Use them to force a session loss.
"""
import argparse
import asyncio
import json
import os
import random
import signal
import sys
import tempfile
import time

DIRS = ("c2s", "s2c")
KEYS = {"delay_ms": float, "jitter_ms": float, "loss": float}
DEFAULT_SOCK = os.path.join(tempfile.gettempdir(), "fault-proxy.sock")


def expand(direction):
    if direction == "both":
        return DIRS
    if direction in DIRS:
        return (direction,)
    raise ValueError(f"bad direction {direction!r}")


class Faults:
    """Fault state, per direction, with the log of every change."""

    def __init__(self, seed=None, log=None):
        self.rng = random.Random(seed)
        self.log_file = log
        self.state = {d: {"delay_ms": 0.0, "jitter_ms": 0.0, "loss": 0.0, "blackhole_until": 0.0} for d in DIRS}
        self.counts = {d: {"fwd": 0, "drop": 0, "bytes": 0} for d in DIRS}
        self.timers = []

    def log(self, event, **fields):
        record = {"ev": event, "mono": round(time.monotonic(), 6), "wall": round(time.time(), 6), **fields}
        if self.log_file:
            self.log_file.write(json.dumps(record) + "\n")
            self.log_file.flush()
        return record

    def set(self, direction, key, value):
        if key not in KEYS:
            raise ValueError(f"bad key {key!r}")
        value = KEYS[key](value)
        if value < 0 or (key == "loss" and value > 1):
            raise ValueError(f"bad value for {key}")
        for d in expand(direction):
            self.state[d][key] = value
        self.log("fault", action="set", dir=direction, key=key, value=value)

    def blackhole(self, direction, seconds):
        for d in expand(direction):
            self.state[d]["blackhole_until"] = time.monotonic() + seconds
        self.log("fault", action="blackhole", dir=direction, seconds=seconds)

    def clear(self):
        for d in DIRS:
            self.state[d].update(delay_ms=0.0, jitter_ms=0.0, loss=0.0, blackhole_until=0.0)
        self.log("fault", action="clear")

    def verdict(self, direction, size):
        """Return None to drop the packet, or the delay in seconds."""
        st = self.state[direction]
        count = self.counts[direction]
        if time.monotonic() < st["blackhole_until"] or (st["loss"] > 0 and self.rng.random() < st["loss"]):
            count["drop"] += 1
            return None
        count["fwd"] += 1
        count["bytes"] += size
        jitter = self.rng.uniform(-st["jitter_ms"], st["jitter_ms"]) if st["jitter_ms"] else 0.0
        return max(0.0, st["delay_ms"] + jitter) / 1000.0

    def status(self):
        now = time.monotonic()
        out = {}
        for d in DIRS:
            st = dict(self.state[d])
            st["blackhole_left_s"] = round(max(0.0, st.pop("blackhole_until") - now), 3)
            out[d] = {"faults": st, "counts": dict(self.counts[d])}
        return out

    def apply(self, request):
        """Run one control request or schedule action. Return a JSON reply."""
        cmd = request.get("cmd")
        after = float(request.get("after", 0) or 0)
        if after > 0 and cmd in ("set", "blackhole", "clear"):
            body = {k: v for k, v in request.items() if k != "after"}
            loop = asyncio.get_running_loop()
            self.timers.append(loop.call_later(after, self._run_later, body))
            self.log("fault", action="scheduled", after_s=after, request=body)
            return {"ok": True, "scheduled_after_s": after}
        if cmd == "set":
            self.set(request["dir"], request["key"], request["value"])
        elif cmd == "blackhole":
            self.blackhole(request["dir"], float(request["seconds"]))
        elif cmd == "clear":
            self.clear()
        elif cmd != "status":
            raise ValueError(f"bad cmd {cmd!r}")
        return {"ok": True, "status": self.status()}

    def _run_later(self, request):
        try:
            self.apply(request)
        except (ValueError, KeyError) as error:
            self.log("error", message=str(error), request=request)


class UdpFront(asyncio.DatagramProtocol):
    """Listen for the client. Open one upstream socket for it."""

    def __init__(self, faults, upstream):
        self.faults, self.upstream = faults, upstream
        self.transport = None
        self.client = None
        self.back = None

    def connection_made(self, transport):
        self.transport = transport

    def datagram_received(self, data, addr):
        self.client = addr
        if self.back is None:
            loop = asyncio.get_running_loop()
            self.back = loop.create_task(self.open_back())
        task = self.back
        asyncio.ensure_future(self.send_when_ready(task, data))

    async def open_back(self):
        loop = asyncio.get_running_loop()
        transport, _ = await loop.create_datagram_endpoint(lambda: UdpBack(self), remote_addr=self.upstream)
        return transport

    async def send_when_ready(self, task, data):
        transport = await task
        delay = self.faults.verdict("c2s", len(data))
        if delay is not None:
            asyncio.get_running_loop().call_later(delay, transport.sendto, data)


class UdpBack(asyncio.DatagramProtocol):
    def __init__(self, front):
        self.front = front

    def datagram_received(self, data, addr):
        front = self.front
        delay = front.faults.verdict("s2c", len(data))
        if delay is not None and front.client:
            asyncio.get_running_loop().call_later(delay, front.transport.sendto, data, front.client)


async def pump(faults, direction, reader, writer):
    """Copy one TCP direction in order, applying delay by due time."""
    last = 0.0
    loop = asyncio.get_running_loop()
    try:
        while True:
            data = await reader.read(65536)
            if not data:
                break
            delay = faults.verdict(direction, len(data))
            if delay is None:
                continue
            last = max(last, loop.time() + delay)
            wait = last - loop.time()
            if wait > 0:
                await asyncio.sleep(wait)
            writer.write(data)
            await writer.drain()
    except (ConnectionError, asyncio.CancelledError):
        pass
    finally:
        try:
            writer.close()
        except Exception:
            pass


def tcp_handler(faults, upstream):
    async def handle(reader, writer):
        try:
            up_reader, up_writer = await asyncio.open_connection(*upstream)
        except OSError as error:
            faults.log("error", message=f"upstream {upstream}: {error}")
            writer.close()
            return
        await asyncio.gather(pump(faults, "c2s", reader, up_writer), pump(faults, "s2c", up_reader, writer))
    return handle


async def stats_loop(faults):
    last = {d: dict(faults.counts[d]) for d in DIRS}
    while True:
        await asyncio.sleep(1)
        now = {d: dict(faults.counts[d]) for d in DIRS}
        delta = {d: {k: now[d][k] - last[d][k] for k in now[d]} for d in DIRS}
        if any(any(v.values()) for v in delta.values()):
            faults.log("stats", **delta)
        last = now


async def control_handler_factory(faults):
    async def handle(reader, writer):
        try:
            async for line in reader:
                try:
                    reply = faults.apply(json.loads(line))
                except (ValueError, KeyError, TypeError) as error:
                    reply = {"ok": False, "error": str(error)}
                writer.write((json.dumps(reply) + "\n").encode())
                await writer.drain()
        except ConnectionError:
            pass
        finally:
            writer.close()
    return handle


def parse_map(text):
    proto, listen, host, port = text.split(":")
    if proto not in ("udp", "tcp"):
        raise ValueError(f"bad protocol in {text!r}")
    return proto, int(listen), (host, int(port))


async def serve(args, ready=None, stop=None):
    log = open(args.log, "a") if args.log else None
    faults = Faults(args.seed, log)
    loop = asyncio.get_running_loop()
    stop = stop or asyncio.Event()
    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            loop.add_signal_handler(sig, stop.set)
        except (NotImplementedError, RuntimeError, ValueError):
            pass
    closers = []
    for text in args.map:
        proto, listen, upstream = parse_map(text)
        if proto == "udp":
            transport, _ = await loop.create_datagram_endpoint(lambda u=upstream: UdpFront(faults, u), local_addr=(args.bind, listen))
            closers.append(transport.close)
        else:
            server = await asyncio.start_server(tcp_handler(faults, upstream), args.bind, listen)
            closers.append(server.close)
        faults.log("map", proto=proto, listen=listen, upstream=f"{upstream[0]}:{upstream[1]}")
    if os.path.exists(args.sock):
        os.unlink(args.sock)
    control = await asyncio.start_unix_server(await control_handler_factory(faults), args.sock)
    closers.append(control.close)
    faults.log("start", seed=args.seed, sock=args.sock)
    tasks = [loop.create_task(stats_loop(faults))]
    if args.schedule:
        with open(args.schedule) as handle:
            for step in json.load(handle):
                action = dict(step["action"])
                tasks.append(loop.call_later(float(step["at_s"]), faults._run_later, action))
    if ready:
        ready.set()
    await stop.wait()
    for timer in faults.timers + [t for t in tasks if not isinstance(t, asyncio.Task)]:
        timer.cancel()
    for task in tasks:
        if isinstance(task, asyncio.Task):
            task.cancel()
    for close in closers:
        close()
    faults.log("stop")
    if os.path.exists(args.sock):
        os.unlink(args.sock)
    if log:
        log.close()


def ctl(args):
    import socket
    requests = []
    for item in args.set or []:
        path, value = item.split("=", 1)
        direction, key = path.split(".", 1)
        requests.append({"cmd": "set", "dir": direction, "key": key, "value": float(value), "after": args.after})
    if args.blackhole:
        requests.append({"cmd": "blackhole", "dir": args.blackhole[0], "seconds": float(args.blackhole[1]), "after": args.after})
    if args.clear:
        requests.append({"cmd": "clear", "after": args.after})
    if args.status or not requests:
        requests.append({"cmd": "status"})
    status = 0
    with socket.socket(socket.AF_UNIX) as sock:
        sock.connect(args.sock)
        stream = sock.makefile("rw")
        for request in requests:
            stream.write(json.dumps(request) + "\n")
            stream.flush()
            reply = json.loads(stream.readline())
            print(json.dumps(reply))
            status |= 0 if reply.get("ok") else 1
    return status


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    run = sub.add_parser("run", help="Run the proxy.")
    run.add_argument("--map", action="append", required=True, metavar="PROTO:LISTEN:HOST:PORT")
    run.add_argument("--bind", default="127.0.0.1")
    run.add_argument("--sock", default=DEFAULT_SOCK, help="Control Unix socket path.")
    run.add_argument("--log", help="JSON lines log file (appended).")
    run.add_argument("--seed", type=int, help="Seed for loss and jitter.")
    run.add_argument("--schedule", help='JSON list of {"at_s": N, "action": {"cmd": ...}}.')
    c = sub.add_parser("ctl", help="Send a control request.")
    c.add_argument("--sock", default=DEFAULT_SOCK)
    c.add_argument("--set", action="append", metavar="DIR.KEY=VALUE", help="KEY is delay_ms, jitter_ms or loss.")
    c.add_argument("--blackhole", nargs=2, metavar=("DIR", "SECONDS"))
    c.add_argument("--after", type=float, default=0, help="Apply this many seconds from now.")
    c.add_argument("--clear", action="store_true")
    c.add_argument("--status", action="store_true")
    args = parser.parse_args(argv)
    if args.command == "ctl":
        return ctl(args)
    for text in args.map:
        parse_map(text)
    asyncio.run(serve(args))
    return 0


if __name__ == "__main__":
    sys.exit(main())
