import contextlib
import json
import os
import plistlib
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest import mock

import offload_artifacts as offload


class OffloadTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name).resolve()
        self.artifacts = root / 'artifacts'
        self.artifacts.mkdir()
        self.sidecar = root / 'sidecar'
        self.sidecar.mkdir()
        self.source = self.artifacts / 'case'
        self.source.mkdir()
        (self.source / 'data').write_bytes(b'original')
        self.patches = [mock.patch.object(offload, 'ARTIFACTS', self.artifacts),
                        mock.patch.object(offload, 'SIDECAR', self.sidecar),
                        mock.patch.object(offload, 'volume', return_value={'uuid': 'test'}),
                        mock.patch.object(offload, 'lease_snapshot', side_effect=lambda *args: contextlib.nullcontext({})),
                        mock.patch.object(offload, 'check_open_handles')]
        for p in self.patches:
            p.start()
            self.addCleanup(p.stop)

    @staticmethod
    def copy_command(source, dest):
        shutil.copytree(source, dest, copy_function=shutil.copy2)

    def test_volume_identity_without_optional_mounted_field(self):
        self.patches[2].stop()
        info = {'MountPoint': str(self.sidecar), 'VolumeUUID': 'abc'}
        with mock.patch.object(offload.subprocess, 'run') as diskutil:
            diskutil.return_value.stdout = plistlib.dumps(info)
            with self.assertRaisesRegex(RuntimeError, 'not a distinct mounted filesystem'):
                offload.volume('abc')
            with self.assertRaisesRegex(RuntimeError, 'mount point or UUID'):
                offload.volume('wrong')
            diskutil.return_value.stdout = plistlib.dumps({**info, 'Mounted': False})
            with self.assertRaisesRegex(RuntimeError, 'mount point or UUID'):
                offload.volume('abc')
            diskutil.return_value.stdout = plistlib.dumps({**info, 'MountPoint': '/other'})
            with self.assertRaisesRegex(RuntimeError, 'mount point or UUID'):
                offload.volume('abc')

    def test_plan_is_read_only(self):
        result = offload.run(self.source, 'test', 'plan')
        self.assertEqual(result['bytes'], 8)
        self.assertFalse((self.sidecar / 'kuluu-artifacts').exists())
        self.assertTrue(self.source.is_dir())

    def test_verified_copy_and_commit_keep_rollback(self):
        with mock.patch.object(offload, 'copy_tree', side_effect=self.copy_command):
            offload.run(self.source, 'test', 'prepare')
        result = offload.run(self.source, 'test', 'commit')
        self.assertTrue(self.source.is_symlink())
        self.assertEqual((self.source / 'data').read_bytes(), b'original')
        self.assertEqual((Path(result['rollback']) / 'data').read_bytes(), b'original')

    def test_changed_source_refuses_commit(self):
        with mock.patch.object(offload, 'copy_tree', side_effect=self.copy_command):
            offload.run(self.source, 'test', 'prepare')
        (self.source / 'data').write_bytes(b'changed')
        with self.assertRaisesRegex(RuntimeError, 'changed'):
            offload.run(self.source, 'test', 'commit')
        self.assertFalse(self.source.is_symlink())
        self.assertFalse((self.artifacts / 'case.offload-rollback').exists())

    def test_link_failure_restores_original(self):
        with mock.patch.object(offload, 'copy_tree', side_effect=self.copy_command):
            offload.run(self.source, 'test', 'prepare')
        with mock.patch.object(offload.os, 'symlink', side_effect=OSError('failed')):
            with self.assertRaises(OSError):
                offload.run(self.source, 'test', 'commit')
        self.assertEqual((self.source / 'data').read_bytes(), b'original')
        self.assertFalse((self.artifacts / 'case.offload-rollback').exists())

    def test_refuses_nested_symlink_and_hardlink(self):
        os.symlink('/tmp', self.source / 'link')
        with self.assertRaisesRegex(RuntimeError, 'symlink'):
            offload.manifest(self.source)
        (self.source / 'link').unlink()
        os.link(self.source / 'data', self.source / 'second')
        with self.assertRaisesRegex(RuntimeError, 'hard-linked'):
            offload.manifest(self.source)

    def test_open_handles_abort_before_copy(self):
        with mock.patch.object(offload, 'check_open_handles', side_effect=RuntimeError('open')):
            with self.assertRaisesRegex(RuntimeError, 'open'):
                offload.run(self.source, 'test', 'prepare')
        self.assertFalse((self.sidecar / 'kuluu-artifacts').exists())

    def registry(self):
        self.patches[3].stop()
        directory = self.sidecar / 'leases'
        directory.mkdir()
        (directory / 'leases.lock').touch()
        resource = 'artifact:' + str(self.source)
        record = {'owner': 'tester', 'expires': 99999999999}
        registry = directory / 'leases.json'
        registry.write_text(json.dumps({resource: record}))
        return directory, registry, resource, record

    def test_owned_lease_and_inventory_are_required(self):
        directory, registry, resource, record = self.registry()
        with mock.patch.object(offload.lease, 'lease_dir', return_value=directory):
            with self.assertRaisesRegex(RuntimeError, 'owned artifact lease'):
                with offload.lease_snapshot(self.source, 'wrong'):
                    pass
            other = {'account:other': {'expires': 99999999999, 'owner': 'other'}}
            registry.write_text(json.dumps({resource: record, **other}))
            inventory = directory / 'review.json'
            inventory.write_text(json.dumps({'source': str(self.source), 'leases': other,
                                             'unrelated': list(other)}))
            with offload.lease_snapshot(self.source, 'tester', inventory) as snapshot:
                self.assertIn(resource, snapshot)
            other['new'] = {'expires': 99999999999, 'owner': 'new'}
            registry.write_text(json.dumps({resource: record, **other}))
            with self.assertRaisesRegex(RuntimeError, 'inventory does not match'):
                with offload.lease_snapshot(self.source, 'tester', inventory):
                    pass

    def test_copy_releases_registry_lock_and_changed_lease_refuses(self):
        directory, registry, resource, record = self.registry()
        def copy_and_change(source, dest):
            with (directory / 'leases.lock').open('rb') as lock:
                import fcntl
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                registry.write_text(json.dumps({resource: record, 'new': {'owner': 'x', 'expires': 99999999999}}))
                fcntl.flock(lock, fcntl.LOCK_UN)
            self.copy_command(source, dest)
        with mock.patch.object(offload.lease, 'lease_dir', return_value=directory):
            with mock.patch.object(offload, 'copy_tree', side_effect=copy_and_change):
                with self.assertRaisesRegex(RuntimeError, 'review live leases'):
                    offload.run(self.source, 'test', 'prepare', owner='tester')
        self.assertTrue(self.source.is_dir())

    def test_destination_outside_sidecar_refused(self):
        with self.assertRaisesRegex(RuntimeError, 'below Sidecar'):
            offload.run(self.source, 'test', 'plan', target=self.artifacts / 'elsewhere')

    def test_walk_error_is_not_silenced(self):
        def failed_walk(root, followlinks, onerror):
            onerror(PermissionError('directory inaccessible'))
            yield
        with mock.patch.object(offload.os, 'walk', side_effect=failed_walk):
            with self.assertRaisesRegex(PermissionError, 'directory inaccessible'):
                offload.manifest(self.source)

    def test_nested_mount_refused(self):
        nested = self.source / 'nested'
        nested.mkdir()
        ismount = os.path.ismount
        with mock.patch.object(offload.os.path, 'ismount', side_effect=lambda path: path == nested or ismount(path)):
            with self.assertRaisesRegex(RuntimeError, 'nested filesystem'):
                offload.manifest(self.source)

    def test_metadata_change_refuses_commit(self):
        with mock.patch.object(offload, 'copy_tree', side_effect=self.copy_command):
            offload.run(self.source, 'test', 'prepare')
        (self.source / 'data').chmod(0o600)
        with self.assertRaisesRegex(RuntimeError, 'changed'):
            offload.run(self.source, 'test', 'commit')


if __name__ == '__main__':
    unittest.main()
