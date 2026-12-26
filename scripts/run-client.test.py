"""Offline launcher isolation checks; no game or account access."""
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

LAUNCHER = runpy.run_path(str(Path(__file__).with_name('run-client.py')))


# Keep launches under test away from the Beads link and the flow logs of the real checkout.
QUIET = {'link_beads': lambda root: None, 'log_launch': lambda *a, **k: None, 'record_pacing': lambda *a, **k: None, 'record_client_process': lambda *a, **k: None, 'resolve': lambda rel, root: Path(root) / rel}


class ClientProfileTests(unittest.TestCase):
    def test_ui_profile_isolates_files_and_keeps_explicit_viewport(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            player = root / 'player/Library/Application Support/kuluu/graphics.json'
            player.parent.mkdir(parents=True)
            original = b'{"preset":"Custom","fps_cap":120}\n'
            player.write_bytes(original)
            env = {'HOME': str(root / 'player'), 'FFXI_WINDOW_SIZE': '960x540'}
            with patch.dict(prepare.__globals__, {'ROOT': root}):
                first = prepare(env, 'minimal-ui')
                second = prepare(dict(env), 'minimal-ui')
            self.assertNotEqual(first, second)
            self.assertEqual(first.parent, root / 'build/verification-runtime')
            manifest = json.loads((first / 'verification-profile.json').read_text())
            settings = json.loads(Path(manifest['graphics']).read_text())
            self.assertTrue(Path(manifest['graphics']).is_relative_to(first))
            self.assertEqual(env['HOME'], str(first))
            self.assertEqual(env['FFXI_WINDOW_SIZE'], '960x540')
            self.assertEqual(settings['fps_cap'], 30)
            self.assertEqual(settings['dynamic_lights'], 'Vanilla')
            self.assertFalse(settings['zone_shadow_cast'])
            self.assertEqual(player.read_bytes(), original)

    def test_ui_profile_preserves_the_archived_runtime(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            artifacts = root / 'artifacts'
            artifacts.mkdir()
            archive = artifacts / 'verification-runtime.tar.zst'
            archive.write_bytes(b'archived profiles')
            previous = artifacts / 'verification-runtime'
            previous.symlink_to(archive.name)
            with patch.dict(prepare.__globals__, {'ROOT': root}):
                runtime = prepare({}, 'minimal-ui')
            self.assertEqual(runtime.parent, root / 'build/verification-runtime')
            self.assertTrue((runtime / 'verification-profile.json').is_file())
            self.assertEqual(previous.readlink(), Path(archive.name))
            self.assertEqual(archive.read_bytes(), b'archived profiles')

    def test_ui_profile_writes_the_requested_ui_scale(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            env = {'HOME': str(root / 'player')}
            with patch.dict(prepare.__globals__, {'ROOT': root}):
                runtime = prepare(env, 'minimal-ui', 1.5)
            manifest = json.loads((runtime / 'verification-profile.json').read_text())
            self.assertEqual(json.loads(Path(manifest['graphics']).read_text())['ui_scale'], 1.5)

    def test_ui_profile_writes_the_requested_fps_cap(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            env = {'HOME': str(root / 'player')}
            with patch.dict(prepare.__globals__, {'ROOT': root}):
                runtime = prepare(env, 'minimal-ui', 1.0, 15)
            manifest = json.loads((runtime / 'verification-profile.json').read_text())
            self.assertEqual(json.loads(Path(manifest['graphics']).read_text())['fps_cap'], 15)

    def test_ui_profile_seeds_standard_keybinds_unless_opted_out(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            with patch.dict(prepare.__globals__, {'ROOT': Path(temp)}):
                env = {}
                runtime = prepare(env, 'minimal-ui')
                found = list(runtime.rglob('keybinds.json'))
                self.assertEqual(len(found), 1)
                self.assertEqual(json.loads(found[0].read_text()), {'preset': 'Standard'})
                self.assertEqual(found[0].parent, next(runtime.rglob('graphics.json')).parent)
                runtime = prepare({}, 'minimal-ui', keyboard='Compact 1')
                self.assertEqual(json.loads(next(runtime.rglob('keybinds.json')).read_text()), {'preset': 'Compact 1'})
                runtime = prepare({}, 'minimal-ui', keyboard=None)
                self.assertEqual(list(runtime.rglob('keybinds.json')), [])

    def test_chat_keep_visible_seeds_window_one_for_the_character(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            with patch.dict(prepare.__globals__, {'ROOT': Path(temp)}):
                plain = prepare({}, 'minimal-ui')
                self.assertEqual(list(plain.rglob('client-config.json')), [])
                runtime = prepare({}, 'minimal-ui', chat_char_id=18)
            saved = json.loads(next(runtime.rglob('client-config.json')).read_text())
            self.assertEqual(saved, {'version': 1, 'chars': {'18': {'log1_reactive': 0, 'log1_min_lines': 4}}})

    def test_character_id_reads_the_trial_registry(self):
        lookup = LAUNCHER['character_id']
        self.assertEqual(lookup('surveyfivn'), 18)
        self.assertIsNone(lookup('No Such Name'))

    def test_saved_profile_keeps_a_home_that_is_not_the_account_home(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            env = {'HOME': '/existing/home', 'XDG_CONFIG_HOME': '/existing/config'}
            before = dict(env)
            with patch.dict(prepare.__globals__, {'ROOT': root}):
                self.assertIsNone(prepare(env, 'saved'))
            self.assertEqual(env, before)
            self.assertEqual(list(root.iterdir()), [])

    @unittest.skipIf(os.name == 'nt', 'the settings path under test is the POSIX one')
    def test_saved_profile_reads_the_player_settings_from_a_private_copy(self):
        prepare = LAUNCHER['prepare_graphics_profile']
        settings_dir = LAUNCHER['settings_dir']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            home = root / 'player'
            env = {'HOME': str(home)}
            player = settings_dir(env)
            (player / 'installs').mkdir(parents=True)
            (player / 'installs/game.dat').write_bytes(b'x')
            original = b'{"preset":"High"}\n'
            (player / 'graphics.json').write_bytes(original)
            (player / 'launcher.json').write_bytes(b'{"accounts":[]}\n')
            with patch.dict(prepare.__globals__, {'ROOT': root, 'account_home': lambda: home}):
                runtime = prepare(env, 'saved')
            self.assertEqual(env['HOME'], str(runtime))
            self.assertTrue(str(runtime).startswith(str(root / 'build/verification-runtime')))
            copy = settings_dir(env)
            self.assertEqual((copy / 'graphics.json').read_bytes(), original)
            self.assertFalse((copy / 'launcher.json').exists())
            self.assertFalse((copy / 'installs').exists())
            (copy / 'graphics.json').write_bytes(b'{}')
            self.assertEqual((player / 'graphics.json').read_bytes(), original)

    def test_default_game_is_the_reference_baseline_game(self):
        baseline = json.loads((LAUNCHER['ROOT'] / 'reference/baseline.json').read_text())
        self.assertEqual(LAUNCHER['default_game'](), LAUNCHER['resolve'](baseline['game'], LAUNCHER['ROOT']))

    def test_each_launch_writes_its_own_user_folder(self):
        prepare = LAUNCHER['prepare_game_view']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            game = root / 'installs/30261102_0'
            (game / 'USER/a').mkdir(parents=True)
            (game / 'USER/a/mcr.dat').write_bytes(b'shared')
            (game / 'ROM').mkdir()
            (game / 'VTABLE.DAT').write_bytes(b'table')
            (root / 'installs/PlayOnlineViewer').mkdir()
            view, user = prepare(root / 'one', game)
            other, other_user = prepare(root / 'two', game)
            self.assertNotEqual(user, other_user)
            self.assertEqual((view / 'USER/a/mcr.dat').read_bytes(), b'shared')
            (view / 'USER/a/mcr.dat').write_bytes(b'mine')
            (view / 'USER/a/es0.dat').write_bytes(b'set')
            self.assertEqual((game / 'USER/a/mcr.dat').read_bytes(), b'shared')
            self.assertEqual((other / 'USER/a/mcr.dat').read_bytes(), b'shared')
            self.assertFalse((game / 'USER/a/es0.dat').exists())
            self.assertTrue((view / 'ROM').samefile(game / 'ROM'))
            self.assertTrue((view / 'VTABLE.DAT').samefile(game / 'VTABLE.DAT'))
            self.assertTrue((view / '.kuluu-lock').samefile(game / '.kuluu-lock'))
            self.assertTrue((view.parent / 'PlayOnlineViewer').samefile(root / 'installs/PlayOnlineViewer'))

    def test_a_named_user_folder_keeps_its_contents(self):
        prepare = LAUNCHER['prepare_game_view']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            game = root / 'game'
            (game / 'USER/a').mkdir(parents=True)
            (game / 'USER/a/mcr.sys').write_bytes(b'install')
            kept = root / 'kept'
            view, user = prepare(root / 'one', game, kept)
            self.assertEqual(user, kept.resolve())
            (view / 'USER/a/mcr.sys').write_bytes(b'changed')
            again, _ = prepare(root / 'two', game, kept)
            self.assertEqual((again / 'USER/a/mcr.sys').read_bytes(), b'changed')
            empty = root / 'empty'
            empty.mkdir()
            blank, _ = prepare(root / 'three', game, empty)
            self.assertEqual(list((blank / 'USER').iterdir()), [])
            for inside in (game, game / 'USER', root, game / 'user/a'):
                with self.assertRaises(ValueError):
                    prepare(root / 'four', game, inside)

    def test_default_launch_keeps_absolute_inputs_and_exec_identity(self):
        main = LAUNCHER['main']
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            game = root / 'game'
            game.mkdir()
            credentials = root / 'credentials.json'
            credentials.write_text('{"user":"test","password":"synthetic-secret"}')
            credentials.chmod(0o600)
            certificate = root / 'login.cert'
            certificate.write_text('test certificate')
            executable = root / 'existing-client'
            arguments = ['run-client.py', '--game', str(game), '--credentials', str(credentials),
                         '--certificate', str(certificate), '--executable', str(executable),
                         '--character', 'Test']
            recorded = []
            with patch.dict(os.environ, {'HOME': str(root / 'player')}, clear=True), \
                    patch.dict(main.__globals__, {'ROOT': root, 'keep_user_focus': lambda: None,
                                                   'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None, **QUIET,
                                                   'record_client_process': lambda *a: recorded.append(a)}), \
                    patch('sys.argv', arguments), patch('os.chdir'), \
                    patch('ssl.PEM_cert_to_DER_cert', return_value=b'test DER'), \
                    patch('subprocess.run') as openssl, patch('os.execve') as execute:
                openssl.return_value.stdout = b'test public key'
                main()
            exe, command, env = execute.call_args.args
            self.assertEqual(recorded, [(env['FFXI_KEY_DRIVE'], os.getpid())])
            self.assertEqual(exe, executable.resolve())
            self.assertEqual(command[0], str(executable.resolve()))
            view = Path(env['FFXI_DAT_PATH'])
            self.assertTrue(view.resolve().is_relative_to(Path(env['HOME']).resolve()))
            self.assertTrue((view / 'USER').is_symlink())
            self.assertEqual(env['KULUU_CREDENTIALS_FILE'], str(credentials.resolve()))
            self.assertNotIn('synthetic-secret', command)
            self.assertNotEqual(env['HOME'], str(root / 'player'))
            self.assertEqual(env['FFXI_WINDOW_SIZE'], '1280x720')
            self.assertIn('--unfocused', command)
            self.assertTrue(env['FFXI_AGENT_LISTEN'].endswith('.sock'))
            self.assertTrue(env['FFXI_KEY_DRIVE'].isdigit())

    def test_a_deep_checkout_moves_the_agent_socket_to_a_short_path(self):
        default_sockets = LAUNCHER['default_sockets']
        with tempfile.TemporaryDirectory(dir='/tmp') as temp:  # the default macOS temp path is itself deep
            for root, deep in ((Path(temp), False), (Path(temp) / ('d' * 90), True)):
                env = {'BEADS_ACTOR': 'implement-6f5f-w31'}
                with patch.dict(default_sockets.__globals__, {'ROOT': root}):
                    default_sockets(env, stream=open(os.devnull, 'w'))
                path = env['FFXI_AGENT_LISTEN']
                self.assertLessEqual(len(os.fsencode(path)), 103)
                self.assertEqual(path.startswith(str(root / 'build')), not deep)

    def test_focus_launch_holds_the_cue_for_the_start(self):
        main = LAUNCHER['main']
        held = []
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            game = root / 'game'
            game.mkdir()
            certificate = root / 'login.cert'
            certificate.write_text('test certificate')
            arguments = ['run-client.py', '--game', str(game), '--certificate', str(certificate),
                         '--executable', str(root / 'client'), '--focus']

            class Hold:
                def __enter__(self):
                    held.append('enter')
                    return self

                def opened(self, pid):
                    held.append(('opened', pid))

                def __exit__(self, *exc):
                    held.append('exit')

            with patch.dict(os.environ, {'HOME': str(root / 'player')}, clear=True), \
                    patch.dict(main.__globals__, {'ROOT': root, 'admit': lambda kind: None, 'prepare_login': lambda *a, **k: None, **QUIET,
                                                   'LaunchHold': lambda note: Hold(),
                                                   'record_client_process': lambda port, pid: held.append(pid)}), \
                    patch('sys.argv', arguments), patch('os.chdir'), \
                    patch('ssl.PEM_cert_to_DER_cert', return_value=b'test DER'), \
                    patch('subprocess.run') as openssl, patch('os.execve') as execute, \
                    patch('subprocess.Popen') as popen:
                openssl.return_value.stdout = b'key'
                popen.return_value.pid = 4242
                popen.return_value.wait.return_value = 0
                popen.return_value.poll.return_value = 0
                with self.assertRaises(SystemExit) as raised:
                    main()
            self.assertEqual(raised.exception.code, 0)
            execute.assert_not_called()
            self.assertEqual(held, ['enter', 4242, ('opened', 4242), 'exit'])
            self.assertNotIn('--unfocused', popen.call_args.args[0])


if __name__ == '__main__':
    unittest.main()
