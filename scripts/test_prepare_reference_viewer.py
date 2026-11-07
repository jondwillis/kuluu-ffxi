"""Synthetic host-only staging checks; no installed game assets or clients are accessed."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location('prepare_viewer', Path(__file__).with_name('prepare-reference-viewer.py'))
VIEWER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VIEWER)


class PrepareViewerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.game = self.root / 'source-game'
        self.game.mkdir()
        self.viewer = self.root / 'source-viewer'
        dictionary = self.viewer / 'data/dic/entryz.dic'
        dictionary.parent.mkdir(parents=True)
        dictionary.write_bytes(b'synthetic dictionary')
        self.output = self.root / 'prepared'
        dlls = {'FFXiMain.dll': b'October main', 'FFXi.dll': b'October core'}
        for name, data in dlls.items():
            (self.game / name).write_bytes(data)
        self.addCleanup(patch.stopall)
        patch.object(VIEWER, 'EXPECTED_DLLS', {name: VIEWER.digest(data) for name, data in dlls.items()}).start()
        patch.object(VIEWER, 'DICTIONARY_SIZE', dictionary.stat().st_size).start()
        patch.object(VIEWER, 'DICTIONARY_SHA256', VIEWER.digest(dictionary.read_bytes())).start()
        for name in ['USER', 'SYS', 'TEMP', 'Tools', 'ToolsEU', 'ToolsUS', 'ROM', 'ROM2', 'sound', 'sound9', 'mov']:
            directory = self.game / name
            directory.mkdir()
            (directory / 'sample').write_bytes(name.encode())
        (self.game / 'unknown-root-file.cfg').write_bytes(b'private copy')

    def prepare(self, output=None):
        return VIEWER.prepare(self.game, self.viewer, output or self.output)

    def test_private_copies_immutable_links_empty_temp_and_manifest(self):
        before = {str(p.relative_to(self.game)): p.read_bytes() for p in self.game.rglob('*') if p.is_file()}
        result = self.prepare()
        self.assertEqual(Path(result['game']), self.output / 'game')
        self.assertFalse(result['runtime_isolation'])
        self.assertFalse((self.output / 'game').is_symlink())
        for name in ['USER', 'SYS', 'Tools', 'ToolsEU', 'ToolsUS']:
            target = self.output / 'game' / name
            self.assertFalse(target.is_symlink())
            self.assertEqual((target / 'sample').read_bytes(), name.encode())
            self.assertNotEqual((target / 'sample').stat().st_ino, (self.game / name / 'sample').stat().st_ino)
        self.assertEqual(list((self.output / 'game/TEMP').iterdir()), [])
        for name in ['ROM', 'ROM2', 'sound', 'sound9', 'mov']:
            self.assertTrue((self.output / 'game' / name).is_symlink())
            self.assertEqual((self.output / 'game' / name).resolve(), self.game / name)
        copied = self.output / 'game/unknown-root-file.cfg'
        self.assertFalse(copied.is_symlink())
        self.assertEqual(copied.read_bytes(), b'private copy')
        dictionary = self.output / 'PlayOnlineViewer/data/dic/entryz.dic'
        self.assertFalse(dictionary.is_symlink())
        self.assertEqual(dictionary.stat().st_mode & 0o777, 0o444)
        manifest = json.loads((self.output / 'manifest.json').read_text())
        self.assertEqual(manifest['dll_sha256'], VIEWER.EXPECTED_DLLS)
        self.assertEqual(len(manifest['immutable_links']), 5)
        self.assertEqual(before, {str(p.relative_to(self.game)): p.read_bytes() for p in self.game.rglob('*') if p.is_file()})

    def test_absent_mismatched_dictionary_and_dll_fail_before_output(self):
        dictionary = self.viewer / 'data/dic/entryz.dic'
        original = dictionary.read_bytes()
        for data in [b'wrong', b'x' * len(original)]:
            dictionary.write_bytes(data)
            with self.assertRaises(ValueError):
                self.prepare()
            self.assertFalse(self.output.exists())
        dictionary.unlink()
        with self.assertRaises(OSError):
            self.prepare()
        dictionary.write_bytes(original)
        (self.game / 'FFXiMain.dll').write_bytes(b'wrong DLL')
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.output.exists())

    def test_preexisting_output_or_symlink_is_never_reused_or_removed(self):
        self.output.mkdir()
        sentinel = self.output / 'sentinel'
        sentinel.write_bytes(b'keep')
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertEqual(sentinel.read_bytes(), b'keep')
        linked = self.root / 'linked'
        linked.symlink_to(self.output, target_is_directory=True)
        with self.assertRaises(ValueError):
            self.prepare(linked)
        dangling = self.root / 'dangling'
        dangling.symlink_to(self.root / 'missing')
        with self.assertRaises(ValueError):
            self.prepare(dangling)
        self.assertTrue(dangling.is_symlink())

    def test_overlap_and_unknown_directory_are_rejected(self):
        for destination in [self.game / 'private', self.viewer / 'private']:
            with self.assertRaises(ValueError):
                self.prepare(destination)
            self.assertFalse(destination.exists())
        (self.game / 'unexpected').mkdir()
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.output.exists())

    def test_nested_mutable_symlink_cleans_only_owned_output(self):
        sentinel = self.root / 'outside'
        sentinel.write_bytes(b'keep')
        (self.game / 'USER/link').symlink_to(sentinel)
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.output.exists())
        self.assertEqual(sentinel.read_bytes(), b'keep')
        self.assertTrue((self.game / 'USER/link').is_symlink())

    def test_source_root_entry_and_dictionary_component_symlinks_are_rejected(self):
        (self.game / 'root-link').symlink_to(self.game / 'FFXi.dll')
        with self.assertRaises(ValueError):
            self.prepare()
        (self.game / 'root-link').unlink()
        dictionary = self.viewer / 'data/dic/entryz.dic'
        saved = self.root / 'saved-dictionary'
        dictionary.rename(saved)
        dictionary.symlink_to(saved)
        with self.assertRaises(OSError):
            self.prepare()
        self.assertFalse(self.output.exists())

    def test_discarded_temp_tree_still_rejects_symlinks(self):
        (self.game / 'TEMP/link').symlink_to(self.game / 'FFXi.dll')
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.output.exists())

    def test_changed_output_ownership_refuses_cleanup(self):
        displaced = self.root / 'displaced'

        def replace_output(*_arguments):
            self.output.rename(displaced)
            self.output.mkdir()
            (self.output / 'foreign').write_bytes(b'keep')
            raise OSError('synthetic replacement')

        with patch.object(VIEWER, 'copy_file', side_effect=replace_output):
            with self.assertRaisesRegex(RuntimeError, 'ownership changed'):
                self.prepare()
        self.assertEqual((self.output / 'foreign').read_bytes(), b'keep')
        self.assertTrue(displaced.is_dir())

    def test_copy_failure_removes_only_new_output(self):
        with patch.object(VIEWER, 'copy_file', side_effect=OSError('synthetic failure')):
            with self.assertRaises(OSError):
                self.prepare()
        self.assertFalse(self.output.exists())
        self.assertTrue((self.game / 'FFXi.dll').is_file())

    def test_explicit_parent_alias_resolves_to_real_parent(self):
        alias = self.root / 'alias'
        alias.symlink_to(self.root, target_is_directory=True)
        result = self.prepare(alias / 'prepared')
        self.assertEqual(Path(result['game']), self.output / 'game')
        self.assertEqual(self.output.parent, self.root)


if __name__ == '__main__':
    unittest.main()
