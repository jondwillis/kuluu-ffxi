#!/usr/bin/env python3
"""Deploy, launch, and inspect Kuluu on the Steam Deck over ssh (Tailscale).

  python3 scripts/deck.py status                 # session mode, running Kuluu, deployed build
  python3 scripts/deck.py deploy [--build]       # copy build/deck/kuluu to the shortcut target
  python3 scripts/deck.py session game|desktop   # switch the Deck's session
  python3 scripts/deck.py launch [--direct]      # start through the Steam shortcut, or directly
  python3 scripts/deck.py pad down down a        # drive a virtual gamepad (scripts/deck/virtual_pad.py)
  python3 scripts/deck.py screenshot             # pull a PNG of the screen to build/deck/logs/
  python3 scripts/deck.py logs [--follow]        # pull kuluu.log to build/deck/logs/
  python3 scripts/deck.py stop                   # end the Kuluu process on the Deck

deploy takes build/deck/kuluu, --binary, a release --archive, or a --run-id of release.yml
(artifact `linux`, needs `gh`).

Configuration, per host and untracked: ~/.config/kuluu/deck.json, or the file that
KULUU_DECK_CONFIG names, holding {"host": "<ssh destination>", "dir": "<install directory>"}.
KULUU_DECK_HOST and KULUU_DECK_DIR override it. "dir" defaults to ffxi-client in the Deck
user's home, the Steam shortcut target that `kuluu steam-shortcut install` wrote.

Launch through Steam sets the Steam environment (SteamAppId, SteamDeck) and applies the
shortcut's Steam Input layout, as Game Mode does. `--direct` starts the binary on the
Desktop Mode display without Steam.
"""

import argparse
import datetime
import functools
import json
import os
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = Path(os.environ.get("KULUU_DECK_CONFIG", Path.home() / ".config/kuluu/deck.json"))
BUILT = ROOT / "build/deck/kuluu"
LOGS = ROOT / "build/deck/logs"
PAD = Path(__file__).with_name("deck") / "virtual_pad.py"
# The desktop user's session bus, which an ssh shell does not inherit.
SESSION_ENV = ('export XDG_RUNTIME_DIR=/run/user/$(id -u); '
               'export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus; ')
SHORTCUT_NAME = "Kuluu"
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]


def shortcut_game_id(exe, name=SHORTCUT_NAME):
    """The rungameid of a non-Steam shortcut: CRC32 of the quoted exe plus the name,
    high bit set, shifted into the upper word with the shortcut type 0x02000000."""
    app_id = zlib.crc32(f'"{exe}"{name}'.encode()) | 0x8000_0000
    return (app_id << 32) | 0x0200_0000


def settings(environ=os.environ, config=CONFIG):
    """(ssh destination, install directory or None) from the environment, then the config file."""
    stored = json.loads(config.read_text()) if config.is_file() else {}
    host = environ.get("KULUU_DECK_HOST") or stored.get("host")
    if not host:
        sys.exit(f'deck: no ssh destination; set KULUU_DECK_HOST or {{"host": ...}} in {config}')
    return host, environ.get("KULUU_DECK_DIR") or stored.get("dir")


def host():
    return settings()[0]


@functools.cache
def deck_home():
    return remote('echo "$HOME"', capture=True).stdout.strip()


def deck_dir():
    return settings()[1] or f"{deck_home()}/ffxi-client"


def backups():
    """Earlier binaries go here, outside the install directory."""
    return f"{deck_home()}/kuluu-backups"


def remote(command, check=True, capture=False):
    result = subprocess.run([*SSH, host(), command], text=True, capture_output=capture)
    if check and result.returncode:
        sys.exit(f"deck: remote command failed ({result.returncode}): {command}\n{result.stderr or ''}")
    return result


def kuluu_pids():
    out = remote("pgrep -x kuluu || true", capture=True).stdout
    return [line for line in out.split() if line]


SESSION_MODE = ("if pgrep -x 'gamescope(-wl)?' >/dev/null; then echo game-mode; "
                "elif pgrep -x plasmashell >/dev/null; then echo desktop-mode; else echo unknown; fi")


def session_mode():
    return remote(SESSION_MODE, capture=True).stdout.strip()


def cmd_status(_args):
    exe = f"{deck_dir()}/kuluu"
    remote(
        f"echo -n 'session: '; {SESSION_MODE}; "
        f"echo -n 'kuluu pids: '; pgrep -x kuluu | tr '\\n' ' '; echo; "
        f"ls -la --time-style=+%Y-%m-%dT%H:%M {shlex.quote(exe)}; sha256sum {shlex.quote(exe)} | cut -c1-16"
    )
    print(f"rungameid: {shortcut_game_id(exe)}")


def download_archive(run_id, directory):
    subprocess.run(["gh", "run", "download", run_id, "-n", "linux", "-D", directory], check=True)
    archives = sorted(Path(directory).glob("*x86_64-linux.tar.gz"))
    if not archives:
        sys.exit(f"deck: run {run_id} has no x86_64 Linux tarball in artifact `linux`")
    return archives[-1]


def extract_binary(archive, directory):
    """Only the `kuluu` member leaves the archive, to a path this script chooses."""
    with tarfile.open(archive) as bundle:
        member = bundle.getmember("kuluu")
        if not member.isfile():
            sys.exit(f"deck: {archive}: `kuluu` is not a regular file")
        target = Path(directory) / "kuluu"
        with open(target, "wb") as out:
            shutil.copyfileobj(bundle.extractfile(member), out)
    return target


def cmd_deploy(args):
    with tempfile.TemporaryDirectory() as work:
        if args.run_id or args.archive:
            binary = extract_binary(args.archive or download_archive(args.run_id, work), work)
        else:
            if args.build:
                subprocess.run([str(ROOT / "docker/build-linux.sh")], check=True)
            binary = args.binary or BUILT
        deploy(binary)


def deploy(binary):
    if not binary.is_file():
        sys.exit(f"deck: {binary} is missing; run with --build or docker/build-linux.sh")
    if kuluu_pids():
        sys.exit("deck: Kuluu is running on the Deck; run `deck.py stop` first")
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    exe = f"{deck_dir()}/kuluu"
    previous = f"{backups()}/kuluu-{stamp}"
    remote(f"mkdir -p {shlex.quote(backups())} {shlex.quote(deck_dir())}; "
           f"if [ -f {shlex.quote(exe)} ]; then cp -p {shlex.quote(exe)} {shlex.quote(previous)}; fi")
    staged = f"{exe}.deploying"
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", str(binary), f"{host()}:{staged}"], check=True)
    # A writer left by an interrupted copy makes Linux refuse to run the file ("Text file busy").
    # `cp` gives the installed file an inode that no earlier copy has open.
    fresh = f"{exe}.fresh"
    remote(f"cp {shlex.quote(staged)} {shlex.quote(fresh)} && chmod +x {shlex.quote(fresh)} && "
           f"mv -f {shlex.quote(fresh)} {shlex.quote(exe)} && rm -f {shlex.quote(staged)}")
    local = subprocess.run(["shasum", "-a", "256", str(binary)], capture_output=True, text=True).stdout.split()[0]
    deployed = remote(f"sha256sum {shlex.quote(exe)}", capture=True).stdout.split()[0]
    if local != deployed:
        sys.exit(f"deck: checksum mismatch after copy: local {local[:16]} deck {deployed[:16]}")
    remote(f"{shlex.quote(exe)} --help >/dev/null")
    print(f"deck: deployed {local[:16]} to {host()}:{exe} (previous binary in {previous})")


def cmd_launch(args):
    if kuluu_pids():
        sys.exit("deck: Kuluu already runs on the Deck; run `deck.py stop` first")
    exe = args.exe or f"{deck_dir()}/kuluu"
    extra = " ".join(f"{shlex.quote(k)}={shlex.quote(v)}" for k, v in (kv.split("=", 1) for kv in args.env))
    if args.direct:
        # Desktop Mode runs KDE on X display :0; the user session owns XAUTHORITY.
        remote(f"cd {shlex.quote(deck_dir())} && DISPLAY=:0 {extra} nohup {shlex.quote(exe)} play "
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
        os.execvp("ssh", [*SSH, host(), f"tail -n 50 -F {shlex.quote(deck_dir())}/kuluu.log"])
    target = LOGS / f"kuluu-{datetime.datetime.now():%Y%m%d-%H%M%S}.log"
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", f"{host()}:{deck_dir()}/kuluu.log", str(target)], check=True)
    print(target)


def cmd_stop(_args):
    pids = kuluu_pids()
    if not pids:
        print("deck: Kuluu is not running")
        return
    remote(f"kill {' '.join(pids)}; for i in $(seq 20); do pgrep -x kuluu >/dev/null || exit 0; sleep 0.5; done; "
           "echo 'still running' >&2; exit 1")
    print(f"deck: stopped {' '.join(pids)}")


def cmd_session(args):
    """steamosctl switches this boot's session and leaves the default login mode alone."""
    wanted = f"{args.mode}-mode"
    if session_mode() == wanted:
        print(f"deck: already in {wanted}")
        return
    if kuluu_pids():
        sys.exit("deck: Kuluu is running on the Deck; run `deck.py stop` first")
    remote(f"{SESSION_ENV}steamosctl switch-to-{wanted}")
    # Steam answers a rungameid only once its client is up in the new session.
    remote(f"for i in $(seq 90); do [ \"$({SESSION_MODE})\" = {wanted} ] && pgrep -x steamwebhelper >/dev/null "
           "&& exit 0; sleep 1; done; echo 'session did not come up' >&2; exit 1")
    print(f"deck: now in {wanted}")


def cmd_pad(args):
    command = shlex.join(["python3", "-", "--settle", str(args.settle), "--", *args.tokens])
    with open(PAD) as source:
        result = subprocess.run([*SSH, host(), command], stdin=source)
    sys.exit(result.returncode)


def cmd_screenshot(_args):
    LOGS.mkdir(parents=True, exist_ok=True)
    target = LOGS / f"deck-{datetime.datetime.now():%Y%m%d-%H%M%S}.png"
    shot = f"/tmp/{target.name}"
    if session_mode() == "game-mode":
        # gamescopectl returns before gamescope has written the file.
        capture = f"gamescopectl screenshot {shot} >/dev/null"
    else:
        capture = f"WAYLAND_DISPLAY=wayland-0 spectacle -b -n -f -o {shot}"
    remote(f"{SESSION_ENV}{capture}; for i in $(seq 20); do [ -s {shot} ] && break; sleep 0.5; done; sleep 1; "
           f"test -s {shot}")
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", f"{host()}:{shot}", str(target)], check=True)
    remote(f"rm -f {shot}")
    print(target)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    sub.add_parser("status")
    deploy_parser = sub.add_parser("deploy")
    source = deploy_parser.add_mutually_exclusive_group()
    source.add_argument("--build", action="store_true", help="run docker/build-linux.sh first")
    source.add_argument("--binary", type=Path, help="x86_64 Linux kuluu executable")
    source.add_argument("--archive", type=Path, help="x86_64 Linux release tarball")
    source.add_argument("--run-id", help="GitHub Actions run id of a release build")
    launch = sub.add_parser("launch")
    launch.add_argument("--direct", action="store_true", help="start the binary on display :0 without Steam")
    launch.add_argument("--env", action="append", default=[], metavar="KEY=VALUE",
                        help="extra environment for --direct, e.g. KULUU_FORM_FACTOR=deck")
    launch.add_argument("--exe", help="shortcut target on the Deck, such as an AppImage (default <dir>/kuluu)")
    logs = sub.add_parser("logs")
    logs.add_argument("--follow", action="store_true")
    sub.add_parser("stop")
    session = sub.add_parser("session")
    session.add_argument("mode", choices=["game", "desktop"])
    pad = sub.add_parser("pad", help="press buttons on a virtual gamepad; the tokens are in virtual_pad.py")
    pad.add_argument("tokens", nargs="+")
    pad.add_argument("--settle", type=float, default=3.0, help="seconds between pad creation and the first token")
    sub.add_parser("screenshot")
    args = ap.parse_args()
    {"status": cmd_status, "deploy": cmd_deploy, "launch": cmd_launch, "logs": cmd_logs, "stop": cmd_stop,
     "session": cmd_session, "pad": cmd_pad, "screenshot": cmd_screenshot}[
        args.command](args)


if __name__ == "__main__":
    main()
