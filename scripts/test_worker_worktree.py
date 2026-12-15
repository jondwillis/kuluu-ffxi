#!/usr/bin/env python3
"""Verify that worker_worktree.py creates, reuses, and forwards a worker worktree in a temporary repository."""

import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / 'worker_worktree.py'
SPEC = importlib.util.spec_from_file_location('worker_worktree', SCRIPT)
worker_worktree = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(worker_worktree)

IDENTITY = ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'core.hooksPath=/dev/null']


def git(cwd, *args):
    return subprocess.run(['git', *IDENTITY, *args], cwd=cwd, check=True, capture_output=True, text=True).stdout


class WorkerWorktree(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.main = Path(self.directory.name, 'repo').resolve()
        (self.main / '.beads').mkdir(parents=True)
        (self.main / '.beads' / 'dolt-server.port').write_text('3307')
        (self.main / '.beads' / '.gitignore').write_text('redirect\n')
        git(self.main, 'init', '-q', '-b', 'main')
        git(self.main, 'add', '.beads/.gitignore')
        git(self.main, 'commit', '-q', '-m', 'one')
        self.path = self.main / '.claude' / 'worktrees' / 'impl-w3'

    def tearDown(self):
        self.directory.cleanup()

    def commit_on_main(self, message):
        git(self.main, 'commit', '-q', '--allow-empty', '-m', message)
        return git(self.main, 'rev-parse', 'main').strip()

    def test_creates_on_a_new_branch_from_main_and_links_beads(self):
        self.assertEqual(worker_worktree.ensure('impl-w3', self.main), self.path)
        self.assertEqual(git(self.path, 'branch', '--show-current').strip(), 'impl-w3')
        self.assertEqual((self.path / '.beads' / 'redirect').read_text().strip(), str(self.main / '.beads'))

    def test_works_from_inside_a_linked_worktree(self):
        worker_worktree.ensure('impl-w3', self.main)
        self.assertEqual(worker_worktree.ensure('impl-w4', self.path),
                         self.main / '.claude' / 'worktrees' / 'impl-w4')

    def test_reuse_forwards_a_merged_tree_and_keeps_own_work(self):
        worker_worktree.ensure('impl-w3', self.main)
        head = self.commit_on_main('two')
        worker_worktree.ensure('impl-w3', self.main)
        self.assertEqual(git(self.path, 'rev-parse', 'HEAD').strip(), head)
        git(self.path, 'commit', '-q', '--allow-empty', '-m', 'mine')
        mine = git(self.path, 'rev-parse', 'HEAD').strip()
        self.commit_on_main('three')
        worker_worktree.ensure('impl-w3', self.main)
        self.assertEqual(git(self.path, 'rev-parse', 'HEAD').strip(), mine)

    def test_a_merged_branch_without_a_tree_restarts_at_main(self):
        worker_worktree.ensure('impl-w3', self.main)
        git(self.main, 'worktree', 'remove', str(self.path))
        head = self.commit_on_main('two')
        worker_worktree.ensure('impl-w3', self.main)
        self.assertEqual(git(self.path, 'rev-parse', 'HEAD').strip(), head)

    def test_a_deleted_directory_is_recreated(self):
        worker_worktree.ensure('impl-w3', self.main)
        subprocess.run(['rm', '-rf', str(self.path)], check=True)
        self.assertTrue(worker_worktree.ensure('impl-w3', self.main).is_dir())

    def test_conflicts_raise(self):
        with self.assertRaises(RuntimeError):
            worker_worktree.ensure('../escape', self.main)
        self.path.mkdir(parents=True)
        with self.assertRaises(RuntimeError):
            worker_worktree.ensure('impl-w3', self.main)

    def test_the_command_prints_the_path_alone_on_the_last_line(self):
        done = subprocess.run(['python3', str(SCRIPT), '--actor', 'impl-w3', '--root', str(self.main)],
                              capture_output=True, text=True, check=True)
        self.assertEqual(done.stdout.splitlines()[-1], str(self.path))


if __name__ == '__main__':
    unittest.main()
