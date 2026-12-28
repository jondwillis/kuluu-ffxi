#!/usr/bin/env python3
"""Write a synthetic crowd with known bodies hidden at close range (kuluu-next-agai.1).

At Character Models Displayed 25 the local player takes one place and 23 other bodies draw.
The farthest bodies by camera depth are hidden. This layout puts 23 bodies 3 to 6 yalms ahead,
to the sides, and three bodies alone in the middle at 7.5 to 9.5 yalms. Names: Crowd001-023 near,
Crowd024-026 hidden. The viewer faces +X (`!pos` ROT 0).

    python3 docs/runsheet-scripts/crowd_depth_survey_b64a_w34.py --center X Y Z [--out DIR]

`--center` is the viewer's `!pos` X Y Z, with Y the height. The encoder takes (x, north, height), so this script swaps the last two.
Set KULUU_LOCK_SLOT as for `synthetic_provider.py crowd`, so the files land in the staged packet directory.
Run the printed lines from the viewer's chat.
"""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import synthetic_provider as sp  # noqa: E402

NEAR_DEPTHS = (3.0, 4.0, 5.0, 6.0)
NEAR_LATERALS = (-7.0, -5.5, -4.0, 4.0, 5.5, 7.0)
NEAR_COUNT = 23
HIDDEN = ((7.5, 0.0), (8.5, -1.5), (9.5, 1.5))


def layout():
    """(depth, lateral) for each body, near bodies first."""
    near = [(depth, lateral) for depth in NEAR_DEPTHS for lateral in NEAR_LATERALS][:NEAR_COUNT]
    return near + list(HIDDEN)


def packets(center):
    """Yield (file name, packet bytes) with the spawn and despawn of each body."""
    cx, cy, cz = center
    for n, (depth, lateral) in enumerate(layout()):
        place = (cx + depth, cz + lateral, cy)
        for kind, despawn in (('c', False), ('d', True)):
            # spacing 0 puts fake PC n exactly on its own centre.
            yield f'{kind}{n + 1}.bin', sp.encode_crowd_pc(n, place, 0.0, despawn=despawn)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--center', type=float, nargs=3, required=True, metavar=('X', 'Y', 'Z'))
    ap.add_argument('--out', type=Path, default=None)
    args = ap.parse_args(argv)
    out = args.out or sp.STAGE / 'packets' / 'crowd'
    out.mkdir(parents=True, exist_ok=True)
    for name, packet in packets(tuple(args.center)):
        (out / name).write_bytes(sp.injection_file(packet))
    spawn, despawn = sp.crowd_inject_lines(len(layout()))
    print(f'wrote {len(layout())} spawn and despawn packets in {out}\nspawn:   {spawn}\ndespawn: {despawn}')


if __name__ == '__main__':
    main()
