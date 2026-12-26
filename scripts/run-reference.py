#!/usr/bin/env python3
"""Launch this workspace's reference against the existing local trial server."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import socket
import stat
import subprocess
import sys
import tempfile
import time

from host_capacity import admit
from checkout_root import link_beads, main_checkout, resolve
from stale_session import prepare_login
from focus_cue import LaunchHold
from launch_focus import keep_user_focus
from reference_stderr import capture_stderr

ROOT = Path(__file__).resolve().parents[1]
# The device name of the control-port virtual gamepad. The pinned build names it 'XI virtual gamepad';
# the fork adapter in build/reference-vpad-p3ap and the candidate names it 'XI control virtual gamepad'.
VIRTUAL_GAMEPAD_MARKER = b'XI virtual gamepad'
VIRTUAL_GAMEPAD_MARKERS = (VIRTUAL_GAMEPAD_MARKER, b'XI control virtual gamepad')
# The host log line of a reference build with the --ffxiuser-dir mount (scripts/reference-patches/ffxiuser-dir.patch).
FFXIUSER_DIR_MARKER = b'[recomp] ffxiuser -> '
FFXIUSER_FILES = ('prohibited.txt', 'allowed.txt')
# The host log line of a reference build with --user-dir. Without the option the host uses <install>/USER,
# which every reference launch on a machine shares.
USER_DIR_MARKER = b'[recomp] USER -> '
# The host log line of a reference build that keeps lobby traffic on --server under --pol-status.
POL_STATUS_SERVER_MARKER = b'session with --server: game hosts stay on the server'
# Build metadata of the pinned layout, then of the upstream layout from v0.4.28 (docs/reference-pin-update.md).
BUILDS_METADATA = ('meta/builds.json', 'recomp/meta/builds.json')
# Untracked trees resolve to the main checkout when a worktree has no copy.
REF = resolve('reference/xi-on-anything/build', ROOT).parent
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
# Every modern.cfg key the host reads at pin 4cb22de (host/modern.c). The host writes game_shadows
# only while it holds Config > Shadows at Off for its sun shadows; absent means "not held".
BASELINE_MODERN_KEYS = {'fps_divisor': '2', 'fps_limit': '0', 'ui_aspect': '0', 'hide': '0',
                        'nameplates': '0', 'nameplate_scale': '1x1'}
BASELINE_MODERN_OMITTED = {'game_shadows': 'host-held copy of Config > Shadows; absent means not held'}
# Overall Quality Classic of the upstream host (host/modern.c QUALITY and CLASSIC_OFF at v0.4.28), with
# fix_ps2 off. A candidate root (upstream layout) adds these keys to BASELINE_FX in the baseline profile,
# and a mods.cfg that turns off every native mod of the root.
# fx.txt keys with digits are skipped by the upstream parser, so fix_ps2 reaches the host only as FFXI_FX_FIX_PS2.
CANDIDATE_CLASSIC_FX = {
    'scene': 0, 'scene_hdr': 0, 'tonemap': 0, 'scene_shadows': 0, 'shadow_softness': 1,
    'shadow_soft_q': 2, 'scene_shadow_size': 2048, 'scene_lamps': 0, 'scene_lamp_shadows': 4,
    'scene_gi': 0, 'scene_gi_q': 2, 'scene_ao': 0, 'scene_ao_q': 1, 'scene_spec': 0,
    'post_shafts': 0, 'post_bloom': 0, 'post_dof': 0, 'fog_modern': 0, 'light': 0, 'sun': 0,
    'ao': 0, 'gi': 0, 'shadow': 0, 'rays': 0, 'bloom': 0, 'sharpen': 0, 'grade': 0, 'aa': 0,
    'water': 0, 'fog_volume': 0, 'grass': 0, 'scene_lamp_glow': 0, 'upscale': 0, 'fix_ps2': 0,
}
CANDIDATE_SETTINGS_PROFILE = 'candidate-classic'


def read_seed(source):
    """Read one regular configuration seed without entering USER."""
    source = Path(source).absolute()
    resolved = source.resolve()
    if any(part.casefold() == 'user' for path in (source, resolved) for part in path.parts):
        raise ValueError('Host configuration seeds must not come from USER')
    record = {'source': str(source), 'resolved_source': str(resolved)}
    directory = os.open(resolved.anchor, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for component in resolved.parts[1:-1]:
            child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory)
            os.close(directory)
            directory = child
        descriptor = os.open(resolved.name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=directory)
        with os.fdopen(descriptor, 'rb') as stream:
            before = os.fstat(stream.fileno())
            if not stat.S_ISREG(before.st_mode):
                raise ValueError(f'Host configuration seed must be a regular file: {source}')
            payload = stream.read()
            after = os.fstat(stream.fileno())
            if (before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_size, after.st_mtime_ns, after.st_ctime_ns):
                raise ValueError(f'Host configuration seed changed while reading: {source}')
    except FileNotFoundError:
        record['status'] = 'absent'
        return None, record
    finally:
        os.close(directory)
    record.update(status='copied', bytes=len(payload), sha256=hashlib.sha256(payload).hexdigest())
    return payload, record


# These values identify the bundled controller seed used in the observed trial.
CONTROLLER_REGISTRY_SECTION = r'HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\PlayOnlineUS\SquareEnix\FinalFantasyXI'
CONTROLLER_SEED_VALUES = {
    'padsin000': '8,9,13,12,10,0,1,3,2,15,-1,-1,14,-33,-33,32,32,-36,-36,35,35,6,7,5,4,11,-1',
    'padmode000': '1,1,0,0,0,1',
}


def read_controller_seed(reference_root):
    """Select the two identified settings from the selected app bundle."""
    source = Path(reference_root) / 'build/Final Fantasy XI.app/Contents/Resources/ffxi.reg'
    payload, record = read_seed(source)
    if payload is None:
        raise ValueError('Controller trial registry source is missing')
    try:
        lines = payload.decode('utf-16').splitlines()
    except UnicodeError as error:
        raise ValueError('Controller trial registry source must be UTF-16') from error
    section = None
    selected = {}
    for line in lines:
        text = line.strip()
        if text.startswith('[') and text.endswith(']'):
            section = text[1:-1].casefold()
            continue
        if section != CONTROLLER_REGISTRY_SECTION.casefold():
            continue
        match = re.match(r'^"(padsin000|padmode000)"', text, re.IGNORECASE)
        if not match:
            continue
        name = match.group(1).lower()
        value = re.fullmatch(r'"(?:padsin000|padmode000)"\s*=\s*"([^"]*)"', text, re.IGNORECASE)
        if name in selected or value is None:
            raise ValueError(f'Controller trial registry entry is duplicate or malformed: {name}')
        selected[name] = value.group(1)
    if selected != CONTROLLER_SEED_VALUES:
        raise ValueError('Controller trial registry entries are missing or differ from the identified trial values')
    return selected, record


def with_padmode_field(values, index, flag):
    """Return the seed with only one zero-based padmode000 field replaced."""
    fields = values['padmode000'].split(',')
    fields[index] = flag
    return {**values, 'padmode000': ','.join(fields)}


def with_force_feedback(values, flag):
    """Return the seed with only padmode000 field 2 (force feedback) replaced."""
    return with_padmode_field(values, 1, flag)


def with_xinput(values, flag):
    """Return the seed with only padmode000 field 6 (XInput) replaced.

    With XInput off the game reads the pad through its DirectInput joystick buffer. That buffer
    feeds the idle-activity check (Auto-Disconnect); the XInput path does not (kuluu-next-vxne.48).
    """
    return with_padmode_field(values, 5, flag)


def write_private(path, payload):
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, 'wb') as stream:
        stream.write(payload)


def replace_private(path, payload):
    """Atomically replace a private file without widening its permissions."""
    descriptor, temporary = tempfile.mkstemp(prefix=f'.{Path(path).name}.', dir=Path(path).parent)
    try:
        with os.fdopen(descriptor, 'wb') as stream:
            stream.write(payload)
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


NO_FOCUS_HINTS = {'SDL_MAC_BACKGROUND_APP': '1', 'SDL_WINDOW_ACTIVATE_WHEN_SHOWN': '0',
                  'SDL_WINDOW_ACTIVATE_WHEN_RAISED': '0'}


def log_launch(auth_port, fps):
    """Record the launch and its server class for the flow report. A failure never blocks the launch."""
    try:
        import flow_report
        flow_report.log_launch('reference', auth_port, fps=fps)
    except Exception:
        pass


def pacing_default(environ):
    """Return the divisor of a launch that names none: FFXI_VERIFICATION_FPS_DIVISOR, or 4 (15 FPS)."""
    divisor = int(environ.get('FFXI_VERIFICATION_FPS_DIVISOR', '4'))
    if divisor not in (1, 2, 3, 4, 6):
        raise ValueError('FFXI_VERIFICATION_FPS_DIVISOR must be 1, 2, 3, 4 or 6')
    return divisor


def record_pacing(control_port, fps):
    """Tell the capture tools this client's frame rate (None: the enhanced profile sets it). A failure never blocks the launch."""
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import client_pacing
        client_pacing.record(control_port, 'reference', fps)
    except Exception:
        pass


def record_client_process(port, pid):
    """Tell `stop_client.py` which process has this control port. A failure never blocks the launch."""
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import client_pacing
        # On a busy port the new client cannot listen, so the record of the one that does stays.
        if client_pacing.port_free(port):
            client_pacing.record_process(port, 'reference', pid)
    except Exception:
        pass


def builds_metadata(ref):
    """The build metadata file of a reference root, in the pinned or the upstream layout."""
    for name in BUILDS_METADATA:
        if (ref / name).is_file():
            return ref / name
    return ref / BUILDS_METADATA[0]


def is_candidate_root(ref):
    """True for a root in the upstream layout (v0.4.28 and later), which only a candidate uses."""
    return not (ref / BUILDS_METADATA[0]).is_file() and (ref / BUILDS_METADATA[1]).is_file()


def prepare_profile(data, profile, *, reference_root=None, fps_divisor=2, candidate=False):
    """Snapshot host settings per launch; enhanced addon installations remain shared.

    `fps_divisor` paces a baseline launch at 60 / divisor frames a second. Only 2 is the baseline.
    `candidate` adds CANDIDATE_CLASSIC_FX to a baseline launch."""
    fx_values = {**BASELINE_FX, **CANDIDATE_CLASSIC_FX} if candidate else BASELINE_FX
    data = Path(data).resolve()
    legacy = data / 'local-runtime'
    seeds = {}
    inherited_requests = {}
    if profile == 'enhanced':
        scalar_keys = {('FFXI_FX' if key == 'fx' else f'FFXI_FX_{key.upper()}') for key in BASELINE_FX}
        scalar_keys.update(('FFXI_FPS_LIMIT', 'FFXI_BUNDLED_TEXTURES', 'FFXI_ADDONS'))
        inherited_requests = {key: os.environ[key] for key in sorted(scalar_keys) if key in os.environ}
        for name in ('modern.cfg', 'addons.cfg'):
            seeds[name] = read_seed(legacy / name)
        fx_source = os.environ.get('FFXI_FX_FILE')
        if fx_source:
            fx_source = Path(fx_source)
            if not fx_source.is_absolute():
                fx_source = Path(reference_root or Path.cwd()) / fx_source
        else:
            fx_source = data / 'cache/fx.txt'
        seeds['fx.txt'] = read_seed(fx_source)

    launches = data / 'launches'
    launches.mkdir(parents=True, exist_ok=True)
    if launches.is_symlink():
        raise ValueError('Launch evidence directory must not be a symlink')
    launch = Path(tempfile.mkdtemp(prefix=profile + '-', dir=launches))
    runtime = launch / 'runtime'
    runtime.mkdir(mode=0o700)
    private_settings = {}
    shared_providers = []
    shared_textures = []
    overrides = {}
    flags = []
    if profile == 'baseline':
        empty = runtime / 'empty-overrides'
        empty.mkdir(mode=0o700)
        modern_keys = {**BASELINE_MODERN_KEYS, 'fps_divisor': str(fps_divisor)}
        payloads = {
            'fx.txt': ''.join(f'{key}={value}\n' for key, value in fx_values.items()),
            'modern.cfg': ''.join(f'{key}={value}\n' for key, value in modern_keys.items()), 'addons.cfg': '',
        }
        if candidate:
            # The upstream host runs each native mod under mods/ unless mods.cfg turns it off.
            mods = sorted(path.parent.name for path in Path(reference_root).glob('mods/*/mod.json'))
            payloads['mods.cfg'] = '[mods]\n' + ''.join(f'{name}=off\n' for name in mods)
        for name, payload in payloads.items():
            write_private(runtime / name, payload.encode())
            private_settings[name] = {'path': str(runtime / name), 'origin': 'generated baseline',
                                      'sha256': hashlib.sha256(payload.encode()).hexdigest()}
        private_settings['modern.cfg'].update(keys=modern_keys, omitted=BASELINE_MODERN_OMITTED)
        for key in list(os.environ):
            if key == 'FFXI_FX' or key.startswith('FFXI_FX_'):
                del os.environ[key]
        overrides = {('FFXI_FX' if key == 'fx' else f'FFXI_FX_{key.upper()}'): str(value)
                     for key, value in fx_values.items()}
        overrides.update(FFXI_BUNDLED_TEXTURES='0', FFXI_FPS_LIMIT='0')
        os.environ.pop('FFXI_PROBE', None)
        flags = ['--fps-divisor', str(fps_divisor), '--nameplates', 'off', '--nameplate-scale', '1',
                 '--ui-aspect', 'off', '--draw-distance', '1x1', '--lod', 'game', '--cexi', 'off',
                 '--textures', str(empty), '--dats', str(empty)]
    else:
        for name, (payload, record) in seeds.items():
            write_private(runtime / name, payload if payload is not None else b'')
            private_settings[name] = {'path': str(runtime / name), **record}
        for kind in ('xi', 'ashita', 'windower'):
            source = legacy / kind
            if source.is_dir():
                (runtime / kind).symlink_to(source, target_is_directory=True)
                shared_providers.append({'kind': kind, 'path': str(source), 'resolved_path': str(source.resolve())})
        textures = legacy / 'textures'
        if textures.is_dir():
            flags = ['--textures', str(textures)]
            shared_textures.append({'path': str(textures), 'resolved_path': str(textures.resolve()), 'use': 'read-only host texture source'})
    overrides['FFXI_FX_FILE'] = str(runtime / 'fx.txt')
    os.environ.update(overrides)
    # Evidence includes managed overrides and allowlisted profile requests, excluding credentials and unrelated environment.
    manifest = {
        'profile': profile, 'environment': overrides, 'arguments': flags,
        'pacing': {'fps_divisor': fps_divisor, 'fps': 60 // fps_divisor, 'baseline': fps_divisor == 2} if profile == 'baseline' else None,
        'runtime': str(runtime), 'launch_directory': str(launch), 'launcher_pid': os.getpid(),
        'live_verified': False, 'private_host_settings': private_settings,
        'inherited_profile_requests': {'values': inherited_requests, 'live_applied': False},
        'shared_provider_roots': shared_providers, 'shared_texture_roots': shared_textures,
        **({'settings_profile': CANDIDATE_SETTINGS_PROFILE} if candidate and profile == 'baseline' else {}),
        'shared_derived_cache': str(data / 'cache'),
        'settings_retention': 'Launch-local host changes are not written back to legacy seeds.',
        'addon_write_scope': 'Provider installations and addon-owned persistent state remain shared; arbitrary addon writes are not isolated.',
        'user_scope': 'The host gets the user_dir folder with --user-dir; the install USER folder is not read or written.',
    }
    write_private(runtime / 'reference-profile.json', (json.dumps(manifest, indent=2) + '\n').encode())
    return runtime, flags


def prepare_user_dir(runtime, game, named=None, tig_dat=None):
    """Choose this launch's USER folder and copy `tig_dat` to its tig.dat; return (folder, record).

    The baseline is an empty folder, so the game starts from its own defaults (Config, Title Config, macros).
    `named` is a folder that keeps its contents across launches. It must not overlap the game install,
    whose USER folder other sessions' references write."""
    folder = (Path(named) if named else Path(runtime) / 'user-settings').resolve()
    install = Path(game).resolve()
    # Casefolded: the default macOS volume ignores case.
    parts, install_parts = ([part.casefold() for part in path.parts] for path in (folder, install))
    shortest = min(len(parts), len(install_parts))
    if parts[:shortest] == install_parts[:shortest]:
        raise ValueError(f'--user-dir must not overlap the game install {install}: {folder}')
    source = None if tig_dat is None else Path(tig_dat).resolve()
    if source is not None and not source.is_file():
        raise ValueError(f'--tig-dat is not a file: {source}')
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    copied = None
    if source is not None:
        payload = source.read_bytes()
        replace_private(folder / 'tig.dat', payload)
        copied = {'source': str(source), 'sha256': hashlib.sha256(payload).hexdigest()}
    return folder, {'path': str(folder), 'persistent': named is not None,
                    'baseline': 'empty folder (game defaults)', 'tig_dat': copied}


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
    metadata = json.loads(builds_metadata(ref).read_text())['builds'][build]
    for name in ('FFXiMain.dll', 'FFXi.dll'):
        digest = hashlib.sha256((game / name).read_bytes()).hexdigest()
        if digest != metadata[name]['sha256']:
            raise ValueError(f'{name} does not match reference build {build}; select a matching --game and --reference-root.')


def find_marker(executable, markers):
    """The first of `markers` that the executable holds, or None."""
    for marker in markers:
        if inspect_executable(executable, marker)[1]:
            return marker
    return None


def inspect_executable(executable, marker=None):
    """Hash an executable and detect an optional marker in bounded memory."""
    digest = hashlib.sha256()
    marker_found = False
    overlap = b''
    with executable.open('rb') as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
            haystack = overlap + chunk
            if marker is not None and marker in haystack:
                marker_found = True
            if marker is not None:
                overlap = haystack[-(len(marker) - 1):]
    return digest.hexdigest(), marker_found


def supervise_silent_audio(command, manifest_path, startup_seconds=60.0, on_start=lambda pid: None):
    """Keep the app's stderr terminal and require its null-sink startup log."""
    import errno
    import select
    import signal
    import subprocess
    import termios
    import time
    import tty

    marker = b'null audio sink (FFXI_NULL_AUDIO=1)'
    fallback_markers = (b'dsound: SDL audio:', b'dsound: no audio device')
    master, slave = os.openpty()
    process = None
    saved_handlers = {}
    eof = False
    sink_ready = False
    failure = None

    def forward_signal(signum, _frame):
        if process is not None and process.poll() is None:
            try:
                process.send_signal(signum)
            except ProcessLookupError:
                pass

    def emit(data):
        while data:
            try:
                written = os.write(2, data)
            except OSError:
                return
            if written <= 0:
                return
            data = data[written:]

    def stop_process():
        if process is not None and process.poll() is None:
            try:
                process.terminate()
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

    try:
        tty.setraw(slave, termios.TCSANOW)
        process = subprocess.Popen(command, stderr=slave)
        on_start(process.pid)
        os.close(slave)
        slave = None
        for signum in (signal.SIGINT, signal.SIGTERM):
            saved_handlers[signum] = signal.getsignal(signum)
            signal.signal(signum, forward_signal)

        deadline = time.monotonic() + startup_seconds
        tail = b''
        tail_size = max(map(len, (marker, *fallback_markers))) - 1
        child_exit_drain_deadline = None
        while True:
            readable = select.select([master], [], [], 0.1)[0] if not eof else []
            if eof:
                time.sleep(0.1)
            if readable:
                try:
                    data = os.read(master, 65536)
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    data = b''
                if not data:
                    eof = True
                else:
                    emit(data)
                    combined = tail + data
                    if not sink_ready and any(token in combined for token in fallback_markers):
                        failure = 'the reference reported an SDL or no-device audio fallback'
                        break
                    if not sink_ready and marker in combined:
                        profile = json.loads(manifest_path.read_text())
                        profile['audio']['live_verified'] = True
                        profile['audio']['sink_ready_marker'] = marker.decode()
                        replace_private(manifest_path, (json.dumps(profile, indent=2) + '\n').encode())
                        sink_ready = True
                        emit(b'[run-reference] verified silent audio sink startup\n')
                    tail = combined[-tail_size:]

            if not sink_ready and time.monotonic() >= deadline:
                failure = f'no null-sink startup log arrived within {startup_seconds:g} seconds'
                break
            if process.poll() is not None:
                if child_exit_drain_deadline is None:
                    child_exit_drain_deadline = time.monotonic() + 1.0
                if eof or time.monotonic() >= child_exit_drain_deadline:
                    break

        if failure is None and not sink_ready:
            failure = 'the reference exited before confirming the null audio sink'
        if failure is not None:
            stop_process()
            emit(f'[run-reference] silent audio check failed: {failure}\n'.encode())
            return 1
        status = process.wait()
        return status if status >= 0 else 128 + abs(status)
    finally:
        stop_process()
        for signum, handler in saved_handlers.items():
            signal.signal(signum, handler)
        if slave is not None:
            os.close(slave)
        os.close(master)


def coverage_setup(root, baseline, actor, now=None):
    """Select the coverage build under the main checkout; return (tree, XI_COV_* environment).

    Raises ValueError when the build is missing or its identity differs from the baseline pin and game.
    """
    main = main_checkout(root)
    build_id = f"cov-{baseline['source_commit'][:7]}-{baseline['game_version']}"
    tree = main / 'build/coverage/tree'
    app = tree / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
    if not app.is_file():
        raise ValueError(f'no coverage build at {tree}; run scripts/ref_coverage.py recipe --run (docs/ref-coverage.md).')
    out_dir = main / 'build/coverage' / build_id
    if not out_dir.is_dir():
        raise ValueError(f'coverage build id {build_id} (baseline pin and game) has no {out_dir}; '
                         'rebuild the coverage tree for the selected baseline.')
    stamp = time.strftime('%Y%m%dT%H%M%S', time.gmtime(now))
    trial = f"{re.sub(r'[^A-Za-z0-9_.-]', '_', actor) or 'trial'}-{stamp}-{os.getpid()}"
    return tree, {'XI_COV_OUT': str(out_dir / f'{trial}.txt'), 'XI_COV_BUILD': build_id}


def control_port_free(port):
    """True when nothing accepts connections on the local reference control port.

    A second reference on a busy port fails to bind, and a driver that then calls the port reaches the
    other session's client.
    """
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.settimeout(0.5)
        return probe.connect_ex(('127.0.0.1', port)) != 0


DEFAULT_CONTROL_PORT = 54300
CONTROL_PORT_SPAN = 100


CONTROL_PORT_TTL = 2 * 3600


def port_holder(port):
    """Name the process that listens on `port` and what the launchers recorded about it."""
    try:
        import client_pacing
        import host_capacity
        import lease
        text = lease.busy_port_holder(port)
        record = client_pacing.recorded_process(port)
        if record and client_pacing.started(record['pid']) == record['started']:
            text += f", recorded as the {record['side']} client PID {record['pid']}"
            try:
                admitted = json.loads((host_capacity.registry_directory() / f"{record['pid']}.json").read_text())
                if admitted.get('actor'):
                    text += f" of {admitted['actor']}"
            except (OSError, ValueError):
                pass
        return text
    except Exception:  # The refusal stands without a name.
        return 'an unknown process'


def port_lease_refusal(entry, owner, pid, free):
    """Why `owner` cannot take a port whose live lease is `entry`, or None.

    A lease that a launch made ends with its launcher: once that process is gone and the port is free,
    anyone takes it. A lease made with lease.py stays its owner's until released or expired.
    """
    if entry is None:
        return None
    import lease
    launcher = entry.get('launcher')
    started = lease.process_start(int(launcher)) if launcher and launcher != pid else None
    launching = started is not None and started <= entry.get('launched', 0) + 5
    if launching:
        return f"a launch of {entry['owner']} (PID {launcher}) has it"
    if entry['owner'] == owner or (entry.get('launch_lease') and free):
        return None
    return f"{entry['owner']} leases it"


def claim_control_port(environ, pid, free=None):
    """Lease a control port for the launch of process `pid`; return (port, error).

    An XI_CONTROL_PORT value is used as given, and refused when something listens on it or another owner
    or launch holds it. Without it, take the actor's own leased port, else the first port from 54300 that
    nothing listens on and nobody holds. The lease store lock makes two launches take distinct ports.
    """
    import lease
    free = free or control_port_free
    given = environ.get('XI_CONTROL_PORT')
    if given and not (given.isdigit() and 0 < int(given) < 65536):
        return None, f'XI_CONTROL_PORT {given!r} is not a port'
    owner = environ.get('BEADS_ACTOR') or f'run-reference-pid{pid}'
    with lease.locked_state(lease.lease_dir()) as state:
        if given:
            candidates = [int(given)]
        else:
            own = sorted(lease.port_of(name) for name, entry in state.items()
                         if name.startswith('reference-port:') and entry['owner'] == owner)
            candidates = own + list(range(DEFAULT_CONTROL_PORT, DEFAULT_CONTROL_PORT + CONTROL_PORT_SPAN))
        for port in candidates:
            name = f'reference-port:{port}'
            entry = state.get(name)
            listening = not free(port)
            refusal = port_lease_refusal(entry, owner, pid, not listening)
            if listening:
                refusal = (f'{port_holder(port)} is listening on it'
                           + (f"; {entry['owner']} leases it" if entry else ''))
            if refusal:
                if given:
                    return None, (f'control port {port} is in use: {refusal}. '
                                  'Unset XI_CONTROL_PORT to take a free port. Do not stop another session\'s client.')
                continue
            previous = entry if entry and entry['owner'] == owner else None
            lease.grant(state, [name], owner, CONTROL_PORT_TTL, previous['note'] if previous else 'run-reference.py')
            state[name].update(launcher=pid, launched=state[name]['acquired'],
                               launch_lease=previous.get('launch_lease', False) if previous else True)
            if previous:
                state[name]['expires'] = max(state[name]['expires'], previous['expires'])
            return port, None
    return None, (f'no free control port in {DEFAULT_CONTROL_PORT}..{DEFAULT_CONTROL_PORT + CONTROL_PORT_SPAN - 1}; '
                  'end your own stale reference or lease one with python3 scripts/lease.py acquire reference-port:<port>')


def choose_control_port(environ, pid, free=None):
    """`claim_control_port`, or an unleased free port when the lease store fails: a store failure never blocks a launch."""
    free = free or control_port_free
    for attempt in range(5):
        try:
            return claim_control_port(environ, pid, free)
        except Exception as error:
            failure = error
            time.sleep(0.2 * (attempt + 1))
    print(f'run-reference: warning: cannot lease a control port: {failure}', file=sys.stderr)
    given = environ.get('XI_CONTROL_PORT')
    ports = [int(given)] if given and given.isdigit() else range(DEFAULT_CONTROL_PORT, DEFAULT_CONTROL_PORT + CONTROL_PORT_SPAN)
    for port in ports:
        if free(port):
            return port, None
    return None, (f'control port {given} is in use: {port_holder(int(given))} is listening on it' if given
                  else 'no free control port')


def parse_ports(parser, text):
    ports = text.split(',')
    if len(ports) != 3 or not all(port.isdigit() and 0 < int(port) < 65536 for port in ports):
        parser.error('--server-ports needs 3 comma-separated port numbers')
    return ports


def main():
    link_beads(ROOT)
    baseline = json.loads((ROOT / 'reference/baseline.json').read_text())
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--credentials', type=Path, default=Path(os.environ.get('FFXI_CREDENTIALS_FILE') or DATA / 'local-login.json'))
    ap.add_argument('--game', type=Path, default=resolve(baseline['game'], ROOT))
    ap.add_argument('--controller-trial-seed', action='store_true',
                    help='Seed the identified bundled controller entries into this launch registry.')
    ap.add_argument('--padmode-force-feedback', choices=('0', '1'),
                    help='With --controller-trial-seed, set only force feedback (field 2 of padmode000) in this launch registry.')
    ap.add_argument('--padmode-xinput', choices=('0', '1'),
                    help='With --controller-trial-seed, set only XInput (field 6 of padmode000). 0 routes pad input through the '
                         'DirectInput buffer that the Auto-Disconnect idle check reads.')
    ap.add_argument('--virtual-gamepad', action='store_true',
                    help='Enable the patched control-port virtual gamepad (FFXI_VPAD=1); reject executables without it. '
                         'See scripts/reference-patches/README.md.')
    ap.add_argument('--rumble-log', type=Path,
                    help='With --virtual-gamepad, append each host rumble call to this file (FFXI_RUMBLELOG).')
    ap.add_argument('--ffxiuser-dir', type=Path,
                    help='Mount this folder as the guest \\ffxiuser, where the term filter reads prohibited.txt and '
                         'allowed.txt; reject executables without the patch. See scripts/reference-patches/README.md.')
    ap.add_argument('--user-dir', type=Path,
                    help='Use this folder as the guest USER folder (Title Config, Config, macros) and keep it after '
                         'the client stops, for a restart check. Name one under build/<actor>/. The default is a new '
                         'empty folder for each launch.')
    ap.add_argument('--tig-dat', type=Path,
                    help='Copy this saved Title Config file to tig.dat in the USER folder before the launch.')
    audio = ap.add_mutually_exclusive_group()
    audio.add_argument('--sound', action='store_true', help='Use the system audio device and clear inherited mute controls.')
    audio.add_argument('--silent-audio', action='store_true',
                       help='Run the patched null audio sink; reject executables without its capability marker.')
    ap.add_argument('--reference-profile', choices=('baseline', 'enhanced'), default='baseline',
                    help='Baseline disables port enhancements and replacement textures/fonts; enhanced retains port settings.')
    ap.add_argument('--fps-divisor', type=int, choices=(1, 2, 3, 4, 6),
                    help='Baseline profile frame pacing: 60 / divisor frames a second (default 4, or FFXI_VERIFICATION_FPS_DIVISOR). '
                         'Only 2 is the baseline; --timing selects it. Use 1 (60 FPS) for a performance row.')
    ap.add_argument('--timing', action='store_true',
                    help='Run at 30 FPS, the baseline rate (divisor 2). Use it for timing, motion, animation, particle, audio, '
                         'and packet-order trials.')
    ap.add_argument('--accept-agreement', '--skip-agreement', action=argparse.BooleanOptionalAction,
                    default=os.environ.get('FFXI_ACCEPT_AGREEMENT', '1') != '0',
                    help='Accept the known agreement once (default: on; FFXI_ACCEPT_AGREEMENT=0 or --no-accept-agreement '
                         'keeps the screen interactive).')
    ap.add_argument('--server-ports', default='58431,58430,58001', help='Loopback auth,data,view ports (default: the shared trial relay). The synthetic provider uses 59431,59430,59001.')
    ap.add_argument('--character', default=os.environ.get('FFXI_CHARACTER') or None, help='Select this exact character name (default: FFXI_CHARACTER); does not accept the agreement.')
    ap.add_argument('--focus', action='store_true', default=os.environ.get('FFXI_LAUNCH_FOCUS') == '1',
                    help='Let the window take keyboard focus at launch (default: FFXI_LAUNCH_FOCUS=1); it opens unfocused otherwise.')
    ap.add_argument('--window', type=size, default=(1280, 720),
                    help='Window and 3D resolution, WIDTHxHEIGHT (registry 0001-0004; default 1280x720).')
    baseline_root = resolve(baseline['reference_root'], ROOT)
    if not baseline_root.is_dir():
        baseline_root = REF
    ap.add_argument('--reference-root', type=Path, default=Path(os.environ.get('XI_REFERENCE_ROOT') or baseline_root),
                    help='Reference checkout whose build/ app runs (default: XI_REFERENCE_ROOT, else reference/baseline.json '
                         'when that tree exists, else reference/xi-on-anything). '
                         'An instrumented worktree can run here while another client keeps the submodule app. '
                         'A candidate root in the upstream layout (recomp/meta/builds.json, docs/reference-pin-update.md) '
                         'gets the candidate-classic settings in the baseline profile.')
    ap.add_argument('--coverage', action='store_true', default=os.environ.get('XI_COVERAGE') == '1',
                    help='Run the coverage build (build/coverage/tree of the main checkout) and write a per-trial dump '
                         '(XI_COVERAGE=1 also enables it). See docs/ref-coverage.md.')
    ap.add_argument('--pol-status', choices=('stdio',), default=None,
                    help='Pass --pol-status stdio for scripts/pol_stub.py run. Needs a host that keeps game hosts '
                         'on --server with a session; the pinned host sends the lobby to ffxi00.pol.com by DNS.')
    ap.add_argument('--ui', type=size, default=None,
                    help='UI resolution, WIDTHxHEIGHT (registry 0037/0038; default: the window size).')
    args = ap.parse_args()
    args.game = args.game.resolve()
    if args.coverage:
        if '--reference-root' in sys.argv[1:] or os.environ.get('XI_REFERENCE_ROOT'):
            ap.error('--coverage selects the reference root itself; drop --reference-root and XI_REFERENCE_ROOT.')
        try:
            args.reference_root, coverage_env = coverage_setup(ROOT, baseline, os.environ.get('BEADS_ACTOR', ''))
        except ValueError as error:
            ap.error(str(error))
        os.environ.update(coverage_env)
        print(f"coverage dump: {coverage_env['XI_COV_OUT']}", file=sys.stderr)
    ref = args.reference_root.resolve()
    data = ref / 'build/milestone-evidence'
    try:
        check_game_build(ref, args.game)
    except (OSError, ValueError, KeyError) as error:
        ap.error(f'Invalid reference/game selection: {error}')
    exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
    if not exe.is_file():
        ap.error(f'No reference app under {ref}/build.')
    try:
        marker = b'null audio sink (FFXI_NULL_AUDIO=1)' if args.silent_audio else None
        executable_sha256, supports_silent_audio = inspect_executable(exe, marker)
    except OSError as error:
        ap.error(f'Cannot inspect the reference app: {error}')
    if args.pol_status:
        try:
            _, keeps_server = inspect_executable(exe, POL_STATUS_SERVER_MARKER)
        except OSError as error:
            ap.error(f'Cannot inspect the reference app: {error}')
        if not keeps_server and is_candidate_root(ref):
            ap.error('--pol-status is not available on this candidate root (upstream layout): its host lacks the '
                     'pol-status server patch, so the lobby would connect to ffxi00.pol.com. Launch without --pol-status.')
        if not keeps_server:
            ap.error('--pol-status requires a reference app whose host keeps game hosts on --server with a '
                     'session; without it the lobby connects to ffxi00.pol.com.')
    if args.rumble_log is not None and not args.virtual_gamepad:
        ap.error('--rumble-log requires --virtual-gamepad.')
    virtual_gamepad_marker = None
    if args.virtual_gamepad:
        try:
            virtual_gamepad_marker = find_marker(exe, VIRTUAL_GAMEPAD_MARKERS)
        except OSError as error:
            ap.error(f'Cannot inspect the reference app: {error}')
        if virtual_gamepad_marker is None:
            ap.error('--virtual-gamepad requires a reference app built with the FFXI_VPAD virtual gamepad patch.')
    ffxiuser_files = None
    if args.ffxiuser_dir is not None:
        args.ffxiuser_dir = args.ffxiuser_dir.resolve()
        if not args.ffxiuser_dir.is_dir():
            ap.error(f'--ffxiuser-dir is not a folder: {args.ffxiuser_dir}')
        try:
            _, supports_ffxiuser_dir = inspect_executable(exe, FFXIUSER_DIR_MARKER)
        except OSError as error:
            ap.error(f'Cannot inspect the reference app: {error}')
        if not supports_ffxiuser_dir:
            ap.error('--ffxiuser-dir requires a reference app built with the ffxiuser-dir patch.')
        ffxiuser_files = {name: hashlib.sha256((args.ffxiuser_dir / name).read_bytes()).hexdigest()
                          for name in FFXIUSER_FILES if (args.ffxiuser_dir / name).is_file()}
    try:
        _, supports_user_dir = inspect_executable(exe, USER_DIR_MARKER)
    except OSError as error:
        ap.error(f'Cannot inspect the reference app: {error}')
    if not supports_user_dir:
        ap.error('This reference app has no --user-dir option, so it would use the shared <install>/USER folder. '
                 'Rebuild it from the pinned source.')
    if args.silent_audio and not supports_silent_audio:
        ap.error('--silent-audio requires a reference app built with the FFXI_NULL_AUDIO null sink.')
    if args.silent_audio:
        audio_mode = 'silent-working-sink'
    elif args.sound:
        audio_mode = 'normal-device'
    else:
        audio_mode = 'no-device'
    if args.character is not None and not args.character.isalpha():
        ap.error('Character must be a nonempty alphabetic name.')
    if not args.credentials.is_file():
        ap.error(f'Credential file not found: {args.credentials}')
    if stat.S_IMODE(args.credentials.stat().st_mode) & 0o077:
        ap.error('Credential file must be private (chmod 600).')
    try:
        credentials = json.loads(args.credentials.read_text())
        if not all(isinstance(credentials[k], str) and credentials[k] for k in ('user', 'password')):
            raise ValueError()
    except (ValueError, KeyError, TypeError):
        ap.error('Invalid private credential file.')
    controller_seed = None
    try:
        if args.padmode_force_feedback is not None and not args.controller_trial_seed:
            raise ValueError('--padmode-force-feedback requires --controller-trial-seed')
        if args.padmode_xinput is not None and not args.controller_trial_seed:
            raise ValueError('--padmode-xinput requires --controller-trial-seed')
        if args.controller_trial_seed:
            controller_seed = read_controller_seed(ref)
            if args.padmode_xinput is not None:
                controller_seed = (with_xinput(controller_seed[0], args.padmode_xinput), controller_seed[1])
            if args.padmode_force_feedback is not None:
                controller_seed = (with_force_feedback(controller_seed[0], args.padmode_force_feedback), controller_seed[1])
        if args.fps_divisor is not None and args.reference_profile != 'baseline':
            raise ValueError('--fps-divisor applies to the baseline profile; the enhanced profile keeps its own pacing')
        if args.timing and (args.fps_divisor or 2) > 2:
            raise ValueError('--timing needs 30 FPS or more; drop --fps-divisor or use 1 or 2')
        if args.fps_divisor is None:
            args.fps_divisor = 2 if args.timing or args.reference_profile != 'baseline' else pacing_default(os.environ)
        runtime, profile_flags = prepare_profile(data, args.reference_profile, reference_root=ref, fps_divisor=args.fps_divisor,
                                                 candidate=is_candidate_root(ref))
        user_dir, user_record = prepare_user_dir(runtime, args.game, args.user_dir, args.tig_dat)
        if is_candidate_root(ref) and args.reference_profile == 'baseline':
            print(f'[run-reference] candidate root {ref}: settings profile {CANDIDATE_SETTINGS_PROFILE} '
                  '(Overall Quality Classic, aa=0, FFXI_FX_FIX_PS2=0)', file=sys.stderr, flush=True)
        if args.fps_divisor != 2:
            print(f'[run-reference] frame pacing: divisor {args.fps_divisor} ({60 // args.fps_divisor} FPS), not the baseline 30 FPS; '
                  'do not record timing, motion, animation, particle, audio, or packet-order evidence from this launch '
                  '(relaunch with --timing for that)', file=sys.stderr, flush=True)
    except (OSError, ValueError) as error:
        ap.error(str(error))
    registry = runtime.parent / 'windowed.reg'
    registry_text = 'REGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\PlayOnlineUS\\SquareEnix\\FinalFantasyXI]\n' + ''.join(
        f'"{key}"=dword:{value:08x}\n' for key, value in [
            ('0001', args.window[0]), ('0002', args.window[1]), ('0003', args.window[0]), ('0004', args.window[1]),
            ('0034', 1), ('0037', (args.ui or args.window)[0]), ('0038', (args.ui or args.window)[1])])
    if controller_seed is not None:
        values, source_record = controller_seed
        registry_text += ''.join(f'"{name}"="{value}"\n' for name, value in values.items())
    write_private(registry, registry_text.encode())
    if audio_mode == 'normal-device':
        os.environ.pop('SDL_AUDIODRIVER', None)
        null_audio = '0'
        ffxi_audio = '1'
    else:
        # Prevent other SDL audio calls from selecting an audible device.
        os.environ['SDL_AUDIODRIVER'] = 'dummy'
        null_audio = '1' if audio_mode == 'silent-working-sink' else '0'
        ffxi_audio = '0'
    control_port, port_error = choose_control_port(os.environ, os.getpid())
    if port_error:
        print(f'run-reference: {port_error}', file=sys.stderr)
        return 2
    if not os.environ.get('XI_CONTROL_PORT'):
        print(f'run-reference: control port {control_port} chosen. Drive this reference with '
              f'XI_CONTROL_PORT={control_port}.', file=sys.stderr)
    os.environ.update(FFXI_PASSWORD=credentials['password'], FFXI_DISCORD='0',
                      FFXI_AUDIO=ffxi_audio, FFXI_NULL_AUDIO=null_audio,
                      FFXI_CONTROL=str(control_port),
                      FFXI_ACCEPT_AGREEMENT='1' if args.accept_agreement else '0',
                      FFXI_CHARACTER=args.character or '', FFXI_CACHE_DIR=str(data / 'cache'))
    # Ignore inherited gamepad controls; only an explicit, marker-checked request enables them.
    for name in ('FFXI_VPAD', 'FFXI_RUMBLELOG', 'SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS'):
        os.environ.pop(name, None)
    if args.virtual_gamepad:
        # The window opens unfocused; SDL drops joystick input without focus unless this is set.
        os.environ.update(FFXI_VPAD='1', SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS='1')
        if args.rumble_log is not None:
            os.environ['FFXI_RUMBLELOG'] = str(args.rumble_log.resolve())
    manifest_path = runtime / 'reference-profile.json'
    manifest = json.loads(manifest_path.read_text())
    manifest.update(reference_root=str(ref), game=str(args.game),
                    registry={'path': str(registry), 'sha256': hashlib.sha256(registry.read_bytes()).hexdigest()},
                    user_dir={**user_record, 'live_verified': False})
    manifest['audio'] = {
        'mode': audio_mode,
        'environment': {
            'FFXI_AUDIO': ffxi_audio,
            'FFXI_NULL_AUDIO': null_audio,
            'FFXI_SOUND_LOG': os.environ.get('FFXI_SOUND_LOG', '0'),
            'SDL_AUDIODRIVER': os.environ.get('SDL_AUDIODRIVER', 'platform-default'),
        },
        'executable_sha256': executable_sha256,
        'live_verified': False,
    }
    if controller_seed is not None:
        manifest['controller_trial_seed'] = {
            'source': source_record, 'selected_values': values,
            'private_registry': str(registry), 'live_verified': False,
        }
        if args.padmode_force_feedback is not None:
            manifest['controller_trial_seed']['force_feedback_override'] = args.padmode_force_feedback
        if args.padmode_xinput is not None:
            manifest['controller_trial_seed']['xinput_override'] = args.padmode_xinput
    if args.virtual_gamepad:
        manifest['virtual_gamepad'] = {
            'marker': virtual_gamepad_marker.decode(), 'executable_sha256': executable_sha256,
            'environment': {name: os.environ[name] for name in
                            ('FFXI_VPAD', 'SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS', 'FFXI_RUMBLELOG') if name in os.environ},
            'live_verified': False,
        }
    if ffxiuser_files is not None:
        manifest['ffxiuser_dir'] = {
            'path': str(args.ffxiuser_dir), 'files_sha256': ffxiuser_files,
            'marker': FFXIUSER_DIR_MARKER.decode(), 'executable_sha256': executable_sha256,
            'live_verified': False,
        }
    manifest_path.write_text(json.dumps(manifest, indent=2) + '\n')
    print(f'[run-reference] profile manifest: {manifest_path}', file=sys.stderr, flush=True)
    print(f'[run-reference] audio mode: {audio_mode}', file=sys.stderr, flush=True)
    if not args.focus:
        # SDL reads these hints from the environment. The app then neither activates at start nor
        # makes its window key, so a launch leaves the user's keyboard focus where it was. The guest
        # still receives its activation messages, which the host sends without an OS focus event.
        os.environ.update(NO_FOCUS_HINTS)
    # Load the workspace adapter sources even when the app predates this patch.
    os.environ['FFXI_ADDONS_LUA'] = str(ref / 'host/addons/lua')
    os.chdir(ref)
    if not args.focus:
        keep_user_focus()
    auth, data, view = parse_ports(ap, args.server_ports)
    launch_fps = 60 // args.fps_divisor if args.reference_profile == 'baseline' else None
    log_launch(auth, launch_fps)
    record_pacing(os.environ['FFXI_CONTROL'], launch_fps)
    command = [str(exe), '--game', str(args.game), '--server', '127.0.0.1', '--authport', auth,
               '--dataport', data, '--viewport', view, '--user', credentials['user'],
               '--data-dir', str(runtime), '--reg-final', str(registry), '--user-dir', str(user_dir), *profile_flags]
    if args.pol_status:
        command += ['--pol-status', args.pol_status]
    if args.ffxiuser_dir is not None:
        command += ['--ffxiuser-dir', str(args.ffxiuser_dir)]
    if sys.platform == 'darwin':
        # A harness sandbox cannot be detected before launch without causing the abort itself.
        print('run-reference: this launch needs host WindowServer access. An abort in RegisterApplication '
              'means a restricted context; rerun with host permission.', file=sys.stderr)
    control_port = int(os.environ['FFXI_CONTROL'])
    if not control_port_free(control_port):
        print(f'run-reference: control port {control_port} is in use by another reference: '
              f'{port_holder(control_port)} is listening on it. Unset XI_CONTROL_PORT to take a free port.', file=sys.stderr)
        return 2
    # Wait until the server times out a stale session on the account, so the login does not meet FFXI-3201.
    prepare_login(int(auth), credentials['user'], character=args.character)
    # Queue behind other sessions' clients while this host lacks CPU or memory (exit 75 on timeout).
    admit('reference')

    def record_child(pid):
        record_client_process(control_port, pid)

    if args.focus:
        # The cue and the lease cover only the start, until the app window is in front.
        # The launcher stays as the parent, so the lease always ends.
        with LaunchHold(f'run-reference --focus {os.environ.get("BEADS_ACTOR", "")}'.strip()) as launch:
            def started(pid):
                record_child(pid)
                launch.opened(pid)

            if audio_mode == 'silent-working-sink':
                return supervise_silent_audio(command, manifest_path, on_start=started)
            with capture_stderr(), subprocess.Popen(command) as child:
                started(child.pid)
                try:
                    return child.wait()
                except BaseException:
                    child.kill()
                    raise
    if audio_mode == 'silent-working-sink':
        return supervise_silent_audio(command, manifest_path, on_start=record_child)
    with capture_stderr():
        # `execv` keeps this PID and its start time.
        record_child(os.getpid())
        os.execv(str(exe), command)


if __name__ == '__main__':
    raise SystemExit(main())
