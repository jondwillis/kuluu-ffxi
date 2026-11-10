#!/usr/bin/env python3
"""Launch this workspace's reference against the existing local trial server."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat

from reference_stderr import capture_stderr

ROOT = Path(__file__).resolve().parents[1]
REF = ROOT / 'reference/xi-on-anything'
DATA = REF / 'build/milestone-evidence'

# The port's defaults include non-original rendering and font replacements.
# Some fixed controls (including fx/filter) ignore fx.txt and require environment overrides.
BASELINE_FX = dict.fromkeys((
    'fx', 'filter', 'rt', 'scene', 'scene_hdr', 'tonemap', 'aa', 'sharpen', 'grade',
    'contrast', 'light', 'sun', 'ao', 'gi', 'shadow', 'rays', 'bloom', 'water',
    'water_lift', 'scene_shadows', 'scene_lamps', 'scene_lamp_shadows', 'scene_gi',
    'scene_ao', 'scene_spec', 'post_bloom', 'post_dof', 'post_shafts', 'fog_modern',
    'fps', 'debug', 'gameshadows',
), 0)
BASELINE_FX.update(aniso=1, sat=1, draw=1, draw_entities=1)
BASELINE_MODERN = ('fps_divisor=2\nfps_limit=0\nui_aspect=0\nhide=0\n'
                   'nameplates=0\nnameplate_scale=1x1\n')


def prepare_profile(data, profile):
    """Select isolated baseline settings, or explicitly retain the port's enhanced settings."""
    if profile == 'enhanced':
        runtime = data / 'local-runtime'
        runtime.mkdir(parents=True, exist_ok=True)
        return runtime, []

    runtime = data / 'baseline-runtime'
    runtime.mkdir(parents=True, exist_ok=True)
    empty = runtime / 'empty-overrides'
    empty.mkdir(exist_ok=True)
    if any(empty.iterdir()):
        raise ValueError(f'Baseline override directory must remain empty: {empty}')
    fx_file = runtime / 'fx.txt'
    fx_file.write_text(''.join(f'{key}={value}\n' for key, value in BASELINE_FX.items()))
    (runtime / 'modern.cfg').write_text(BASELINE_MODERN)
    (runtime / 'addons.cfg').write_text('')
    for key in list(os.environ):
        if key == 'FFXI_FX' or key.startswith('FFXI_FX_'):
            del os.environ[key]
    overrides = {('FFXI_FX' if key == 'fx' else f'FFXI_FX_{key.upper()}'): str(value)
                 for key, value in BASELINE_FX.items()}
    overrides.update(FFXI_FX_FILE=str(fx_file), FFXI_BUNDLED_TEXTURES='0', FFXI_FPS_LIMIT='0')
    os.environ.update(overrides)
    os.environ.pop('FFXI_PROBE', None)
    flags = ['--fps-divisor', '2', '--nameplates', 'off', '--nameplate-scale', '1',
             '--ui-aspect', 'off', '--draw-distance', '1x1', '--lod', 'game', '--cexi', 'off',
             '--textures', str(empty), '--dats', str(empty)]
    # No credentials or arbitrary inherited environment enters this evidence file.
    (runtime / 'reference-profile.json').write_text(json.dumps({
        'profile': 'baseline', 'environment': overrides, 'arguments': flags,
        'runtime': str(runtime), 'live_verified': False,
    }, indent=2) + '\n')
    return runtime, flags


def size(text):
    """Parse WIDTHxHEIGHT."""
    try:
        width, height = (int(v) for v in text.lower().split('x'))
    except ValueError:
        raise argparse.ArgumentTypeError('expected WIDTHxHEIGHT') from None
    if width <= 0 or height <= 0:
        raise argparse.ArgumentTypeError('expected positive WIDTHxHEIGHT')
    return width, height


def check_game_build(ref, game):
    """Reject game DLLs that do not match the compiled reference build."""
    stamp = ref / 'build/Final Fantasy XI.app/Contents/Resources/runtime.json'
    build = json.loads(stamp.read_text())['build']
    metadata = json.loads((ref / 'meta/builds.json').read_text())['builds'][build]
    for name in ('FFXiMain.dll', 'FFXi.dll'):
        digest = hashlib.sha256((game / name).read_bytes()).hexdigest()
        if digest != metadata[name]['sha256']:
            raise ValueError(f'{name} does not match reference build {build}; select a matching --game and --reference-root.')


def main():
    baseline = json.loads((ROOT / 'reference/baseline.json').read_text())
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--credentials', type=Path, default=Path(os.environ.get('FFXI_CREDENTIALS_FILE') or DATA / 'local-login.json'))
    ap.add_argument('--game', type=Path, default=ROOT / baseline['game'])
    ap.add_argument('--sound', action='store_true', help='Use normal audio output instead of silent output.')
    ap.add_argument('--reference-profile', choices=('baseline', 'enhanced'), default='baseline',
                    help='Baseline disables port enhancements and replacement textures/fonts; enhanced retains port settings.')
    ap.add_argument('--accept-agreement', '--skip-agreement', action=argparse.BooleanOptionalAction,
                    default=os.environ.get('FFXI_ACCEPT_AGREEMENT') == '1',
                    help='Accept the known agreement once (default: FFXI_ACCEPT_AGREEMENT=1).')
    ap.add_argument('--character', default=os.environ.get('FFXI_CHARACTER') or None, help='Select this exact character name (default: FFXI_CHARACTER); does not accept the agreement.')
    ap.add_argument('--window', type=size, default=(1280, 720),
                    help='Window and 3D resolution, WIDTHxHEIGHT (registry 0001-0004; default 1280x720).')
    ap.add_argument('--reference-root', type=Path, default=Path(os.environ.get('XI_REFERENCE_ROOT') or ROOT / baseline['reference_root']),
                    help='Reference checkout whose build/ app runs (default: XI_REFERENCE_ROOT, else reference/baseline.json). '
                         'An instrumented worktree can run here while another client keeps the submodule app.')
    ap.add_argument('--ui', type=size, default=None,
                    help='UI resolution, WIDTHxHEIGHT (registry 0037/0038; default: the window size).')
    args = ap.parse_args()
    args.game = args.game.resolve()
    ref = args.reference_root.resolve()
    data = ref / 'build/milestone-evidence'
    try:
        check_game_build(ref, args.game)
    except (OSError, ValueError, KeyError) as error:
        ap.error(f'Invalid reference/game selection: {error}')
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
    try:
        runtime, profile_flags = prepare_profile(data, args.reference_profile)
    except ValueError as error:
        ap.error(str(error))
    registry = data / 'windowed.reg'
    registry.write_text('REGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\PlayOnlineUS\\SquareEnix\\FinalFantasyXI]\n' + ''.join(
        f'"{key}"=dword:{value:08x}\n' for key, value in [
            ('0001', args.window[0]), ('0002', args.window[1]), ('0003', args.window[0]), ('0004', args.window[1]),
            ('0034', 1), ('0037', (args.ui or args.window)[0]), ('0038', (args.ui or args.window)[1])]))
    os.environ.update(FFXI_PASSWORD=credentials['password'], FFXI_DISCORD='0',
                      FFXI_AUDIO='1' if args.sound else '0', FFXI_CONTROL=os.environ.get('XI_CONTROL_PORT', '54300'),
                      FFXI_ACCEPT_AGREEMENT='1' if args.accept_agreement else '0',
                      FFXI_CHARACTER=args.character or '', FFXI_CACHE_DIR=str(data / 'cache'))
    # Load the workspace adapter sources even when the app predates this patch.
    os.environ['FFXI_ADDONS_LUA'] = str(ref / 'host/addons/lua')
    exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
    if not exe.is_file():
        ap.error(f'No reference app under {ref}/build.')
    os.chdir(ref)
    with capture_stderr():
        os.execv(str(exe), [str(exe), '--game', str(args.game), '--server', '127.0.0.1', '--authport', '58431',
                           '--dataport', '58430', '--viewport', '58001', '--user', credentials['user'],
                           '--data-dir', str(runtime), '--reg-final', str(registry), *profile_flags])


if __name__ == '__main__':
    main()
