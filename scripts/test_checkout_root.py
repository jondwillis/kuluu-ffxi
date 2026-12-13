"""A linked worktree finds the untracked main-checkout resources through every launcher default."""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
BASELINE = {'game': 'build/game-installs/x', 'reference_root': 'build/reference-x'}
REGISTRY = {'credentials_root': 'reference/xi-on-anything/build/milestone-evidence', 'accounts': []}


def git(cwd, *args):
    subprocess.run(['git', '-C', str(cwd), '-c', 'user.name=t', '-c', 'user.email=t@t', *args],
                   check=True, capture_output=True)


def load(scripts, filename):
    """Import a launcher from a copied scripts directory, so its ROOT is the temporary checkout."""
    spec = importlib.util.spec_from_file_location(filename.replace('-', '_').removesuffix('.py'), scripts / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class WorktreeDefaults(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = Path(tempfile.mkdtemp()).resolve()
        cls.main = cls.tmp / 'main'
        cls.work = cls.tmp / 'work'
        cls.main.mkdir()
        git(cls.main, 'init', '-q', '-b', 'main')
        (cls.main / 'reference').mkdir()
        (cls.main / 'reference/baseline.json').write_text(json.dumps(BASELINE))
        (cls.main / 'docs').mkdir()
        (cls.main / 'docs/trial-characters.json').write_text('{}')
        (cls.main / '.beads').mkdir()
        (cls.main / '.beads/dolt-server.port').write_text('3307')
        shutil.copytree(SCRIPTS, cls.main / 'scripts', ignore=shutil.ignore_patterns('__pycache__', '*.json', 'trial-server', 'reference-patches'))
        (cls.main / 'scripts/synthetic-provider').mkdir(exist_ok=True)
        (cls.main / 'scripts/synthetic-provider/registry.json').write_text(json.dumps(REGISTRY))
        git(cls.main, 'add', '-A')
        git(cls.main, 'commit', '-qm', 'init')
        git(cls.main, 'worktree', 'add', '-q', str(cls.work))
        # Untracked resources exist only in the main checkout.
        for rel in ('artifacts/network', 'build/game-installs/x', 'build/reference-x',
                    'reference/xi-on-anything/build/milestone-evidence'):
            (cls.main / rel).mkdir(parents=True)
        (cls.main / 'artifacts/network/login.cert').write_text('cert')
        (cls.main / 'reference/xi-on-anything/build/milestone-evidence/local-login.json').write_text('{}')
        # The port file is ignored by Git, so a real worktree never has it.
        (cls.work / '.beads/dolt-server.port').unlink()
        sys.path.insert(0, str(cls.work / 'scripts'))
        cls.checkout_root = load(cls.work / 'scripts', 'checkout_root.py')

    @classmethod
    def tearDownClass(cls):
        sys.path.remove(str(cls.work / 'scripts'))
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def test_main_checkout_is_found_from_the_worktree_and_from_itself(self):
        self.assertEqual(self.checkout_root.main_checkout(self.work), self.main)
        self.assertEqual(self.checkout_root.main_checkout(self.main), self.main)

    def test_resolve_prefers_the_worktree_copy(self):
        (self.work / 'artifacts/network').mkdir(parents=True)
        (self.work / 'artifacts/network/own.cert').write_text('own')
        (self.main / 'artifacts/network/own.cert').write_text('main')
        self.assertEqual(self.checkout_root.resolve('artifacts/network/own.cert', self.work),
                         self.work / 'artifacts/network/own.cert')

    def test_run_client_defaults(self):
        module = load(self.work / 'scripts', 'run-client.py')
        self.assertEqual(module.default_game(), self.main / 'build/game-installs/x')

    def test_run_reference_defaults(self):
        module = load(self.work / 'scripts', 'run-reference.py')
        self.assertEqual(module.DATA, self.main / 'reference/xi-on-anything/build/milestone-evidence')
        self.assertEqual(module.REF, self.main / 'reference/xi-on-anything')

    def test_synthetic_provider_creds_root_and_lease_registry(self):
        provider = load(self.work / 'scripts', 'synthetic_provider.py')
        self.assertEqual(provider.CREDENTIALS_ROOT, self.main / 'reference/xi-on-anything/build/milestone-evidence')
        lease = load(self.work / 'scripts', 'lease.py')
        self.assertEqual(lease.resolve(REGISTRY['credentials_root'], lease.ROOT),
                         self.main / REGISTRY['credentials_root'])

    def test_launcher_sources_never_build_untracked_defaults_from_root(self):
        """A new `ROOT / 'artifacts/...'` or `ROOT / baseline[...]` default would break worktrees again."""
        banned = ("ROOT / 'artifacts/network/login.cert'", "ROOT / baseline['game']",
                  "ROOT / 'reference/xi-on-anything/build", "ROOT / data[\"credentials_root\"]")
        for name in ('run-client.py', 'run-reference.py', 'synthetic_provider.py', 'lease.py'):
            text = (SCRIPTS / name).read_text()
            for pattern in banned:
                self.assertNotIn(pattern, text, f'{name} resolves a shared resource inside the worktree')

    def test_check_flags_a_missing_default_and_fix_links_beads(self):
        root = self.work
        rows = {name: ok for name, _, ok in self.checkout_root.check(root)}
        self.assertTrue(rows['login certificate'])
        self.assertFalse(rows['bd server link'])
        self.assertTrue(self.checkout_root.link_beads(root))
        self.assertEqual((root / '.beads/redirect').read_text().strip(), str(self.main / '.beads'))
        self.assertFalse(self.checkout_root.link_beads(root))
        self.assertTrue(all(ok for _, _, ok in self.checkout_root.check(root)))
        game = self.main / 'build/game-installs/x'
        game.rmdir()
        self.addCleanup(game.mkdir)
        self.assertFalse(dict((n, ok) for n, _, ok in self.checkout_root.check(root))['game install'])
        env = {**os.environ, 'PATH': os.environ['PATH']}
        done = subprocess.run([sys.executable, str(root / 'scripts/checkout_root.py'), '--check', '--root', str(root)],
                              capture_output=True, text=True, env=env)
        self.assertEqual(done.returncode, 1)
        self.assertIn('MISSING game install', done.stdout)


if __name__ == '__main__':
    unittest.main()
