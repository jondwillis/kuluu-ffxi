#!/usr/bin/env python3
"""Launch the Kuluu application against the local trial server."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import ssl
import stat
import subprocess
import sys
import tempfile

from focus_cue import TITLE_TAG, hold
from host_capacity import admit
from launch_focus import keep_user_focus
from checkout_root import link_beads, resolve
from stale_session import credentials_user, prepare_login

ROOT = Path(__file__).resolve().parents[1]

# Config > Windows values that stop the chat log box from idling out (Window 1).
# Defaults are Reactive ON and Minimum lines 0, so the box hides about 5 s per line after the last line.
CHAT_KEEP_VISIBLE = {'log1_reactive': 0, 'log1_min_lines': 4}


# Config names that the client reads from client-options.json, by the switch name in that file.
OPTION_SWITCHES = {
    'auto_target': 'auto_target', 'area_display': 'area_effect', 'target_expressions': 'target_effects',
    'party_icon_display': 'party_status_icons', 'timer_display': 'status_timers',
    'furniture_camera_collision': 'furnishing_camera_collision',
}
# Config > Windows > Multi-window values, by the graphics.json chat_layout that holds them.
MULTI_WINDOW_LAYOUTS = ('Vertical', 'SideBySide', 'Unified')
# Config names that no seeded file holds, with the route that does work.
UNSEEDABLE = {
    'keyboard_size': 'use --keyboard or --keybinds',
    'effects_volume': 'set it in the running client Config menu',
    'music_volume': 'set it in the running client Config menu',
    'chat_timestamp': 'type /timestamp in the running client',
    'style_lock': 'the server holds it',
}


def route_config(values, chat_layout):
    """Split --config-set values by the file the client reads them from.

    Returns (client-config values, client-options switches, chat_layout). Raises ValueError for a
    value that a seeded file cannot give the client."""
    fields, switches = {}, {}
    for name, value in values.items():
        if name in UNSEEDABLE:
            raise ValueError(f'--config-set {name} has no effect at launch: {UNSEEDABLE[name]}.')
        if name in OPTION_SWITCHES:
            if value not in (0, 1):
                raise ValueError(f'--config-set {name} takes 0 or 1.')
            switches[OPTION_SWITCHES[name]] = bool(value)
        elif name == 'multi_window':
            if not 0 <= value < len(MULTI_WINDOW_LAYOUTS):
                raise ValueError('--config-set multi_window takes 0 (Vertical), 1 (Horizontal) or 2 (OFF).')
            layout = MULTI_WINDOW_LAYOUTS[value]
            if chat_layout not in (None, layout):
                raise ValueError(f'--config-set multi_window={value} and --chat-layout {chat_layout} disagree.')
            chat_layout = layout
        else:
            fields[name] = value
    return fields, switches, chat_layout


def seed_options(config, char_id, switches):
    """Write option switches for one character into a fresh isolated client-options.json."""
    path = config / 'client-options.json'
    path.write_text(json.dumps({'version': 1, 'chars': {str(char_id): {'switches': switches}}}, indent=2) + '\n')
    path.chmod(0o600)


def character_id(name):
    """The charid the trial registry records for a character name, or None."""
    registry = json.loads((ROOT / 'docs/trial-characters.json').read_text())
    for account in registry.get('accounts', []):
        for entry in account.get('characters', []):
            if entry.get('name', '').lower() == name.lower():
                return entry['charid']
    return None


def seed_chat_window(config, char_id, values=CHAT_KEEP_VISIBLE):
    """Write Config values for one character into a fresh isolated client-config.json."""
    path = config / 'client-config.json'
    saved = json.loads(path.read_text()) if path.exists() else {'version': 1, 'chars': {}}
    saved.setdefault('chars', {}).setdefault(str(char_id), {}).update(values)
    path.write_text(json.dumps(saved, indent=2) + '\n')
    path.chmod(0o600)


def log_launch(side, auth_port, **fields):
    """Record the launch and its server class for the flow report. A failure never blocks the launch."""
    try:
        import flow_report
        flow_report.log_launch(side, auth_port, **fields)
    except Exception:
        pass


def account_home():
    """The signed-in account's home directory, whatever HOME says."""
    try:
        import pwd
        return Path(pwd.getpwuid(os.getuid()).pw_dir)
    except (ImportError, KeyError):
        return Path(os.path.expanduser('~'))


def settings_dir(env):
    """Where the client keeps its settings under this environment."""
    home = Path(env.get('HOME') or os.path.expanduser('~'))
    if sys.platform == 'darwin':
        return home / 'Library/Application Support/kuluu'
    if sys.platform == 'win32':
        return Path(env.get('APPDATA') or home / 'AppData/Roaming') / 'kuluu'
    return Path(env.get('XDG_CONFIG_HOME') or home / '.config') / 'kuluu'


def isolate_home(env, runtime):
    """Point the client's home at runtime and return its settings directory."""
    env['HOME'] = str(runtime)
    env['XDG_CONFIG_HOME'] = str(runtime / '.config')
    env['XDG_DATA_HOME'] = str(runtime / '.local/share')
    env['XDG_CACHE_HOME'] = str(runtime / '.cache')
    if sys.platform == 'win32':
        env['USERPROFILE'] = str(runtime)
        env['APPDATA'] = str(runtime / 'AppData/Roaming')
        env['LOCALAPPDATA'] = str(runtime / 'AppData/Local')
    return settings_dir(env)


def private_saved_settings(env):
    """Give the saved profile a private copy of the player's settings.

    The client writes its settings files at start and exit, so a trial on the player's own
    directory rewrote them (2026-12-24). A caller whose HOME is already not the account's home
    keeps it: that directory is the caller's own, and its settings persist across launches."""
    if sys.platform != 'win32' and Path(env.get('HOME') or '').resolve() != account_home().resolve():
        return None
    source = settings_dir(env)
    base = ROOT / 'build/verification-runtime'
    base.mkdir(parents=True, exist_ok=True)
    runtime = Path(tempfile.mkdtemp(prefix='saved-', dir=base))
    config = isolate_home(env, runtime)
    config.mkdir(parents=True)
    if source.is_dir():
        for item in source.iterdir():
            # Directories hold game installs. launcher.json holds the player's account list.
            if item.is_file() and item.suffix == '.json' and item.name != 'launcher.json':
                shutil.copy2(item, config / item.name)
    return runtime


def prepare_graphics_profile(env, profile, ui_scale=1.0, fps_cap=30, keyboard='Standard', chat_char_id=None, chat_layout=None, config_values=None, keybinds_file=None, padbinds_file=None, master_volume=None, option_switches=None):
    """Isolate UI verification settings without changing the player's files.

    chat_char_id seeds Config > Windows so the chat log box stays visible for that character."""
    if profile == 'saved':
        return private_saved_settings(env)
    # Artifact paths can become archive symlinks. Each live profile needs a writable directory.
    base = ROOT / 'build/verification-runtime'
    base.mkdir(parents=True, exist_ok=True)
    runtime = Path(tempfile.mkdtemp(prefix='native-ui-', dir=base))
    config = isolate_home(env, runtime)
    config.mkdir(parents=True)
    # GraphicsStore overlays Low defaults; a preset label alone changes no knobs.
    # These are the Reference Minimum cell (GraphicsSettings::for_level): lowest
    # quality, every authored reference effect kept, including zone lamps.
    settings = {
        'preset': 'Minimum', 'fidelity': 'Reference', 'fps_cap': fps_cap, 'vsync': True,
        'anti_aliasing': 'Off', 'texture_filtering': 'Vanilla',
        'draw_distance_scale': 1.0, 'dynamic_lights': 'Vanilla',
        'shadow_max_distance': 100.0, 'shadowed_lights': 0,
        'light_flicker': False, 'model_light_count': 4,
        'character_shadow_cast': False, 'zone_shadow_cast': False,
        'faithful_shadow_receive': False, 'realistic_character_lighting': False,
        'bloom_intensity': 0.0, 'volumetric_fog': False,
        'depth_of_field': False, 'neural_uplift': False,
        'enhanced_actor_arrival': False, 'render_scale': 1.0, 'ui_scale': ui_scale,
    }
    if chat_layout:
        settings['chat_layout'] = chat_layout
    if master_volume is not None:
        audio = config / 'audio.json'
        audio.write_text(json.dumps({'master': master_volume}) + '\n')
        audio.chmod(0o600)
    keybinds = config / 'keybinds.json'
    # Without this file the client loads the Compact 2 first-run layout, so numpad keys do nothing.
    if keybinds_file:
        keybinds.write_text(Path(keybinds_file).read_text())
        keybinds.chmod(0o600)
    elif keyboard and not keybinds.exists():
        keybinds.write_text(json.dumps({'preset': keyboard}) + '\n')
        keybinds.chmod(0o600)
    if padbinds_file:
        padbinds = config / 'gamepad.json'
        padbinds.write_text(Path(padbinds_file).read_text())
        padbinds.chmod(0o600)
    if chat_char_id is not None:
        seed_chat_window(config, chat_char_id)
    if config_values:
        char_id, values = config_values
        seed_chat_window(config, char_id, values)
    if option_switches:
        seed_options(config, *option_switches)
    graphics = config / 'graphics.json'
    graphics.write_text(json.dumps(settings, indent=2) + '\n')
    graphics.chmod(0o600)
    (runtime / 'verification-profile.json').write_text(json.dumps({
        'profile': profile, 'graphics': str(graphics),
        'purpose': 'UI/interaction verification; not a 3D appearance baseline',
    }, indent=2) + '\n')
    env.setdefault('FFXI_WINDOW_SIZE', '1280x720')
    return runtime

def default_game():
    """The game install the reference baseline runs, so paired trials read the same data."""
    baseline = json.loads((ROOT / 'reference/baseline.json').read_text())
    return resolve(baseline['game'], ROOT)


def default_sockets(env, stream=sys.stdout):
    """Set the agent socket and key-drive port when the caller set neither, and print them.

    A worker that launches without a socket must kill and relaunch the client to add one, and a
    killed client leaves a server session behind. With both always present, no relaunch is needed.
    """
    actor = env.get('BEADS_ACTOR') or 'run-client'
    if not env.get('FFXI_AGENT_LISTEN'):
        path = ROOT / 'build' / actor / f'kuluu-{os.getpid()}.sock'
        # macOS socket paths hold 103 bytes. A 104-byte worktree path was not created (2026-12-14), so keep a margin.
        if len(str(path).encode()) > 90:
            path = Path(tempfile.gettempdir()) / f'kuluu-{os.getpid()}.sock'
        path.parent.mkdir(parents=True, exist_ok=True)
        env['FFXI_AGENT_LISTEN'] = str(path)
    if not env.get('FFXI_KEY_DRIVE'):
        with socket.socket() as probe:
            probe.bind(('127.0.0.1', 0))
            env['FFXI_KEY_DRIVE'] = str(probe.getsockname()[1])
    print(f"[run-client] FFXI_AGENT_LISTEN={env['FFXI_AGENT_LISTEN']} FFXI_KEY_DRIVE={env['FFXI_KEY_DRIVE']}", file=stream, flush=True)


def record_pacing(env, fps):
    """Tell the capture tools this client's frame rate (None: the saved profile sets it). A failure never blocks the launch."""
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import client_pacing
        for key in (env['FFXI_KEY_DRIVE'], env['FFXI_AGENT_LISTEN']):
            client_pacing.record(key, 'kuluu', fps)
    except Exception:
        pass


def record_client_process(port, pid):
    """Tell `stop_client.py` which process has this key-drive port. A failure never blocks the launch."""
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import client_pacing
        # On a busy port the new client cannot listen, so the record of the one that does stays.
        if client_pacing.port_free(port):
            client_pacing.record_process(port, 'kuluu', pid)
    except Exception:
        pass


def link_entry(source, target, windows=sys.platform == 'win32'):
    """Make `target` another name for `source`. Windows needs no symlink privilege for a junction or a hard link."""
    if not windows:
        os.symlink(source, target)
    elif source.is_dir():
        import _winapi
        _winapi.CreateJunction(str(source), str(target))
    else:
        try:
            os.link(source, target)
        except OSError:
            shutil.copy2(source, target)


def prepare_game_view(runtime, game, named=None):
    """Build this launch's view of `game` with its own USER folder; return (game root, USER folder).

    The client writes macro and equipment set files to <FFXI_DAT_PATH>/USER/<character id>, and every
    session on this host reads the same install. The view links each other install entry, so only USER
    differs. A new USER folder starts as a copy of the install's. A `named` folder that exists keeps its
    contents. It must not overlap the game install."""
    game = Path(game).resolve()
    folder = (Path(named) if named else Path(runtime) / 'user-settings').resolve()
    # Casefolded: the default macOS volume ignores case.
    parts, game_parts = ([part.casefold() for part in path.parts] for path in (folder, game))
    shortest = min(len(parts), len(game_parts))
    if parts[:shortest] == game_parts[:shortest]:
        raise ValueError(f'--user-dir must not overlap the game install {game}: {folder}')
    if not folder.exists():
        if (game / 'USER').is_dir():
            shutil.copytree(game / 'USER', folder)
        else:
            folder.mkdir(parents=True)
    # The client also reads beside and above the install: PlayOnlineViewer, then XI-Pivot's config and overlays.
    base = Path(runtime) / 'game-view'
    view = base / 'SquareEnix' / game.name
    view.mkdir(parents=True)
    for source, target in ((game.parent / 'PlayOnlineViewer', view.parent / 'PlayOnlineViewer'),
                           (game.parent.parent / 'config', base / 'config'),
                           (game.parent.parent / 'polplugins', base / 'polplugins')):
        if source.is_dir() and source != game:
            link_entry(source, target)
    # The install lock must stay one file for all views; opening a dangling link creates it in the install.
    (game / '.kuluu-lock').touch(exist_ok=True)
    for entry in game.iterdir():
        if entry.name.casefold() != 'user':
            link_entry(entry, view / entry.name)
    link_entry(folder, view / 'USER')
    return view, folder


def parse_ports(parser, text, count):
    ports = text.split(',')
    if len(ports) != count or not all(port.isdigit() and 0 < int(port) < 65536 for port in ports):
        parser.error(f'--server-ports needs {count} comma-separated port numbers')
    return ports


def main():
    link_beads(ROOT)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--credentials', type=Path, default=Path(os.environ['KULUU_CREDENTIALS_FILE']) if os.environ.get('KULUU_CREDENTIALS_FILE') else None, help='Optional private JSON file with user and password (default: KULUU_CREDENTIALS_FILE).')
    parser.add_argument('--certificate', type=Path, default=resolve('artifacts/network/login.cert', ROOT))
    parser.add_argument('--executable', type=Path, default=ROOT / 'target/debug/kuluu')
    parser.add_argument('--game', type=Path, default=None, help='Local game install (default: the reference baseline game in reference/baseline.json).')
    users = parser.add_mutually_exclusive_group()
    users.add_argument('--user-dir', type=Path, help='Use this folder as the client USER folder (macros, equipment sets) and keep it after the client exits, for a check that restarts the client. A new folder starts as a copy of the game install USER folder. Must not overlap the game install.')
    users.add_argument('--install-user', action='store_true', help='Write macros and equipment sets into the game install USER folder, for play on your own install. Never use it for a trial.')
    parser.add_argument('--sound', action='store_true', help='Enable game audio; muted by default.')
    parser.add_argument('--master-volume', type=float, help='Master volume from 0 to 1 for --sound. 0.001 plays every voice inaudibly, so the audio log is complete.')
    parser.add_argument('--character', default=os.environ.get('KULUU_CHARACTER') or None, help='Select this exact character name (default: KULUU_CHARACTER); combine with --credentials for automatic login.')
    parser.add_argument('--menu-profile', choices=['baseline', 'enhanced'], default=os.environ.get('KULUU_MENU_PROFILE', 'baseline'), help='Command menu composition; enhanced adds native Graphics/Debug access. Set KULUU_MENU_PROFILE=enhanced for play.')
    parser.add_argument('--motion-producer', choices=['native', 'baseline'], default=os.environ.get('KULUU_MOTION_PRODUCER'), help='Actor motion producer: native clip chooser, or the baseline seven-role queue (default: KULUU_MOTION_PRODUCER, else baseline for the baseline menu profile and native for enhanced).')
    parser.add_argument('--graphics-profile', choices=['minimal-ui', 'saved'], default=os.environ.get('KULUU_VERIFICATION_GRAPHICS_PROFILE', 'minimal-ui'), help='minimal-ui isolates Reference Minimum graphics at 15 FPS (30 with --timing); saved reads the caller settings for matched graphics/timing tests, from a private copy for each launch; set HOME to your own directory to keep settings across launches.')
    parser.add_argument('--show-agreement', action='store_true', help='Show the user agreement after sign-in, as the reference does. Kuluu skips it by default.')
    parser.add_argument('--focus', action='store_true', default=os.environ.get('KULUU_LAUNCH_FOCUS') == '1', help='Let the window take keyboard focus at launch (default: KULUU_LAUNCH_FOCUS=1); it opens unfocused otherwise.')
    parser.add_argument('--keyboard', default='Standard', help="Keyboard preset seeded into a fresh minimal-ui settings directory (default Standard, the Full layout); 'none' seeds nothing, so the client keeps its first-run layout. The saved profile never gets a seeded file.")
    parser.add_argument('--keybinds', metavar='FILE', help='Seed the isolated profile with this keybinds.json (preset plus Key Assignment rows, for example {"preset": "Compact2", "assignments": {"movement": {"target_cursor_up": "KeyT"}}}). Replaces --keyboard.')
    parser.add_argument('--padbinds', metavar='FILE', help='Seed the isolated profile with this gamepad.json, for example {"overrides": {"Confirm": "East", "Cancel": "South"}} to swap confirm and cancel.')
    parser.add_argument('--ui-scale', type=float, default=1.0, help='UI Scale for the minimal-ui profile, 0.5 to 2.0 (default 1.0); for layout checks at another scale.')
    parser.add_argument('--chat-keep-visible', action='store_true', help='Seed the isolated profile with Config > Windows Window 1 Reactive OFF and Minimum lines 4, so chat-reading captures see the log box after the line idles out. Without it the box hides about 5 s per line after the last line.')
    parser.add_argument('--chat-layout', choices=['Unified', 'Tabbed', 'Vertical', 'SideBySide'], help='Seed the isolated profile with this Multi-window layout (Vertical gives two log windows).')
    parser.add_argument('--config-set', action='append', default=[], metavar='NAME=VALUE', help='Seed one Config field (for example effect_you_to_you=1) for the --character into the isolated profile. Repeatable.')
    parser.add_argument('--chat-char-id', type=int, default=None, help='charid for --chat-keep-visible when the character is not in docs/trial-characters.json.')
    parser.add_argument('--server-ports', default='58431,58430,58001,58002', help='Loopback auth,data,view,search ports (default: the shared trial relay). The synthetic provider uses 59431,59430,59001,59002.')
    parser.add_argument('--fps-cap', type=int, help='Frame cap for the minimal-ui profile, 10 to 120 (default 15, or KULUU_VERIFICATION_FPS). Pass --timing for the baseline 30, or a higher cap for a performance row. Unfocused windows update at most 60 times a second.')
    parser.add_argument('--timing', action='store_true', help='Run at 30 FPS, the baseline rate. Use it for timing, motion, animation, particle, audio, and packet-order trials.')
    args = parser.parse_args()
    explicit_cap = args.fps_cap is not None
    if args.timing and explicit_cap and args.fps_cap < 30:
        parser.error('--timing needs 30 FPS or more; drop --fps-cap or raise it.')
    if not explicit_cap:
        args.fps_cap = 30 if args.timing else int(os.environ.get('KULUU_VERIFICATION_FPS', '15'))
    if not 0.5 <= args.ui_scale <= 2.0:
        parser.error('--ui-scale must be between 0.5 and 2.0.')
    if args.ui_scale != 1.0 and args.graphics_profile == 'saved':
        parser.error('--ui-scale applies to the minimal-ui profile; the saved profile keeps its own UI Scale.')
    if not 10 <= args.fps_cap <= 120:
        parser.error('--fps-cap must be between 10 and 120.')
    if explicit_cap and args.graphics_profile == 'saved':
        parser.error('--fps-cap applies to the minimal-ui profile; the saved profile keeps its own frame cap.')
    chat_char_id = None
    if args.chat_keep_visible:
        if args.graphics_profile == 'saved':
            parser.error('--chat-keep-visible seeds the isolated profile; set Config > Windows by hand for the saved profile.')
        chat_char_id = args.chat_char_id if args.chat_char_id is not None else character_id(args.character or '')
        if chat_char_id is None:
            parser.error('--chat-keep-visible needs --chat-char-id or a --character listed in docs/trial-characters.json.')
    if args.graphics_profile == 'saved':
        ignored = [flag for flag, given in (
            ('--chat-layout', args.chat_layout), ('--keybinds', args.keybinds), ('--padbinds', args.padbinds),
            ('--master-volume', args.master_volume is not None),
            ('--keyboard', args.keyboard.lower() not in ('standard', 'none'))) if given]
        if ignored:
            parser.error(f'{", ".join(ignored)} seeds the isolated profile; the saved profile keeps its own settings.')
    if args.chat_layout == 'Tabbed' and args.menu_profile == 'baseline':
        parser.error('--chat-layout Tabbed is not a reference layout, so the baseline menu draws Unified; add --menu-profile enhanced.')
    config_values = option_switches = None
    if args.config_set:
        if args.graphics_profile == 'saved':
            parser.error('--config-set seeds the isolated profile.')
        set_id = args.chat_char_id if args.chat_char_id is not None else character_id(args.character or '')
        if set_id is None:
            parser.error('--config-set needs --chat-char-id or a --character listed in docs/trial-characters.json.')
        try:
            requested = {k: int(v) for k, v in (item.split('=', 1) for item in args.config_set)}
        except ValueError:
            parser.error('--config-set takes NAME=INTEGER.')
        try:
            fields, switches, args.chat_layout = route_config(requested, args.chat_layout)
        except ValueError as error:
            parser.error(str(error))
        config_values = (set_id, fields) if fields else None
        option_switches = (set_id, switches) if switches else None
    if args.game is None:
        args.game = default_game()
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
    if args.motion_producer:
        env['KULUU_MOTION_PRODUCER'] = args.motion_producer
    else:
        env.pop('KULUU_MOTION_PRODUCER', None)
    if args.show_agreement:
        env['KULUU_SHOW_AGREEMENT'] = '1'
    else:
        env.pop('KULUU_SHOW_AGREEMENT', None)
    env['FFXI_DAT_PATH'] = str(args.game.resolve())
    env['KULUU_CERT_SPKI'] = spki.hex()
    env['KULUU_CERT_SHA256'] = hashlib.sha256(der).hexdigest()
    env.pop('KULUU_CREDENTIALS_FILE', None)
    if args.credentials:
        if not args.credentials.is_file():
            parser.error(f'Credential file not found: {args.credentials}')
        if stat.S_IMODE(args.credentials.stat().st_mode) & 0o077:
            parser.error('Credential file must be private (chmod 600).')
        env['KULUU_CREDENTIALS_FILE'] = str(args.credentials.resolve())
    exe = args.executable.resolve()
    os.chdir(ROOT)
    auth, data, view, search = parse_ports(parser, args.server_ports, 4)
    launch_fps = args.fps_cap if args.graphics_profile == 'minimal-ui' else None
    log_launch('kuluu', auth, fps=launch_fps)
    command = [str(exe), '--server', '127.0.0.1', '--auth-port', auth, '--data-port', data, '--view-port', view, '--search-port', search, 'play']
    if not args.sound:
        command.append('--mute')
    if args.character:
        command.extend(['--character', args.character])
    if not args.focus:
        command.append('--unfocused')
    runtime = prepare_graphics_profile(env, args.graphics_profile, args.ui_scale, args.fps_cap, None if args.keyboard.lower() == 'none' else args.keyboard, chat_char_id, args.chat_layout, config_values, args.keybinds, args.padbinds, args.master_volume, option_switches)
    if runtime and args.graphics_profile == 'saved':
        print(f'[run-client] saved: private copy of the player settings: {runtime}', flush=True)
    elif runtime:
        print(f'[run-client] minimal-ui: Reference Minimum, {args.fps_cap} FPS, UI Scale {args.ui_scale}; isolated settings: {runtime}', flush=True)
    # Paired captures must state this: the enhanced profile adds Kuluu-only presentation, such as the target highlight pulse.
    print(f'[run-client] menu profile: {args.menu_profile}' + ('' if args.menu_profile == 'baseline' else '; not for paired trials'), flush=True)
    print(f'[run-client] motion producer: {args.motion_producer or "profile default"}', flush=True)
    if not args.install_user:
        if runtime is None:
            base = ROOT / 'build/verification-runtime'
            base.mkdir(parents=True, exist_ok=True)
            view_runtime = Path(tempfile.mkdtemp(prefix='user-', dir=base))
        else:
            view_runtime = runtime
        try:
            view, user_folder = prepare_game_view(view_runtime, args.game, args.user_dir)
        except ValueError as error:
            parser.error(str(error))
        env['FFXI_DAT_PATH'] = str(view)
        print(f'[run-client] USER folder: {user_folder} (game view of {args.game.resolve()}: {view})', flush=True)
    default_sockets(env)
    record_pacing(env, launch_fps)
    if args.credentials:
        # Wait until the server times out a stale session on the account, so the login does not meet FFXI-3201.
        prepare_login(int(auth), credentials_user(args.credentials), character=args.character)
    # Queue behind other sessions' clients while this host lacks CPU or memory (exit 75 on timeout).
    admit('kuluu')
    if args.focus:
        # A focused launch is for a person at the window: hold the host focus lease and show the cue
        # until the client exits. The launcher stays as the parent, so the lease always ends.
        env['KULUU_TRIAL_TITLE_TAG'] = TITLE_TAG
        with hold(f'run-client --focus {os.environ.get("BEADS_ACTOR", "")}'.strip()):
            child = subprocess.Popen(command, env=env)
            record_client_process(env['FFXI_KEY_DRIVE'], child.pid)
            try:
                raise SystemExit(child.wait())
            finally:
                if child.poll() is None:
                    child.terminate()
                    child.wait()
    keep_user_focus()
    # `execve` keeps this PID and its start time.
    record_client_process(env['FFXI_KEY_DRIVE'], os.getpid())
    os.execve(exe, command, env)

if __name__ == '__main__':
    main()
