"""Verify bounded storage without risking sources or active Cargo builds."""

import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import build_storage as storage
import target_hygiene as hygiene


class StoragePolicy(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.state = self.root / 'state'
        self.config = storage.DEFAULTS | {'cap_gib': 0, 'target_gib': 0, 'min_free_gib': 0}
        self.entries = []

    def profile(self, name='target/debug', rank=2):
        profile = self.root / name
        profile.mkdir(parents=True)
        for lock in hygiene.LOCKS:
            (profile / lock).touch()
        self.entries.append({'path': str(profile), 'owner': str(self.root), 'rank': rank})
        for name in ['deps/libfixture.rlib', '.fingerprint/fixture/lib.json', 'build/fixture/out/value', 'incremental/fixture/state']:
            path = profile / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b'x' * 16384)
        return profile

    def sweep(self, apply=True):
        return storage.sweep(self.entries, config=self.config, state=self.state, apply=apply)

    def test_dry_run_is_read_only_and_does_not_double_count(self):
        profile = self.profile()
        before = storage.allocated_many([profile])
        result = self.sweep(False)
        self.assertFalse(self.state.exists())
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())
        self.assertLessEqual(result['planned_bytes'], before)
        self.assertEqual(result['bytes_after'], before)

    def test_partial_incremental_plan_is_not_counted_again(self):
        profile = self.profile()
        (profile / 'incremental/runtime.so').write_bytes(b'x' * 4096)
        result = self.sweep(False)
        entry = result['profiles'][0]
        actions = entry['actions']
        self.assertEqual([a['kind'] for a in actions], ['incremental', 'intermediates'])
        self.assertLessEqual(result['planned_bytes'], result['bytes_before'])
        self.assertEqual(actions[1]['items'], 3)

    def test_intermediates_evicted_but_outputs_and_runtime_libraries_survive(self):
        profile = self.profile()
        for name in ['app', 'app.dSYM/symbols', 'deps/libruntime.dylib', 'build/native/out/libcustom.so.1']:
            path = profile / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('preserve')
        result = self.sweep()
        self.assertGreater(result['removed_bytes'], 0)
        self.assertFalse((profile / 'deps/libfixture.rlib').exists())
        self.assertFalse((profile / '.fingerprint').exists())
        for name in ['app', 'app.dSYM/symbols', 'deps/libruntime.dylib', 'build/native/out/libcustom.so.1', *hygiene.LOCKS]:
            self.assertTrue((profile / name).exists(), name)
        self.assertTrue(result['limits_unmet'])

    def test_all_cargo_locks_and_global_lock_prevent_eviction(self):
        profile = self.profile()
        for name in hygiene.LOCKS:
            with hygiene.exclusive(profile / name):
                result = self.sweep()
            self.assertTrue((profile / 'deps/libfixture.rlib').exists())
            self.assertIn('busy', result['profiles'][0]['skipped'])
        with hygiene.exclusive(self.state / 'maintenance.lock', create=True):
            result = self.sweep()
        self.assertIn('active', result['skipped'][0]['reason'])

    def test_final_measurement_reports_concurrent_growth(self):
        self.profile()
        self.config.update(cap_gib=1, target_gib=.8)
        with patch.object(storage, 'allocated_many', side_effect=[4096, 0, 4096, 2 * hygiene.GIB]):
            result = self.sweep()
        self.assertEqual(result['bytes_after'], 2 * hygiene.GIB)
        self.assertTrue(result['limits_unmet'])

    def test_symlinked_intermediate_refused_and_nested_link_preserved(self):
        profile = self.profile()
        outside = self.root / 'evidence'
        outside.mkdir()
        (outside / 'keep').write_text('keep')
        shutil.rmtree(profile / 'deps')
        (profile / 'deps').symlink_to(outside)
        result = self.sweep()
        self.assertIn('symlink', result['profiles'][0]['skipped'])
        self.assertTrue((outside / 'keep').exists())
        (profile / 'deps').unlink()
        (profile / 'deps').mkdir()
        (profile / 'deps/link').symlink_to(outside)
        self.sweep()
        self.assertTrue((profile / 'deps/link').is_symlink())
        self.assertTrue((outside / 'keep').exists())

    def test_priority_receipts_and_unrecorded_sizes(self):
        a = self.profile('target/aux/debug', 0)
        b = self.profile('worktree/target/debug', 1)
        c = self.profile('target/debug', 2)
        entries = [dict(e, bytes=100) for e in self.entries]
        self.assertEqual([e['path'] for e in storage.ordered(entries, self.state)], list(map(str, [a, b, c])))
        entries[1]['rank'] = 0
        storage.write_json(storage.receipt_path(self.state, a), {'last_used': 20})
        self.assertEqual(storage.ordered(entries, self.state)[0]['path'], str(b))
        storage.write_json(storage.receipt_path(self.state, b), {'last_used': 30})
        self.assertEqual(storage.ordered(entries, self.state)[0]['path'], str(a))

    def test_receipts_only_record_selected_profiles_and_ignore_runtime_args(self):
        main = self.profile()
        aux = self.profile('target/aux/debug', 0)
        cross = self.profile('target/wasm32-unknown-unknown/release', 0)
        with patch.object(hygiene, 'cargo_roots', return_value=[self.root / 'target']):
            storage.record_use(self.state, self.entries, ['test', '--', '--target=ignored'])
            self.assertTrue(storage.receipt_path(self.state, main).exists())
            self.assertFalse(storage.receipt_path(self.state, aux).exists())
            storage.record_use(self.state, self.entries, ['bench', '--target=wasm32-unknown-unknown'])
            self.assertTrue(storage.receipt_path(self.state, cross).exists())

    def test_hardlink_accounting_and_report_rotation(self):
        profile = self.profile()
        os.link(profile / 'deps/libfixture.rlib', profile / 'app')
        outside = self.root / 'recording'
        outside.write_bytes(b'x' * 32768)
        (profile / 'external-link').symlink_to(outside)
        self.assertEqual(storage.allocated_many([profile]), hygiene.allocated(profile))
        for value in range(4):
            storage.save_report(self.state, {'value': value})
        self.assertEqual(json.loads((self.state / 'latest.json').read_text())['value'], 3)
        self.assertEqual(json.loads((self.state / 'previous.json').read_text())['value'], 2)
        self.assertEqual(len(list(self.state.glob('*.json'))), 2)

    def test_native_measurement_failure_and_large_lists_use_safe_fallback(self):
        profile = self.profile()
        expected = hygiene.allocated(profile)
        with patch.object(storage.subprocess, 'run', side_effect=subprocess.CalledProcessError(1, 'du')):
            self.assertEqual(storage.allocated_many([profile]), expected)
        self.assertEqual(storage.allocated_many([profile] * 129), expected)

    def test_unsupported_platform_refuses_cleanup(self):
        self.profile()
        with patch.object(storage.os, 'name', 'nt'):
            with self.assertRaisesRegex(ValueError, 'POSIX'):
                self.sweep()

    def test_threshold_validation_and_shared_config(self):
        storage.write_json(self.state / 'config.json', {'cap_gib': 120, 'target_gib': 90})
        self.assertEqual(storage.configuration(self.state)['cap_gib'], 120)
        with patch.dict(os.environ, {'KULUU_INCREMENTAL_CAP_GIB': '24', 'KULUU_MIN_FREE_GIB': '48'}):
            config = storage.configuration(self.state)
            self.assertEqual(config['incremental_cap_gib'], 24)
            self.assertEqual(config['min_free_gib'], 48)
        with self.assertRaises(ValueError):
            storage.configuration(self.state, {'target_gib': 130})
        with self.assertRaises(ValueError):
            storage.configuration(self.state, {'cap_gib': float('nan')})

    def test_registered_codex_and_claude_worktrees_and_protected_original(self):
        source = self.root / 'original'
        source.mkdir()
        subprocess.run(['git', 'init', '-q', str(source)], check=True)
        (source / 'Cargo.toml').write_text('[workspace]\n')
        subprocess.run(['git', '-C', str(source), 'add', 'Cargo.toml'], check=True)
        subprocess.run(['git', '-C', str(source), '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                        'commit', '-qm', 'fixture'], check=True)
        worktrees = [self.root / '.codex/worktrees/a/ffxi', source / '.claude/worktrees/a']
        for wt in worktrees:
            subprocess.run(['git', '-C', str(source), 'worktree', 'add', '--detach', str(wt)],
                           check=True, capture_output=True)
            self.assertEqual(storage.shared_root(wt), source)
            profile = wt / 'target-custom/release'
            profile.mkdir(parents=True)
            (profile / '.cargo-lock').touch()
            (wt / 'target').symlink_to(source / 'target')
        config = self.config | {'worktree_sources': [str(source)], 'protected': [str(source / 'target')]}
        with patch.object(storage, 'ROOT', source), patch.object(hygiene, 'cargo_roots', return_value=[]):
            entries, roots, skipped = storage.discover(config)
        self.assertEqual(len(entries), 2)
        self.assertEqual(len(roots), 2)
        self.assertEqual(len(skipped), 2)
        config['protected'] = [str(source)]
        with patch.object(storage, 'ROOT', source), patch.object(hygiene, 'cargo_roots', return_value=[]):
            entries, _, _ = storage.discover(config)
        self.assertEqual(len(entries), 1)

    def test_launchagent_install_and_remove(self):
        response = subprocess.CompletedProcess([], 0, stdout='registered')
        with patch.object(storage.sys, 'platform', 'darwin'), patch.object(Path, 'home', return_value=self.root):
            with patch.object(storage.subprocess, 'run', return_value=response) as run:
                result = storage.launchagent('install', self.state)
                payload = plistlib.loads(Path(result['installed']).read_bytes())
                self.assertEqual(payload['StartInterval'], 3600)
                self.assertEqual(payload['ProcessType'], 'Standard')
                self.assertEqual(payload['Nice'], 10)
                self.assertEqual(payload['StandardOutPath'], '/dev/null')
                self.assertIn('bootstrap', run.call_args_list[-2].args[0])
                storage.launchagent('remove', self.state)
                self.assertFalse(Path(result['installed']).exists())


@unittest.skipUnless(shutil.which('cargo'), 'Cargo required')
class CargoRebuild(unittest.TestCase):
    def test_cold_rebuild_preserves_runnable_output_and_other_profile_reuse(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / 'src').mkdir()
            (root / 'Cargo.toml').write_text('[package]\nname="storage-fixture"\nversion="0.0.0"\nedition="2021"\n')
            (root / 'src/main.rs').write_text('fn main() { println!("fixture"); }\n')
            env = os.environ | {'CARGO_TARGET_DIR': str(root / 'target'), 'CARGO_BUILD_BUILD_DIR': str(root / 'target')}
            for extra in [[], ['--release']]:
                subprocess.run(['cargo', 'build', '--offline', *extra], cwd=root, env=env, check=True, capture_output=True)
            profile = root / 'target/debug'
            config = storage.DEFAULTS | {'cap_gib': 0, 'target_gib': 0, 'min_free_gib': 0}
            result = storage.sweep([{'path': str(profile), 'owner': str(root), 'rank': 2}],
                                   config=config, state=root / 'state', apply=True)
            self.assertGreater(result['removed_bytes'], 0)
            executable = profile / 'storage-fixture'
            self.assertEqual(subprocess.check_output([str(executable)], text=True).strip(), 'fixture')
            for extra, expected in [(['--release'], False), ([], True)]:
                rebuilt = subprocess.run(['cargo', 'build', '--offline', *extra], cwd=root, env=env, capture_output=True, text=True)
                self.assertEqual(rebuilt.returncode, 0, rebuilt.stderr)
                self.assertEqual('Compiling' in rebuilt.stderr, expected)


if __name__ == '__main__':
    unittest.main()
