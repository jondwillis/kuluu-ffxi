"""Public launcher preparations with synthetic config/game metadata; no app is executed."""
import contextlib
import os
import io
import json
import hashlib
import stat
import subprocess
import sys
import concurrent.futures
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

PROFILE_TESTS = runpy.run_path(str(Path(__file__).with_name('run-reference.test.py')))
REFERENCE = runpy.run_path(str(Path(__file__).with_name('run-reference.py')))
# No test leases a real control port; a free one is picked, since a real reference may hold 54300.
REFERENCE['main'].__globals__['choose_control_port'] = lambda environ, pid: (int(environ.get('XI_CONTROL_PORT') or next(
    port for port in range(54300, 54400) if REFERENCE['main'].__globals__['control_port_free'](port))), None)


class ReferenceRuntimeIsolation(unittest.TestCase):
    def fixture(self, root, reference='compiled-reference'):
        return PROFILE_TESTS['ReferenceProfileTests'].launcher_fixture(self, root, reference)

    def prepare(self, root, credentials, profile='baseline', window='1280x720', environment=None, extra=()):
        main = REFERENCE['main']
        with patch.dict(main.__globals__, {'ROOT': root, 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'control_port_free': lambda port: True}), \
                patch.dict(os.environ, environment or {}, clear=True), \
                patch('sys.argv', ['run-reference.py', '--credentials', str(credentials), '--reference-profile', profile, '--window', window, *extra]), \
                patch('os.chdir'), patch('sys.stderr', new_callable=io.StringIO) as errors, \
                patch('os.execv') as execute:
            main()
            argv = execute.call_args.args[1]
            runtime = Path(argv[argv.index('--data-dir') + 1])
            self.assertIn(str(runtime / 'reference-profile.json'), errors.getvalue())
            return argv, dict(os.environ)

    def test_two_public_preparations_keep_distinct_registry_and_runtime_inputs(self):
        for profile in ['baseline', 'enhanced']:
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary).resolve()
                _, _, credentials = self.fixture(root)
                first, _ = self.prepare(root, credentials, profile, '1280x720')
                registry = Path(first[first.index('--reg-final') + 1])
                runtime = Path(first[first.index('--data-dir') + 1])
                before = registry.read_bytes()
                second, _ = self.prepare(root, credentials, profile, '800x600')
                self.assertNotEqual(registry, Path(second[second.index('--reg-final') + 1]), 'each launch owns its registry path')
                self.assertNotEqual(runtime, Path(second[second.index('--data-dir') + 1]), 'each launch owns its runtime path')
                self.assertEqual(registry.read_bytes(), before, 'later preparation cannot rewrite earlier launch inputs')

    def test_enhanced_seed_values_and_all_host_writes_are_private(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            ref, _, credentials = self.fixture(root)
            data = ref / 'build/milestone-evidence'
            legacy = data / 'local-runtime'
            legacy.mkdir(parents=True)
            (data / 'cache').mkdir()
            sources = {legacy / 'modern.cfg': b'fps_limit=47\n',
                       legacy / 'addons.cfg': b'xi sample\n', data / 'cache/fx.txt': b'ao=0.75\n'}
            for path, payload in sources.items():
                path.write_bytes(payload)
            first, environment = self.prepare(root, credentials, 'enhanced', environment={'FFXI_FX_AO': '0.4', 'UNRELATED_TOKEN': 'synthetic-token',
                        'FFXI_FPS_LIMIT': '47', 'FFXI_BUNDLED_TEXTURES': '1', 'FFXI_ADDONS': '1'})
            second, _ = self.prepare(root, credentials, 'enhanced')
            runtime = Path(first[first.index('--data-dir') + 1])
            other = Path(second[second.index('--data-dir') + 1])
            manifest = json.loads((runtime / 'reference-profile.json').read_text())
            self.assertEqual(environment['FFXI_FX_AO'], '0.4')
            self.assertEqual(manifest['inherited_profile_requests'], {
                'values': {'FFXI_FX_AO': '0.4', 'FFXI_FPS_LIMIT': '47',
                           'FFXI_BUNDLED_TEXTURES': '1', 'FFXI_ADDONS': '1'}, 'live_applied': False})
            self.assertNotIn('FFXI_FX_FILE', manifest['inherited_profile_requests']['values'])
            self.assertNotIn('synthetic-token', json.dumps(manifest))
            self.assertEqual(environment['FFXI_FX_FILE'], str(runtime / 'fx.txt'))
            self.assertEqual(environment['FFXI_CACHE_DIR'], str(data / 'cache'))
            for source, payload in sources.items():
                target = runtime / source.name
                self.assertFalse(target.is_symlink())
                self.assertEqual(target.read_bytes(), payload)
                self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o600)
                record = manifest['private_host_settings'][source.name]
                self.assertEqual(record['source'], str(source))
                self.assertEqual(record['sha256'], hashlib.sha256(payload).hexdigest())
                target.write_bytes(b'host changed setting')
                self.assertEqual(source.read_bytes(), payload)
                self.assertEqual((other / source.name).read_bytes(), payload)
            registry = Path(first[first.index('--reg-final') + 1])
            self.assertEqual(stat.S_IMODE(registry.stat().st_mode), 0o600)
            other_registry = Path(second[second.index('--reg-final') + 1])
            other_registry_before = other_registry.read_bytes()
            registry.write_text('host changed display')
            self.assertEqual(other_registry.read_bytes(), other_registry_before)
            self.assertEqual(manifest['shared_derived_cache'], str(data / 'cache'))
            self.assertIn('not written back', manifest['settings_retention'])
            self.assertNotIn('synthetic-secret', json.dumps(manifest))

    def test_enhanced_retains_only_recognized_providers_and_texture_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            ref, _, credentials = self.fixture(root)
            legacy = ref / 'build/milestone-evidence/local-runtime'
            for kind in ('xi', 'ashita', 'windower', 'textures', 'USER', 'unrelated'):
                (legacy / kind).mkdir(parents=True)
            (legacy / 'xi/persistent.txt').write_text('addon owned')
            first, _ = self.prepare(root, credentials, 'enhanced')
            runtime = Path(first[first.index('--data-dir') + 1])
            manifest = json.loads((runtime / 'reference-profile.json').read_text())
            self.assertEqual([item['kind'] for item in manifest['shared_provider_roots']], ['xi', 'ashita', 'windower'])
            for kind in ('xi', 'ashita', 'windower'):
                self.assertTrue((runtime / kind).is_symlink())
                self.assertEqual((runtime / kind).resolve(), legacy / kind)
            self.assertFalse((runtime / 'USER').exists())
            self.assertFalse((runtime / 'unrelated').exists())
            self.assertFalse((runtime / 'textures').exists())
            self.assertEqual(first[first.index('--textures') + 1], str(legacy / 'textures'))
            self.assertIn('arbitrary addon writes are not isolated', manifest['addon_write_scope'])
            baseline, _ = self.prepare(root, credentials)
            baseline_runtime = Path(baseline[baseline.index('--data-dir') + 1])
            self.assertFalse(any((baseline_runtime / kind).exists() for kind in ('xi', 'ashita', 'windower')))
            self.assertNotEqual(baseline[baseline.index('--textures') + 1], str(legacy / 'textures'))

    def test_explicit_fx_seed_is_resolved_at_selected_reference_and_not_modified(self):
        for absolute in (False, True):
            with self.subTest(absolute=absolute), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary).resolve()
                _, _, credentials = self.fixture(root)
                override, _, _ = self.fixture(root, 'override')
                selected = override / 'selected-fx.txt'
                selected.write_bytes(b'grade=0.25\n')
                argv, environment = self.prepare(root, credentials, 'enhanced',
                    environment={'XI_REFERENCE_ROOT': str(override), 'FFXI_FX_FILE': str(selected) if absolute else selected.name},
                    extra=('--reference-root', str(override)))
                runtime = Path(argv[argv.index('--data-dir') + 1])
                self.assertEqual(runtime.parent.parent, override / 'build/milestone-evidence/launches')
                self.assertEqual((runtime / 'fx.txt').read_bytes(), selected.read_bytes())
                self.assertEqual(environment['FFXI_FX_FILE'], str(runtime / 'fx.txt'))
                manifest = json.loads((runtime / 'reference-profile.json').read_text())
                self.assertEqual(manifest['private_host_settings']['fx.txt']['source'], str(selected))
                self.assertEqual(manifest['reference_root'], str(override))
                (runtime / 'fx.txt').write_bytes(b'changed')
                self.assertEqual(selected.read_bytes(), b'grade=0.25\n')

    def test_missing_enhanced_seeds_are_private_empty_defaults(self):
        with tempfile.TemporaryDirectory() as temporary, patch.dict(os.environ, {}, clear=True):
            runtime, _ = REFERENCE['prepare_profile'](Path(temporary), 'enhanced')
            manifest = json.loads((runtime / 'reference-profile.json').read_text())
            for name in ('modern.cfg', 'addons.cfg', 'fx.txt'):
                self.assertEqual((runtime / name).read_bytes(), b'')
                self.assertEqual(manifest['private_host_settings'][name]['status'], 'absent')

    def test_user_seed_and_nonregular_seed_rejected_without_reading(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            user = root / 'USER'
            user.mkdir()
            source = user / 'fx.txt'
            source.touch()
            alias = root / 'alias'
            alias.symlink_to(source)
            for path in (source, alias):
                with self.subTest(path=path), patch('os.open') as opened:
                    with self.assertRaisesRegex(ValueError, 'must not come from USER'):
                        REFERENCE['read_seed'](path)
                    opened.assert_not_called()
            pipe = root / 'fx-pipe'
            os.mkfifo(pipe)
            with self.assertRaisesRegex(ValueError, 'regular file'):
                REFERENCE['read_seed'](pipe)

    def test_concurrent_public_launcher_preparations_do_not_alias(self):
        child = """
import contextlib, json, os, runpy, sys
from pathlib import Path
from unittest.mock import patch
script, fixture, credentials, profile, window = sys.argv[1:]
sys.path.insert(0, str(Path(script).parent))
main = runpy.run_path(script)['main']
with patch.dict(main.__globals__, {'ROOT': Path(fixture), 'capture_stderr': contextlib.nullcontext, 'keep_user_focus': lambda: None, 'admit': lambda kind: None, 'control_port_free': lambda port: True, 'choose_control_port': lambda environ, pid: (54300, None)}), patch('sys.argv', [script, '--credentials', credentials, '--reference-profile', profile, '--window', window]), patch('os.chdir'), patch('os.execv') as execute:
    main()
    print(json.dumps({'argv': execute.call_args.args[1], 'fx': os.environ['FFXI_FX_FILE']}))
"""
        for profile in ('baseline', 'enhanced'):
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary).resolve()
                _, _, credentials = self.fixture(root)
                def prepare(window):
                    result = subprocess.run([sys.executable, '-c', child,
                        str(Path(__file__).with_name('run-reference.py')), str(root), str(credentials), profile, window],
                        capture_output=True, text=True, env={}, timeout=15, check=True)
                    return json.loads(result.stdout)
                with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
                    results = list(executor.map(prepare, ('1280x720', '800x600')))
                registries = [Path(item['argv'][item['argv'].index('--reg-final') + 1]) for item in results]
                self.assertNotEqual(registries[0], registries[1])
                for result, registry, width in zip(results, registries, ('00000500', '00000320')):
                    runtime = Path(result['argv'][result['argv'].index('--data-dir') + 1])
                    self.assertEqual(result['fx'], str(runtime / 'fx.txt'))
                    self.assertIn(f'"0001"=dword:{width}', registry.read_text())
                    self.assertTrue((runtime / 'reference-profile.json').is_file())


class CoverageSetup(unittest.TestCase):
    BASELINE = {'source_commit': '4cb22de1a9997df324e0b25e77bd2eda1dac0ef2', 'game_version': '30261102_0'}

    def tree(self, root, dumps=True):
        app = root / 'build/coverage/tree/build/Final Fantasy XI.app/Contents/MacOS'
        app.mkdir(parents=True)
        (app / 'Final Fantasy XI').write_bytes(b'')
        if dumps:
            (root / 'build/coverage/cov-4cb22de-30261102_0').mkdir(parents=True)

    def test_selects_tree_and_names_unique_dump(self):
        setup = REFERENCE['coverage_setup']
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            self.tree(root)
            tree, env = setup(root, self.BASELINE, 'w1', now=0)
            self.assertEqual(tree, root / 'build/coverage/tree')
            self.assertEqual(env['XI_COV_BUILD'], 'cov-4cb22de-30261102_0')
            out = Path(env['XI_COV_OUT'])
            self.assertEqual(out.parent, root / 'build/coverage/cov-4cb22de-30261102_0')
            self.assertTrue(out.name.startswith('w1-19700101T000000-'))
            self.assertEqual(out.suffix, '.txt')
            self.assertNotEqual(env['XI_COV_OUT'], setup(root, self.BASELINE, 'w2', now=0)[1]['XI_COV_OUT'])

    def test_refuses_missing_build_and_identity_mismatch(self):
        setup = REFERENCE['coverage_setup']
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            with self.assertRaisesRegex(ValueError, 'no coverage build'):
                setup(root, self.BASELINE, 'w1')
            self.tree(root)
            with self.assertRaisesRegex(ValueError, 'cov-4cb22de-30261103_0'):
                setup(root, {**self.BASELINE, 'game_version': '30261103_0'}, 'w1')
            with self.assertRaisesRegex(ValueError, 'cov-1111111-30261102_0'):
                setup(root, {**self.BASELINE, 'source_commit': '1' * 40}, 'w1')


if __name__ == '__main__':
    unittest.main()
