#!/usr/bin/env python3
"""Print the one-line GM fixture that knocks a character out and offers a raise on a server timer.

The offer runs on the lock server, so no second GM chat line sits inside the K.O. window.
A K.O. reference refuses typed lines, and a timer cannot revive: `setHP` on a dead player sets
the HP value but leaves the character K.O. (live 2026-12-13, local slot). Only `sendRaise`
revives, and only after the player accepts. Accept with a key (Enter) on the raise prompt.
Type the printed line once into each client on a local or lock server, at least 2 s apart:

    python3 scripts/ko_revive_fixture.py --delay-ms 800
    python3 scripts/pair_drive.py chat "$(python3 scripts/ko_revive_fixture.py)"

Never use it on xi-trial. Bead kuluu-next-zm81.6 uses it for revive-before-cue cancellation.
"""
import argparse
import sys

# pair_drive.py takes GM lines up to this length and rejects longer ones.
GM_LINE_LIMIT = 115


def ko_revive_line(delay_ms):
    """`!exec` line: arm the raise-offer timer, then set HP 0. HP 0 is the K.O. anchor, the offer follows delay_ms later."""
    if delay_ms < 0:
        raise ValueError('delay must not be negative')
    line = f'!exec player:timer({int(delay_ms)},function(p)p:sendRaise(3)end) player:setHP(0)'
    if len(line.encode()) > GM_LINE_LIMIT:
        raise ValueError(f'{len(line.encode())}-byte GM line exceeds {GM_LINE_LIMIT}')
    return line


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--delay-ms', type=int, default=800, help='offer the raise this long after HP 0 (default 800)')
    args = parser.parse_args(argv)
    try:
        print(ko_revive_line(args.delay_ms))
    except ValueError as err:
        sys.exit(f'ko_revive_fixture: {err}')


if __name__ == '__main__':
    main()
