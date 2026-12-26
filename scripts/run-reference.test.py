"""Offline checks for reference profile isolation; no game or account access."""
import os
import contextlib
import hashlib
import io
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import MagicMock, patch
import json

REFERENCE = runpy.run_path(str(Path(__file__).with_name('run-reference.py')))
# Launches under test stay out of the real flow logs.
REFERENCE['main'].__globals__['log_launch'] = lambda *a, **k: None
REFERENCE['main'].__globals__['record_pacing'] = lambda *a, **k: None
REFERENCE['main'].__globals__['record_client_process'] = lambda *a, **k: None
# No test leases a real control port; a free one is picked, since a real reference may hold 54300.
REFERENCE['main'].__globals__['choose_control_port'] = lambda environ, pid: (int(environ.get('XI_CONTROL_PORT') or next(
    port for port in range(54300, 54400) if REFERENCE['main'].__globals__['control_port_free'](port))), None)


class ReferenceProfileTests(unittest.TestCase):
    def launcher_fixture(self, root, reference='compiled-reference'):
        ref = root / reference
        game = root / 'game'
        game.mkdir(exist_ok=True)
        hashes = {}
        for name in ('FFXiMain.dll', 'FFXi.dll'):
            payload = f'synthetic {name}'.encode()
            (game / name).write_bytes(payload)
            hashes[name] = {'sha256': hashlib.sha256(payload).hexdigest()}
        resources = ref / 'build/Final Fantasy XI.app/Contents/Resources'
        resources.mkdir(parents=True)
        (resources / 'runtime.json').write_text(json.dumps({'build': 'fixture-build'}))
        (ref / 'meta').mkdir()
        (ref / 'meta/builds.json').write_text(json.dumps({'builds': {'fixture-build': hashes}}))
        exe = resources.parent / 'MacOS/Final Fantasy XI'
        exe.parent.mkdir()
        exe.write_bytes(REFERENCE['USER_DIR_MARKER'])
        (root / 'reference').mkdir(exist_ok=True)
        (root / 'reference/baseline.json').write_text(json.dumps({
            'game': 'game', 'reference_root': reference,
        }))
        credentials = root / 'private.json'
        credentials.write_text(json.dumps({'user': 'Test', 'password': 'synthetic-secret'}))
        credentials.chmod(0o600)
        return ref, game, credentials

    def test_default_launcher_forwards_baseline_without_exposing_password(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
                'FFXI_NULL_AUDIO': '1', 'FFXI_SOUND_LOG': '1', 'SDL_AUDIODRIVER': 'coreaudio'}, clear=True):
            root = Path(temp).resolve()
            ref, game, credentials = self.launcher_fixture(root)
            data = ref / 'build/milestone-evidence'
            main = REFERENCE['main']
            recorded = []
            with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None,
                                              'record_client_process': lambda port, pid: recorded.append((port, pid))}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials)]), \
                    patch('os.chdir') as change_directory, patch('os.execv') as execute:
                main()
            self.assertEqual(recorded, [(int(os.environ['FFXI_CONTROL']), os.getpid())])
            arguments = execute.call_args.args[1]
            pairs = dict(zip(arguments[1::2], arguments[2::2]))
            runtime = Path(pairs['--data-dir'])
            self.assertEqual(runtime.parent.parent, data / 'launches')
            self.assertEqual(pairs['--lod'], 'game')
            self.assertEqual(pairs['--game'], str(game))
            self.assertEqual(pairs['--reg-final'], str(runtime.parent / 'windowed.reg'))
            self.assertTrue(Path(pairs['--reg-final']).is_file())
            self.assertEqual(os.environ['FFXI_CACHE_DIR'], str(data / 'cache'))
            self.assertEqual(os.environ['FFXI_ADDONS_LUA'], str(ref / 'host/addons/lua'))
            change_directory.assert_called_once_with(ref)
            self.assertEqual(os.environ['FFXI_FX'], '0')
            self.assertEqual(os.environ['FFXI_AUDIO'], '0')
            self.assertEqual(os.environ['FFXI_NULL_AUDIO'], '0')
            self.assertEqual(os.environ['SDL_AUDIODRIVER'], 'dummy')
            self.assertNotIn('synthetic-secret', arguments)
            self.assertEqual(os.environ['FFXI_PASSWORD'], 'synthetic-secret')
            self.assertEqual(os.environ['SDL_WINDOW_ACTIVATE_WHEN_SHOWN'], '0')
            self.assertEqual(os.environ['SDL_WINDOW_ACTIVATE_WHEN_RAISED'], '0')
            self.assertEqual(os.environ['SDL_MAC_BACKGROUND_APP'], '1')
            manifest = json.loads((runtime / 'reference-profile.json').read_text())
            self.assertEqual(manifest['audio']['mode'], 'no-device')
            self.assertEqual(manifest['audio']['environment']['SDL_AUDIODRIVER'], 'dummy')
            self.assertEqual(manifest['audio']['environment']['FFXI_SOUND_LOG'], '1')
            self.assertFalse(manifest['audio']['live_verified'])

    def test_sound_clears_inherited_silent_audio_controls(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
                'FFXI_NULL_AUDIO': '1', 'SDL_AUDIODRIVER': 'dummy'}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--sound']), \
                    patch('os.chdir'), patch('os.execv') as execute:
                REFERENCE['main']()
            self.assertEqual(os.environ['FFXI_AUDIO'], '1')
            self.assertEqual(os.environ['FFXI_NULL_AUDIO'], '0')
            self.assertNotIn('SDL_AUDIODRIVER', os.environ)
            arguments = execute.call_args.args[1]
            runtime = Path(arguments[arguments.index('--data-dir') + 1])
            manifest_path = runtime / 'reference-profile.json'
            manifest = json.loads(manifest_path.read_text())
            self.assertEqual(manifest['audio']['mode'], 'normal-device')
            self.assertEqual(manifest['audio']['environment']['SDL_AUDIODRIVER'], 'platform-default')

    def test_silent_audio_requires_the_compiled_null_sink_marker(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--silent-audio']), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit) as rejected:
                    REFERENCE['main']()
            self.assertEqual(rejected.exception.code, 2)
            self.assertIn('requires a reference app built with the FFXI_NULL_AUDIO null sink', errors.getvalue())
            execute.assert_not_called()
            self.assertFalse((ref / 'build/milestone-evidence').exists())

    def test_pol_status_requires_the_server_redirect_marker(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--pol-status', 'stdio']), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit) as rejected:
                    REFERENCE['main']()
            self.assertEqual(rejected.exception.code, 2)
            self.assertIn('lobby connects to ffxi00.pol.com', errors.getvalue())
            execute.assert_not_called()
            self.assertFalse((ref / 'build/milestone-evidence').exists())

    def test_pol_status_forwards_stdio_to_a_marked_host(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            exe.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'prefix ' + REFERENCE['POL_STATUS_SERVER_MARKER'] + b' suffix')
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--pol-status', 'stdio']), \
                    patch('os.chdir'), patch('os.execv') as execute:
                REFERENCE['main']()
            arguments = execute.call_args.args[1]
            self.assertEqual(arguments[-2:], ['--pol-status', 'stdio'])
            self.assertEqual(arguments[arguments.index('--server') + 1], '127.0.0.1')

    def run_launcher(self, root, credentials, *extra):
        with patch.dict(REFERENCE['main'].__globals__, {
                'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), *extra]), \
                patch('os.chdir'), patch('os.execv') as execute:
            REFERENCE['main']()
        arguments = execute.call_args.args[1]
        runtime = Path(arguments[arguments.index('--data-dir') + 1])
        return json.loads((runtime / 'reference-profile.json').read_text())

    def test_virtual_gamepad_requires_the_compiled_marker(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--virtual-gamepad']), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit) as rejected:
                    REFERENCE['main']()
            self.assertEqual(rejected.exception.code, 2)
            self.assertIn('FFXI_VPAD virtual gamepad patch', errors.getvalue())
            execute.assert_not_called()
            self.assertFalse((ref / 'build/milestone-evidence').exists())

    def test_rumble_log_requires_virtual_gamepad(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            with patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--rumble-log', 'r.log']), \
                    patch.dict(REFERENCE['main'].__globals__, {'ROOT': root}), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit):
                    REFERENCE['main']()
            self.assertIn('--rumble-log requires --virtual-gamepad', errors.getvalue())
            execute.assert_not_called()

    def test_virtual_gamepad_forwards_and_records_its_environment(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            exe.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'prefix ' + REFERENCE['VIRTUAL_GAMEPAD_MARKER'] + b' suffix')
            rumble = root / 'rumble.log'
            manifest = self.run_launcher(root, credentials, '--virtual-gamepad', '--rumble-log', str(rumble))
            self.assertEqual(os.environ['FFXI_VPAD'], '1')
            self.assertEqual(os.environ['SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS'], '1')
            self.assertEqual(os.environ['FFXI_RUMBLELOG'], str(rumble))
            recorded = manifest['virtual_gamepad']
            self.assertEqual(recorded['marker'], 'XI virtual gamepad')
            self.assertEqual(recorded['environment']['FFXI_RUMBLELOG'], str(rumble))
            self.assertFalse(recorded['live_verified'])

    def test_padmode_xinput_replaces_only_field_six(self):
        seed = {'padsin000': 'x', 'padmode000': '1,1,0,0,0,1'}
        off = REFERENCE['with_xinput'](seed, '0')
        self.assertEqual(off['padmode000'], '1,1,0,0,0,0')
        self.assertEqual(off['padsin000'], 'x')
        self.assertEqual(seed['padmode000'], '1,1,0,0,0,1')
        self.assertEqual(REFERENCE['with_force_feedback'](seed, '0')['padmode000'], '1,0,0,0,0,1')

    def test_padmode_xinput_requires_the_controller_seed(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            with patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--padmode-xinput', '0']), \
                    patch.dict(REFERENCE['main'].__globals__, {'ROOT': root}), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit):
                    REFERENCE['main']()
            self.assertIn('--padmode-xinput requires --controller-trial-seed', errors.getvalue())
            execute.assert_not_called()

    def test_default_launch_ignores_inherited_virtual_gamepad_controls(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
                'FFXI_VPAD': '1', 'FFXI_RUMBLELOG': '/tmp/x', 'SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS': '1'}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            manifest = self.run_launcher(root, credentials)
            for name in ('FFXI_VPAD', 'FFXI_RUMBLELOG', 'SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS'):
                self.assertNotIn(name, os.environ)
            self.assertNotIn('virtual_gamepad', manifest)

    def launch_with_ffxiuser_dir(self, root, credentials, folder):
        with patch.dict(REFERENCE['main'].__globals__, {
                'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--ffxiuser-dir', str(folder)]), \
                patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.chdir'), patch('os.execv') as execute:
            try:
                REFERENCE['main']()
            except SystemExit as rejected:
                return rejected, errors.getvalue(), execute
        return None, errors.getvalue(), execute

    def test_ffxiuser_dir_requires_the_compiled_marker(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            folder = root / 'ffxiuser'
            folder.mkdir()
            rejected, errors, execute = self.launch_with_ffxiuser_dir(root, credentials, folder)
            self.assertEqual(rejected.code, 2)
            self.assertIn('ffxiuser-dir patch', errors)
            execute.assert_not_called()
            self.assertFalse((ref / 'build/milestone-evidence').exists())

    def test_ffxiuser_dir_rejects_a_missing_folder(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            exe.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'prefix ' + REFERENCE['FFXIUSER_DIR_MARKER'] + b'%s suffix')
            rejected, errors, execute = self.launch_with_ffxiuser_dir(root, credentials, root / 'absent')
            self.assertEqual(rejected.code, 2)
            self.assertIn('--ffxiuser-dir is not a folder', errors)
            execute.assert_not_called()

    def test_ffxiuser_dir_forwards_the_mount_and_records_its_files(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            exe.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'prefix ' + REFERENCE['FFXIUSER_DIR_MARKER'] + b'%s suffix')
            folder = root / 'ffxiuser'
            folder.mkdir()
            (folder / 'prohibited.txt').write_bytes(b'kuluutest')
            rejected, _, execute = self.launch_with_ffxiuser_dir(root, credentials, folder)
            self.assertIsNone(rejected)
            arguments = execute.call_args.args[1]
            self.assertEqual(arguments[arguments.index('--ffxiuser-dir') + 1], str(folder))
            runtime = Path(arguments[arguments.index('--data-dir') + 1])
            recorded = json.loads((runtime / 'reference-profile.json').read_text())['ffxiuser_dir']
            self.assertEqual(recorded['path'], str(folder))
            self.assertEqual(recorded['files_sha256'], {'prohibited.txt': hashlib.sha256(b'kuluutest').hexdigest()})
            self.assertFalse(recorded['live_verified'])

    def test_default_launch_mounts_no_ffxiuser_dir(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            manifest = self.run_launcher(root, credentials)
            self.assertNotIn('ffxiuser_dir', manifest)

    def test_silent_audio_records_and_forwards_the_working_sink(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
                'FFXI_NULL_AUDIO': '0', 'FFXI_SOUND_LOG': '1', 'SDL_AUDIODRIVER': 'coreaudio'}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            executable = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            executable.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'compiled null audio sink: null audio sink (FFXI_NULL_AUDIO=1)')
            launch = {}

            def supervise(command, manifest_path, on_start):
                launch.update(command=command, manifest_path=manifest_path)
                on_start(4242)
                return 0

            recorded = []

            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None,
                    'supervise_silent_audio': supervise,
                    'record_client_process': lambda port, pid: recorded.append(pid)}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--silent-audio']), \
                    patch('os.chdir'):
                self.assertEqual(REFERENCE['main'](), 0)
            self.assertEqual(recorded, [4242])
            self.assertEqual(os.environ['FFXI_AUDIO'], '0')
            self.assertEqual(os.environ['FFXI_NULL_AUDIO'], '1')
            self.assertEqual(os.environ['SDL_AUDIODRIVER'], 'dummy')
            arguments = launch['command']
            self.assertEqual(arguments[0], str(executable))
            runtime = Path(arguments[arguments.index('--data-dir') + 1])
            manifest_path = runtime / 'reference-profile.json'
            self.assertEqual(launch['manifest_path'], manifest_path)
            manifest = json.loads(manifest_path.read_text())
            self.assertEqual(manifest['audio']['mode'], 'silent-working-sink')
            self.assertEqual(manifest['audio']['environment']['FFXI_NULL_AUDIO'], '1')
            self.assertEqual(manifest['audio']['environment']['FFXI_SOUND_LOG'], '1')
            self.assertEqual(manifest['audio']['executable_sha256'], hashlib.sha256(executable.read_bytes()).hexdigest())

    def test_silent_audio_supervisor_confirms_sink_and_updates_manifest(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            executable = root / 'sink-probe'
            executable.write_text(
                '#!/usr/bin/env python3\n'
                'import sys\n'
                'sys.stderr.write("null audio sink (FFXI_NULL_AUDIO=1): 48000 Hz, no output device\\n")\n'
                'sys.stderr.flush()\n'
            )
            executable.chmod(0o700)
            manifest = root / 'reference-profile.json'
            manifest.write_text(json.dumps({'audio': {'mode': 'silent-working-sink', 'live_verified': False}}))
            spawned = []
            status = REFERENCE['supervise_silent_audio']([str(executable)], manifest, startup_seconds=1,
                                                         on_start=spawned.append)
            self.assertEqual(status, 0)
            self.assertEqual(len(spawned), 1)
            self.assertNotEqual(spawned[0], os.getpid())
            saved = json.loads(manifest.read_text())
            self.assertTrue(saved['audio']['live_verified'])
            self.assertEqual(saved['audio']['sink_ready_marker'], 'null audio sink (FFXI_NULL_AUDIO=1)')

    def test_silent_audio_supervisor_fails_on_device_fallback_or_missing_sink(self):
        probes = (
            ('fallback', 'import sys\nsys.stderr.write("dsound: SDL audio: Audio target dummy not available\\n")\nsys.stderr.flush()\n'),
            ('missing', 'import time\ntime.sleep(2)\n'),
        )
        for name, body in probes:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                executable = root / 'sink-probe'
                executable.write_text('#!/usr/bin/env python3\n' + body)
                executable.chmod(0o700)
                manifest = root / 'reference-profile.json'
                manifest.write_text(json.dumps({'audio': {'mode': 'silent-working-sink', 'live_verified': False}}))
                status = REFERENCE['supervise_silent_audio']([str(executable)], manifest, startup_seconds=.1)
                self.assertEqual(status, 1)
                saved = json.loads(manifest.read_text())
                self.assertFalse(saved['audio']['live_verified'])

    def test_focus_option_leaves_window_activation_to_the_host(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            main = REFERENCE['main']
            recorded = []
            launcher_subprocess = MagicMock()
            child = launcher_subprocess.Popen.return_value.__enter__.return_value
            child.pid, child.wait.return_value = 4242, 0
            with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None,
                                              'LaunchHold': lambda note: contextlib.nullcontext(MagicMock()), 'subprocess': launcher_subprocess,
                                              'record_client_process': lambda port, pid: recorded.append(pid)}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--focus']), \
                    patch('os.chdir'), patch('os.execv') as execed:
                self.assertEqual(main(), 0)
            launcher_subprocess.Popen.assert_called_once()
            self.assertEqual(recorded, [4242])
            execed.assert_not_called()
            self.assertFalse([key for key in os.environ if key.startswith('SDL_WINDOW_ACTIVATE') or key == 'SDL_MAC_BACKGROUND_APP'])

    def test_virtual_gamepad_accepts_the_fork_adapter_marker(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            exe = ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'
            exe.write_bytes(REFERENCE['USER_DIR_MARKER'] + b'prefix XI control virtual gamepad suffix')
            manifest = self.run_launcher(root, credentials, '--virtual-gamepad')
            self.assertEqual(os.environ['SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS'], '1')
            self.assertEqual(manifest['virtual_gamepad']['marker'], 'XI control virtual gamepad')

    def candidate_fixture(self, root):
        """A root in the upstream layout: build metadata under recomp/meta."""
        ref, game, credentials = self.launcher_fixture(root)
        (ref / 'recomp').mkdir()
        (ref / 'meta').rename(ref / 'recomp/meta')
        for mod in ('timers', 'itemrows'):
            (ref / 'mods' / mod).mkdir(parents=True)
            (ref / 'mods' / mod / 'mod.json').write_text('{}')
        return ref, game, credentials

    def test_candidate_root_reads_upstream_metadata_and_adds_classic_settings(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.candidate_fixture(root)
            manifest = self.run_launcher(root, credentials, '--reference-root', str(ref))
            self.assertEqual(manifest['settings_profile'], 'candidate-classic')
            self.assertEqual(os.environ['FFXI_FX_FIX_PS2'], '0')
            self.assertEqual(os.environ['FFXI_FX_AA'], '0')
            self.assertEqual(os.environ['FFXI_FX_SCENE_SHADOW_SIZE'], '2048')
            fx = (Path(manifest['runtime']) / 'fx.txt').read_text()
            self.assertIn('scene_lamp_shadows=4\n', fx)
            self.assertIn('fog_volume=0\n', fx)
            mods = (Path(manifest['runtime']) / 'mods.cfg').read_text()
            self.assertEqual(mods, '[mods]\nitemrows=off\ntimers=off\n')

    def test_pinned_root_keeps_its_settings_without_the_candidate_keys(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            manifest = self.run_launcher(root, credentials)
            self.assertNotIn('settings_profile', manifest)
            self.assertNotIn('FFXI_FX_FIX_PS2', os.environ)
            fx = (Path(manifest['runtime']) / 'fx.txt').read_text()
            self.assertEqual(fx, ''.join(f'{k}={v}\n' for k, v in REFERENCE['BASELINE_FX'].items()))
            self.assertFalse((Path(manifest['runtime']) / 'mods.cfg').exists())

    def test_candidate_root_names_the_missing_pol_status_patch(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.candidate_fixture(root)
            with patch.dict(REFERENCE['main'].__globals__, {
                    'ROOT': root, 'capture_stderr': contextlib.nullcontext,
                    'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                    patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--reference-root', str(ref),
                                       '--pol-status', 'stdio']), \
                    patch('sys.stderr', new_callable=io.StringIO) as errors, patch('os.execv') as execute:
                with self.assertRaises(SystemExit) as rejected:
                    REFERENCE['main']()
            self.assertEqual(rejected.exception.code, 2)
            self.assertIn('not available on this candidate root', errors.getvalue())
            execute.assert_not_called()

    def test_reference_override_owns_runtime_files(self):
        for explicit in (False, True):
            with self.subTest(explicit=explicit), tempfile.TemporaryDirectory() as temp, \
                    patch.dict(os.environ, {}, clear=True):
                root = Path(temp).resolve()
                default, game, credentials = self.launcher_fixture(root)
                override, _, _ = self.launcher_fixture(root, 'instrumented-reference')
                (root / 'reference/baseline.json').write_text(json.dumps({
                    'game': 'game', 'reference_root': 'compiled-reference',
                }))
                os.environ['XI_REFERENCE_ROOT'] = str(default if explicit else override)
                argv = ['run-reference.py', '--credentials', str(credentials), '--game', str(game)]
                if explicit:
                    argv += ['--reference-root', str(override)]
                main = REFERENCE['main']
                with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), patch('sys.argv', argv), \
                        patch('os.chdir'), patch('os.execv') as execute:
                    main()
                data = override / 'build/milestone-evidence'
                self.assertEqual(execute.call_args.args[0],
                                 str(override / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI'))
                arguments = execute.call_args.args[1]
                runtime = Path(arguments[arguments.index('--data-dir') + 1])
                self.assertEqual(runtime.parent.parent, data / 'launches')
                self.assertTrue((runtime / 'reference-profile.json').is_file())
                self.assertTrue((runtime.parent / 'windowed.reg').is_file())
                self.assertEqual(os.environ['FFXI_CACHE_DIR'], str(data / 'cache'))
                self.assertFalse((default / 'build/milestone-evidence').exists())

    def test_mismatched_dll_rejected_before_credentials_or_runtime_changes(self):
        for name in ('FFXiMain.dll', 'FFXi.dll'):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temp, \
                    patch.dict(os.environ, {}, clear=True):
                root = Path(temp).resolve()
                ref, game, credentials = self.launcher_fixture(root)
                (game / name).write_bytes(b'wrong build')
                credentials.unlink()
                main = REFERENCE['main']
                with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None}), \
                        patch('sys.argv', ['run-reference.py', '--credentials', str(credentials)]), \
                        patch('sys.stderr', new_callable=io.StringIO) as errors, \
                        patch('os.execv') as execute:
                    with self.assertRaises(SystemExit) as rejected:
                        main()
                self.assertEqual(rejected.exception.code, 2)
                self.assertIn(f'{name} does not match reference build fixture-build', errors.getvalue())
                execute.assert_not_called()
                self.assertNotIn('FFXI_PASSWORD', os.environ)
                self.assertFalse((ref / 'build/milestone-evidence').exists())

    def test_baseline_ignores_inherited_effects_and_saved_enhancements(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'FFXI_FX': '1', 'FFXI_FX_RT': '1', 'FFXI_FX_FILE': '/unrelated/fx.txt',
            'FFXI_FX_SCENE': '2', 'FFXI_BUNDLED_TEXTURES': '1', 'FFXI_PROBE': 'gpu',
        }, clear=True):
            data = Path(temp)
            old = data / 'local-runtime'
            old.mkdir()
            (old / 'modern.cfg').write_text('fps_divisor=0\nfps_limit=120\n')
            runtime, flags = REFERENCE['prepare_profile'](data, 'baseline')
            self.assertNotEqual(runtime, old)
            self.assertEqual((old / 'modern.cfg').read_text(), 'fps_divisor=0\nfps_limit=120\n')
            for key in ['FFXI_FX', 'FFXI_FX_RT', 'FFXI_FX_SCENE', 'FFXI_FX_FILTER',
                        'FFXI_FX_POST_BLOOM', 'FFXI_FX_SCENE_HDR', 'FFXI_FX_WATER_LIFT']:
                self.assertEqual(os.environ[key], '0')
            self.assertEqual(os.environ['FFXI_BUNDLED_TEXTURES'], '0')
            self.assertNotIn('FFXI_PROBE', os.environ)
            self.assertEqual(Path(os.environ['FFXI_FX_FILE']), runtime / 'fx.txt')
            self.assertIn('fps_divisor=2', (runtime / 'modern.cfg').read_text())
            self.assertEqual((runtime / 'addons.cfg').read_text(), '')
            pairs = dict(zip(flags[::2], flags[1::2]))
            self.assertEqual(pairs['--nameplates'], 'off')
            self.assertEqual(pairs['--lod'], 'game')
            self.assertEqual(pairs['--draw-distance'], '1x1')
            self.assertEqual(pairs['--fps-divisor'], '2')
            self.assertEqual(list(Path(pairs['--textures']).iterdir()), [])
            self.assertEqual(pairs['--textures'], pairs['--dats'])

    def test_baseline_names_every_modern_cfg_key_of_the_pinned_host(self):
        import re
        root = Path(__file__).resolve().parents[1]
        source = root / 'reference/xi-on-anything/host/modern.c'
        if not source.is_file():
            self.skipTest('reference submodule is not checked out')
        read = set(re.findall(r'cfg_value\(path, "([a-z_]+)"', source.read_text()))
        covered = set(REFERENCE['BASELINE_MODERN_KEYS']) | set(REFERENCE['BASELINE_MODERN_OMITTED'])
        self.assertTrue(read)
        self.assertEqual(read, covered)
        self.assertFalse(set(REFERENCE['BASELINE_MODERN_KEYS']) & set(REFERENCE['BASELINE_MODERN_OMITTED']))

    def test_enhanced_profile_preserves_explicit_port_configuration(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'FFXI_FX': '1'}, clear=True):
            data = Path(temp)
            runtime, flags = REFERENCE['prepare_profile'](data, 'enhanced')
            self.assertNotEqual(runtime, data / 'local-runtime')
            self.assertEqual(flags, [])
            self.assertEqual(os.environ['FFXI_FX'], '1')
            self.assertEqual((runtime / 'fx.txt').read_bytes(), b'')

    def test_baseline_preserves_and_ignores_historical_override_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            data = Path(temp)
            target = data / 'baseline-runtime/empty-overrides'
            target.mkdir(parents=True)
            (target / 'replacement.dds').write_text('test')
            runtime, flags = REFERENCE['prepare_profile'](data, 'baseline')
            self.assertEqual((target / 'replacement.dds').read_text(), 'test')
            self.assertEqual(list((runtime / 'empty-overrides').iterdir()), [])
            self.assertNotIn(str(target), flags)

    def launch_arguments(self, root, credentials, *extra):
        with patch.dict(REFERENCE['main'].__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None, 'control_port_free': lambda port: True}), \
                patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), *extra]), \
                patch('os.chdir'), patch('os.execv') as execute:
            REFERENCE['main']()
        arguments = execute.call_args.args[1]
        return dict(zip(arguments[1::2], arguments[2::2]))

    def test_each_launch_gets_its_own_empty_user_folder(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, game, credentials = self.launcher_fixture(root)
            (game / 'USER').mkdir()
            (game / 'USER/tig.dat').write_bytes(b'saved by another session')
            first = self.launch_arguments(root, credentials)
            second = self.launch_arguments(root, credentials)
            folder = Path(first['--user-dir'])
            self.assertEqual(folder, Path(first['--data-dir']) / 'user-settings')
            self.assertNotEqual(first['--user-dir'], second['--user-dir'])
            self.assertEqual(list(folder.iterdir()), [])
            self.assertEqual((game / 'USER/tig.dat').read_bytes(), b'saved by another session')
            manifest = json.loads((Path(first['--data-dir']) / 'reference-profile.json').read_text())
            self.assertFalse(manifest['user_dir']['persistent'])

    def test_named_user_folder_keeps_its_settings_across_launches(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, _, credentials = self.launcher_fixture(root)
            named = root / 'build/actor/user'
            first = self.launch_arguments(root, credentials, '--user-dir', str(named))
            (named / 'tig.dat').write_bytes(b'saved by the game')
            second = self.launch_arguments(root, credentials, '--user-dir', str(named))
            self.assertEqual([first['--user-dir'], second['--user-dir']], [str(named)] * 2)
            self.assertEqual((named / 'tig.dat').read_bytes(), b'saved by the game')

    def test_tig_dat_seeds_the_user_folder_without_touching_the_source(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            _, game, credentials = self.launcher_fixture(root)
            (game / 'USER').mkdir()
            source = game / 'USER/saved-tig.dat'
            source.write_bytes(b'kept setting')
            arguments = self.launch_arguments(root, credentials, '--tig-dat', str(source))
            copy = Path(arguments['--user-dir']) / 'tig.dat'
            self.assertEqual(copy.read_bytes(), b'kept setting')
            copy.write_bytes(b'changed by the game')
            self.assertEqual(source.read_bytes(), b'kept setting')
            manifest = json.loads((Path(arguments['--data-dir']) / 'reference-profile.json').read_text())
            self.assertEqual(manifest['user_dir']['tig_dat']['sha256'],
                             hashlib.sha256(b'kept setting').hexdigest())

    def test_user_folder_may_not_overlap_the_game_install(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            game = root / 'game'
            (game / 'USER').mkdir(parents=True)
            (root / 'alias').symlink_to(game / 'USER')
            for named in (game / 'USER', game / 'other', root, root / 'alias', root / 'GAME/USER'):
                with self.subTest(named=named), self.assertRaisesRegex(ValueError, 'overlap'):
                    REFERENCE['prepare_user_dir'](root / 'runtime', game, named)
            self.assertFalse((game / 'other').exists())
            with self.assertRaisesRegex(ValueError, 'not a file'):
                REFERENCE['prepare_user_dir'](root / 'runtime', game, None, root / 'absent.dat')

    def test_reference_without_the_user_dir_option_is_refused(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = self.launcher_fixture(root)
            (ref / 'build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI').write_bytes(b'old host')
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors), self.assertRaises(SystemExit):
                self.launch_arguments(root, credentials)
            self.assertIn('--user-dir', errors.getvalue())

    def test_pacing_default_is_15_fps_and_follows_the_environment(self):
        self.assertEqual(REFERENCE['pacing_default']({}), 4)
        self.assertEqual(REFERENCE['pacing_default']({'FFXI_VERIFICATION_FPS_DIVISOR': '1'}), 1)
        with self.assertRaises(ValueError):
            REFERENCE['pacing_default']({'FFXI_VERIFICATION_FPS_DIVISOR': '5'})

    def test_baseline_pacing_divisor_reaches_settings_flags_and_manifest(self):
        with tempfile.TemporaryDirectory() as temp:
            runtime, flags = REFERENCE['prepare_profile'](Path(temp), 'baseline', fps_divisor=4)
            self.assertIn('fps_divisor=4\n', (runtime / 'modern.cfg').read_text())
            self.assertEqual(flags[flags.index('--fps-divisor') + 1], '4')
            manifest = json.loads((runtime / 'reference-profile.json').read_text())
            self.assertEqual(manifest['pacing'], {'fps_divisor': 4, 'fps': 15, 'baseline': False})
            runtime, flags = REFERENCE['prepare_profile'](Path(temp), 'baseline')
            self.assertEqual(flags[flags.index('--fps-divisor') + 1], '2')
            self.assertTrue(json.loads((runtime / 'reference-profile.json').read_text())['pacing']['baseline'])

    def test_manifest_contains_only_selected_profile_data(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'FFXI_PASSWORD': 'synthetic-secret', 'UNRELATED_TOKEN': 'synthetic-token',
        }, clear=True):
            runtime, _ = REFERENCE['prepare_profile'](Path(temp), 'baseline')
            raw = (runtime / 'reference-profile.json').read_text()
            self.assertNotIn('synthetic-secret', raw)
            self.assertNotIn('synthetic-token', raw)
            manifest = json.loads(raw)
            self.assertEqual(manifest['profile'], 'baseline')
            self.assertFalse(manifest['live_verified'])


if __name__ == '__main__':
    unittest.main()
