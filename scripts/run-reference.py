#!/usr/bin/env python3
"""Launch this workspace's reference against the existing local trial server."""
import argparse
import json
import os
from pathlib import Path
import stat

ROOT = Path(__file__).resolve().parents[1]
REF = ROOT / 'reference/xi-on-anything'
DATA = REF / 'build/milestone-evidence'


def size(text):
    """Parse WIDTHxHEIGHT."""
    try:
        width, height = (int(v) for v in text.lower().split('x'))
    except ValueError:
        raise argparse.ArgumentTypeError('expected WIDTHxHEIGHT') from None
    if width <= 0 or height <= 0:
        raise argparse.ArgumentTypeError('expected positive WIDTHxHEIGHT')
    return width, height


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--credentials', type=Path, default=Path(os.environ.get('FFXI_CREDENTIALS_FILE') or DATA / 'local-login.json'))
    ap.add_argument('--game', type=Path, default=Path.home() / 'Library/Application Support/kuluu/installs/retail/SquareEnix/FINAL FANTASY XI')
    ap.add_argument('--sound', action='store_true', help='Use normal audio output instead of silent output.')
    ap.add_argument('--accept-agreement', '--skip-agreement', action=argparse.BooleanOptionalAction,
                    default=os.environ.get('FFXI_ACCEPT_AGREEMENT') == '1',
                    help='Accept the known agreement once (default: FFXI_ACCEPT_AGREEMENT=1).')
    ap.add_argument('--character', default=os.environ.get('FFXI_CHARACTER') or None, help='Select this exact character name (default: FFXI_CHARACTER); does not accept the agreement.')
    ap.add_argument('--window', type=size, default=(1280, 720),
                    help='Window and 3D resolution, WIDTHxHEIGHT (registry 0001-0004; default 1280x720).')
    ap.add_argument('--ui', type=size, default=None,
                    help='UI resolution, WIDTHxHEIGHT (registry 0037/0038; default: the window size).')
    args = ap.parse_args()
    if args.character is not None and not args.character.isalpha():
        ap.error('Character must be a nonempty alphabetic name.')
    if stat.S_IMODE(args.credentials.stat().st_mode) & 0o077:
        ap.error('Credential file must be private (chmod 600).')
    try:
        credentials = json.loads(args.credentials.read_text())
        if not all(isinstance(credentials[k], str) and credentials[k] for k in ('user', 'password')):
            raise ValueError()
    except (ValueError, KeyError, TypeError):
        ap.error('Invalid private credential file.')
    runtime = DATA / 'local-runtime'
    runtime.mkdir(parents=True, exist_ok=True)
    registry = DATA / 'windowed.reg'
    registry.write_text('REGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\PlayOnlineUS\\SquareEnix\\FinalFantasyXI]\n' + ''.join(
        f'"{key}"=dword:{value:08x}\n' for key, value in [
            ('0001', args.window[0]), ('0002', args.window[1]), ('0003', args.window[0]), ('0004', args.window[1]),
            ('0034', 1), ('0037', (args.ui or args.window)[0]), ('0038', (args.ui or args.window)[1])]))
    os.environ.update(FFXI_PASSWORD=credentials['password'], FFXI_DISCORD='0',
                      FFXI_AUDIO='1' if args.sound else '0', FFXI_CONTROL=os.environ.get('XI_CONTROL_PORT', '54300'),
                      FFXI_ACCEPT_AGREEMENT='1' if args.accept_agreement else '0',
                      FFXI_CHARACTER=args.character or '', FFXI_CACHE_DIR=str(DATA / 'cache'))
    # Load the workspace adapter sources even when the app predates this patch.
    os.environ['FFXI_ADDONS_LUA'] = str(REF / 'host/addons/lua')
    exe = REF / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
    os.chdir(REF)
    os.execv(str(exe), [str(exe), '--game', str(args.game), '--server', '127.0.0.1', '--authport', '58431',
                       '--dataport', '58430', '--viewport', '58001', '--user', credentials['user'],
                       '--data-dir', str(runtime), '--reg-final', str(registry)])


if __name__ == '__main__':
    main()
