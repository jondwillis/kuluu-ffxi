#!/usr/bin/env python3
"""Send an x86_64 Linux Kuluu build to the Steam Deck through Syncthing.

The Deck has no sshd, but Syncthing already shares the `ffxi-deck` folder. This script
places the `kuluu` binary in that folder and waits until Syncthing reports delivery.

Choose the binary source:
  python3 scripts/sync_to_deck.py --build       # docker/build-linux.sh on OrbStack, then sync
  python3 scripts/sync_to_deck.py --binary build/deck/kuluu
  python3 scripts/sync_to_deck.py --run-id <id> # artifact `linux` of a release.yml run
  python3 scripts/sync_to_deck.py --archive path/to/kuluu-<tag>-x86_64-linux.tar.gz

Environment:
  KULUU_SYNC_DIR  Syncthing folder path (default ~/Sync-ffxi-deck)
  ST_FOLDER       Syncthing folder id for the delivery check (default ffxi-deck)
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
from pathlib import Path

SYNC_DIR = Path(os.environ.get("KULUU_SYNC_DIR", Path.home() / "Sync-ffxi-deck"))
FOLDER = os.environ.get("ST_FOLDER", "ffxi-deck")
CONFIG = Path.home() / "Library/Application Support/Syncthing/config.xml"
BASE = "http://127.0.0.1:8384"
ROOT = Path(__file__).resolve().parent.parent
BUILT = ROOT / "build/deck/kuluu"


def download_archive(run_id, directory):
    subprocess.run(["gh", "run", "download", run_id, "-n", "linux", "-D", directory], check=True)
    archives = sorted(Path(directory).glob("*x86_64-linux.tar.gz"))
    if not archives:
        raise SystemExit(f"run {run_id} has no x86_64 Linux tarball in artifact `linux`")
    return archives[-1]


def extract_binary(archive, directory):
    with tarfile.open(archive) as bundle:
        member = bundle.getmember("kuluu")
        if not member.isfile():
            raise SystemExit(f"{archive}: `kuluu` is not a regular file")
        source = bundle.extractfile(member)
        target = Path(directory) / "kuluu"
        with open(target, "wb") as out:
            shutil.copyfileobj(source, out)
    return target


def publish(binary):
    SYNC_DIR.mkdir(parents=True, exist_ok=True)
    # Syncthing would publish a truncated file mid-copy, so rename into place.
    temporary = SYNC_DIR / f".kuluu.tmp.{os.getpid()}"
    shutil.copyfile(binary, temporary)
    temporary.chmod(0o755)
    temporary.replace(SYNC_DIR / "kuluu")
    print(f">> placed {binary.stat().st_size / 1e6:.0f} MB in {SYNC_DIR}/kuluu")


def get(path, key):
    request = urllib.request.Request(BASE + path, headers={"X-API-Key": key})
    return json.load(urllib.request.urlopen(request, timeout=5))


def wait_for_delivery():
    try:
        key = re.search(r"<apikey>(.*?)</apikey>", CONFIG.read_text()).group(1)
        me = get("/rest/system/status", key)["myID"]
        folder = next((f for f in get("/rest/config/folders", key) if f["id"] == FOLDER), None)
    except (OSError, AttributeError, urllib.error.URLError):
        print(">> could not query Syncthing; the file is queued and will sync regardless")
        return
    remotes = [d["deviceID"] for d in (folder or {}).get("devices", []) if d["deviceID"] != me]
    if not remotes:
        print(f">> Syncthing folder `{FOLDER}` is not shared with a device; file is in place locally")
        return
    print(">> waiting for Syncthing to deliver to the Deck...")
    for _ in range(60):
        worst = min(get(f"/rest/db/completion?folder={FOLDER}&device={d}", key).get("completion", 0)
                    for d in remotes)
        if worst >= 100:
            print(">> delivered to Deck (100%). Re-run ./kuluu on the Deck.")
            return
        print(f"   {worst:5.1f}% ...")
        time.sleep(3)
    print(">> still syncing after 3 minutes; it will finish in the background")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--build", action="store_true", help="build with docker/build-linux.sh")
    source.add_argument("--binary", type=Path, help="x86_64 Linux kuluu executable")
    source.add_argument("--run-id", help="GitHub Actions run id of a release build")
    source.add_argument("--archive", type=Path, help="x86_64 Linux release tarball")
    parser.add_argument("--no-wait", action="store_true", help="skip the delivery check")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        if args.build:
            subprocess.run([ROOT / "docker/build-linux.sh"], check=True)
            binary = BUILT
        elif args.binary:
            binary = args.binary
        else:
            archive = args.archive or download_archive(args.run_id, work)
            binary = extract_binary(archive, work)
        publish(binary)
    if not args.no_wait:
        wait_for_delivery()
    return 0


if __name__ == "__main__":
    sys.exit(main())
