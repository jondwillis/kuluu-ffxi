"""Verify bounded storage without risking sources or active Cargo builds."""

import json
import itertools
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import build_storage as storage
import lease
import storage_hygiene as hygiene


def setUpModule():
    # Fixture profiles are new, so the keep-warm rule would protect every one of them.
    unittest.enterModuleContext(patch.dict(storage.DEFAULTS, {'warm_hours': 0}))


class StoragePolicy(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.state = self.root / 'state'
        # A sweep refuses profiles off the checkout's volume, and TMPDIR can be on another one.
        self.enterContext(patch.object(storage, 'ROOT', self.root))
        self.config = storage.DEFAULTS | {'cap_gib': 0, 'target_gib': 0, 'min_free_gib': 0}
        self.entries = []
        self.leases = self.root / 'leases'
        self.enterContext(patch.dict(os.environ, {'KULUU_LEASE_DIR': str(self.leases)}))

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

    def objects(self, directory, unit, invocation, age, count=2):
        directory.mkdir(parents=True, exist_ok=True)
        paths = []
        for index in range(count):
            path = directory / f'{unit}.cgu{index}.{invocation}.rcgu.o'
            path.write_bytes(b'x' * 16384)
            os.utime(path, (time.time() - age, time.time() - age))
            paths.append(path)
        return paths

    def test_superseded_debug_objects_are_removed_without_budget_pressure(self):
        self.config = storage.DEFAULTS | {'cap_gib': 1, 'target_gib': 1, 'min_free_gib': 0}
        profile = self.profile()
        unit = 'fixture-0123456789abcdef'
        deps, out = profile / 'deps', profile / 'build/fixture/fedcba9876543210/out'
        old = self.objects(deps, unit, 'aaaaaaa', 300) + self.objects(out, unit, 'aaaaaaa', 300)
        live = self.objects(deps, unit, 'bbbbbbb', 200) + self.objects(out, unit, 'bbbbbbb', 200)
        for directory in (deps, out):
            (directory / f'lib{unit}.rlib').write_bytes(b'x')
        report = self.sweep(False)
        self.assertEqual(report['profiles'][0]['actions'], [{'kind': 'stale-objects', 'items': 4, 'bytes': report['stale_object_bytes']}])
        self.assertEqual(report['planned_bytes'], report['stale_object_bytes'])
        self.assertEqual(report['pressure_phase_bytes'], 0)
        self.assertTrue(all(path.exists() for path in old))
        result = self.sweep()
        self.assertFalse(any(path.exists() for path in old))
        self.assertTrue(all(path.exists() for path in live))
        self.assertTrue((deps / 'libfixture.rlib').exists())
        self.assertGreater(result['removed_bytes'], 0)

    def test_objects_of_an_unfinished_invocation_keep_the_previous_set(self):
        profile = self.profile()
        unit = 'fixture-0123456789abcdef'
        deps = profile / 'deps'
        oldest = self.objects(deps, unit, 'aaaaaaa', 300)
        linked = self.objects(deps, unit, 'bbbbbbb', 200)
        output = deps / f'lib{unit}.rlib'
        output.write_bytes(b'x')
        os.utime(output, (time.time() - 150, time.time() - 150))
        unfinished = self.objects(deps, unit, 'ccccccc', 10)
        stale, _ = storage.stale_objects(profile)
        self.assertEqual(sorted(stale), sorted(oldest))
        self.assertTrue(all(path.exists() for path in linked + unfinished))

    def reserve_config(self):
        free = shutil.disk_usage(self.root).free
        self.config = storage.DEFAULTS | {'cap_gib': 1000, 'target_gib': 900, 'incremental_cap_gib': 1000,
                                          'min_free_gib': free / 2 ** 30 + 1, 'retire_idle_hours': 1}

    def test_idle_profile_is_retired_below_the_reserve_even_under_the_cap(self):
        self.reserve_config()
        idle = self.profile('target/idx-old/debug', rank=0)
        (idle / 'app').write_bytes(b'x' * 16384)
        recent = self.profile('target/idx-new/debug', rank=0)
        old = time.time() - 7200
        for path in [idle, *idle.iterdir()]:
            os.utime(path, (old, old), follow_symlinks=False)
        report = self.sweep(False)
        self.assertEqual(report['retired_profiles'], [str(idle)])
        self.assertTrue(idle.exists())
        self.sweep()
        self.assertFalse(idle.exists())
        self.assertFalse(idle.parent.exists())
        self.assertTrue((recent / 'app').exists() or recent.exists())

    def test_artifact_tiering_runs_before_profiles_are_retired(self):
        self.reserve_config()
        idle = self.profile('target/idx-old/debug', rank=0)
        old = time.time() - 7200
        for path in [idle, *idle.iterdir()]:
            os.utime(path, (old, old), follow_symlinks=False)
        calls = []
        def tier(target, apply):
            calls.append((target, apply))
            return {'planned_bytes': 2 ** 60}
        report = storage.sweep(self.entries, config=self.config, state=self.state, apply=False, artifact_phase=tier)
        self.assertEqual(calls, [(report['free_target_bytes'], False)])
        self.assertEqual(report['artifacts'], {'planned_bytes': 2 ** 60})
        self.assertEqual(report['retired_profiles'], [])

    def test_artifact_tiering_is_not_called_without_pressure(self):
        self.profile()
        calls = []
        storage.sweep(self.entries, config=self.config, state=self.state, apply=False,
                      artifact_phase=lambda target, apply: calls.append(target) or {})
        self.assertEqual(calls, [])

    def test_only_the_background_front_door_tiers_artifacts(self):
        with patch.object(storage, 'discover', return_value=([], [], [])), \
             patch.object(storage, 'sweep', return_value={'skipped': []}) as sweep:
            storage.run(apply=False, state=self.state)
            storage.run(apply=False, state=self.state, artifacts=True)
            storage.run(apply=False, state=self.state, artifacts=True, overrides={'artifact_tiering': False})
        phases = [call.kwargs['artifact_phase'] for call in sweep.call_args_list]
        self.assertIsNone(phases[0])
        self.assertTrue(callable(phases[1]))
        self.assertIsNone(phases[2])

    def test_only_the_background_job_prunes_worktrees(self):
        for flags, calls in (([], 0), (['--background'], 1)):
            with patch.object(storage, 'run', return_value={}), patch('builtins.print'), \
                 patch.object(storage, 'tidy_worktrees') as tidy, patch('sys.argv', ['storage_hygiene.py', *flags]):
                storage.main()
            self.assertEqual(tidy.call_count, calls)

    def test_a_failed_worktree_prune_does_not_stop_the_sweep(self):
        with patch.object(storage.subprocess, 'run', side_effect=OSError('no python')):
            storage.tidy_worktrees()

    def test_invalid_artifact_settings_are_refused(self):
        with self.assertRaises(ValueError):
            storage.configuration(self.state, {'artifact_minutes': -1})

    def test_leased_or_running_profile_is_not_retired(self):
        self.reserve_config()
        leased = self.profile('target/idx-leased/debug', rank=0)
        running = self.profile('target/idx-running/debug', rank=0)
        old = time.time() - 7200
        for path in [leased, running, *leased.iterdir(), *running.iterdir()]:
            os.utime(path, (old, old), follow_symlinks=False)
        self.leases.mkdir()
        (self.leases / 'leases.json').write_text(json.dumps({'build:idx-leased': {'expires': time.time() + 600}}))
        with patch.object(storage, 'running_command_lines', return_value=[f'{running}/kuluu play']):
            result = self.sweep()
        self.assertEqual(result['retired_profiles'], [])
        self.assertTrue(leased.exists() and running.exists())

    def test_busy_profile_keeps_superseded_debug_objects(self):
        profile = self.profile()
        old = self.objects(profile / 'deps', 'fixture-0123456789abcdef', 'aaaaaaa', 300)
        self.objects(profile / 'deps', 'fixture-0123456789abcdef', 'bbbbbbb', 200)
        with hygiene.exclusive(profile / '.cargo-lock'):
            self.sweep()
        self.assertTrue(all(path.exists() for path in old))

    def current_unit(self, profile, age):
        unit = profile / 'build/fixture/0123456789abcdef'
        for name in ('fingerprint/lib-fixture', 'out/libfixture.rlib'):
            (unit / name).parent.mkdir(parents=True, exist_ok=True)
            (unit / name).write_bytes(b'x' * 16384)
        os.utime(unit / 'fingerprint', (time.time() - age, time.time() - age))
        return unit

    def age_legacy(self, profile, age):
        for entry in (profile / '.fingerprint').iterdir():
            os.utime(entry, (time.time() - age, time.time() - age))

    def test_layout_before_cargo_1_100_is_removed_after_a_build_in_the_current_layout(self):
        self.config = storage.DEFAULTS | {'cap_gib': 1, 'target_gib': 1, 'min_free_gib': 0}
        profile = self.profile()
        legacy_unit = profile / 'build/native-0123456789abcdef/out/value'
        legacy_unit.parent.mkdir(parents=True)
        legacy_unit.write_bytes(b'x' * 16384)
        (profile / 'deps/libruntime.dylib').write_text('preserve')
        (profile / 'app').write_text('preserve')
        self.age_legacy(profile, 300)
        unit = self.current_unit(profile, 100)
        report = self.sweep(False)
        self.assertEqual([a['kind'] for a in report['profiles'][0]['actions']], ['superseded-layout'])
        self.assertTrue((profile / '.fingerprint').exists())
        result = self.sweep()
        self.assertGreater(result['superseded_layout_bytes'], 0)
        self.assertFalse((profile / '.fingerprint').exists())
        self.assertFalse((profile / 'deps/libfixture.rlib').exists())
        self.assertFalse(legacy_unit.exists())
        self.assertEqual((profile / 'deps/libruntime.dylib').read_text(), 'preserve')
        self.assertEqual((profile / 'app').read_text(), 'preserve')
        self.assertTrue((unit / 'out/libfixture.rlib').exists())
        self.assertTrue((profile / 'build/fixture/out/value').exists())
        self.assertTrue((profile / 'incremental/fixture/state').exists())

    def test_legacy_layout_stays_when_it_is_the_newer_one_or_the_only_one(self):
        self.config = storage.DEFAULTS | {'cap_gib': 1, 'target_gib': 1, 'min_free_gib': 0}
        only = self.profile('target/only')
        mixed = self.profile('target/mixed')
        self.current_unit(mixed, 300)
        self.age_legacy(mixed, 100)
        busy = self.profile('target/busy')
        self.age_legacy(busy, 300)
        self.current_unit(busy, 100)
        with hygiene.exclusive(busy / '.cargo-lock'):
            result = self.sweep()
        self.assertEqual(result['superseded_layout_bytes'], 0)
        for profile in (only, mixed, busy):
            self.assertTrue((profile / 'deps/libfixture.rlib').exists())
            self.assertTrue((profile / '.fingerprint/fixture/lib.json').exists())

    def test_partial_incremental_plan_is_not_counted_again(self):
        profile = self.profile()
        (profile / 'incremental/runtime.so').write_bytes(b'x' * 4096)
        result = self.sweep(False)
        entry = result['profiles'][0]
        actions = entry['actions']
        self.assertEqual([a['kind'] for a in actions], ['incremental', 'intermediates'])
        self.assertLessEqual(result['planned_bytes'], result['bytes_before'])
        self.assertEqual(actions[1]['items'], 3)

    def test_kache_incremental_directory_counts_and_is_evicted_as_incremental(self):
        self.config = storage.DEFAULTS | {'incremental_cap_gib': 0, 'min_free_gib': 0}
        profile = self.profile()
        state = profile / 'incremental.kache-auto/v2/unit/state.bin'
        state.parent.mkdir(parents=True)
        state.write_bytes(b'x' * 8192)
        entry = self.sweep(False)['profiles'][0]
        self.assertGreaterEqual(entry['actions'][0]['bytes'], 8192)
        self.assertIn(str(profile / 'incremental.kache-auto'), entry['actions'][0]['paths'])
        self.sweep()
        self.assertFalse(state.exists())
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_idle_kache_units_go_without_pressure_and_recent_units_stay(self):
        self.config = storage.DEFAULTS | {'min_free_gib': 0}
        profile = self.profile()
        units = {}
        for name, age_hours in (('idle', 13), ('recent', 11)):
            units[name] = profile / 'incremental.kache-auto/v2' / name
            units[name].mkdir(parents=True)
            for file in ('unit.lock', 'state.bin'):
                (units[name] / file).write_bytes(b'x' * 8192)
                stamp = time.time() - age_hours * 3600
                os.utime(units[name] / file, (stamp, stamp))
            os.utime(units[name], (stamp, stamp))
        planned = self.sweep(False)
        self.assertEqual([a['kind'] for a in planned['profiles'][0]['actions']], ['idle-incremental'])
        self.assertEqual(planned['planned_bytes'], planned['idle_incremental_bytes'])
        self.sweep()
        self.assertFalse(units['idle'].exists())
        self.assertTrue(units['recent'].exists())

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

    def test_emergency_headroom_plans_more_than_minimum_reserve(self):
        profile = self.profile()
        incremental = storage.allocated_many([profile / 'incremental'])
        reserve = incremental * 5 // 4
        initial_free = reserve // 4
        self.config.update(cap_gib=1, target_gib=1, incremental_cap_gib=1,
                           min_free_gib=reserve / hygiene.GIB)
        usage = shutil._ntuple_diskusage(10**9, 10**9 - initial_free, initial_free)
        with patch.object(storage.shutil, 'disk_usage', return_value=usage):
            result = self.sweep(False)
        actions = result['profiles'][0]['actions']
        self.assertTrue(result['emergency_pressure'])
        self.assertGreater(result['free_target_bytes'], result['min_free_bytes'])
        self.assertEqual([a['kind'] for a in actions], ['incremental', 'intermediates'])
        self.assertGreaterEqual(initial_free + incremental, result['min_free_bytes'])
        self.assertLess(initial_free + incremental, result['free_target_bytes'])
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_pressure_and_stale_objects_are_not_double_counted(self):
        profile = self.profile()
        unit = 'fixture-0123456789abcdef'
        deps = profile / 'deps'
        self.objects(deps, unit, 'aaaaaaa', 300)
        self.objects(deps, unit, 'bbbbbbb', 200)
        (deps / f'lib{unit}.rlib').write_bytes(b'x')
        result = self.sweep(False)
        self.assertGreater(result['stale_object_bytes'], 0)
        self.assertGreater(result['pressure_phase_bytes'], 0)
        self.assertLess(result['planned_bytes'], result['stale_object_bytes'] + result['pressure_phase_bytes'])
        self.assertLessEqual(result['planned_bytes'], result['bytes_before'])
        self.assertTrue(result['retains_runtime_libraries_and_symlinks'])

    def test_emergency_uses_free_space_before_early_cleanup(self):
        self.profile()
        self.config.update(cap_gib=1, target_gib=1, incremental_cap_gib=1, min_free_gib=1)
        low = shutil._ntuple_diskusage(10 * hygiene.GIB, 10 * hygiene.GIB, hygiene.GIB // 4)
        recovered = shutil._ntuple_diskusage(10 * hygiene.GIB, 9 * hygiene.GIB, hygiene.GIB)
        with patch.object(storage.shutil, 'disk_usage', side_effect=itertools.chain([low], itertools.repeat(recovered))):
            result = self.sweep()
        self.assertTrue(result['emergency_pressure'])
        self.assertEqual(result['free_before'], hygiene.GIB // 4)
        self.assertEqual(result['free_target_bytes'], 6 * hygiene.GIB // 5)
        self.assertTrue(result['cleanup_target_unmet'])

    def test_ordinary_pressure_keeps_existing_reserve_target(self):
        profile = self.profile()
        incremental = storage.allocated_many([profile / 'incremental'])
        reserve = incremental * 2
        initial_free = reserve * 3 // 4
        self.config.update(cap_gib=1, target_gib=1, incremental_cap_gib=1,
                           min_free_gib=reserve / hygiene.GIB)
        usage = shutil._ntuple_diskusage(10**9, 10**9 - initial_free, initial_free)
        with patch.object(storage.shutil, 'disk_usage', return_value=usage):
            result = self.sweep(False)
        self.assertFalse(result['emergency_pressure'])
        self.assertEqual(result['free_target_bytes'], result['min_free_bytes'])
        self.assertEqual([a['kind'] for a in result['profiles'][0]['actions']], ['incremental'])

    def test_recent_profile_keeps_its_caches_under_ordinary_pressure(self):
        warm = self.profile('target/warm/debug')
        cold = self.profile('target/cold/debug')
        old = time.time() - 7200
        for path in [cold, *cold.iterdir()]:
            os.utime(path, (old, old), follow_symlinks=False)
        self.config.update(cap_gib=1, target_gib=1, incremental_cap_gib=1, warm_hours=1)
        reserve = 10 * hygiene.GIB
        self.config['min_free_gib'] = reserve / hygiene.GIB
        ordinary = shutil._ntuple_diskusage(100 * hygiene.GIB, 100 * hygiene.GIB - reserve * 3 // 4, reserve * 3 // 4)
        with patch.object(storage.shutil, 'disk_usage', return_value=ordinary):
            result = self.sweep()
        self.assertEqual(result['kept_warm'], [str(warm)])
        self.assertTrue((warm / 'incremental/fixture/state').exists())
        self.assertFalse((cold / 'incremental/fixture/state').exists())
        emergency = shutil._ntuple_diskusage(100 * hygiene.GIB, 100 * hygiene.GIB - reserve // 4, reserve // 4)
        with patch.object(storage.shutil, 'disk_usage', return_value=emergency):
            result = self.sweep()
        self.assertTrue(result['emergency_pressure'])
        self.assertEqual(result['kept_warm'], [])
        self.assertFalse((warm / 'incremental/fixture/state').exists())

    def test_emergency_preserves_leased_busy_and_runtime_outputs(self):
        kept = self.profile('target/idx-kept/debug')
        busy = self.profile('target/idx-busy/debug')
        idle = self.profile('target/idx-idle/debug')
        (idle / 'app').write_text('executable')
        (idle / 'deps/runtime.dylib').write_text('runtime')
        self.grant_build('build:idx-kept')
        self.config.update(cap_gib=1, target_gib=1, incremental_cap_gib=1, min_free_gib=1)
        usage = shutil._ntuple_diskusage(10**9, 10**9, 0)
        with patch.object(storage.shutil, 'disk_usage', return_value=usage):
            with hygiene.exclusive(busy / '.cargo-lock'):
                result = self.sweep()
        self.assertTrue(result['emergency_pressure'])
        self.assertEqual(result['pressure_skip_count'], 2)
        self.assertTrue(result['cleanup_target_unmet'])
        self.assertTrue((kept / 'deps/libfixture.rlib').exists())
        self.assertTrue((busy / 'deps/libfixture.rlib').exists())
        self.assertFalse((idle / 'deps/libfixture.rlib').exists())
        self.assertEqual((idle / 'app').read_text(), 'executable')
        self.assertEqual((idle / 'deps/runtime.dylib').read_text(), 'runtime')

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

    def grant_build(self, resource, ttl=3600):
        with lease.locked_state(self.leases) as state:
            lease.grant(state, [resource], 'fixture-builder', ttl, 'verification sequence')

    def test_a_running_test_keeps_its_outputs_under_emergency_pressure(self):
        kept = self.profile('target/idx-kept/debug')
        removed = self.profile('target/idx-other/debug')
        binary = kept / 'build/fixture/out/value'
        self.config['min_free_gib'] = 10**9
        with storage.pin_outputs(self.root / 'target/idx-kept', self.root):
            result = self.sweep()
            self.assertTrue(result['emergency_pressure'])
            self.assertTrue(binary.exists())
            self.assertFalse((removed / 'deps/libfixture.rlib').exists())
            entry = next(e for e in result['profiles'] if e['path'] == str(kept))
            self.assertIn('A test run uses', entry['skipped'])
        self.sweep()
        self.assertFalse(binary.exists())

    def test_the_pin_of_a_killed_test_run_protects_nothing(self):
        profile = self.profile()
        code = ('import sys, time; sys.path.insert(0, sys.argv[1]); import build_storage\n'
                'with build_storage.pin_outputs(sys.argv[2], sys.argv[3]):\n'
                "    print('held', flush=True); time.sleep(60)\n")
        process = subprocess.Popen([sys.executable, '-c', code, str(Path(__file__).parent), str(self.root / 'target'),
                                    str(self.root)], stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.stdout.close)
        self.addCleanup(process.kill)
        self.assertEqual(process.stdout.readline().strip(), 'held')
        self.sweep()
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())
        process.kill()
        process.wait(5)
        pins = self.leases / storage.RUNNING_TESTS
        self.sweep(apply=False)
        self.assertEqual(len(list(pins.iterdir())), 1)
        self.sweep()
        self.assertFalse((profile / 'deps/libfixture.rlib').exists())
        self.assertEqual(list(pins.iterdir()), [])

    def test_live_build_lease_preserves_matching_profile_but_keeps_its_accounting(self):
        kept = self.profile('target/idx-kept/debug')
        removed = self.profile('target/idx-other/debug')
        self.grant_build('build:idx-kept')
        result = self.sweep()
        self.assertTrue((kept / 'deps/libfixture.rlib').exists())
        self.assertFalse((removed / 'deps/libfixture.rlib').exists())
        entry = next(e for e in result['profiles'] if e['path'] == str(kept))
        self.assertIn('build:idx-kept', entry['skipped'])
        self.assertEqual(entry['actions'], [])
        self.assertGreater(entry['bytes'], 0)
        self.assertGreaterEqual(result['bytes_after'], storage.allocated_many([kept]))
        self.assertTrue(result['limits_unmet'])
        self.assertTrue(result['cleanup_target_unmet'])
        self.assertFalse(result['budget_coverage_unproven'])

    def test_absolute_build_directory_lease_protects_native_and_cross_target_profiles(self):
        kept = self.profile('target/idx-kept/debug')
        cross = self.profile('target/idx-kept/aarch64-apple-darwin/release')
        control = self.profile('target/idx-kept-other/debug')
        self.grant_build(f'build:{kept.parent}')
        result = self.sweep()
        for profile in [kept, cross]:
            self.assertTrue((profile / 'deps/libfixture.rlib').exists())
            entry = next(item for item in result['profiles'] if item['path'] == str(profile))
            self.assertIn(f'build:{kept.parent}', entry['skipped'])
            self.assertGreater(entry['bytes'], 0)
        self.assertFalse((control / 'deps/libfixture.rlib').exists())
        with lease.locked_state(self.leases) as state:
            state.pop(f'build:{kept.parent}')
        self.sweep()
        self.assertFalse((kept / 'deps/libfixture.rlib').exists())
        self.assertFalse((cross / 'deps/libfixture.rlib').exists())

    def test_absolute_profile_lease_does_not_protect_sibling_profiles(self):
        kept = self.profile('target/debug')
        control = self.profile('target/release')
        self.grant_build(f'build:{kept}')
        result = self.sweep()
        self.assertTrue((kept / 'deps/libfixture.rlib').exists())
        self.assertFalse((control / 'deps/libfixture.rlib').exists())
        self.assertTrue(result['limits_unmet'])

    def test_expired_and_unrelated_absolute_leases_allow_eviction(self):
        profile = self.profile('target/idx-kept/debug')
        self.grant_build(f'build:{profile.parent}', ttl=-1)
        self.grant_build(f'build:{self.root.parent / "other-workspace" / "target" / "idx-kept"}')
        result = self.sweep()
        self.assertFalse((profile / 'deps/libfixture.rlib').exists())
        self.assertGreater(result['removed_bytes'], 0)

    def test_expired_build_lease_allows_eviction(self):
        profile = self.profile('target/idx-expired/debug')
        self.grant_build('build:idx-expired', ttl=-1)
        result = self.sweep()
        self.assertFalse((profile / 'deps/libfixture.rlib').exists())
        self.assertGreater(result['removed_bytes'], 0)

    def test_leased_incremental_excess_reports_unmet_limit_without_aggregate_pressure(self):
        profile = self.profile('target/idx-kept/debug')
        self.config.update(cap_gib=1, target_gib=.8, incremental_cap_gib=0)
        self.grant_build('build:idx-kept')
        result = self.sweep()
        self.assertLess(result['bytes_after'], result['cap_bytes'])
        self.assertGreater(result['incremental_remaining_estimate'], 0)
        self.assertTrue(result['limits_unmet'])
        self.assertEqual(result['removed_bytes'], 0)
        self.assertTrue((profile / 'incremental/fixture/state').exists())

    def test_cross_target_profiles_share_the_matching_named_build_lease(self):
        kept = self.profile('target/idx-kept/aarch64-apple-darwin/release')
        control = self.profile('target/idx-kept-other/debug')
        self.grant_build('build:idx-kept')
        result = self.sweep()
        self.assertTrue((kept / 'deps/libfixture.rlib').exists())
        self.assertFalse((control / 'deps/libfixture.rlib').exists())
        self.assertIn('build:idx-kept', result['profiles'][0]['skipped'])

    def test_report_only_missing_registry_is_read_only_and_existing_lease_is_counted(self):
        profile = self.profile('target/idx-kept/debug')
        result = self.sweep(False)
        self.assertFalse(self.leases.exists())
        self.assertGreater(result['planned_bytes'], 0)
        self.grant_build('build:idx-kept')
        before = (self.leases / 'leases.json').read_bytes()
        result = self.sweep(False)
        self.assertEqual(result['planned_bytes'], 0)
        self.assertGreater(result['bytes_before'], 0)
        self.assertTrue(result['limits_unmet'])
        self.assertEqual((self.leases / 'leases.json').read_bytes(), before)
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_report_only_registry_without_lock_fails_closed_without_creating_one(self):
        self.profile('target/idx-kept/debug')
        self.leases.mkdir()
        (self.leases / 'leases.json').write_text('{}')
        result = self.sweep(False)
        self.assertIn('registry unavailable', result['profiles'][0]['skipped'])
        self.assertEqual(result['planned_bytes'], 0)
        self.assertFalse((self.leases / 'leases.lock').exists())

    def test_malformed_registry_fails_closed_without_rewriting_it(self):
        profile = self.profile('target/idx-kept/debug')
        self.leases.mkdir()
        for value in ['{broken', '[]', '{"build:idx-kept": {"expires": "tomorrow"}}',
                      '{"build:idx-kept": {"expires": NaN}}']:
            with self.subTest(value=value):
                path = self.leases / 'leases.json'
                path.write_text(value)
                result = self.sweep()
                self.assertIn('registry unavailable', result['profiles'][0]['skipped'])
                self.assertEqual(result['removed_bytes'], 0)
                self.assertTrue(result['limits_unmet'])
                self.assertEqual(path.read_text(), value)
                self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_busy_and_unreadable_registry_fail_closed(self):
        profile = self.profile('target/idx-kept/debug')
        with lease.locked_state(self.leases):
            result = self.sweep()
        self.assertIn('registry unavailable', result['profiles'][0]['skipped'])
        self.assertEqual(result['removed_bytes'], 0)
        (self.leases / 'leases.json').unlink()
        (self.leases / 'leases.json').mkdir()
        result = self.sweep()
        self.assertIn('registry unavailable', result['profiles'][0]['skipped'])
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_lease_acquired_after_accounting_is_rechecked_before_eviction(self):
        profile = self.profile('target/idx-late/debug')
        original = storage.ordered
        granted = False

        def order_and_grant(*args):
            nonlocal granted
            if not granted:
                self.grant_build('build:idx-late')
                granted = True
            return original(*args)

        with patch.object(storage, 'ordered', side_effect=order_and_grant):
            result = self.sweep()
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())
        self.assertEqual(result['removed_bytes'], 0)

    def test_lease_writer_cannot_grant_until_guarded_deletion_finishes(self):
        profile = self.profile('target/idx-race/debug')
        marker = profile / 'deps/libfixture.rlib'
        writer = '''
import sys
from pathlib import Path
import lease
print('waiting', flush=True)
with lease.locked_state(Path(sys.argv[1])) as state:
    assert not Path(sys.argv[2]).exists()
    lease.grant(state, ['build:idx-race'], 'writer', 60, 'after sweep')
print('granted', flush=True)
'''
        with storage.build_lease_guard(profile, self.root, apply=True) as reason:
            self.assertIsNone(reason)
            process = subprocess.Popen([sys.executable, '-c', writer, str(self.leases), str(marker)],
                                       cwd=Path(storage.__file__).parent, stdout=subprocess.PIPE,
                                       stderr=subprocess.PIPE, text=True)
            self.addCleanup(lambda: process.kill() if process.poll() is None else None)
            self.assertEqual(process.stdout.readline().strip(), 'waiting')
            self.assertIsNone(process.poll())
            hygiene.remove_cache(marker, self.root)
        stdout, stderr = process.communicate(timeout=10)
        self.assertEqual(process.returncode, 0, stderr)
        self.assertEqual(stdout.strip(), 'granted')
        self.assertIn('build:idx-race', json.loads((self.leases / 'leases.json').read_text()))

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
            storage.record_use(self.state, self.entries, ['test', '--', '--target=ignored'], config=self.config | {'worktree_sources': []})
            self.assertTrue(storage.receipt_path(self.state, main).exists())
            self.assertFalse(storage.receipt_path(self.state, aux).exists())
            storage.record_use(self.state, self.entries, ['bench', '--target=wasm32-unknown-unknown'], config=self.config | {'worktree_sources': []})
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
            with patch.dict(os.environ):
                os.environ.pop('KULUU_LEASE_DIR', None)
                self.assertEqual(storage.build_lease_directory(wt), source / '.git/kuluu-leases')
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

    def test_worker_target_below_the_build_directory_is_enrolled(self):
        (self.root / 'Cargo.toml').write_text('[workspace]\n')
        for name in ('target/debug', 'build/worker-1/target/debug', 'build/worker-1/frames'):
            (self.root / name).mkdir(parents=True)
        for name in ('target/debug', 'build/worker-1/target/debug'):
            (self.root / name / '.cargo-lock').touch()
        config = self.config | {'worktree_sources': []}
        with patch.object(storage, 'ROOT', self.root), patch.object(hygiene, 'cargo_roots', return_value=[]):
            entries, roots, _ = storage.discover(config)
        self.assertEqual(sorted(Path(e['path']).relative_to(self.root).as_posix() for e in entries),
                         ['build/worker-1/target/debug', 'target/debug'])
        self.assertEqual(len(roots), 2)

    def test_symlinked_build_directory_is_not_scanned(self):
        (self.root / 'Cargo.toml').write_text('[workspace]\n')
        (self.root / 'store/target/debug').mkdir(parents=True)
        (self.root / 'store/target/debug/.cargo-lock').touch()
        (self.root / 'build').mkdir()
        (self.root / 'build/tiered').symlink_to(self.root / 'store')
        self.assertEqual(storage.worker_targets(self.root), [])
        self.assertEqual(storage.worker_targets(self.root / 'absent'), [])

    def test_protected_target_profile_and_deep_child_survive_direct_apply(self):
        for index, suffix in enumerate(['', 'debug', 'debug/deps/libfixture.rlib']):
            with self.subTest(protected=suffix):
                self.entries.clear()
                target = f'target-protected-{index}'
                profile = self.profile(f'{target}/debug')
                control = self.profile(f'target-control-{index}/debug', rank=0)
                config = self.config | {'protected': [str(self.root / target / suffix)]}
                result = storage.sweep(self.entries, config=config, state=self.state, apply=True)
                self.assertTrue((profile / 'deps/libfixture.rlib').exists())
                self.assertFalse((control / 'deps/libfixture.rlib').exists())
                self.assertTrue(result['limits_unmet'])
                self.assertTrue(any('protected' in e['reason'].lower() for e in result['skipped']))

    def test_protected_skip_reports_unknown_coverage_without_observed_excess(self):
        profile = self.profile()
        config = self.config | {'protected': [str(profile)], 'cap_gib': 100, 'target_gib': 80}
        result = storage.sweep(self.entries, config=config, state=self.state, apply=True)
        self.assertTrue(result['budget_coverage_unproven'])
        self.assertTrue(result['limits_unmet'])
        self.assertLess(result['bytes_before'], result['cap_bytes'])
        self.assertTrue((profile / 'deps/libfixture.rlib').exists())

    def test_mandatory_legacy_protection_cannot_be_removed_by_configuration(self):
        # The paths come back resolved, and a host can keep this checkout behind a link.
        self.assertIn(Path('/Users/jon/src/ffxi').resolve(), storage.protected_paths({'protected': []}))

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
                self.assertTrue(any('bootstrap' in call.args[0] for call in run.call_args_list))
                storage.launchagent('remove', self.state)
                self.assertFalse(Path(result['installed']).exists())

    def test_install_replaces_an_agent_installed_under_the_old_name(self):
        response = subprocess.CompletedProcess([], 0, stdout='registered')
        directory = self.root / 'Library/LaunchAgents'
        directory.mkdir(parents=True)
        legacy = directory / 'com.kuluu.target-hygiene.plist'
        legacy.write_bytes(plistlib.dumps({'Label': 'com.kuluu.target-hygiene'}))
        with patch.object(storage.sys, 'platform', 'darwin'), patch.object(Path, 'home', return_value=self.root):
            with patch.object(storage.subprocess, 'run', return_value=response) as run:
                result = storage.launchagent('install', self.state)
        self.assertFalse(legacy.exists())
        self.assertEqual(plistlib.loads(Path(result['installed']).read_bytes())['ProgramArguments'][1].split('/')[-1],
                         'storage_hygiene.py')
        labels = [call.args[0][2].split('/')[-1] for call in run.call_args_list if call.args[0][1] == 'bootout']
        self.assertIn('com.kuluu.target-hygiene', labels)
        bootstrap = next(i for i, call in enumerate(run.call_args_list) if call.args[0][1] == 'bootstrap')
        legacy_stop = next(i for i, call in enumerate(run.call_args_list)
                           if call.args[0][1:3] == ['bootout', f'gui/{os.getuid()}/com.kuluu.target-hygiene'])
        self.assertGreater(legacy_stop, bootstrap)

    def test_new_state_name_links_to_the_directory_old_copies_use(self):
        old = self.root / 'artifacts/target-hygiene'
        old.mkdir(parents=True)
        (old / 'config.json').write_text('{}')
        self.assertEqual(storage.state_directory(self.root), old)
        new = storage.link_state(self.root)
        self.assertEqual(new, self.root / 'artifacts/storage-hygiene')
        self.assertEqual(os.readlink(new), 'target-hygiene')
        self.assertTrue((new / 'config.json').samefile(old / 'config.json'))
        self.assertEqual(storage.state_directory(self.root), new)
        with hygiene.exclusive(old / 'maintenance.lock', create=True):
            with self.assertRaises(hygiene.Busy), hygiene.exclusive(new / 'maintenance.lock'):
                pass

    def test_state_link_creates_the_old_directory_on_a_new_host(self):
        new = storage.link_state(self.root)
        self.assertTrue(new.is_symlink() and new.is_dir())
        self.assertFalse((self.root / 'artifacts/target-hygiene').is_symlink())

    def test_moved_state_directory_is_not_recreated_under_the_old_name(self):
        new = self.root / 'artifacts/storage-hygiene'
        new.mkdir(parents=True)
        self.assertEqual(storage.link_state(self.root), new)
        self.assertFalse(new.is_symlink())
        self.assertFalse((self.root / 'artifacts/target-hygiene').exists())

    def test_old_script_name_still_runs_the_same_front_door(self):
        shim = Path(__file__).with_name('target_hygiene.py')
        result = subprocess.run([sys.executable, str(shim), '--help'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0)
        self.assertIn('--no-artifacts', result.stdout)


@unittest.skipUnless(shutil.which('cargo') and shutil.which('git'), 'Git and Cargo required')
class SharedTargetEnrollment(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name).resolve()
        self.primary = self.base / 'primary'
        self.linked = self.base / 'linked'
        (self.primary / 'src').mkdir(parents=True)
        (self.primary / 'Cargo.toml').write_text('[package]\nname="shared-target-fixture"\nversion="0.0.0"\nedition="2021"\n[workspace]\n')
        (self.primary / 'src/main.rs').write_text('fn main() {}\n')
        subprocess.run(['git', 'init', '-q', str(self.primary)], check=True)
        subprocess.run(['cargo', 'generate-lockfile', '--offline'], cwd=self.primary, check=True, capture_output=True)
        subprocess.run(['git', '-C', str(self.primary), 'add', '.'], check=True)
        subprocess.run(['git', '-C', str(self.primary), '-c', 'user.name=Fixture',
                        '-c', 'user.email=fixture@example.invalid', '-c', 'core.hooksPath=/dev/null',
                        'commit', '-qm', 'fixture'], check=True)
        subprocess.run(['git', '-C', str(self.primary), 'worktree', 'add', '--detach', str(self.linked)], check=True, capture_output=True)
        self.config = storage.DEFAULTS | {'worktree_sources': [str(self.primary)], 'protected': []}
        self.state = self.base / 'state'
        self.target = self.primary / 'target'
        self.enterContext(patch.object(storage, 'ROOT', self.linked))
        self.enterContext(patch.object(hygiene, 'ROOT', self.linked))
        self.enterContext(patch.object(storage, 'PRIMARY', self.primary))
        self.enterContext(patch.dict(os.environ, {'CARGO_TARGET_DIR': str(self.target)}))
        os.environ.pop('CARGO_BUILD_BUILD_DIR', None)

    def profile(self, target):
        p = target / 'debug'
        p.mkdir(parents=True)
        (p / '.cargo-lock').touch()
        return p

    def test_real_shared_primary_environment_enrolls_owner_and_usage(self):
        profile = self.profile(self.target)
        entries, roots, skipped = storage.discover(self.config, ['check'])
        self.assertIn(self.target, roots)
        self.assertEqual(next(e['owner'] for e in entries if e['path'] == str(profile)), str(self.primary))
        self.assertFalse(skipped)
        storage.record_use(self.state, entries, ['check'], config=self.config)
        self.assertEqual(storage.read_json(storage.receipt_path(self.state, profile), {})['path'], str(profile))

    def test_shared_policy_run_applies_fixture_cleanup_and_records_owner_usage(self):
        profile = self.profile(self.target)
        marker = profile / 'deps/intermediate'
        marker.parent.mkdir();marker.write_text('disposable fixture cache')
        config = self.config | {'cap_gib': 0, 'target_gib': 0, 'min_free_gib': 0}
        result = storage.run(apply=True, arguments=['check'], state=self.state, overrides=config)
        self.assertFalse(marker.exists())
        self.assertEqual(result['profiles'][0]['owner'], str(self.primary))
        self.assertEqual(storage.read_json(storage.receipt_path(self.state, profile), {})['path'], str(profile))
        self.assertTrue((self.state / 'latest.json').is_file())
        # A zero cap cannot be met where the retained profile directory itself has allocated blocks (ext4).
        self.assertFalse(result['budget_coverage_unproven'])
        self.assertEqual(sum(p.stat().st_blocks for p in self.target.rglob('*') if p.is_file()), 0)

    def test_real_shared_primary_cli_override_records_only_selected_profile(self):
        unused = self.profile(self.target)
        selected = self.profile(self.target / 'idx-shared')
        args = ['check', '--target-dir', str(selected.parent), '--', '--target-dir', '/outside']
        entries, roots, skipped = storage.discover(self.config, args)
        self.assertIn(selected.parent, roots)
        self.assertEqual(next(e['owner'] for e in entries if e['path'] == str(selected)), str(self.primary))
        storage.record_use(self.state, entries, args, config=self.config)
        self.assertTrue(storage.receipt_path(self.state, selected).is_file())
        self.assertFalse(storage.receipt_path(self.state, unused).exists())
        self.assertFalse(skipped)

    def test_distinct_empty_registered_build_root_does_not_hide_target_usage(self):
        selected = self.profile(self.target)
        os.environ['CARGO_BUILD_BUILD_DIR'] = str(self.linked / 'target-build')
        entries, _, skipped = storage.discover(self.config, ['check'])
        storage.record_use(self.state, entries, ['check'], config=self.config)
        self.assertTrue(storage.receipt_path(self.state, selected).exists())
        self.assertFalse(skipped)

    def test_distinct_registered_build_and_target_profiles_keep_exact_usage_receipts(self):
        target_profile = self.profile(self.target)
        build_profile = self.profile(self.linked / 'target-build')
        os.environ['CARGO_BUILD_BUILD_DIR'] = str(build_profile.parent)
        entries, _, skipped = storage.discover(self.config, ['check'])
        owners = {entry['path']: entry['owner'] for entry in entries}
        self.assertEqual(owners[str(target_profile)], str(self.primary))
        self.assertEqual(owners[str(build_profile)], str(self.linked))
        with patch.object(storage.time, 'time', return_value=42.0):
            storage.record_use(self.state, entries, ['check'], config=self.config)
        for profile in [target_profile, build_profile]:
            self.assertEqual(storage.read_json(storage.receipt_path(self.state, profile), {}),
                             {'path': str(profile), 'last_used': 42.0})
        self.assertFalse(skipped)

    def test_default_cargo_roots_does_not_accept_external_owner_without_enrollment(self):
        with self.assertRaisesRegex(ValueError, 'eligible workspace'):
            hygiene.cargo_roots(['check'])

    def test_protected_descendant_discovery_preserves_cache_and_unrelated_cleanup(self):
        profile = self.profile(self.target)
        protected = profile / 'deps/keep'
        protected.parent.mkdir();protected.write_text('protected fixture')
        control = self.profile(self.primary / 'target-other')
        removable = control / 'deps/remove'
        removable.parent.mkdir();removable.write_text('eligible fixture')
        config = self.config | {'protected': [str(protected)], 'cap_gib': 0, 'target_gib': 0, 'min_free_gib': 0}
        entries, roots, skipped = storage.discover(config, ['check'])
        self.assertNotIn(self.target, roots)
        self.assertEqual([entry['path'] for entry in entries], [str(control)])
        result = storage.sweep(entries, config=config, state=self.state, apply=True, skipped=skipped)
        self.assertEqual(protected.read_text(), 'protected fixture')
        self.assertFalse(removable.exists())
        self.assertTrue(result['budget_coverage_unproven'])
        stale = [{'path': str(profile), 'owner': str(self.primary), 'rank': 2}]
        storage.record_use(self.state, stale, ['check'], config=config)
        self.assertFalse(storage.receipt_path(self.state, profile).exists())

    def test_unregistered_external_and_foreign_workspace_remain_refused(self):
        for args, reason in [(['check', '--target-dir', str(self.base / 'outside')], 'below'),
                             (['check', '--manifest-path', str(self.primary / 'Cargo.toml')], 'different workspace')]:
            with self.subTest(args=args), self.assertRaisesRegex(ValueError, reason):
                storage.discover(self.config, args)

    def test_shared_target_symlink_is_refused(self):
        self.profile(self.target)
        alias = self.primary / 'target-alias'
        alias.symlink_to(self.target, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, 'symlink'):
            storage.discover(self.config, ['check', '--target-dir', str(alias)])
        with patch.dict(os.environ, {'CARGO_TARGET_DIR': str(alias)}):
            with self.assertRaisesRegex(ValueError, 'symlink'):
                storage.discover(self.config, ['check'])

    def test_protected_shared_target_never_enrolls_or_records_usage(self):
        profile = self.profile(self.target)
        entries, roots, skipped = storage.discover(self.config | {'protected': [str(self.target)]}, ['check'])
        self.assertFalse(entries)
        self.assertFalse(roots)
        self.assertTrue(any('protected' in e['reason'].lower() for e in skipped))
        storage.record_use(self.state, entries, ['check'], config=self.config)
        self.assertFalse(storage.receipt_path(self.state, profile).exists())


@unittest.skipUnless(shutil.which('cargo'), 'Cargo required')
class CargoRebuild(unittest.TestCase):
    def test_cold_rebuild_preserves_runnable_output_and_other_profile_reuse(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            self.enterContext(patch.object(storage, 'ROOT', root))
            self.enterContext(patch.dict(os.environ, {'KULUU_LEASE_DIR': str(root / 'leases')}))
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


class LinkedWorktreePointer(unittest.TestCase):
    def test_pointer_root_finds_the_main_checkout_without_git(self):
        with tempfile.TemporaryDirectory() as temp:
            main = Path(temp).resolve() / 'main'
            work = Path(temp).resolve() / 'work'
            work.mkdir()
            (work / '.git').write_text(f'gitdir: {main}/.git/worktrees/work\n')
            self.assertEqual(storage.pointer_root(work), main)
            (work / '.git').write_text('gitdir: ../main/.git/worktrees/work\n')
            self.assertEqual(storage.pointer_root(work).resolve(), main)
            (work / '.git').write_text('gitdir: /elsewhere/modules/x\n')
            self.assertIsNone(storage.pointer_root(work))
            self.assertIsNone(storage.pointer_root(main))


if __name__ == '__main__':
    unittest.main()
