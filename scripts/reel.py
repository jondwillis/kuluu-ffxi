#!/usr/bin/env python3
"""Keep footage for the Kuluu sizzle reel in `reel/` of the main checkout, laid out for a video editor.

usage: reel.py init
       reel.py shot add ID --title T --what W [--sides kuluu,reference] [--fixture F] [--seconds N]
                           [--bead ID] [--row SCENARIO] [--tag TAG]...
       reel.py shot list [--json]
       reel.py shot share
       reel.py take SHOT [--kuluu DIR] [--reference DIR] [--capture DIR] [--kuluu-commit REV]
                         [--note TEXT] [--move] [--from SECONDS] [--to SECONDS] [--static]
       reel.py still SHOT FILE... [--side SIDE] [--note TEXT]
       reel.py drop SHOT (--take TAKE | --still FILE)
       reel.py encode [SHOT] [--take TAKE] [--codec prores|h264] [--fps N]
       reel.py status

`reel/` is ignored by Git, like `artifacts/`. It holds game imagery, so it never publishes.
docs/reel.md gives the layout, the quality bar and the capture commands.

  init     make the directories and the Spotlight marker
  shot     keep the shot list: what to film, on which clients, from which fixture
           the definitions are tracked in docs/reel-shots.json, so both hosts film from one list
           reel/shots.json holds what this host has filed for each shot
  take     copy one capture into reel/footage/SHOT/TAKE/SIDE/ and write take.json beside it
           --kuluu and --reference take a frame directory (a capture_keydrive.py burst, or any fNNNNNN files)
           --capture takes a capture_windows.py output directory and files each label under its side
           --from and --to file only that excerpt of a long capture, in seconds after its first frame
  still    copy single frames into reel/stills/SHOT/; a second file of the same name gets a numbered name
  drop     move one take or still to reel/rejected/SHOT/ and take it off the shot list; nothing is deleted
  encode   write one constant-rate movie for each take side into reel/clips/ (needs a working ffmpeg)
  status   print counts and disk use

A take side is `video` when its frames arrived at MIN_FPS or more with no gap over MAX_GAP_S,
and at least MIN_FPS of them a second show a new picture. --static drops the last test.
Other sides are `stills`: the frames are kept, and `encode` leaves them out.
"""
import argparse
import datetime
import hashlib
import itertools
import json
import os
from pathlib import Path
import re
import shutil
import socket
import struct
import subprocess
import sys

MIN_FPS = 24.0
MAX_GAP_S = 0.1
DEFAULT_FPS = 30
SIDES = ("kuluu", "reference")
FRAME = re.compile(r"^f\d+\.(png|jpe?g)$", re.IGNORECASE)
SHOT_ID = re.compile(r"^[a-z0-9][a-z0-9-]{1,60}$")
DIRECTORIES = ("footage", "clips", "stills", "audio", "edit")
# What a shot is, kept in Git so every host films from one list. What a host has filed stays in reel/shots.json.
DEFINITION = ("title", "what", "sides", "fixture", "seconds", "bead", "row", "tags")
# Tests set this to their own list of tracked shot list paths.
TRACKED = None
# Tags the colour of an encoded movie. ffmpeg leaves both fields unknown without it.
COLOUR = "setparams=color_primaries=bt709:color_trc=bt709"
CODECS = {
    "prores": (["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"], "mov"),
    "h264": (["-c:v", "libx264", "-crf", "16", "-preset", "slow", "-pix_fmt", "yuv420p"], "mp4"),
}


def main_checkout():
    """Return the main checkout, so a worker in a worktree files footage in the one shared place."""
    here = Path(__file__).resolve().parents[1]
    out = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                         cwd=here, text=True, capture_output=True)
    return Path(out.stdout.strip()).parent if out.returncode == 0 and out.stdout.strip() else here


def reel_root(arg=None):
    return Path(arg or os.environ.get("KULUU_REEL") or main_checkout() / "reel")


def tracked_lists():
    """The tracked shot lists: docs/reel-shots.json of this checkout, then of the main checkout."""
    if TRACKED is not None:
        return list(TRACKED)
    here = Path(__file__).resolve().parents[1]
    return list(dict.fromkeys(base / "docs" / "reel-shots.json" for base in (here, main_checkout())))


def load_tracked(path):
    return json.loads(path.read_text()).get("shots", {}) if path.exists() else {}


def load(root):
    """Return this host's shot index, with each shot's definition taken from the tracked list."""
    path = root / "shots.json"
    data = json.loads(path.read_text()) if path.exists() else {"version": 1, "shots": {}}
    for tracked in reversed(tracked_lists()):
        for shot_id, definition in load_tracked(tracked).items():
            data["shots"].setdefault(shot_id, {"status": "planned", "takes": [], "stills": []}).update(definition)
    return data


def define(shots):
    """Write shot definitions to this checkout's tracked list. Commit that file to share the shots."""
    path = tracked_lists()[0]
    listed = load_tracked(path)
    for shot_id, shot in shots.items():
        listed[shot_id] = {key: shot.get(key) for key in DEFINITION}
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"version": 1, "shots": listed}, indent=1, ensure_ascii=False) + "\n")
    return path


def save(root, data):
    root.mkdir(parents=True, exist_ok=True)
    tmp = root / "shots.json.tmp"
    tmp.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")
    tmp.replace(root / "shots.json")


def init(root):
    for name in DIRECTORIES:
        (root / name).mkdir(parents=True, exist_ok=True)
    (root / ".metadata_never_index").touch()
    if not (root / "shots.json").exists():
        save(root, load(root))
    return root


def image_size(path):
    """Return (width, height) from a PNG or JPEG header, or None."""
    with open(path, "rb") as f:
        head = f.read(32)
        if head[:8] == b"\x89PNG\r\n\x1a\n":
            return struct.unpack(">II", head[16:24])
        if head[:2] != b"\xff\xd8":
            return None
        f.seek(2)
        while True:
            marker = f.read(4)
            if len(marker) < 4 or marker[0] != 0xFF:
                return None
            length = struct.unpack(">H", marker[2:4])[0]
            if 0xC0 <= marker[1] <= 0xCF and marker[1] not in (0xC4, 0xC8, 0xCC):
                height, width = struct.unpack(">HH", f.read(5)[1:5])
                return (width, height)
            f.seek(length - 2, os.SEEK_CUR)


def frame_times(meta):
    """Return each frame's time in seconds on one clock, from either capture tool's timestamps.json."""
    frames = meta.get("frames") if isinstance(meta, dict) else None
    if not frames:
        return None
    # A client burst stamps client_elapsed_s on the frame it requests; readback_s is the later GPU delivery.
    for key in ("t_mono", "client_elapsed_s", "readback_s"):
        if all(isinstance(f, dict) and key in f for f in frames):
            return [float(f[key]) for f in frames]
    return None


def new_pictures(directory, files):
    """Return the indexes of the frames that differ from the frame before them.

    A window recorder delivers frames faster than a slow client draws them, and repeats the last picture.
    """
    kept, last = [], None
    for index, name in enumerate(files):
        digest = hashlib.sha1((directory / name).read_bytes()).digest()
        if digest != last:
            kept.append(index)
        last = digest
    return kept


def measure(directory, start=None, end=None, static=False):
    """Describe one frame directory: count, size, achieved rate, largest gap and the video verdict.

    start and end, in seconds after the first frame, keep only that excerpt of a long capture.
    The rate that decides is the rate of new pictures, unless static says the picture holds still.
    """
    directory = Path(directory)
    files = sorted(p.name for p in directory.iterdir() if FRAME.match(p.name))
    if not files:
        raise SystemExit(f"reel: {directory} holds no fNNNNNN.png or .jpg frames")
    meta_path = directory / "timestamps.json"
    meta = json.loads(meta_path.read_text()) if meta_path.exists() else {}
    times = frame_times(meta)
    skipped = 0.0
    if start is not None or end is not None:
        if not times or len(times) != len(files):
            raise SystemExit(f"reel: {directory} has no per-frame times, so --from and --to cannot cut it")
        low, high = times[0] + (start or 0.0), times[0] + end if end is not None else times[-1]
        kept = [i for i, t in enumerate(times) if low <= t <= high]
        if not kept:
            raise SystemExit(f"reel: no frame of {directory} lies between --from and --to")
        skipped = times[kept[0]] - times[0]
        files, times = [files[i] for i in kept], [times[i] for i in kept]
    if times and len(times) == len(files) and len(times) > 1:
        gaps = [b - a for a, b in zip(times, times[1:])]
        span = times[-1] - times[0]
        fps, max_gap = ((len(times) - 1) / span if span > 0 else 0.0), max(gaps)
        fresh = new_pictures(directory, files)
        content_fps = (len(fresh) - 1) / span if span > 0 else 0.0
    else:
        times, fps, max_gap, fresh, content_fps = None, None, None, None, None
    reasons = []
    if fps is None:
        reasons.append("no per-frame times")
    else:
        if fps < MIN_FPS:
            reasons.append(f"{fps:.1f} fps is below {MIN_FPS:g}")
        elif content_fps < MIN_FPS and not static:
            reasons.append(f"{content_fps:.1f} new pictures a second is below {MIN_FPS:g} "
                           "(pass --static for a shot whose picture holds still)")
        if max_gap > MAX_GAP_S:
            reasons.append(f"largest gap {max_gap * 1000:.0f} ms is over {MAX_GAP_S * 1000:.0f} ms")
    first = meta.get("frames", [{}])[0] if isinstance(meta, dict) and meta.get("frames") else {}
    size = image_size(directory / files[0])
    start_wall = meta.get("started_unix_s", first.get("t_wall")) if isinstance(meta, dict) else None
    return {
        "frames": len(files), "first": files[0], "extension": files[0].rsplit(".", 1)[1].lower(),
        "size": list(size) if size else None,
        "fps": round(fps, 2) if fps is not None else None,
        "content_fps": round(content_fps, 2) if content_fps is not None else None,
        "new_pictures": len(fresh) if fresh is not None else None,
        "max_gap_s": round(max_gap, 4) if max_gap is not None else None,
        "seconds": round(times[-1] - times[0], 2) if times else None,
        "start_wall": start_wall + skipped if start_wall is not None else None,
        "excerpt_s": [start, end] if start is not None or end is not None else None,
        "use": "stills" if reasons else "video",
        "reasons": reasons,
        "source": str(directory),
        "_files": files, "_times": times, "_fresh": fresh,
    }


def write_concat(directory, files, times, fresh=None):
    """Write an ffconcat list that keeps each picture's real duration, so a movie plays at true speed.

    Only new pictures are listed. A repeated frame adds its time to the picture it repeats.
    """
    fresh = list(range(len(files))) if fresh is None else fresh
    usual = (times[-1] - times[0]) / max(1, len(times) - 1)
    lines = ["ffconcat version 1.0"]
    for at, i in enumerate(fresh):
        gap = times[fresh[at + 1]] - times[i] if at + 1 < len(fresh) else times[-1] - times[i] + usual
        lines += [f"file '{files[i]}'", f"duration {max(gap, 0.001):.6f}"]
    lines.append(f"file '{files[fresh[-1]]}'")
    (directory / "frames.ffconcat").write_text("\n".join(lines) + "\n")


def side_of(label):
    low = label.lower()
    return "reference" if low.startswith("ref") else "kuluu" if low.startswith(("kul", "nat")) else low


def capture_sides(capture):
    """Map a capture_windows.py output directory to {side: frame directory}."""
    capture = Path(capture)
    if not (capture / "capture.json").exists():
        raise SystemExit(f"reel: {capture} has no capture.json; pass frame directories with --kuluu or --reference")
    labels = json.loads((capture / "capture.json").read_text()).get("captures", {})
    return {side_of(label): capture / label for label in labels}


def next_take(shot_dir, today=None):
    day = (today or datetime.date.today()).strftime("%Y%m%d")
    taken = [p.name for p in shot_dir.glob(f"{day}-*")] if shot_dir.exists() else []
    return f"{day}-{len(taken) + 1:02d}"


def reference_pin(root):
    out = subprocess.run(["git", "rev-parse", "HEAD:reference/xi-on-anything"], cwd=root.parent,
                         text=True, capture_output=True)
    return out.stdout.strip()[:8] if out.returncode == 0 else None


def settle_status(shot):
    """Set a shot's status from what is filed for it: captured, stills or planned."""
    takes, wanted = shot.get("takes", []), shot.get("sides") or list(SIDES)
    if takes and all(any(t["sides"].get(side) == "video" for t in takes) for side in wanted):
        shot["status"] = "captured"
    else:
        shot["status"] = "stills" if takes or shot.get("stills") else "planned"


def take(root, shot_id, sources, kuluu_commit=None, note=None, move=False, start=None, end=None, static=False):
    data = load(root)
    shot = data["shots"].get(shot_id)
    if shot is None:
        raise SystemExit(f"reel: no shot {shot_id}; add it with `reel.py shot add {shot_id} --title ... --what ...`")
    if not sources:
        raise SystemExit("reel: give --kuluu DIR, --reference DIR or --capture DIR")
    init(root)
    if move and (start is not None or end is not None):
        raise SystemExit("reel: --move takes a whole capture; file an excerpt without it")
    measured = {side: measure(directory, start, end, static) for side, directory in sources.items()}
    take_id = next_take(root / "footage" / shot_id)
    take_dir = root / "footage" / shot_id / take_id
    sides = {}
    for side, info in measured.items():
        target = take_dir / side
        target.mkdir(parents=True)
        source = Path(info["source"])
        frames, times, fresh = info.pop("_files"), info.pop("_times"), info.pop("_fresh")
        # An excerpt keeps its times in frames.ffconcat only: the source's timestamps.json lists every frame.
        whole = info["excerpt_s"] is None and (source / "timestamps.json").exists()
        for name in frames + (["timestamps.json"] if whole else []):
            (shutil.move if move else shutil.copy2)(str(source / name), str(target / name))
        if times:
            write_concat(target, frames, times, fresh)
        sides[side] = info
    starts = {s: i["start_wall"] for s, i in sides.items() if i.get("start_wall")}
    record = {
        "shot": shot_id, "take": take_id, "created": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "host": socket.gethostname(), "sides": sides,
        # Seconds each side starts after the earliest one. Slip the later clip by this much to align a pair.
        "sync_offset_s": {s: round(t - min(starts.values()), 3) for s, t in starts.items()} if len(starts) > 1 else {},
        "identities": {"kuluu_commit": kuluu_commit, "reference_pin": reference_pin(root)},
        "note": note,
    }
    (take_dir / "take.json").write_text(json.dumps(record, indent=1, ensure_ascii=False) + "\n")
    shot.setdefault("takes", []).append(
        {"take": take_id, "sides": {s: i["use"] for s, i in sides.items()}, "note": note})
    settle_status(shot)
    save(root, data)
    return record


def still_name(target, file, side):
    """Return the name to file a still under, and whether that exact file is already there.

    Two sources often share a name, such as frame.png of two trials. The later one gets a numbered name.
    """
    stem = f"{side}__{file.stem}" if side else file.stem
    content = file.read_bytes()
    for n in itertools.count(1):
        name = f"{stem}{'' if n == 1 else f'-{n}'}{file.suffix}"
        if not (target / name).exists():
            return name, False
        if (target / name).read_bytes() == content:
            return name, True


def still(root, shot_id, files, side=None, note=None):
    data = load(root)
    shot = data["shots"].get(shot_id)
    if shot is None:
        raise SystemExit(f"reel: no shot {shot_id}")
    target = init(root) / "stills" / shot_id
    target.mkdir(parents=True, exist_ok=True)
    listed = {entry["file"]: entry for entry in shot.setdefault("stills", [])}
    filed = []
    for file in map(Path, files):
        name, present = still_name(target, file, side)
        if not present:
            shutil.copy2(file, target / name)
        if name in listed:
            # The same file again: keep one entry, and take the newer note when one is given.
            listed[name].update({"side": side, "note": note or listed[name].get("note")})
        else:
            listed[name] = {"file": name, "side": side, "note": note}
            shot["stills"].append(listed[name])
        filed.append(name)
    settle_status(shot)
    save(root, data)
    return filed


def drop(root, shot_id, take_id=None, still_file=None):
    """Take one take or still out of a shot. The files move to rejected/, so nothing is deleted."""
    data = load(root)
    shot = data["shots"].get(shot_id)
    if shot is None:
        raise SystemExit(f"reel: no shot {shot_id}")
    if (take_id is None) == (still_file is None):
        raise SystemExit("reel: give one of --take ID or --still FILE")
    kind, key, name = ("takes", "take", take_id) if take_id else ("stills", "file", still_file)
    if not any(entry[key] == name for entry in shot.get(kind, [])):
        raise SystemExit(f"reel: shot {shot_id} lists no {key} {name}")
    source = root / ("footage" if take_id else "stills") / shot_id / name
    bin_dir = root / "rejected" / shot_id
    bin_dir.mkdir(parents=True, exist_ok=True)
    target = bin_dir / name
    for n in itertools.count(2):
        if not target.exists():
            break
        target = bin_dir / f"{name}.{n}"
    if source.exists():
        shutil.move(str(source), str(target))
    shot[kind] = [entry for entry in shot[kind] if entry[key] != name]
    settle_status(shot)
    save(root, data)
    return target


def ffmpeg_command(side_dir, info, out, codec, fps):
    """Return the ffmpeg command that turns one take side into a constant-rate movie."""
    options, _ = CODECS[codec]
    if (side_dir / "frames.ffconcat").exists():
        source = ["-f", "concat", "-safe", "0", "-i", str(side_dir / "frames.ffconcat"), "-vf", f"fps={fps},{COLOUR}"]
    else:
        digits = len(re.search(r"\d+", info["first"]).group())
        source = ["-framerate", str(fps), "-start_number", str(int(re.search(r"\d+", info["first"]).group())),
                  "-i", str(side_dir / f"f%0{digits}d.{info['first'].rsplit('.', 1)[1]}"), "-vf", COLOUR]
    return ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *source, *options, str(out)]


def encode(root, shot_id=None, take_id=None, codec="prores", fps=DEFAULT_FPS, ffmpeg="ffmpeg"):
    probe = subprocess.run([ffmpeg, "-version"], text=True, capture_output=True) if shutil.which(ffmpeg) else None
    if probe is None or probe.returncode:
        cause = (probe.stderr.strip().splitlines() or ["it exits with an error"])[0] if probe else "it is not on PATH"
        raise SystemExit(f"reel: ffmpeg does not run on this host ({cause}). Repair it, then run encode again; "
                         "the frame sequences in reel/footage/ import into an editor as they are.")
    written = []
    for record_path in sorted((root / "footage").glob("*/*/take.json")):
        record = json.loads(record_path.read_text())
        if (shot_id and record["shot"] != shot_id) or (take_id and record["take"] != take_id):
            continue
        for side, info in record["sides"].items():
            if info["use"] != "video":
                continue
            out = root / "clips" / f"{record['shot']}__{record['take']}__{side}.{CODECS[codec][1]}"
            if out.exists():
                continue
            command = ffmpeg_command(record_path.parent / side, info, out, codec, fps)
            command[0] = ffmpeg
            subprocess.run(command, check=True)
            written.append(out.name)
    return written


def shot_rows(data):
    for shot_id, shot in sorted(data["shots"].items()):
        takes = shot.get("takes", [])
        video = sum(1 for t in takes if "video" in t["sides"].values())
        yield shot_id, shot.get("status", "planned"), len(takes), video, len(shot.get("stills", [])), shot["title"]


def disk_use(root):
    total = 0
    for base, _, names in os.walk(root):
        total += sum(os.lstat(os.path.join(base, n)).st_size for n in names)
    return total


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reel", help="reel directory (default: reel/ in the main checkout, or KULUU_REEL)")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("init")
    sub.add_parser("status")
    shot = sub.add_parser("shot").add_subparsers(dest="verb", required=True)
    add = shot.add_parser("add")
    add.add_argument("id")
    add.add_argument("--title", required=True)
    add.add_argument("--what", required=True, help="what the viewer sees, in one or two sentences")
    add.add_argument("--sides", default="kuluu,reference")
    add.add_argument("--fixture", help="zone, position, commands and camera that stage the shot")
    add.add_argument("--seconds", type=float)
    add.add_argument("--bead")
    add.add_argument("--row", help="scorecard scenario the shot shows")
    add.add_argument("--tag", action="append", default=[])
    shot.add_parser("list").add_argument("--json", action="store_true")
    shot.add_parser("share", help="write every shot this host knows to the tracked list")
    tk = sub.add_parser("take")
    tk.add_argument("shot")
    tk.add_argument("--kuluu")
    tk.add_argument("--reference")
    tk.add_argument("--capture", help="a capture_windows.py output directory")
    tk.add_argument("--kuluu-commit")
    tk.add_argument("--note")
    tk.add_argument("--move", action="store_true", help="move the frames instead of copying them")
    tk.add_argument("--static", action="store_true", help="the picture holds still, so judge the frame rate only")
    tk.add_argument("--from", dest="start", type=float, help="file only the frames from this second of the capture")
    tk.add_argument("--to", dest="end", type=float, help="file only the frames up to this second of the capture")
    st = sub.add_parser("still")
    st.add_argument("shot")
    st.add_argument("files", nargs="+")
    st.add_argument("--side")
    st.add_argument("--note")
    dr = sub.add_parser("drop", help="move one take or still to rejected/ and unlist it")
    dr.add_argument("shot")
    dr.add_argument("--take")
    dr.add_argument("--still")
    en = sub.add_parser("encode")
    en.add_argument("shot", nargs="?")
    en.add_argument("--take")
    en.add_argument("--codec", choices=sorted(CODECS), default="prores")
    en.add_argument("--fps", type=int, default=DEFAULT_FPS)
    args = parser.parse_args(argv)
    root = reel_root(args.reel)

    if args.command == "init":
        print(init(root))
    elif args.command == "shot" and args.verb == "add":
        if not SHOT_ID.match(args.id):
            raise SystemExit("reel: a shot id is lower-case letters, digits and hyphens, for example al-zahbi-orb")
        data = load(root)
        if args.id in data["shots"]:
            raise SystemExit(f"reel: shot {args.id} exists")
        init(root)
        data["shots"][args.id] = {
            "title": args.title, "what": args.what, "sides": [s for s in args.sides.split(",") if s],
            "fixture": args.fixture, "seconds": args.seconds, "bead": args.bead, "row": args.row,
            "tags": args.tag, "status": "planned", "takes": [], "stills": [],
        }
        save(root, data)
        print(f"added shot {args.id}; commit {define({args.id: data['shots'][args.id]})} to share it")
    elif args.command == "shot" and args.verb == "share":
        data = load(root)
        print(f"wrote {len(data['shots'])} shots to {define(data['shots'])}; commit it to share them")
    elif args.command == "shot":
        data = load(root)
        if args.json:
            print(json.dumps(data, indent=1, ensure_ascii=False))
        else:
            for shot_id, status, takes, video, stills, title in shot_rows(data):
                print(f"{shot_id:32} {status:9} takes {takes} (video {video}) stills {stills}  {title}")
    elif args.command == "take":
        sources = capture_sides(args.capture) if args.capture else {}
        sources.update({s: Path(d) for s, d in (("kuluu", args.kuluu), ("reference", args.reference)) if d})
        record = take(root, args.shot, sources, args.kuluu_commit, args.note, args.move, args.start, args.end, args.static)
        for side, info in record["sides"].items():
            why = f" ({'; '.join(info['reasons'])})" if info["reasons"] else ""
            print(f"{record['shot']} {record['take']} {side}: {info['frames']} frames, {info['fps']} fps "
                  f"({info['content_fps']} new pictures a second), "
                  f"{info['size']}, use as {info['use']}{why}")
    elif args.command == "still":
        print("\n".join(still(root, args.shot, args.files, args.side, args.note)))
    elif args.command == "drop":
        print(f"moved to {drop(root, args.shot, args.take, args.still)}")
    elif args.command == "encode":
        written = encode(root, args.shot, args.take, args.codec, args.fps)
        print("\n".join(written) if written else "reel: nothing to encode")
    elif args.command == "status":
        rows = list(shot_rows(load(root)))
        by = {}
        for _, status, *_ in rows:
            by[status] = by.get(status, 0) + 1
        print(f"reel: {root}")
        print(f"shots {len(rows)}: " + ", ".join(f"{k} {v}" for k, v in sorted(by.items())))
        print(f"disk {disk_use(root) / 2**30:.2f} GiB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
