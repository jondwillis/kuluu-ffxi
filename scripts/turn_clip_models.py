#!/usr/bin/env python3
"""List NPC model DATs whose @tl0/@tr0 turn routines use half-clip motion stages (kuluu-next-w7xb).

A Motion stage (opcode 0x05) carries a mode nibble in the top four bits of byte +0x1F and a loop
byte at +0x1E; mode 1 plays the first half of the clip and mode 2 the second half. Only a model
with such a stage can show the half-clip rule, and only when it turns in place. This scan reads the
install's DATs, maps each file to its VTABLE/FTABLE file id, and inverts the NPC model-id to
file-id buckets (kuluu-render look_resolver npc_dat_id) to name the model ids to look for.

  turn_clip_models.py --game build/game-installs/30261102_0 [--model 2712] [--out models.json]

Match the model ids against a zone's entities (control command `entities`, or the Kuluu
entity list) to find an NPC that can show the rule.
"""
import argparse, json, struct, sys
from pathlib import Path

BUCKETS = [(1500, 1300), (3000, 50295), (3500, 96907), (1 << 16, 98239)]


def model_of(file_id):
    lo = 0
    for limit, base in BUCKETS:
        if lo + base <= file_id < limit + base:
            return file_id - base
        lo = limit
    return None


def chunks(data):
    off = 0
    while off + 16 <= len(data):
        word = struct.unpack_from("<I", data, off + 4)[0]
        size = ((word >> 7) & 0x7FFFF) * 16
        if size < 16 or off + size > len(data):
            return
        yield off, data[off:off + 4], word & 0x7F, size
        off += size


def motion_stages(chunk):
    cur = struct.unpack_from("<I", chunk, 0x24)[0]
    while 0x30 <= cur < len(chunk):
        word = struct.unpack_from("<I", chunk, cur)[0]
        op, length = word & 0xFF, (word >> 8) & 0x1F
        if op == 0 or length == 0:
            return
        if op == 0x05 and length >= 8 and cur + 0x20 <= len(chunk):
            yield chunk[cur + 0x1E], chunk[cur + 0x1F] >> 4
        cur += length * 4


def scan_file(path):
    data = path.read_bytes()
    found = {}
    for off, name, kind, size in chunks(data):
        if kind != 7 or name not in (b"@tl0", b"@tr0"):
            continue
        for loop, mode in motion_stages(data[off:off + size]):
            found.setdefault(name.decode(), []).append({"loop_byte": loop, "mode": mode})
    return found


def file_ids(game):
    """Map (rom_dir, dir, file) to file id through FTABLE files: the value is dir * 128 + file."""
    ids = {}
    for table in sorted(game.glob("ROM*/FTABLE*.DAT")) + [game / "FTABLE.DAT"]:
        if not table.is_file():
            continue
        rom = "ROM" if table.parent == game else table.parent.name
        values = struct.unpack("<%dH" % (table.stat().st_size // 2), table.read_bytes())
        for fid, v in enumerate(values):
            ids.setdefault((rom, v >> 7, v & 0x7F), fid)
    return ids


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--game", type=Path, required=True)
    ap.add_argument("--model", type=int, help="report only this NPC model id")
    ap.add_argument("--out", type=Path)
    a = ap.parse_args(argv)
    ids = file_ids(a.game)
    rows = []
    for path in sorted(a.game.glob("ROM*/*/*.DAT")):
        rom, d, f = path.parts[-3], int(path.parts[-2]), int(path.stem)
        fid = ids.get((rom, d, f))
        model = model_of(fid) if fid is not None else None
        if model is None or (a.model is not None and model != a.model):
            continue
        found = scan_file(path)
        half = {k: [s for s in v if s["mode"] in (1, 2)] for k, v in found.items()}
        if any(half.values()):
            rows.append({"path": f"{rom}/{d}/{f}.DAT", "file_id": fid, "model_id": model, "half_clip_stages": {k: v for k, v in half.items() if v}})
    text = json.dumps(rows, indent=1)
    if a.out:
        a.out.write_text(text + "\n")
    print(f"{len(rows)} NPC model DATs with half-clip turn stages", file=sys.stderr)
    if not a.out:
        print(text)


if __name__ == "__main__":
    main()
