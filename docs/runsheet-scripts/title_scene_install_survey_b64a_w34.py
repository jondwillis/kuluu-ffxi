#!/usr/bin/env python3
"""Clone a game install and make its title screen play one scene only (kuluu-next-zf1e).

File id 23 holds the title scene list. Its `loop` routine names one movie per stage, and both
clients pick a movie from that list. This tool renames every listed movie to the chosen one in a
clone of the install, so a reference (`--game`) and Kuluu (`--game`) play the same scene.

    python3 docs/runsheet-scripts/title_scene_install_survey_b64a_w34.py \
        --game build/game-installs/30261102_0 --movie ex1c --out build/<actor>/title130

`ex1c` is the only movie of game 30261102_0 that names zone 130. The source install stays unchanged.
Delete the clone after the trial.
"""
import argparse
from pathlib import Path
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))

TITLE_FILE_ID = 23
CHUNK_HEADER = 16
SCHEDULER_KIND = 0x07
SECTION2_SLOT = 0x14
SCHEDULER_HEADER = 64
MOVIE_OPCODE = 0x3B
STAGE_ID = 8


def scheduler_stages(data, name):
    """Yield (opcode, file offset, byte length) for the stages of the scheduler chunk `name`."""
    offset = 0
    while offset + CHUNK_HEADER <= len(data):
        value = struct.unpack_from('<I', data, offset + 4)[0]
        size = ((value >> 7) & 0x7FFFF) * 16
        if size < CHUNK_HEADER:
            break
        if value & 0x7F == SCHEDULER_KIND and data[offset:offset + 4] == name:
            body = offset + CHUNK_HEADER
            start = struct.unpack_from('<I', data, body + SECTION2_SLOT)[0]
            cursor = offset + start if start >= CHUNK_HEADER + 32 else body + SCHEDULER_HEADER
            while cursor + 4 <= offset + size:
                opcode = data[cursor]
                length = (struct.unpack_from('<H', data, cursor + 1)[0] & 0x1F) * 4
                if length < 4 or opcode == 0:
                    return
                yield opcode, cursor, length
                cursor += length
            return
        offset += size
    raise ValueError(f'no scheduler {name!r}')


def one_scene(data, movie):
    """Return (patched bytes, replaced movie names). Every movie stage of `loop` names `movie`."""
    out = bytearray(data)
    stages = [at for opcode, at, length in scheduler_stages(data, b'loop')
              if opcode == MOVIE_OPCODE and length >= STAGE_ID + 4]
    names = [bytes(data[at + STAGE_ID:at + STAGE_ID + 4]) for at in stages]
    if movie not in names:
        raise ValueError(f'loop does not list {movie!r}; it lists {names}')
    for at in stages:
        out[at + STAGE_ID:at + STAGE_ID + 4] = movie
    return bytes(out), names


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', type=Path, required=True)
    ap.add_argument('--movie', default='ex1c')
    ap.add_argument('--out', type=Path, required=True, help='a path that does not exist yet')
    args = ap.parse_args(argv)
    if args.out.exists():
        ap.error(f'{args.out} exists')
    from event_dat_flag_scan import Install

    source = Install(args.game).resolve(TITLE_FILE_ID)
    if source is None:
        ap.error(f'file id {TITLE_FILE_ID} does not resolve in {args.game}')
    patched, names = one_scene(source.read_bytes(), args.movie.encode('ascii'))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    # -c makes an APFS clone, so the copy uses no extra space until a file changes.
    subprocess.run(['cp', '-cR', str(args.game.resolve()), str(args.out)], check=True)
    target = args.out / source.relative_to(args.game)
    target.chmod(0o644)
    target.write_bytes(patched)
    print(f'{target}: {len(names)} movie stages now name {args.movie}')


if __name__ == '__main__':
    main()
