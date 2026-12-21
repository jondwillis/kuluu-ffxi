#!/usr/bin/env python3
"""Deploy, launch, and inspect Kuluu on the Steam Deck over ssh (Tailscale).

  python3 scripts/deck.py status                 # session mode, running Kuluu, deployed build
  python3 scripts/deck.py deploy [--build]       # copy build/deck/kuluu to the shortcut target
  python3 scripts/deck.py launch [--direct]      # start through the Steam shortcut, or directly
  python3 scripts/deck.py logs [--follow]        # pull kuluu.log to build/deck/logs/
  python3 scripts/deck.py stop                   # end the Kuluu process on the Deck

Environment:
  KULUU_DECK_HOST  ssh destination (default deck@steamdeck, the Tailscale name)
  KULUU_DECK_DIR   install directory on the Deck (default /home/deck/ffxi-client,
                   the Steam shortcut target that `kuluu steam-shortcut install` wrote)

Launch through Steam sets the Steam environment (SteamAppId, SteamDeck) and applies the
shortcut's Steam Input layout, as Game Mode does. `--direct` starts the binary on the
Desktop Mode display without Steam.
"""

import argparse
import datetime
import os
import shlex
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOST = os.environ.get("KULUU_DECK_HOST", "deck@steamdeck")
DECK_DIR = os.environ.get("KULUU_DECK_DIR", "/home/deck/ffxi-client")
BUILT = ROOT / "build/deck/kuluu"
LOGS = ROOT / "build/deck/logs"
# The Deck keeps earlier binaries here, outside the Syncthing-shared install directory.
BACKUPS = "/home/deck/kuluu-backups"
SHORTCUT_NAME = "Kuluu"
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]


def shortcut_game_id(exe, name=SHORTCUT_NAME):
    """The rungameid of a non-Steam shortcut: CRC32 of the quoted exe plus the name,
    high bit set, shifted into the upper word with the shortcut type 0x02000000."""
    app_id = zlib.crc32(f'"{exe}"{name}'.encode()) | 0x8000_0000
    return (app_id << 32) | 0x0200_0000


def remote(command, check=True, capture=False):
    result = subprocess.run([*SSH, HOST, command], text=True, capture_output=capture)
    if check and result.returncode:
        sys.exit(f"deck: remote command failed ({result.returncode}): {command}\n{result.stderr or ''}")
    return result


def kuluu_pids():
    out = remote("pgrep -x kuluu || true", capture=True).stdout
    return [line for line in out.split() if line]


def cmd_status(_args):
    exe = f"{DECK_DIR}/kuluu"
    remote(
        "echo -n 'session: '; if pgrep -x gamescope >/dev/null; then echo game-mode; "
        "elif pgrep -x plasmashell >/dev/null; then echo desktop-mode; else echo unknown; fi; "
        f"echo -n 'kuluu pids: '; pgrep -x kuluu | tr '\\n' ' '; echo; "
        f"ls -la --time-style=+%Y-%m-%dT%H:%M {shlex.quote(exe)}; sha256sum {shlex.quote(exe)} | cut -c1-16"
    )
    print(f"rungameid: {shortcut_game_id(exe)}")


def cmd_deploy(args):
    if args.build:
        subprocess.run([str(ROOT / "docker/build-linux.sh")], check=True)
    if not BUILT.is_file():
        sys.exit(f"deck: {BUILT} is missing; run with --build or docker/build-linux.sh")
    if kuluu_pids():
        sys.exit("deck: Kuluu is running on the Deck; run `deck.py stop` first")
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    exe = f"{DECK_DIR}/kuluu"
    remote(f"mkdir -p {BACKUPS} {shlex.quote(DECK_DIR)}; "
           f"if [ -f {shlex.quote(exe)} ]; then cp -p {shlex.quote(exe)} {BACKUPS}/kuluu-{stamp}; fi")
    staged = f"{exe}.deploying"
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", str(BUILT), f"{HOST}:{staged}"], check=True)
    remote(f"chmod +x {shlex.quote(staged)} && mv -f {shlex.quote(staged)} {shlex.quote(exe)}")
    local = subprocess.run(["shasum", "-a", "256", str(BUILT)], capture_output=True, text=True).stdout.split()[0]
    deployed = remote(f"sha256sum {shlex.quote(exe)}", capture=True).stdout.split()[0]
    if local != deployed:
        sys.exit(f"deck: checksum mismatch after copy: local {local[:16]} deck {deployed[:16]}")
    print(f"deck: deployed {local[:16]} to {HOST}:{exe} (previous binary in {BACKUPS}/kuluu-{stamp})")


def cmd_launch(args):
    if kuluu_pids():
        sys.exit("deck: Kuluu already runs on the Deck; run `deck.py stop` first")
    exe = f"{DECK_DIR}/kuluu"
    extra = " ".join(f"{shlex.quote(k)}={shlex.quote(v)}" for k, v in (kv.split("=", 1) for kv in args.env))
    if args.direct:
        # Desktop Mode runs KDE on X display :0; the user session owns XAUTHORITY.
        remote(f"cd {shlex.quote(DECK_DIR)} && DISPLAY=:0 {extra} nohup {shlex.quote(exe)} play "
               f">/dev/null 2>&1 </dev/null & disown; sleep 1; pgrep -x kuluu")
    else:
        if extra:
            print("deck: --env applies only with --direct; Steam starts the shortcut with its own environment",
                  file=sys.stderr)
        game_id = shortcut_game_id(exe)
        # -ifrunning hands the URL to the running Steam client and returns; a backgrounded
        # `steam` call is lost when the ssh session ends.
        remote(f"DISPLAY=:0 timeout 20 steam -ifrunning steam://rungameid/{game_id} >/dev/null 2>&1 </dev/null")
        print(f"deck: asked Steam to start rungameid {game_id}")


def cmd_logs(args):
    LOGS.mkdir(parents=True, exist_ok=True)
    if args.follow:
        os.execvp("ssh", [*SSH, HOST, f"tail -n 50 -F {shlex.quote(DECK_DIR)}/kuluu.log"])
    target = LOGS / f"kuluu-{datetime.datetime.now():%Y%m%d-%H%M%S}.log"
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", f"{HOST}:{DECK_DIR}/kuluu.log", str(target)], check=True)
    print(target)


def cmd_stop(_args):
    pids = kuluu_pids()
    if not pids:
        print("deck: Kuluu is not running")
        return
    remote(f"kill {' '.join(pids)}; for i in $(seq 20); do pgrep -x kuluu >/dev/null || exit 0; sleep 0.5; done; "
           "echo 'still running' >&2; exit 1")
    print(f"deck: stopped {' '.join(pids)}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    sub.add_parser("status")
    deploy = sub.add_parser("deploy")
    deploy.add_argument("--build", action="store_true", help="run docker/build-linux.sh first")
    launch = sub.add_parser("launch")
    launch.add_argument("--direct", action="store_true", help="start the binary on display :0 without Steam")
    launch.add_argument("--env", action="append", default=[], metavar="KEY=VALUE",
                        help="extra environment for --direct, e.g. KULUU_FORM_FACTOR=deck")
    logs = sub.add_parser("logs")
    logs.add_argument("--follow", action="store_true")
    sub.add_parser("stop")
    args = ap.parse_args()
    {"status": cmd_status, "deploy": cmd_deploy, "launch": cmd_launch, "logs": cmd_logs, "stop": cmd_stop}[
        args.command](args)


if __name__ == "__main__":
    main()
