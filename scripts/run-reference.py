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


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--credentials', type=Path, default=DATA / 'local-login.json')
    ap.add_argument('--game', type=Path, default=Path.home() / 'Library/Application Support/kuluu/installs/retail/SquareEnix/FINAL FANTASY XI')
    ap.add_argument('--sound', action='store_true', help='Use normal audio output instead of silent output.')
    ap.add_argument('--accept-agreement', action='store_true', help='Accept the known agreement once; use only after accepting its terms.')
    args = ap.parse_args()
    if stat.S_IMODE(args.credentials.stat().st_mode) & 0o077:
        ap.error('Credential file must be private (chmod 600).')
    credentials = json.loads(args.credentials.read_text())
    runtime = DATA / 'local-runtime'
    runtime.mkdir(parents=True, exist_ok=True)
    registry = DATA / 'windowed.reg'
    registry.write_text('REGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\PlayOnlineUS\\SquareEnix\\FinalFantasyXI]\n' + ''.join(
        f'"{key}"=dword:{value:08x}\n' for key, value in [('0001',1280),('0002',720),('0003',1280),('0004',720),('0034',1),('0037',1280),('0038',720)]))
    os.environ.update(FFXI_PASSWORD=credentials['password'], FFXI_DISCORD='0',
                      FFXI_AUDIO='1' if args.sound else '0', FFXI_CONTROL=os.environ.get('XI_CONTROL_PORT', '54300'),
                      FFXI_ACCEPT_AGREEMENT='1' if args.accept_agreement else '0', FFXI_CACHE_DIR=str(DATA / 'cache'))
    exe = REF / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
    os.chdir(REF)
    os.execv(str(exe), [str(exe), '--game', str(args.game), '--server', '127.0.0.1', '--authport', '58431',
                       '--dataport', '58430', '--viewport', '58001', '--user', credentials['user'],
                       '--data-dir', str(runtime), '--reg-final', str(registry)])


if __name__ == '__main__':
    main()
