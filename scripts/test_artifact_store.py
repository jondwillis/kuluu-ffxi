import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest
from unittest import mock
from unittest.mock import patch

import artifact_store as store

REAL_LEASE_CONFLICT = store.lease_conflict


class StoreCase(unittest.TestCase):
    """One host with two tiers, an artifacts directory, and a build directory."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name).resolve()
        self.artifacts = root / 'artifacts'
        self.artifacts.mkdir()
        self.build = root / 'build'
        self.build.mkdir()
        self.volumes = {}
        tiers = []
        for name in ('first', 'second'):
            mount = root / name
            (mount / 'store').mkdir(parents=True)
            self.volumes[name] = True
            tiers.append({'name': name, 'mount': str(mount), 'root': str(mount / 'store')})
        self.tiers = tiers
        self.enterContext(patch.object(store, 'ARTIFACTS', self.artifacts))
        self.enterContext(patch.object(store, 'WORKTREE_ARTIFACTS', self.artifacts))
        self.enterContext(patch.object(store, 'BUILD', self.build))
        self.enterContext(patch.object(store, 'DEFAULT_TIERS', tiers))
        self.enterContext(patch.object(store, 'mounted', lambda mount: self.volumes[Path(mount).name]))
        self.enterContext(patch.object(store, 'tracked_names', lambda: set()))
        self.enterContext(patch.object(store, 'lease_conflict', lambda name, owner=None: None))
        self.enterContext(patch.object(store, 'open_handles', lambda path: False))
        for name in ('first', 'second'):
            store.init_tier(name)

    def make(self, name='case', size=2048):
        directory = self.artifacts / name
        (directory / 'sub').mkdir(parents=True)
        (directory / 'sub' / 'data').write_bytes(b'x' * size)
        (directory / 'script.sh').write_text('#!/bin/sh\n')
        (directory / 'script.sh').chmod(0o755)
        (directory / 'link').symlink_to('sub/data')
        old = time.time() - 30 * 86400
        for path in [directory, *directory.rglob('*')]:
            os.utime(path, (old, old), follow_symlinks=False)
        return directory


class ArtifactStore(StoreCase):
    def test_offload_replaces_directory_with_link_and_frees_the_source(self):
        self.make()
        entry = store.offload('case', 'first')
        link = self.artifacts / 'case'
        self.assertTrue(link.is_symlink())
        self.assertEqual((link / 'sub' / 'data').read_bytes(), b'x' * 2048)
        self.assertEqual(entry['tiers'], {'first': str(Path(self.tiers[0]['root']) / 'case')})
        self.assertFalse((self.artifacts / 'case.offloading').exists())

    def test_active_directory_is_refused(self):
        directory = self.make()
        (directory / 'sub' / 'data').write_bytes(b'new')
        with self.assertRaisesRegex(RuntimeError, 'active within'):
            store.offload('case', 'first')
        self.assertFalse(directory.is_symlink())

    def test_unmounted_tier_is_refused_and_never_written(self):
        self.make()
        self.volumes['first'] = False
        with self.assertRaisesRegex(RuntimeError, 'not mounted'):
            store.offload('case', 'first')
        self.assertFalse((Path(self.tiers[0]['root']) / 'case').exists())

    def test_replaced_marker_blocks_the_tier(self):
        self.make()
        (Path(self.tiers[0]['root']) / store.MARKER).write_text('other\n')
        with self.assertRaisesRegex(RuntimeError, 'marker does not match'):
            store.offload('case', 'first')

    def test_a_host_without_a_recorded_id_is_told_to_run_init_and_init_keeps_the_marker(self):
        self.make()
        marker = Path(self.tiers[0]['root']) / store.MARKER
        before = marker.read_text()
        (store.index_dir() / 'config.json').unlink()
        with self.assertRaisesRegex(RuntimeError, 'no recorded id for the first tier'):
            store.offload('case', 'first')
        store.init_tier('first')
        self.assertEqual(marker.read_text(), before)
        store.offload('case', 'first')

    def test_corrupt_copy_keeps_the_source(self):
        directory = self.make()
        real = store.rsync
        def corrupt(source, destination):
            real(source, destination)
            (destination / 'sub' / 'data').write_bytes(b'y' * 2048)
        with patch.object(store, 'rsync', corrupt):
            with self.assertRaisesRegex(RuntimeError, 'does not match'):
                store.offload('case', 'first')
        self.assertFalse(directory.is_symlink())
        self.assertTrue((Path(self.tiers[0]['root']) / 'case.partial').exists())

    def test_failover_between_tiers_and_missing_volumes(self):
        self.make()
        store.offload('case', 'first')
        store.replicate('case', 'second')
        link = self.artifacts / 'case'
        self.volumes['first'] = False
        report = store.relink()
        self.assertEqual(report['relinked'], ['case'])
        self.assertEqual(os.readlink(link), str(Path(self.tiers[1]['root']) / 'case'))
        self.assertEqual((link / 'sub' / 'data').read_bytes(), b'x' * 2048)
        self.volumes['second'] = False
        report = store.relink()
        self.assertIn('case', report['unavailable'])
        self.assertEqual(store.status()['dangling'], ['case'])
        self.volumes['first'] = True
        self.assertEqual(store.relink()['relinked'], ['case'])
        self.assertTrue(link.exists())

    def test_fetch_restores_a_local_directory_with_modes(self):
        self.make()
        store.offload('case', 'first')
        store.fetch('case')
        local = self.artifacts / 'case'
        self.assertFalse(local.is_symlink())
        self.assertTrue(os.access(local / 'script.sh', os.X_OK))
        self.assertTrue((local / 'link').is_symlink())

    def test_interrupted_copy_resumes_from_its_partial_directory(self):
        source = self.make()
        partial = Path(self.tiers[0]['root']) / 'case.partial'
        (partial / 'sub').mkdir(parents=True)
        marker = partial / 'sub' / 'data'
        marker.write_bytes(b'x' * 2048)
        mtime = (source / 'sub' / 'data').stat().st_mtime
        os.utime(marker, (mtime, mtime))
        inode = marker.stat().st_ino
        store.offload('case', 'first')
        self.assertEqual((Path(self.tiers[0]['root']) / 'case' / 'sub' / 'data').stat().st_ino, inode)

    def test_source_change_during_copy_leaves_a_partial_and_no_index_entry(self):
        directory = self.make()
        real = store.rsync
        def writer(source, destination):
            real(source, destination)
            (directory / 'sub' / 'data').write_bytes(b'changed')
        with patch.object(store, 'rsync', writer):
            with self.assertRaisesRegex(RuntimeError, 'changed during the copy'):
                store.offload('case', 'first')
        root = Path(self.tiers[0]['root'])
        self.assertTrue((root / 'case.partial').exists())
        self.assertFalse((root / 'case').exists())
        self.assertIsNone(store.load_entry('case'))
        self.assertFalse(directory.is_symlink())
        os.utime(directory / 'sub' / 'data', (1, 1))
        store.offload('case', 'first')
        self.assertEqual((self.artifacts / 'case' / 'sub' / 'data').read_bytes(), b'changed')

    def test_archive_round_trip_and_replicate(self):
        directory = self.make()
        before = store.manifest_of(directory)
        entry = store.archive('case', 'first')
        archive_path = Path(self.tiers[0]['root']) / 'case.tar.zst'
        self.assertEqual(entry['format'], 'tar.zst')
        self.assertTrue(archive_path.is_file())
        self.assertFalse((Path(self.tiers[0]['root']) / ('case.tar.zst' + store.PARTIAL)).exists())
        self.assertTrue(directory.is_symlink())
        self.assertEqual(directory.resolve(), archive_path.resolve())
        store.replicate('case', 'second')
        self.assertTrue((Path(self.tiers[1]['root']) / 'case.tar.zst').is_file())
        self.volumes['first'] = False
        self.assertEqual(store.relink()['relinked'], ['case'])
        self.assertEqual(directory.resolve(), (Path(self.tiers[1]['root']) / 'case.tar.zst').resolve())
        store.fetch('case')
        self.assertFalse(directory.is_symlink())
        self.assertEqual(store.comparable(store.manifest_of(directory)), store.comparable(before))
        self.assertEqual(os.stat(directory / 'script.sh').st_mode & 0o777, before['script.sh']['mode'])
        self.assertEqual(sorted(p.name for p in self.artifacts.iterdir() if p.name != '.index'), ['case'])

    def test_archive_accepts_a_hard_link(self):
        directory = self.make()
        os.link(directory / 'sub' / 'data', directory / 'sub' / 'twin')
        old = time.time() - 30 * 86400
        for path in [directory, *directory.rglob('*')]:
            os.utime(path, (old, old), follow_symlinks=False)
        store.archive('case', 'first')
        store.fetch('case')
        self.assertEqual((directory / 'sub' / 'twin').read_bytes(), (directory / 'sub' / 'data').read_bytes())

    def test_archive_refuses_a_directory_that_changes_while_packing(self):
        directory = self.make()
        real = store.pack
        def writer(source, target):
            real(source, target)
            (directory / 'sub' / 'data').write_bytes(b'changed')
        with patch.object(store, 'pack', writer):
            with self.assertRaisesRegex(RuntimeError, 'changed while it was packed'):
                store.archive('case', 'first')
        root = Path(self.tiers[0]['root'])
        self.assertEqual([p.name for p in root.iterdir() if p.name.startswith('case')], [])
        self.assertFalse(directory.is_symlink())
        self.assertIsNone(store.load_entry('case'))

    def small_plan(self):
        real = store.plan
        return patch.object(store, 'plan', lambda **kw: real(min_bytes=0, **kw))

    def test_tier_until_reports_an_unavailable_tier_without_raising(self):
        self.make()
        self.volumes['first'] = False
        result = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=1, minutes=5)
        self.assertIn('not mounted', result['unavailable'])
        self.assertFalse((self.artifacts / 'case').is_symlink())

    def test_tier_until_plans_without_changing_anything_and_archives_when_applied(self):
        self.make('one')
        self.make('two')
        with self.small_plan():
            planned = store.tier_until(2 ** 60, apply=False, tier_name='first', idle_hours=0, jobs=1, minutes=5)
            self.assertEqual(sorted(planned['directories']), ['one', 'two'])
            self.assertFalse((self.artifacts / 'one').is_symlink())
            done = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=2, minutes=5)
        self.assertEqual(done['archived'], 2)
        self.assertEqual(done['failed'], [])
        self.assertTrue((self.artifacts / 'one').is_symlink() and (self.artifacts / 'two').is_symlink())

    def worker(self, name, age_hours=48):
        directory = self.build / name
        (directory / 'frames').mkdir(parents=True)
        (directory / 'frames' / 'f.png').write_bytes(b'p' * 512)
        old = time.time() - age_hours * 3600
        for path in [directory, *directory.rglob('*')]:
            os.utime(path, (old, old), follow_symlinks=False)
        return directory

    def test_idle_worker_directories_move_to_artifacts_and_stay_reachable(self):
        self.worker('survey-131d-w22')
        self.worker('implement-c262-w3', age_hours=1)
        self.worker('implement-c262')
        (self.worker('impl-cfg-w70') / 'target').mkdir()
        self.worker('game-installs')
        self.assertEqual(store.stage_workers(apply=False), ['survey-131d-w22'])
        self.assertFalse((self.build / 'survey-131d-w22').is_symlink())
        self.assertEqual(store.stage_workers(), ['survey-131d-w22'])
        link = self.build / 'survey-131d-w22'
        self.assertTrue(link.is_symlink())
        self.assertEqual((link / 'frames' / 'f.png').read_bytes(), b'p' * 512)
        self.assertTrue((self.artifacts / 'build-survey-131d-w22').is_dir())
        self.assertIsNone(store.eligible('build-survey-131d-w22', idle_hours=6, tracked=set()))
        for kept in ('implement-c262-w3', 'implement-c262', 'impl-cfg-w70', 'game-installs'):
            self.assertFalse((self.build / kept).is_symlink(), kept)

    def test_archive_drops_a_dead_worker_socket_and_keeps_a_live_one(self):
        import socket
        directory = self.artifacts / 'build-impl-w1'
        directory.mkdir()
        (directory / 'log').write_text('x')
        short = Path(tempfile.mkdtemp(dir='/tmp'))
        dead = socket.socket(socket.AF_UNIX)
        dead.bind(str(short / 'ag.sock'))
        dead.close()
        (short / 'ag.sock').rename(directory / 'ag.sock')
        self.assertEqual(store.drop_dead_sockets(directory), [])
        self.assertFalse((directory / 'ag.sock').exists())
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(str(short / 'live.sock'))
            server.listen()
            self.assertEqual(store.drop_dead_sockets(short), [str(short / 'live.sock')])

    def test_archive_checks_build_and_retired_worktree_directories_for_sockets(self):
        for name in ('build-impl-w1', 'worktree-archive-impl-w1'):
            directory = self.artifacts / name
            directory.mkdir()
            (directory / 'log').write_text('x')
            with patch.object(store, 'tier_named', return_value={}), \
                    patch.object(store, 'write_blocked', return_value=None), \
                    patch.object(store, 'eligible', return_value=None), \
                    patch.object(store, 'ssh_tier', return_value=None), \
                    patch.object(store, 'drop_dead_sockets', return_value=['live.sock']) as probe:
                with self.assertRaisesRegex(RuntimeError, 'still listens'):
                    store.archive(name)
            probe.assert_called_once_with(directory)

    def test_drop_dead_sockets_drops_an_unread_fifo_and_keeps_a_read_one(self):
        directory = self.artifacts / 'build-impl-w2'
        directory.mkdir()
        os.mkfifo(directory / 'cmd.fifo')
        self.assertEqual(store.drop_dead_sockets(directory), [])
        self.assertFalse((directory / 'cmd.fifo').exists())
        os.mkfifo(directory / 'kp.fifo')
        reader = os.open(directory / 'kp.fifo', os.O_RDONLY | os.O_NONBLOCK)
        try:
            self.assertEqual(store.drop_dead_sockets(directory), [str(directory / 'kp.fifo')])
        finally:
            os.close(reader)

    def test_a_worker_named_in_a_live_lease_stays(self):
        self.worker('implement-c5c6-w9')
        with patch.object(store, 'lease_conflict', lambda name, owner=None: 'slot:paired-1'):
            self.assertEqual(store.stage_workers(), [])

    def retired(self, name, size=512, age_hours=48, target=False):
        directory = self.build / 'worktree-archive' / name / 'build' / 'impl-w1'
        directory.mkdir(parents=True)
        (directory / 'f.png').write_bytes(b'p' * size)
        if target:
            (directory.parent / 'target').mkdir()
        old = time.time() - age_hours * 3600
        for path in [self.build / 'worktree-archive' / name, *(self.build / 'worktree-archive' / name).rglob('*')]:
            os.utime(path, (old, old), follow_symlinks=False)

    def test_retired_entries_stage_largest_first_and_keep_a_link(self):
        self.retired('small', 100)
        self.retired('big', 5000)
        self.retired('fresh', 9000, age_hours=1)
        self.retired('built', 9000, target=True)
        self.retired('live-branch', 9000)
        with patch.object(store, 'live_worktree_names', lambda: {'live-branch'}), \
                patch.object(store, 'open_handles', lambda path: None):
            self.assertEqual(store.stage_retired(apply=False, idle_hours=6), ['big', 'small'])
            self.assertFalse((self.build / 'worktree-archive' / 'big').is_symlink())
            self.assertEqual(store.stage_retired(idle_hours=6), ['big', 'small'])
        link = self.build / 'worktree-archive' / 'big'
        self.assertTrue(link.is_symlink())
        self.assertEqual((link / 'build' / 'impl-w1' / 'f.png').read_bytes(), b'p' * 5000)
        self.assertTrue((self.artifacts / 'worktree-archive-big').is_dir())
        for kept in ('fresh', 'built', 'live-branch'):
            self.assertFalse((self.build / 'worktree-archive' / kept).is_symlink(), kept)

    def test_retired_entry_with_a_lease_or_open_handle_stays(self):
        self.retired('leased')
        self.retired('held')
        with patch.object(store, 'live_worktree_names', lambda: set()), \
                patch.object(store, 'lease_conflict', lambda name, owner=None: 'slot:x' if name == 'leased' else None), \
                patch.object(store, 'open_handles', lambda path: 'vim pid 1' if path.name == 'held' else None):
            self.assertEqual(store.stage_retired(), [])

    def test_tier_until_archives_staged_retired_entries(self):
        self.retired('old-branch')
        with self.small_plan(), patch.object(store, 'live_worktree_names', lambda: set()), \
                patch.object(store, 'open_handles', lambda path: None):
            planned = store.tier_until(2 ** 60, apply=False, tier_name='first', idle_hours=0, jobs=1, minutes=5)
            self.assertEqual(planned['retired_entries'], 1)
            done = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=1, minutes=5)
        self.assertEqual((done['staged_retired'], done['archived']), (1, 1))
        self.assertTrue((self.artifacts / 'worktree-archive-old-branch').is_symlink())
        self.assertTrue((self.build / 'worktree-archive' / 'old-branch').is_symlink())

    def test_tier_until_archives_staged_worker_directories(self):
        self.worker('survey-131d-w22')
        with self.small_plan():
            planned = store.tier_until(2 ** 60, apply=False, tier_name='first', idle_hours=0, jobs=1, minutes=5)
            self.assertEqual(planned['worker_directories'], 1)
            done = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=1, minutes=5)
        self.assertEqual((done['staged_workers'], done['archived']), (1, 1))
        self.assertTrue((self.artifacts / 'build-survey-131d-w22').is_symlink())
        self.assertTrue((self.build / 'survey-131d-w22').is_symlink())

    def test_tier_until_stops_starting_directories_after_its_deadline(self):
        self.make('one')
        with self.small_plan(), patch.object(store.time, 'monotonic', side_effect=[0, 10 ** 9, 10 ** 9]):
            done = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=1, minutes=1)
        self.assertEqual(done['archived'], 0)
        self.assertFalse((self.artifacts / 'one').is_symlink())

    def test_tier_until_reports_a_busy_store(self):
        self.make()
        with store.store_lock(), self.small_plan():
            result = store.tier_until(2 ** 60, apply=True, tier_name='first', idle_hours=0, jobs=1, minutes=5)
        self.assertIn('another artifact_store', result['unavailable'])


class StoreLockWait(unittest.TestCase):
    def test_lock_waits_for_a_holder_then_refuses_after_the_bound(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(store, 'ARTIFACTS', Path(temp)):
                with store.store_lock():
                    with patch.object(store.time, 'sleep'):
                        with self.assertRaisesRegex(RuntimeError, 'waited 0.2 s'):
                            with store.store_lock(0.2):
                                pass
                with store.store_lock(1):
                    pass

    def test_lock_acquires_once_the_holder_releases_inside_the_wait(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(store, 'ARTIFACTS', Path(temp)):
                holder = store.store_lock()
                holder.__enter__()
                released = []

                def release(_seconds):
                    if not released:
                        released.append(True)
                        holder.__exit__(None, None, None)

                with patch.object(store.time, 'sleep', release):
                    with store.store_lock(30):
                        pass
                self.assertTrue(released)


class SharedCase(StoreCase):
    """Two hosts share the first tier; each has its own artifacts directory and local index."""

    def setUp(self):
        super().setUp()
        self.enterContext(patch.object(store, 'SHARED_TIER', 'first'))
        self.root = Path(self.tiers[0]['root'])
        self.other = Path(self.temp.name).resolve() / 'other-artifacts'
        self.other.mkdir()

    def on_other_host(self):
        patcher = patch.object(store, 'ARTIFACTS', self.other)
        patcher.start()
        self.addCleanup(patcher.stop)
        store.init_tier('first')


class OpenHandles(unittest.TestCase):
    HUNG = ("lsof: WARNING: can't stat() smbfs file system /Volumes/Kuluu\n"
            '      Output information may be incomplete.\n      assuming "dev=36000032" from mount table\n')

    def handles(self, stdout, stderr):
        result = store.lsof_deadline.Result(stdout, stderr, 1)
        with patch.object(store.lsof_deadline, 'lsof', lambda *a, **k: result), patch.object(store.time, 'sleep'):
            return store.open_handles(Path('/local'))

    def test_a_hung_share_warning_does_not_hide_the_answer(self):
        self.assertIsNone(self.handles('', self.HUNG))
        self.assertEqual(self.handles('COMMAND PID\ntail 42 x\n', self.HUNG), 'tail pid 42')

    def test_any_other_warning_still_refuses(self):
        with self.assertRaisesRegex(RuntimeError, 'permission'):
            self.handles('', self.HUNG + 'lsof: permission denied\n')


class SshUpload(SharedCase):
    """The first tier has an ssh host; a local shell stands in for the remote one."""

    def setUp(self):
        super().setUp()
        config = store.load_config()
        config['tiers'][0]['ssh'] = 'mini'
        store.save_config(config)
        self.commands, self.cut = [], []
        self.enterContext(patch.object(store, 'remote', self.remote))
        self.enterContext(patch.object(store, 'UPLOAD_RETRY_SECONDS', 0))
        self.enterContext(patch.object(store, 'OUTBOX_RESERVE', 0))

    def remote(self, host, command, stdin=subprocess.DEVNULL):
        self.commands.append(command)
        if 'cat >> ' in command and self.cut:
            limit = self.cut.pop(0)
            subprocess.run(['sh', '-c', command], input=os.read(stdin.fileno(), limit), check=True)
            return subprocess.CompletedProcess(command, 255, b'', b'connection lost')
        return subprocess.run(['sh', '-c', command], stdin=stdin, capture_output=True)

    def outbox(self):
        return sorted(p.name for p in (self.artifacts / '.index' / 'outbox').iterdir())

    def stored(self):
        return sorted(p.name for p in self.root.iterdir() if p.name.startswith('case'))

    def test_archive_resumes_after_lost_connections_and_round_trips(self):
        directory = self.make()
        before = store.manifest_of(directory)
        self.cut = [40, 30]
        entry = store.archive('case', 'first')
        self.assertEqual(sum('cat >> ' in c for c in self.commands), 3)
        self.assertEqual(entry['archive_sha256'], store.hash_file(self.root / 'case.tar.zst'))
        self.assertEqual((self.stored(), self.outbox()), (['case.tar.zst'], []))
        store.fetch('case')
        self.assertEqual(store.comparable(store.manifest_of(directory)), store.comparable(before))

    def test_a_stalled_upload_keeps_the_source_and_the_next_run_resumes_it(self):
        directory = self.make()
        self.cut = [40] + [0] * 20
        with self.assertRaisesRegex(RuntimeError, 'stalled at 40 of'):
            store.archive('case', 'first')
        self.assertFalse(directory.is_symlink())
        self.assertEqual(self.outbox(), ['case.tar.zst'])
        self.cut = []
        with patch.object(store, 'pack', side_effect=AssertionError('packed again')):
            store.archive('case', 'first')
        self.assertTrue(directory.is_symlink())
        self.assertEqual((self.stored(), self.outbox()), (['case.tar.zst'], []))

    def test_a_corrupt_upload_is_refused_and_the_source_stays(self):
        directory = self.make()
        real = self.remote

        def corrupt(host, command, stdin=subprocess.DEVNULL):
            result = real(host, command, stdin)
            if 'cat >> ' in command:
                partial = next(self.root.glob('case*' + store.PARTIAL))
                partial.write_bytes(b'?' + partial.read_bytes()[1:])
            return result
        with patch.object(store, 'remote', corrupt):
            with self.assertRaisesRegex(RuntimeError, 'hash mismatch'):
                store.archive('case', 'first')
        self.assertFalse(directory.is_symlink())
        self.assertEqual(self.stored(), [])

    def test_a_host_without_the_marker_receives_nothing(self):
        self.make()
        real = self.remote

        def unmounted(host, command, stdin=subprocess.DEVNULL):
            return real(host, command.replace(store.MARKER, 'absent'), stdin)
        with patch.object(store, 'remote', unmounted):
            with self.assertRaisesRegex(RuntimeError, 'marker does not match'):
                store.archive('case', 'first')
        self.assertEqual(self.stored(), [])

    def test_archive_and_publish_work_while_the_mount_is_gone(self):
        directory = self.make()
        self.make('other')
        self.volumes['first'] = False
        with patch.object(store, 'tier_available', side_effect=AssertionError('used the mount')):
            store.archive('case', 'first')
            store.publish('other')
        self.assertTrue(directory.is_symlink())
        self.volumes['first'] = True
        self.assertTrue(store.shared_has('case') and store.shared_has('other'))
        self.assertFalse((self.root / '.index' / 'share.lock.owner').exists())
        store.fetch('case')
        self.assertFalse(directory.is_symlink())

    def test_archive_retires_a_published_match_and_keeps_a_changed_directory(self):
        directory = self.make()
        store.publish('case')
        self.commands.clear()
        store.archive('case', 'first')
        self.assertTrue(directory.is_symlink())
        self.assertFalse(any('cat >> ' in c for c in self.commands))
        changed = self.make('changed')
        store.publish('changed')
        old = time.time() - 30 * 86400
        (changed / 'late').write_text('new')
        for path in (changed / 'late', changed):
            os.utime(path, (old, old))
        with self.assertRaisesRegex(RuntimeError, 'differs from its published archive'):
            store.archive('changed', 'first')
        self.assertFalse(changed.is_symlink())

    def test_finder_files_do_not_block_an_archive_but_a_real_change_does(self):
        real = self.remote

        def while_uploading(write):
            def run(host, command, stdin=subprocess.DEVNULL):
                if 'cat >> ' in command:
                    write()
                return real(host, command, stdin)
            return patch.object(store, 'remote', run)
        directory = self.make()
        (directory / 'sub' / '.DS_Store').write_bytes(b'opened today')
        with while_uploading(lambda: (directory / '.DS_Store').write_bytes(b'layout')):
            store.archive('case', 'first')
        self.assertTrue(directory.is_symlink())
        other = self.make('other')
        with while_uploading(lambda: (other / 'sub' / 'data').write_bytes(b'changed')):
            with self.assertRaisesRegex(RuntimeError, 'changed while it was uploaded'):
                store.archive('other', 'first')
        self.assertFalse(other.is_symlink())

    def test_an_archive_that_already_arrived_is_not_sent_again(self):
        directory = self.make()
        with patch.object(store.SshTier, 'share', side_effect=RuntimeError('lost')), \
                patch.object(store.Path, 'unlink', lambda *a, **k: None):
            with self.assertRaisesRegex(RuntimeError, 'lost'):
                store.archive('case', 'first')
        self.commands.clear()
        store.archive('case', 'first')
        self.assertFalse(any('cat >> ' in c for c in self.commands))
        self.assertTrue(directory.is_symlink())

    def test_publish_uploads_and_keeps_the_local_copy(self):
        directory = self.make()
        store.publish('case')
        self.assertTrue(any('cat >> ' in c for c in self.commands))
        self.assertFalse(directory.is_symlink())
        self.assertTrue(store.shared_has('case'))


class SharedIndex(SharedCase, ArtifactStore):
    def test_publish_keeps_the_local_copy_and_lists_it_in_the_shared_index(self):
        directory = self.make()
        before = store.manifest_of(directory)
        entry = store.publish('case')
        self.assertFalse(directory.is_symlink())
        self.assertTrue((self.root / 'case.tar.zst').is_file())
        self.assertTrue((self.root / '.index' / 'case.json').is_file())
        self.assertEqual(entry['origin_host'], store.socket.gethostname())
        self.assertIn('published', entry)
        self.assertTrue(store.shared_has('case'))
        self.assertEqual(store.comparable(store.shared_manifest('case')), store.comparable(before))
        self.assertIsNone(store.load_entry('case'))

    def test_publish_refuses_a_directory_without_files(self):
        (store.ARTIFACTS / 'hollow' / 'sub').mkdir(parents=True)
        with self.assertRaisesRegex(RuntimeError, 'holds no files'):
            store.publish('hollow')
        self.assertFalse(store.shared_has('hollow'))

    def test_publish_from_a_worktree_reads_the_worktree_artifacts(self):
        worktree = Path(self.temp.name).resolve() / 'worktree-artifacts'
        directory = worktree / 'case'
        directory.mkdir(parents=True)
        (directory / 'frame').write_bytes(b'x')
        with patch.object(store, 'WORKTREE_ARTIFACTS', worktree):
            entry = store.publish('case')
        self.assertEqual(entry['files'], 1)
        self.assertTrue(store.shared_has('case'))

    def test_main_runs_publish_under_a_wait_and_prints_one_summary_line(self):
        self.make()
        out, err = io.StringIO(), io.StringIO()
        with patch('sys.stdout', out), patch('sys.stderr', err):
            code = store.main(['--wait', '3', 'publish', 'case'])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out.getvalue())[0]['name'], 'case')
        self.assertRegex(err.getvalue().strip(), r'^published case: \d+ files, \d+ bytes to the first tier$')

    def test_main_publishes_while_an_offload_sweep_holds_the_store_lock(self):
        self.make()
        out, err = io.StringIO(), io.StringIO()
        with store.store_lock(), patch('sys.stdout', out), patch('sys.stderr', err):
            code = store.main(['--wait', '0', 'publish', 'case'])
        self.assertEqual(code, 0, err.getvalue())
        self.assertTrue(store.shared_has('case'))

    def test_main_takes_wait_after_the_publish_subcommand(self):
        self.make()
        seen = []
        with patch.object(store, 'publish', lambda name, replace=False, wait_seconds=None: seen.append(wait_seconds) or {'name': name, 'files': 0, 'archive_bytes': 0, 'sha256': ''}), \
                patch('sys.stdout', io.StringIO()):
            self.assertEqual(store.main(['publish', 'case', '--wait', '7']), 0)
            self.assertEqual(store.main(['--wait', '9', 'publish', 'case']), 0)
        self.assertEqual(seen, [7.0, 9.0])

    def test_publish_ignores_idle_age_and_size(self):
        directory = self.make()
        (directory / 'sub' / 'data').write_bytes(b'fresh')
        store.publish('case')
        self.assertTrue(store.shared_has('case'))

    def test_publish_refuses_credentials_leases_links_and_repeats(self):
        self.make('network')
        with self.assertRaisesRegex(RuntimeError, 'not publishable'):
            store.publish('network')
        directory = self.make()
        (directory / 'sub' / 'w3-creds.json').write_text('{}')
        with self.assertRaisesRegex(RuntimeError, 'login files.*w3-creds.json'):
            store.publish('case')
        (directory / 'sub' / 'w3-creds.json').unlink()
        with patch.object(store, 'lease_conflict', lambda name, owner=None: 'trial-slot'):
            with self.assertRaisesRegex(RuntimeError, 'live lease'):
                store.publish('case')
        store.publish('case')
        with self.assertRaisesRegex(RuntimeError, 'already published'):
            store.publish('case')
        store.publish('case', replace=True)
        (self.artifacts / 'gone').symlink_to(self.root)
        with self.assertRaisesRegex(RuntimeError, 'not a local directory'):
            store.publish('gone')
        stranded = self.artifacts.parent / '.claude/worktrees/w9/artifacts/kept'
        stranded.mkdir(parents=True)
        with self.assertRaisesRegex(RuntimeError, f'no directory .*found it in {stranded}'):
            store.publish('kept')
        self.assertFalse((self.root / 'network.tar.zst').exists())

    def test_tier_lock_excludes_by_exclusive_create_and_takes_over_a_stale_holder(self):
        root = Path(tempfile.mkdtemp())
        owner = store.shared_index(root) / 'share.lock.owner'
        with store.tier_lock(root):
            self.assertTrue(owner.exists())
            with self.assertRaisesRegex(RuntimeError, 'holds the shared index lock'):
                with store.tier_lock(root, wait_seconds=0):
                    pass
        self.assertFalse(owner.exists())
        owner.write_text('{"host": "gone"}')
        old = time.time() - store.SHARE_LOCK_STALE_SECONDS - 5
        os.utime(owner, (old, old))
        with store.tier_lock(root, wait_seconds=0):
            self.assertIn(store.socket.gethostname(), owner.read_text())

    def test_tier_lock_stays_fresh_while_held_and_keeps_a_lock_another_host_took(self):
        root = Path(tempfile.mkdtemp())
        owner = store.shared_index(root) / 'share.lock.owner'
        with mock.patch.object(store, 'SHARE_LOCK_REFRESH_SECONDS', 0.05):
            with store.tier_lock(root):
                old = time.time() - store.SHARE_LOCK_STALE_SECONDS - 5
                os.utime(owner, (old, old))
                deadline = time.monotonic() + 5
                while time.time() - owner.stat().st_mtime > store.SHARE_LOCK_STALE_SECONDS:
                    self.assertLess(time.monotonic(), deadline, 'the holder did not refresh the lock')
                    time.sleep(0.01)
                owner.write_text('{"host": "other"}')
            self.assertEqual(owner.read_text(), '{"host": "other"}')

    def test_lease_conflict_passes_the_owner_s_own_leases(self):
        import lease
        directory = Path(tempfile.mkdtemp())
        later = time.time() + 600
        (directory / 'leases.json').write_text(json.dumps({
            'active:impl-w9': {'owner': 'impl-w9', 'note': 'artifacts/case', 'expires': later}}))
        with patch.object(lease, 'lease_dir', lambda: directory):
            self.assertEqual(REAL_LEASE_CONFLICT('case'), 'active:impl-w9')
            self.assertIsNone(REAL_LEASE_CONFLICT('case', 'impl-w9'))
            self.assertEqual(REAL_LEASE_CONFLICT('case', 'impl-w2'), 'active:impl-w9')

    def test_lease_conflict_passes_the_active_lease_named_for_the_owner(self):
        import lease
        directory = Path(tempfile.mkdtemp())
        (directory / 'leases.json').write_text(json.dumps({
            'active:impl-w9': {'owner': 'session-x', 'note': 'artifacts/case', 'expires': time.time() + 600}}))
        with patch.object(lease, 'lease_dir', lambda: directory):
            self.assertIsNone(REAL_LEASE_CONFLICT('case', 'impl-w9'))
            self.assertEqual(REAL_LEASE_CONFLICT('case', 'impl-w2'), 'active:impl-w9')

    def test_publish_refuses_a_directory_that_changes_while_packing(self):
        directory = self.make()
        real = store.pack
        def writer(source, target):
            real(source, target)
            (directory / 'sub' / 'data').write_bytes(b'changed')
        with patch.object(store, 'pack', writer):
            with self.assertRaisesRegex(RuntimeError, 'changed while it was packed'):
                store.publish('case')
        self.assertFalse(store.shared_has('case'))
        self.assertEqual([p.name for p in self.root.iterdir() if p.name.startswith('case')], [])

    def test_second_host_fetches_a_published_directory_with_hash_verification(self):
        directory = self.make()
        before = store.manifest_of(directory)
        store.publish('case')
        self.on_other_host()
        self.assertTrue(store.shared_has('case'))
        store.fetch('case')
        fetched = self.other / 'case'
        self.assertFalse(fetched.is_symlink())
        self.assertEqual(store.comparable(store.manifest_of(fetched)), store.comparable(before))
        self.assertTrue(os.access(fetched / 'script.sh', os.X_OK))
        with self.assertRaisesRegex(RuntimeError, 'already a local directory'):
            store.fetch('case')

    def test_fetch_refuses_a_corrupt_archive(self):
        self.make()
        store.publish('case')
        archive = self.root / 'case.tar.zst'
        archive.write_bytes(archive.read_bytes() + b'x')
        self.on_other_host()
        with self.assertRaisesRegex(RuntimeError, 'recorded hash'):
            store.fetch('case')
        self.assertFalse((self.other / 'case').exists())

    def test_fetch_of_an_unknown_name_is_refused(self):
        self.on_other_host()
        with self.assertRaisesRegex(RuntimeError, 'not in the shared index'):
            store.fetch('nothing')

    def test_share_index_copies_local_entries_without_moving_archives(self):
        self.make()
        store.archive('case', 'first')
        (self.root / '.index' / 'case.json').unlink()  # an entry written before the shared index existed
        report = store.share_index()
        self.assertEqual(report['shared'], ['case'])
        self.assertEqual(store.share_index()['present'], ['case'])
        self.on_other_host()
        store.fetch('case')
        self.assertEqual((self.other / 'case' / 'sub' / 'data').read_bytes(), b'x' * 2048)

    def test_archive_lists_the_directory_in_the_shared_index(self):
        self.make()
        entry = store.archive('case', 'first')
        self.assertEqual(store.shared_entry('case')['archive_sha256'], entry['archive_sha256'])

    def test_archive_replaces_an_unindexed_archive_left_by_a_failed_run(self):
        self.make()
        with patch.object(store, 'share_entry', side_effect=OSError(5, 'Input/output error')):
            with self.assertRaises(OSError):
                store.archive('case', 'first')
        self.assertTrue((self.artifacts / 'case').is_dir())
        self.assertIsNone(store.shared_entry('case'))
        entry = store.archive('case', 'first')
        self.assertEqual(store.shared_entry('case')['archive_sha256'], entry['archive_sha256'])

    def test_archive_retires_a_published_directory_that_still_matches(self):
        self.make()
        published = store.publish('case')
        entry = store.archive('case', 'first')
        self.assertEqual(entry['archive_sha256'], published['archive_sha256'])
        self.assertTrue((self.artifacts / 'case').is_symlink())

    def test_archive_keeps_a_published_directory_that_changed(self):
        self.make()
        store.publish('case')
        late = self.artifacts / 'case' / 'late.txt'
        late.write_text('new')
        old = time.time() - 30 * 86400
        for path in (late, late.parent):
            os.utime(path, (old, old))
        with self.assertRaisesRegex(RuntimeError, 'differs from its published archive'):
            store.archive('case', 'first')
        self.assertTrue((self.artifacts / 'case').is_dir())

    def test_shared_root_override_serves_a_host_without_a_mount(self):
        self.make()
        store.publish('case')
        self.volumes['first'] = False
        self.assertFalse(store.shared_has('case'))
        with patch.dict(os.environ, {'KULUU_ARTIFACT_SHARED_ROOT': str(self.root)}):
            self.assertTrue(store.shared_has('case'))
        with patch.dict(os.environ, {'KULUU_ARTIFACT_SHARED_ROOT': str(self.root / 'nowhere')}):
            self.assertFalse(store.shared_has('case'))


class Evidence(SharedCase):
    """Cited evidence paths: the durability check for scorecard rows and the read-only locate route."""

    def setUp(self):
        super().setUp()
        self.main = self.artifacts.parent
        self.worktree = self.main / '.claude/worktrees/impl-w1'
        (self.main / 'docs').mkdir()
        (self.main / 'docs/obs.json').write_text('{}')

    def problems(self, text):
        return store.durability_problems(text, self.main)

    def test_cited_paths_drop_sections_line_numbers_and_punctuation(self):
        text = ('docs/obs.json#cases.a; frames artifacts/case/sub/data, ./build/w1/x.png. '
                'see scripts/x.py:12 and docs/obs.json:40 (kuluu-next-2jj0.17) /tmp/a/build/b.')
        self.assertEqual(store.cited_paths(text), ['docs/obs.json', 'artifacts/case/sub/data', 'build/w1/x.png',
                                                    'docs/obs.json', '/tmp/a/build/b'])

    def test_text_without_paths_and_durable_paths_pass(self):
        self.make()
        for text in ('kuluu-next-2jj0.17', 'commit 51b30938c, reference pin 4cb22de1', 'REVIEW.md section 2',
                     'docs/obs.json#cases.galka', 'artifacts/case/sub/data and artifacts/case/{link,script.sh}',
                     'docs/*.json', '/Volumes/Kuluu/src/xi-ref-audio', 'target/debug/kuluu sha b7f0114a'):
            self.assertEqual(self.problems(text), [], text)

    def test_scratch_worktree_and_absent_paths_are_refused(self):
        self.make()
        cited = [path for path, _ in self.problems(
            f'build/w1/f/ref.png; .claude/worktrees/impl-w1/build/impl-w1/a.png; {self.worktree}/artifacts/x/b.png; '
            f'/Volumes/Kuluu/src/kuluu/.claude/worktrees/impl-w2/build/o/k.png; {self.main}/build/w1/c.png; '
            'docs/missing.json; artifacts/case/sub/missing; artifacts/nowhere/a.png')]
        self.assertEqual(cited, ['build/w1/f/ref.png', '.claude/worktrees/impl-w1/build/impl-w1/a.png',
                                 f'{self.worktree}/artifacts/x/b.png',
                                 '/Volumes/Kuluu/src/kuluu/.claude/worktrees/impl-w2/build/o/k.png',
                                 f'{self.main}/build/w1/c.png', 'docs/missing.json', 'artifacts/case/sub/missing',
                                 'artifacts/nowhere/a.png'])

    def test_an_artifact_in_the_shared_index_or_the_local_index_passes(self):
        self.make('old')
        store.archive('old', 'first')
        self.assertEqual(self.problems('artifacts/old/sub/data'), [])
        self.make()
        store.publish('case')
        self.on_other_host()
        self.assertEqual(self.problems('artifacts/case/sub/data'), [])

    def test_an_artifact_only_in_the_worktree_names_the_worktree_and_the_index_state(self):
        (self.worktree / 'artifacts/impl-w1').mkdir(parents=True)
        [(_, reason)] = store.durability_problems('artifacts/impl-w1/a.png', self.worktree)
        self.assertIn(f'only in {self.worktree}/artifacts/impl-w1', reason)
        self.volumes['first'] = False
        [(_, reason)] = store.durability_problems('artifacts/impl-w1/a.png', self.worktree)
        self.assertIn('shared index is not reachable', reason)

    def test_evidence_dir_links_the_worktree_to_the_main_checkout(self):
        (self.worktree / 'artifacts').mkdir(parents=True)
        out = io.StringIO()
        with patch.object(store.build_storage, 'ROOT', self.worktree), patch('sys.stdout', out):
            self.assertEqual(store.main(['evidence-dir', '--actor', 'impl-w1']), 0)
        self.assertEqual(out.getvalue().strip(), str(self.artifacts / 'impl-w1'))
        self.assertEqual((self.worktree / 'artifacts/impl-w1').resolve(), self.artifacts / 'impl-w1')
        out, err = io.StringIO(), io.StringIO()
        with patch.dict(os.environ, {'BEADS_ACTOR': ''}), patch('sys.stdout', out), patch('sys.stderr', err):
            self.assertEqual(store.main(['evidence-dir']), 1)
        self.assertEqual(out.getvalue(), '')
        self.assertIn('BEADS_ACTOR', err.getvalue())

    def test_evidence_dir_in_a_worker_worktree_ignores_the_inherited_coordinator_name(self):
        tree = Path('/repo/.claude/worktrees/impl-w1')
        self.assertEqual(store.evidence_actor('impl', tree), 'impl-w1')
        self.assertEqual(store.evidence_actor('impl-w1', tree), 'impl-w1')
        self.assertEqual(store.evidence_actor('survey', tree), 'survey')
        self.assertEqual(store.evidence_actor('impl', Path('/repo')), 'impl')

    def test_locate_finds_a_live_worktree_and_a_retired_one(self):
        live = self.worktree / 'build/impl-w1/f.png'
        live.parent.mkdir(parents=True)
        live.write_bytes(b'x')
        found = store.locate('.claude/worktrees/impl-w1/build/impl-w1/f.png')
        self.assertEqual((found['status'], found['path']), ('here', str(live)))
        self.assertEqual(store.locate('build/impl-w1/f.png')['path'], str(live))
        retired = self.build / store.RETIRED / 'impl-w2/build/impl-w2/g.png'
        retired.parent.mkdir(parents=True)
        retired.write_bytes(b'x')
        found = store.locate(f'/Volumes/Kuluu/src/kuluu/.claude/worktrees/impl-w2/build/impl-w2/g.png')
        self.assertEqual((found['status'], found['path']), ('here', str(retired)))

    def test_locate_names_the_store_entry_to_fetch(self):
        retired = self.make(f'{store.RETIRED}-impl-w3')
        (retired / 'build').mkdir()
        (retired / 'sub').rename(retired / 'build/impl-w3')
        old = time.time() - 30 * 86400
        for path in [retired, *retired.rglob('*')]:
            os.utime(path, (old, old), follow_symlinks=False)
        store.archive(f'{store.RETIRED}-impl-w3', 'first')
        found = store.locate('.claude/worktrees/impl-w3/build/impl-w3/data')
        self.assertEqual((found['status'], found['name']), ('archived', f'{store.RETIRED}-impl-w3'))
        self.assertIn('fetch worktree-archive-impl-w3', '\n'.join(store.locate_lines(found)))
        self.make('case')
        store.publish('case')
        shutil.rmtree(self.artifacts / 'case')  # the hosts share a parent here, so only the other copy may exist
        self.on_other_host()
        with patch.object(store.socket, 'gethostname', lambda: 'mini'):
            found = store.locate('artifacts/case/sub/data')
            self.assertEqual((found['status'], found['name'], found['path']),
                             ('shared', 'case', str(self.other / 'case/sub/data')))
            self.assertIn('the other host', store.locate_lines(found)[0])
        found = store.locate('build/impl-w3/data')
        self.assertEqual((found['status'], found['name']), ('shared', f'{store.RETIRED}-impl-w3'))

    def test_locate_reports_a_missing_path_with_the_places_searched(self):
        found = store.locate('build/impl-w9/none.png')
        self.assertEqual(found['status'], 'missing')
        self.assertIn(str(self.build / store.RETIRED / '*' / 'build/impl-w9/none.png'), found['searched'])
        self.volumes['first'] = False
        found = store.locate('build/impl-w9/none.png')
        self.assertIn('not reachable', found['shared_index'])
        with patch('sys.stdout', io.StringIO()) as out:
            self.assertEqual(store.main(['locate', 'build/impl-w9/none.png']), 1)
        self.assertIn('mount Kuluu', out.getvalue())


if __name__ == '__main__':
    unittest.main()
