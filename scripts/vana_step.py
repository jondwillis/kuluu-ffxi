#!/usr/bin/env python3
"""Move a leased local server's clock forward in steps that keep logged-in clients connected.

`!addtime N` sets the clock to the real clock plus N earth seconds. The map server ends a session whose last
packet is older than `map.MAX_TIME_LASTUPDATE` (60 s) on that same offset clock, so one large forward jump, or
any backward one, drops the clients (LSB 73e01519 src/map/map_session_container.cpp, settings/default/map.lua).
This script sends small forward jumps with a pause between them, so each client sends a packet in between.

It reads the offset in force from the `!time` line "(S seconds) since the Vana'diel epoch", refuses a backward
move, and ends with a `!time` on every client it was given, so a dropped client fails the run.

    BEADS_ACTOR=<actor> python3 scripts/vana_step.py --at 17:00 --agent SOCK --key-drive K --ref-port P
    BEADS_ACTOR=<actor> python3 scripts/vana_step.py --offset 2400 --ref-port P
    BEADS_ACTOR=<actor> python3 scripts/vana_step.py --status --ref-port P

One client sends the jumps: Kuluu when `--agent` and `--key-drive` are given, otherwise the reference. Its
character needs GM level 5. `--offset` is the absolute offset that `vana_time.py` prints as `addtime_seconds`.
Zone each client afterwards: a running client re-reads the clock at zone-in.
"""
import argparse
import json
import re
import socket
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pair_drive  # noqa: E402
import vana_time  # noqa: E402
import world_state_guard  # noqa: E402

STEP_SECONDS = 40  # under the 60 s session timeout, with room for a stalled client
MAX_STEP_SECONDS = 50
INTERVAL_SECONDS = 4.0
MIN_INTERVAL_SECONDS = 2.2  # the GM server drops a line that follows another too closely
TOLERANCE = 2  # the server reports whole seconds
MAX_ROUND_TRIP = 15.0  # a slower reply leaves the offset too uncertain to step from
REPLY_TIMEOUT = 30.0
EPOCH_LINE = re.compile(r"\((\d+) seconds\) since the Vana'diel epoch")


class StepError(Exception):
    pass


def offset_bounds(server_seconds, sent_at, received_at):
    """The lowest and highest offset that fit a `!time` reply read between two real-clock times."""
    base = server_seconds + vana_time.VANADIEL_EPOCH
    return int(base - received_at), int(base - sent_at) + 1


class Link:
    """GM lines and their `!time` replies on one client.

    `send(line)` puts a line on the client; `client` supplies `chat_mark` and `chat_after`. The caller checks the
    world-state guard once, because the per-line check of pair_drive can take tens of seconds.
    """

    def __init__(self, name, client, send, clock=time.time, sleep=time.sleep):
        self.name, self.client, self.send = name, client, send
        self.clock, self.sleep = clock, sleep

    def ask(self, line):
        """Send `line` and return the offset bounds from the clock reply it causes."""
        mark = self.client.chat_mark()
        sent_at = self.clock()
        self.send(line)
        while True:
            lines, mark = self.client.chat_after(mark)
            found = [m for m in (EPOCH_LINE.search(str(row.get("text"))) for row in lines) if m]
            received_at = self.clock()
            if found:
                break
            if received_at - sent_at > REPLY_TIMEOUT:
                raise StepError(f"{self.name}: no clock reply to {line!r} in {REPLY_TIMEOUT:g} s; is the client "
                                "still logged in, and may its character use GM commands?")
            self.sleep(0.5)
        if received_at - sent_at > MAX_ROUND_TRIP:
            raise StepError(f"{self.name}: the reply to {line!r} took {received_at - sent_at:.0f} s, too slow "
                            "to step safely")
        return offset_bounds(int(found[-1][1]), sent_at, received_at)


def remaining_to_offset(target):
    return lambda now, offset: target - offset


def remaining_to_time(minute_of_day, lead_vmin):
    """Earth seconds of clock still to add until the next HH:MM, `lead_vmin` Vana'diel minutes early."""
    return lambda now, offset: round(vana_time.offset_to_vana_minute(now + offset, minute_of_day, lead_vmin))


def run_steps(link, remaining, step=STEP_SECONDS, interval=INTERVAL_SECONDS, clock=time.time, sleep=time.sleep,
              emit=print):
    """Step the clock until `remaining(now, offset)` reaches zero. Returns the offset in force."""
    low, high = link.ask("!time")
    # The first jump is from the low bound, so the true jump is never longer than planned.
    offset = low
    need = remaining(clock(), offset)
    if need < -TOLERANCE:
        raise StepError(f"refused: the target is {-need} s before the offset in force ({low} to {high} s), and a "
                        "backward move drops every session")
    # A target inside the reading's uncertainty is the offset in force.
    if need <= high - low + TOLERANCE:
        return offset
    while need > TOLERANCE:
        jump = min(need, step)
        offset += jump
        low, high = link.ask(f"!addtime {offset}")
        if not low - TOLERANCE <= offset <= high + TOLERANCE:
            raise StepError(f"{link.name}: the server reports an offset of {low} to {high} s, not {offset} s")
        emit(json.dumps({"offset": offset, "remaining": need - jump}))
        expected = need - jump
        sleep(interval)
        need = remaining(clock(), offset)
        # The running clock passed a time of day between two jumps, so the next one is a day away.
        if need > expected + TOLERANCE:
            break
    return offset


def reference_link(port):
    reference = pair_drive.Reference(port)

    def send(line):
        with socket.create_connection(("127.0.0.1", port), timeout=30) as s:
            s.sendall((json.dumps({"id": 1, "cmd": "chat_send", "args": {"line": line}}) + "\n").encode())
            reply = s.makefile("rb").readline()
        if not reply or not json.loads(reply).get("ok"):
            raise StepError(f"reference chat_send failed: {reply!r}")

    return Link("reference", reference, send)


def kuluu_link(agent, key_port):
    kuluu = pair_drive.Kuluu(agent, key_port)

    def send(line):
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(10)
            s.connect(agent)
            s.sendall((json.dumps({"cmd": "chat", "kind": 0, "text": line}) + "\n").encode())
            time.sleep(0.05)

    return Link("kuluu", kuluu, send)


def _minute(text):
    match = re.fullmatch(r"(\d{1,2}):(\d{2})", text)
    if not match or int(match[1]) > 23 or int(match[2]) > 59:
        raise argparse.ArgumentTypeError("needs HH:MM inside one day")
    return int(match[1]) * 60 + int(match[2])


def build_parser():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    goal = p.add_mutually_exclusive_group(required=True)
    goal.add_argument("--offset", type=int, help="absolute !addtime offset in earth seconds")
    goal.add_argument("--at", type=_minute, help="next Vana'diel time of day, HH:MM")
    goal.add_argument("--status", action="store_true", help="only report the offset in force")
    p.add_argument("--lead-vmin", type=int, default=5, help="Vana'diel minutes before --at")
    p.add_argument("--ref-port", type=int, help="reference control port")
    p.add_argument("--agent", help="Kuluu agent socket")
    p.add_argument("--key-drive", type=int, help="Kuluu key-drive port")
    p.add_argument("--step", type=int, default=STEP_SECONDS, help=f"largest jump, 1 to {MAX_STEP_SECONDS} s")
    p.add_argument("--interval", type=float, default=INTERVAL_SECONDS, help="pause between jumps in seconds")
    return p


def main(argv=None, links=None):
    parser = build_parser()
    args = parser.parse_args(argv)
    if not 1 <= args.step <= MAX_STEP_SECONDS:
        parser.error(f"--step must be 1 to {MAX_STEP_SECONDS}")
    if args.interval < MIN_INTERVAL_SECONDS:
        parser.error(f"--interval must be at least {MIN_INTERVAL_SECONDS}")
    if bool(args.agent) != bool(args.key_drive):
        parser.error("--agent and --key-drive go together")
    if links is None and not (args.agent or args.ref_port):
        parser.error("give --agent with --key-drive, or --ref-port")
    try:
        if links is None:
            ports = [p for p in (args.key_drive, args.ref_port) if p]
            for port in ports:
                world_state_guard.check("!addtime 0", port)
            links = [kuluu_link(args.agent, args.key_drive)] if args.agent else []
            links += [reference_link(args.ref_port)] if args.ref_port else []
        if not args.status:
            remaining = (remaining_to_offset(args.offset) if args.offset is not None
                         else remaining_to_time(args.at, args.lead_vmin))
            run_steps(links[0], remaining, args.step, args.interval)
        report = {}
        for link in links:
            low, high = link.ask("!time")
            report[link.name] = {"offset_low": low, "offset_high": high}
            link.sleep(MIN_INTERVAL_SECONDS)
    except (StepError, pair_drive.DriveError, world_state_guard.WorldStateRefused, OSError) as err:
        print(f"vana_step: {err}", file=sys.stderr)
        return 1
    print(json.dumps({"clients": report}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
