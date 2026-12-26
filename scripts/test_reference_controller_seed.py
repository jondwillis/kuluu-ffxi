"""Offline controller registry launch contracts."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).parent
REFERENCE = runpy.run_path(str(HERE / 'run-reference.py'))
FIXTURE_MODULE = runpy.run_path(str(HERE / 'run-reference.test.py'))
# No test leases a real control port; a free one is picked, since a real reference may hold 54300.
REFERENCE['main'].__globals__['choose_control_port'] = lambda environ, pid: (int(environ.get('XI_CONTROL_PORT') or next(
    port for port in range(54300, 54400) if REFERENCE['main'].__globals__['control_port_free'](port))), None)
SECTION = REFERENCE['CONTROLLER_REGISTRY_SECTION']
VALUES = REFERENCE['CONTROLLER_SEED_VALUES']


def bundled(ref, entries=None):
    source = ref / 'build/Final Fantasy XI.app/Contents/Resources/ffxi.reg'
    entries = entries if entries is not None else ''.join(f'"{key}"="{value}"\n' for key, value in VALUES.items())
    source.write_bytes(('Windows Registry Editor Version 5.00\n\n[' + SECTION + ']\n' + entries).encode('utf-16'))
    return source


class ControllerSeedTests(unittest.TestCase):
    def launch(self, root, credentials, *args):
        main = REFERENCE['main']
        with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'control_port_free': lambda port: True}), \
                patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), *args]), \
                patch('os.chdir'), patch('os.execv') as execute, contextlib.redirect_stderr(io.StringIO()):
            main()
        argv = execute.call_args.args[1]
        runtime = Path(argv[argv.index('--data-dir') + 1])
        registry = Path(argv[argv.index('--reg-final') + 1])
        return runtime, registry, argv

    def test_option_omission_preserves_registry_without_seed_source(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = FIXTURE_MODULE['ReferenceProfileTests']().launcher_fixture(root)
            runtime, registry, argv = self.launch(root, credentials)
            data = registry.read_text()
            self.assertNotIn('padsin000', data)
            self.assertNotIn('padmode000', data)
            self.assertNotIn('controller_trial_seed', json.loads((runtime / 'reference-profile.json').read_text()))
            self.assertNotIn('--controller-trial-seed', argv)
            self.assertFalse((ref / 'build/Final Fantasy XI.app/Contents/Resources/ffxi.reg').exists())

    def test_explicit_seed_is_private_recorded_and_forwarded_in_both_profiles(self):
        for profile in ('baseline', 'enhanced'):
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
                root = Path(temp).resolve()
                ref, _, credentials = FIXTURE_MODULE['ReferenceProfileTests']().launcher_fixture(root)
                source = bundled(ref)
                initial = source.read_bytes()
                runtime, registry, argv = self.launch(root, credentials, '--reference-profile', profile, '--controller-trial-seed')
                text = registry.read_text()
                for name, value in VALUES.items():
                    self.assertIn(f'"{name}"="{value}"\n', text)
                self.assertEqual(registry.parent, runtime.parent)
                self.assertEqual(registry.stat().st_mode & 0o777, 0o600)
                self.assertEqual(source.read_bytes(), initial)
                manifest = json.loads((runtime / 'reference-profile.json').read_text())
                seed = manifest['controller_trial_seed']
                self.assertEqual(seed['source']['sha256'], hashlib.sha256(initial).hexdigest())
                self.assertEqual(seed['source']['source'], str(source))
                self.assertEqual(seed['selected_values'], VALUES)
                self.assertEqual(seed['private_registry'], str(registry))
                self.assertFalse(seed['live_verified'])
                self.assertEqual(manifest['registry']['sha256'], hashlib.sha256(registry.read_bytes()).hexdigest())
                self.assertEqual(argv[argv.index('--reg-final') + 1], str(registry))
                self.assertNotIn('--controller-trial-seed', argv)
                second, second_registry, _ = self.launch(root, credentials, '--controller-trial-seed')
                self.assertNotEqual(second, runtime)
                self.assertNotEqual(second_registry, registry)

    def test_force_feedback_option_changes_only_field_two(self):
        for flag in ('0', '1'):
            with self.subTest(flag=flag), tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
                root = Path(temp).resolve()
                ref, _, credentials = FIXTURE_MODULE['ReferenceProfileTests']().launcher_fixture(root)
                bundled(ref)
                runtime, registry, _ = self.launch(root, credentials, '--controller-trial-seed', '--padmode-force-feedback', flag)
                fields = VALUES['padmode000'].split(',')
                fields[1] = flag
                text = registry.read_text()
                self.assertIn('"padmode000"="' + ','.join(fields) + '"\n', text)
                self.assertIn(f'"padsin000"="{VALUES["padsin000"]}"\n', text)
                seed = json.loads((runtime / 'reference-profile.json').read_text())['controller_trial_seed']
                self.assertEqual(seed['force_feedback_override'], flag)
                self.assertEqual(seed['selected_values']['padmode000'], ','.join(fields))

    def test_force_feedback_option_requires_seed_and_pin_match(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp).resolve()
            ref, _, credentials = FIXTURE_MODULE['ReferenceProfileTests']().launcher_fixture(root)
            bundled(ref, ''.join(f'"{k}"="{v}"\n' for k, v in VALUES.items()).replace('1,1,0,0,0,1', '1,1,0,0,0,0'))
            for extra in ([], ['--controller-trial-seed']):
                with patch.dict(REFERENCE['main'].__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'control_port_free': lambda port: True}), \
                        patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--padmode-force-feedback', '0', *extra]), \
                        patch('os.execv') as execute, contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaises(SystemExit):
                        REFERENCE['main']()
                execute.assert_not_called()

    def test_missing_malformed_or_changed_seed_fails_before_launch(self):
        complete = ''.join(f'"{name}"="{value}"\n' for name, value in VALUES.items())
        variants = [None, 'not utf16', '', complete + complete, complete + '"padmode000" invalid\n', complete.replace('"padmode000"="', '"padmode000"=dword:'), complete.replace('1,1,0,0,0,1', '1,1,0,0,0,0')]
        for variant in variants:
            with self.subTest(variant=variant), tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
                root = Path(temp).resolve()
                ref, _, credentials = FIXTURE_MODULE['ReferenceProfileTests']().launcher_fixture(root)
                if variant == 'not utf16':
                    (ref / 'build/Final Fantasy XI.app/Contents/Resources/ffxi.reg').write_bytes(b'not utf16')
                elif variant is not None:
                    bundled(ref, variant)
                main = REFERENCE['main']
                with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'control_port_free': lambda port: True}), \
                        patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--controller-trial-seed']), \
                        patch('os.execv') as execute, contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaises(SystemExit):
                        main()
                execute.assert_not_called()
                self.assertFalse((ref / 'build/milestone-evidence/launches').exists())


if __name__ == '__main__':
    unittest.main()
