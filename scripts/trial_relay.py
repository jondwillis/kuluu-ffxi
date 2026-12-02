#!/usr/bin/env python3
"""Relay the trial and lock servers' TCP ports from loopback on this host to the Mac mini.

Kuluu accepts its pinned local certificate only for a loopback server, and launchers pass
`--server 127.0.0.1`. The shared trial server (xi-trial, 58xxx) and the
lock server (xi-survey, 59xxx) run on the Mac mini (scripts/trial-server, scripts/synthetic-provider).
This relay listens on 127.0.0.1 for each server's auth, lobby data, lobby view, and search ports,
and forwards each connection to `host` in docs/trial-characters.json. The lock server is
started on lease, so its ports refuse connections while it is stopped.

The map servers use UDP and are not relayed. Their zone address in `zone_settings.zoneip` is the
mini's Tailscale address, and clients connect to it directly.

  python3 scripts/trial_relay.py           run in the foreground (launchd runs it this way)
  python3 scripts/trial_relay.py --check   test the trial ports once and exit
  python3 scripts/trial_relay.py --check --lock   also test the lock server ports
  python3 scripts/trial_relay.py --only lock      relay only the lock ports, beside an older relay

The lock server is down between leases, so --check skips its ports unless you pass --lock or
--only lock. Exit codes for --check: 0 when every tested port accepts connections, 1 when any fails.
"""
import argparse
import asyncio
import json
import os
from pathlib import Path
import socket
import sys

REGISTRY = Path(__file__).resolve().parents[1] / "docs/trial-characters.json"
# One entry per server: auth (TLS), lobby data, lobby view, search.
SERVER_PORTS = {
    "trial": (58431, 58430, 58001, 58002),
    "lock": (59431, 59430, 59001, 59002),
}
PORTS = tuple(port for ports in SERVER_PORTS.values() for port in ports)


def target_host():
    return os.environ.get("KULUU_TRIAL_HOST") or json.loads(REGISTRY.read_text())["host"]


async def pipe(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        writer.close()


def handler(host, port):
    async def handle(client_reader, client_writer):
        try:
            server_reader, server_writer = await asyncio.wait_for(asyncio.open_connection(host, port), 10)
        except (OSError, asyncio.TimeoutError) as error:
            print(f"relay {port}: cannot reach {host}:{port}: {error}", file=sys.stderr, flush=True)
            client_writer.close()
            return
        for writer in (client_writer, server_writer):
            writer.get_extra_info("socket").setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        await asyncio.gather(pipe(client_reader, server_writer), pipe(server_reader, client_writer))
    return handle


async def serve(host, ports=PORTS):
    servers = [await asyncio.start_server(handler(host, port), "127.0.0.1", port) for port in ports]
    print(f"relaying 127.0.0.1:{','.join(map(str, ports))} to {host}", flush=True)
    await asyncio.gather(*(server.serve_forever() for server in servers))


def check(host, ports=PORTS):
    """Test that the server and the local relay both accept each port."""
    failed = False
    for address in [(host, port) for port in ports] + [("127.0.0.1", port) for port in ports]:
        try:
            socket.create_connection(address, timeout=5).close()
            print(f"{address[0]}:{address[1]} accepts connections")
        except OSError as error:
            failed = True
            print(f"{address[0]}:{address[1]} failed: {error}")
    return failed


def check_ports(only=None, lock=False):
    """Ports for --check: the always-on trial ports, plus the lock server's when asked."""
    if only:
        return SERVER_PORTS[only]
    return PORTS if lock else SERVER_PORTS["trial"]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="Test the local relay ports and exit.")
    parser.add_argument("--only", choices=sorted(SERVER_PORTS), help="Relay or test one server's ports.")
    parser.add_argument("--lock", "--all", dest="lock", action="store_true",
                        help="With --check, also test the lock server ports, which refuse connections between leases.")
    args = parser.parse_args()
    host = target_host()
    if args.check:
        sys.exit(1 if check(host, check_ports(args.only, args.lock)) else 0)
    asyncio.run(serve(host, SERVER_PORTS[args.only] if args.only else PORTS))


if __name__ == "__main__":
    main()
