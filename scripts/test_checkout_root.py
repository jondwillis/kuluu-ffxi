"""A linked worktree finds the untracked main-checkout resources through every launcher default."""
import ast
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
BASELINE = {'game': 'build/game-installs/x', 'reference_root': 'build/reference-x'}
REGISTRY = {'credentials_root': 'reference/xi-on-anything/build/milestone-evidence', 'accounts': []}


# Shared untracked resources, matched against string pieces joined onto the checkout root.
SHARED = re.compile(r'login\.cert|credentials_root|reference/xi-on-anything/build|xi-on-anything/build|'
                    r'build/game-installs|build/lsb-server|build/reference-|^(game|reference_root)$')
# (file name, line) pairs that may join the root with a shared path, each with its reason.
ROOT_JOIN_ALLOWED = {}
ROOT_JOIN_ALLOWED_FILES = {
    'test_checkout_root.py': 'holds the scanner sources as string literals, not defaults',
}


def is_root(node):
    """True for `ROOT` and for `Path(__file__)...parent(s)` chains."""
    if isinstance(node, ast.Name):
        return node.id == 'ROOT'
    return any(isinstance(n, ast.Name) and n.id == '__file__' for n in ast.walk(node))


def default_expressions(tree):
    """Module-level expressions outside functions, plus every `add_argument` default anywhere."""
    def walk(node, in_function):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.Lambda)):
            in_function = True
        if not in_function:
            yield node
        elif isinstance(node, ast.Call) and getattr(node.func, 'attr', '') == 'add_argument':
            yield from (kw.value for kw in node.keywords if kw.arg == 'default')
        for child in ast.iter_child_nodes(node):
            yield from walk(child, in_function)
    return walk(tree, False)


def root_joins(node):
    """Yield each `root / <shared resource>` division at the top of `node`."""
    if not (isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div)):
        return
    left = node
    pieces = []
    while isinstance(left, ast.BinOp) and isinstance(left.op, ast.Div):
        pieces.append(left.right)
        left = left.left
    if not is_root(left):
        return
    for piece in pieces:
        if any(isinstance(n, ast.Constant) and isinstance(n.value, str) and SHARED.search(n.value)
               for n in ast.walk(piece)):
            yield node
            return
    joined = '/'.join(n.value for piece in reversed(pieces) for n in ast.walk(piece)
                      if isinstance(n, ast.Constant) and isinstance(n.value, str))
    if SHARED.search(joined):
        yield node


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

    def test_no_default_joins_root_with_a_shared_resource(self):
        """A module-level or argparse default built as `ROOT / <shared path>` breaks worktrees."""
        found = []
        for path in sorted(SCRIPTS.glob('*.py')):
            tree = ast.parse(path.read_text(), filename=str(path))
            for node in default_expressions(tree):
                found += [f'{path.name}:{hit.lineno}' for hit in root_joins(node)
                          if (path.name, hit.lineno) not in ROOT_JOIN_ALLOWED and path.name not in ROOT_JOIN_ALLOWED_FILES]
        self.assertEqual(found, [], 'resolve these through checkout_root.resolve, or allow-list with a reason')

    def test_scan_catches_root_joins_whatever_the_quote_style(self):
        for source in ('X = ROOT / "artifacts/network/login.cert"', "X = ROOT / 'build/reference-a/build'",
                       "X = Path(__file__).resolve().parents[1] / 'build/lsb-server'",
                       "p.add_argument('--g', default=ROOT / baseline['game'])",
                       "X = ROOT / 'reference' / 'xi-on-anything/build/x'"):
            tree = ast.parse(source)
            hits = [hit for node in default_expressions(tree) for hit in root_joins(node)]
            self.assertTrue(hits, source)
        for source in ("X = resolve('artifacts/network/login.cert', ROOT)", "def f():\n    return ROOT / 'build/lsb-server'",
                       "X = ROOT / 'docs/x.json'"):
            tree = ast.parse(source)
            self.assertFalse([hit for node in default_expressions(tree) for hit in root_joins(node)], source)

    def test_stale_beads_redirect_is_rewritten_and_missing_port_file_blocks_the_link(self):
        root = self.work
        redirect = root / '.beads/redirect'
        port = self.main / '.beads/dolt-server.port'
        self.addCleanup(lambda: redirect.exists() and redirect.unlink())
        redirect.write_text(str(self.tmp / 'gone') + '\n')
        self.assertFalse(self.checkout_root.check(root)[-1][2])
        self.assertTrue(self.checkout_root.link_beads(root))
        self.assertEqual(redirect.read_text().strip(), str(self.main / '.beads'))
        redirect.unlink()
        port.rename(port.with_name('hidden'))
        self.addCleanup(lambda: port.with_name('hidden').rename(port))
        self.assertFalse(self.checkout_root.link_beads(root))
        self.assertFalse(redirect.exists())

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
