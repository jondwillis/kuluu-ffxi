#!/usr/bin/env python3
"""Relay the trial server's TCP ports from loopback on this host to the shared server.

Kuluu accepts its pinned local certificate only for a loopback server, and launchers pass
`--server 127.0.0.1`. The shared trial server runs on the Mac mini (scripts/trial-server).
This relay listens on 127.0.0.1 for the auth, lobby data, lobby view, and search ports, and
forwards each connection to `host` in docs/trial-characters.json.

The map server uses UDP and is not relayed. Its zone address in `zone_settings.zoneip` is the
server's Tailscale address, and clients connect to it directly.

  python3 scripts/trial_relay.py           run in the foreground (launchd runs it this way)
  python3 scripts/trial_relay.py --check   test each relayed port once and exit
"""
import argparse
import asyncio
import json
import os
from pathlib import Path
import socket
import sys

REGISTRY = Path(__file__).resolve().parents[1] / "docs/trial-characters.json"
# auth (TLS), lobby data, lobby view, search
PORTS = (58431, 58430, 58001, 58002)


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


async def serve(host):
    servers = [await asyncio.start_server(handler(host, port), "127.0.0.1", port) for port in PORTS]
    print(f"relaying 127.0.0.1:{','.join(map(str, PORTS))} to {host}", flush=True)
    await asyncio.gather(*(server.serve_forever() for server in servers))


def check(host):
    """Test that the server and the local relay both accept each port."""
    failed = False
    for address in [(host, port) for port in PORTS] + [("127.0.0.1", port) for port in PORTS]:
        try:
            socket.create_connection(address, timeout=5).close()
            print(f"{address[0]}:{address[1]} accepts connections")
        except OSError as error:
            failed = True
            print(f"{address[0]}:{address[1]} failed: {error}")
    return failed


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="Test the local relay ports and exit.")
    args = parser.parse_args()
    host = target_host()
    if args.check:
        sys.exit(1 if check(host) else 0)
    asyncio.run(serve(host))


if __name__ == "__main__":
    main()
