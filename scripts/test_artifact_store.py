import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import patch

import artifact_store as store


class ArtifactStore(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name).resolve()
        self.artifacts = root / 'artifacts'
        self.artifacts.mkdir()
        self.volumes = {}
        tiers = []
        for name in ('first', 'second'):
            mount = root / name
            (mount / 'store').mkdir(parents=True)
            self.volumes[name] = True
            tiers.append({'name': name, 'mount': str(mount), 'root': str(mount / 'store')})
        self.tiers = tiers
        self.enterContext(patch.object(store, 'ARTIFACTS', self.artifacts))
        self.enterContext(patch.object(store, 'DEFAULT_TIERS', tiers))
        self.enterContext(patch.object(store, 'mounted', lambda mount: self.volumes[Path(mount).name]))
        self.enterContext(patch.object(store, 'tracked_names', lambda: set()))
        self.enterContext(patch.object(store, 'lease_conflict', lambda name: None))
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

    def test_adopt_indexes_an_existing_link(self):
        remote = Path(self.tiers[1]['mount']) / 'old' / 'case'
        (remote / 'sub').mkdir(parents=True)
        (remote / 'sub' / 'data').write_bytes(b'z')
        (self.artifacts / 'case').symlink_to(remote)
        entry = store.adopt('case')
        self.assertEqual(entry['tiers'], {'second': str(remote)})
        store.replicate('case', 'first')
        self.assertEqual(sorted(store.load_entry('case')['tiers']), ['first', 'second'])


if __name__ == '__main__':
    unittest.main()
