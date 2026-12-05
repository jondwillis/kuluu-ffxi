#!/usr/bin/env python3
"""Write the 96-byte s2c 0x00E packets of the ak76 name-rule legs and print their !inject lines.

Base: the registry fixture turnclip-0x00e-spawn-2712 (model 2712, ActIndex 1000, id 17740776, Bastok Markets).
Variants follow docs/npc-0x00e-name-selection-research-20261204-w12.json:
  smoke  rule D marker name 'Turner' at ActIndex 1000. w21 V1 drew it in both clients and matched.
  long24 rule D marker name of 24 characters (ActIndex 1001..1003, one per position).
  door   look kind 2 (u16 at 0x30), marker name, dynamic ActIndex 2033 (w21 V6 drew nothing in either client).
Default positions sit 3 to 4 yalms from the standing point (-158.4, -4.839, -117), where w21 and w48 saw the actor.
The script writes files into the staged packet directory of the active synthetic-provider slot. It sends nothing.
"""

import argparse
import struct
import sys
from pathlib import Path

import synthetic_provider as provider

FIXTURE = 'turnclip-0x00e-spawn-2712'
SIZE = 96
LONG_NAME = 'ABCDEFGHIJKLMNOPQRSTUVWX'  # 24 characters, the rule D maximum.
POSITIONS = ((-155.0, -4.839, -114.0), (-156.0, -4.839, -112.5), (-153.5, -4.839, -115.5))
DOOR_ACT_INDEX = 2033
PLAYER = (-158.4, -4.839, -117.0)


def unique_no(act_index):
    """Static NPC id of zone 235 for an actor index (base 0x01000000 + zone * 0x1000)."""
    return 0x1000000 + 235 * 0x1000 + act_index


def packet(variant, position, slot=0, name=None):
    """Return the 96-byte packet for a variant. `slot` picks the ActIndex of long24."""
    if variant not in ('smoke', 'long24', 'door'):
        raise ValueError(f'unknown variant {variant}')
    recipe = dict(provider.fixture(provider.load_registry(), FIXTURE)['packet'], size=SIZE)
    act = {'smoke': 1000, 'long24': 1001 + slot, 'door': DOOR_ACT_INDEX}[variant]
    label = name or ('Turner' if variant == 'smoke' else LONG_NAME if variant == 'long24' else 'DoorKind')
    if not 1 <= len(label.encode('ascii')) <= 24:
        raise ValueError('name must be 1 to 24 ASCII characters')
    x, z, y = position
    patches = [(4, 'u32', unique_no(act)), (8, 'u16', act), (12, 'f32', x), (16, 'f32', z), (20, 'f32', y),
               (52, 'u8', 1), (53, 'cstr', label)]
    if variant == 'door':
        patches.append((48, 'u16', 2))
    data = bytearray(provider.render_packet(recipe, patches))
    struct.pack_into('<H', data, 0, 0x00E | SIZE // 4 << 9)
    return bytes(data)


def distance_ok(position, limit=6.0):
    """True when the position is within `limit` yalms of the standing point, so the camera sees it."""
    return ((position[0] - PLAYER[0]) ** 2 + (position[2] - PLAYER[2]) ** 2) ** 0.5 <= limit


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('variant', choices=('smoke', 'long24', 'door'))
    parser.add_argument('--slot', type=int, default=0, help='position and ActIndex slot 0..2 (long24)')
    parser.add_argument('--pos', type=float, nargs=3, metavar=('X', 'Z', 'Y'), help='world x, height, y')
    parser.add_argument('--name')
    parser.add_argument('--out-dir', help='default: the staged packet directory')
    args = parser.parse_args(argv)
    position = tuple(args.pos) if args.pos else POSITIONS[args.slot]
    if not distance_ok(position):
        sys.exit(f'{position} is more than 6 yalms from the standing point {PLAYER}')
    data = packet(args.variant, position, args.slot, args.name)
    out = Path(args.out_dir) if args.out_dir else provider.STAGE / 'packets'
    out.mkdir(parents=True, exist_ok=True)
    path = out / f'ak76-00e-{args.variant}-{args.slot}.bin'
    path.write_bytes(provider.injection_file(data))
    print(f'wrote {path}')
    print(f'!inject synthetic/{path.name}')


if __name__ == '__main__':
    main()
