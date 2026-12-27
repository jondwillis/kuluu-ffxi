#!/usr/bin/env python3
"""Sample the own character's position on both clients and report how far and how long it was shoved.

The pair_drive state read has no per-frame path (kuluu-next-dwfc.7.10), so this polls each client
in its own thread. Start it, send the mob skill GM line within the window, and read one JSON object:
per side the distance, start and end of the motion, sample count and the largest sample gap.
A sample gap near the motion length means the time is not usable; the distance still is.

    python3 displacement_sample_survey_b64a_w33.py --ref-port P --key-drive K --seconds 30 --out kb.json
"""
import argparse
import json
import math
from pathlib import Path
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import pair_drive  # noqa: E402

# Position noise under this, in yalms per sample, is not motion.
STILL_YALMS = 0.005


def summarize(samples):
    """`samples` is [(seconds, x, y, z)]. Return the motion's distance, start, end and sampling quality."""
    if len(samples) < 2:
        return {'samples': len(samples), 'moved': False}
    moving = [i for i in range(1, len(samples))
              if math.dist(samples[i - 1][1:], samples[i][1:]) > STILL_YALMS]
    gap = max(b[0] - a[0] for a, b in zip(samples, samples[1:]))
    out = {'samples': len(samples), 'max_gap_s': round(gap, 3), 'moved': bool(moving)}
    if moving:
        before, after = samples[moving[0] - 1], samples[moving[-1]]
        out.update(distance=round(math.dist(before[1:], after[1:]), 3), start_s=round(before[0], 3),
                   seconds=round(after[0] - before[0], 3), heading_from=list(before[1:]), heading_to=list(after[1:]))
    return out


def sample(client, seconds, rows, errors):
    begin = time.monotonic()
    while time.monotonic() - begin < seconds:
        try:
            state = client.state()
        except pair_drive.DriveError as err:
            errors.append(str(err))
            return
        point = [pair_drive.lookup(state, f'player.position.{axis}') for axis in 'xyz']
        if pair_drive.MISSING not in point:
            rows.append((time.monotonic() - begin, *map(float, point)))
        time.sleep(0.01)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--ref-port', type=int)
    parser.add_argument('--key-drive', type=int)
    parser.add_argument('--seconds', type=float, default=30.0)
    parser.add_argument('--out', type=Path, help='also write every sample here')
    args = parser.parse_args(argv)
    clients = {}
    if args.ref_port:
        clients['ref'] = pair_drive.Reference(args.ref_port)
    if args.key_drive:
        clients['kuluu'] = pair_drive.Kuluu(key_port=args.key_drive)
    if not clients:
        parser.error('give --ref-port, --key-drive or both')
    rows = {name: [] for name in clients}
    errors = []
    threads = [threading.Thread(target=sample, args=(c, args.seconds, rows[n], errors)) for n, c in clients.items()]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    result = {name: summarize(values) for name, values in rows.items()}
    if args.out:
        args.out.write_text(json.dumps({'summary': result, 'samples': rows}), encoding='utf-8')
    print(json.dumps(result))
    if errors:
        sys.exit('displacement_sample: ' + '; '.join(errors))


if __name__ == '__main__':
    main()
