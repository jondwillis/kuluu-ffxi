#!/usr/bin/env python3
"""Launch the Kuluu application against the local trial server."""
import argparse
import hashlib
import os
from pathlib import Path
import ssl
import stat
import subprocess

ROOT = Path(__file__).resolve().parents[1]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--credentials', type=Path, default=Path(os.environ['KULUU_CREDENTIALS_FILE']) if os.environ.get('KULUU_CREDENTIALS_FILE') else None, help='Optional private JSON file with user and password (default: KULUU_CREDENTIALS_FILE).')
    parser.add_argument('--certificate', type=Path, default=ROOT / 'artifacts/network/login.cert')
    parser.add_argument('--executable', type=Path, default=ROOT / 'target/debug/kuluu')
    parser.add_argument('--game', type=Path, default=Path.home() / 'Library/Application Support/kuluu/installs/retail/SquareEnix/FINAL FANTASY XI', help='Local game install, matching the reference by default.')
    parser.add_argument('--sound', action='store_true', help='Enable game audio; muted by default.')
    parser.add_argument('--character', default=os.environ.get('KULUU_CHARACTER') or None, help='Select this exact character name (default: KULUU_CHARACTER); combine with --credentials for automatic login.')
    parser.add_argument('--menu-profile', choices=['baseline', 'enhanced'], default=os.environ.get('KULUU_MENU_PROFILE', 'enhanced'), help='Command menu composition; enhanced retains native Graphics/Debug access.')
    args = parser.parse_args()
    try:
        der = ssl.PEM_cert_to_DER_cert(args.certificate.read_text())
    except (OSError, ValueError):
        parser.error('Cannot read the local server certificate. See docs/network-import.md.')
    public_pem = subprocess.run(['openssl', 'x509', '-in', str(args.certificate), '-pubkey', '-noout'], check=True, capture_output=True).stdout
    spki = subprocess.run(['openssl', 'pkey', '-pubin', '-outform', 'DER'], input=public_pem, check=True, capture_output=True).stdout
    if not args.game.is_dir():
        parser.error('Game install not found; supply --game with your local FFXI directory.')
    env = os.environ.copy()
    env['KULUU_MENU_PROFILE'] = args.menu_profile
    env['FFXI_DAT_PATH'] = str(args.game.resolve())
    env['KULUU_CERT_SPKI'] = spki.hex()
    env['KULUU_CERT_SHA256'] = hashlib.sha256(der).hexdigest()
    env.pop('KULUU_CREDENTIALS_FILE', None)
    if args.credentials:
        if stat.S_IMODE(args.credentials.stat().st_mode) & 0o077:
            parser.error('Credential file must be private (chmod 600).')
        env['KULUU_CREDENTIALS_FILE'] = str(args.credentials.resolve())
    exe = args.executable.resolve()
    os.chdir(ROOT)
    command = [str(exe), '--server', '127.0.0.1', '--auth-port', '58431', '--data-port', '58430', '--view-port', '58001', '--search-port', '58002', 'play']
    if not args.sound:
        command.append('--mute')
    if args.character:
        command.extend(['--character', args.character])
    os.execve(exe, command, env)

if __name__ == '__main__':
    main()
