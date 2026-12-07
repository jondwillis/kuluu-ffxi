from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import runsheet_check as check


class RunsheetPaths(unittest.TestCase):
    def run_check(self, text, folder, shared=()):
        notes = []
        with patch.object(check.artifact_store, 'shared_has', lambda name: name in shared):
            found = check.problems(text, 'bundle', set(), [], [], folder, notes)
        return found, notes

    def test_links_resolve_relative_to_the_sheet_folder(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            (folder / 'runsheet-scripts').mkdir()
            (folder / 'runsheet-scripts' / 'run.sh').write_text('')
            found, _ = self.run_check('[run](runsheet-scripts/run.sh) [gone](runsheet-scripts/none.sh)', folder)
        self.assertEqual(found, ['missing link runsheet-scripts/none.sh'])

    def test_a_folder_name_ending_in_scripts_is_not_a_repository_path(self):
        found, _ = self.run_check('see runsheet-scripts/run.sh', Path('/nonexistent'))
        self.assertEqual(found, [])

    def test_missing_artifacts_are_shared_or_local_only_on_no_host(self):
        text = '`artifacts/zz-shared-test/a.png` and `artifacts/zz-absent-test/b.png`'
        found, notes = self.run_check(text, None, shared={'zz-shared-test'})
        self.assertEqual(found, ['missing path artifacts/zz-absent-test/b.png (local-only on no host)'])
        self.assertEqual(len(notes), 1)
        self.assertIn('shared artifacts/zz-shared-test/a.png', notes[0])


if __name__ == '__main__':
    unittest.main()
