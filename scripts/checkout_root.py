#!/usr/bin/env python3
"""Find the main checkout from a linked worktree, and resolve untracked resources through it.

The game install, login certificate, reference build tree, and credential files are not tracked.
They exist only in the main checkout. A launcher default built as `ROOT / rel` fails in a
worktree. `resolve` returns the worktree copy when it exists and the main checkout copy otherwise.
`evidence_dir` returns an actor's evidence directory in the main checkout and links a worktree to it.

`python3 scripts/checkout_root.py --check` lists each default that resolves nowhere. `--fix`
also links the worktree's `.beads` to the main one, so `bd` finds the shared Dolt server.
Worktrees share the main checkout's Beads database. The link is written only when the main
`.beads` has a `dolt-server.port` file. A redirect to a missing directory is stale and is rewritten.
"""
import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ACTOR = re.compile(r'[A-Za-z][\w.-]*\Z')

# Untracked resources the launchers default to, as paths below the checkout root.
RESOURCES = {
    'login certificate': 'artifacts/network/login.cert',
    'reference credentials': 'reference/xi-on-anything/build/milestone-evidence',
    'reference build tree': 'reference/xi-on-anything/build',
}


def main_checkout(root=ROOT):
    """The main checkout of the repository that holds `root`; `root` itself when it is the main one."""
    root = Path(root)
    try:
        result = subprocess.run(
            ['git', '-C', str(root), 'rev-parse', '--path-format=absolute', '--git-common-dir'],
            capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.SubprocessError):
        return root
    common = Path(result.stdout.strip())
    if result.returncode == 0 and common.name == '.git':
        return common.parent
    return root


def resolve(rel, root=ROOT):
    """`root/rel` when it exists, else the main checkout's copy when that exists, else `root/rel`."""
    own = Path(root) / rel
    if own.exists():
        return own
    main = main_checkout(root)
    shared = main / rel
    return shared if main != Path(root) and shared.exists() else own


def baseline_resources(root=ROOT):
    """The game install and alternate reference root that reference/baseline.json names."""
    try:
        baseline = json.loads((Path(root) / 'reference/baseline.json').read_text())
    except (OSError, ValueError):
        return {}
    found = {}
    if baseline.get('game'):
        found['game install'] = baseline['game']
    if baseline.get('reference_root'):
        found['baseline reference root'] = baseline['reference_root']
    return found


def redirect_target(beads):
    """The directory a `.beads/redirect` file names, or None without a readable redirect."""
    try:
        text = (Path(beads) / 'redirect').read_text().strip()
    except OSError:
        return None
    return Path(text) if text else None


def link_beads(root=ROOT):
    """Point a worktree's `.beads` at the main one. Returns True when it wrote the redirect.

    A worktree has no `dolt-server.port`, so `bd` dials port 0. A redirect makes it read the main
    checkout's port file. A worktree with its own port file, or a redirect to an existing
    directory, is left alone.
    """
    root = Path(root)
    main = main_checkout(root)
    beads, shared = root / '.beads', main / '.beads'
    if main == root or not beads.is_dir() or not shared.is_dir():
        return False
    if not (shared / 'dolt-server.port').exists() or (beads / 'dolt-server.port').exists():
        return False
    if redirect_target(beads) is not None and redirect_target(beads).is_dir():
        return False
    (beads / 'redirect').write_text(f'{shared}\n')
    return True


def evidence_dir(actor, root=ROOT, artifacts=None):
    """Return `<main checkout>/artifacts/<actor>`, the actor's evidence directory, after it exists.

    `artifacts` overrides the main checkout's `artifacts` directory. In a linked worktree,
    `artifacts/<actor>` becomes a relative link to the evidence directory, so relative paths reach it.
    The worktree prune skips links, so the files stay when the worktree goes. A real worktree
    directory moves to the main checkout when the main one does not exist yet. Raises RuntimeError
    when both exist, because a merge of the two could overwrite evidence.
    """
    if not ACTOR.match(actor) or actor == 'network':
        raise RuntimeError(f'not an evidence directory name: {actor!r}')
    root = Path(root)
    durable = Path(artifacts or main_checkout(root) / 'artifacts') / actor
    own = root / 'artifacts' / actor
    if own.parent.resolve() == durable.parent.resolve():
        durable.mkdir(parents=True, exist_ok=True)
        return durable
    if own.is_symlink():
        if own.resolve() != durable.resolve():
            raise RuntimeError(f'{own} links to {os.readlink(own)}, not {durable}')
        durable.mkdir(parents=True, exist_ok=True)
        return durable
    if own.is_dir():
        if durable.exists() or durable.is_symlink():
            raise RuntimeError(f'{own} and {durable} both exist; move the files from {own} to {durable}, then rerun')
        durable.parent.mkdir(parents=True, exist_ok=True)
        os.rename(own, durable)
    elif own.exists():
        raise RuntimeError(f'{own} is a file, not a directory')
    durable.mkdir(parents=True, exist_ok=True)
    own.parent.mkdir(parents=True, exist_ok=True)
    os.symlink(os.path.relpath(durable, own.parent), own)
    return durable


def check(root=ROOT):
    """Return (name, resolved path, ok) for every shared default."""
    root = Path(root)
    wanted = {**RESOURCES, **baseline_resources(root)}
    rows = [(name, resolve(rel, root), None) for name, rel in wanted.items()]
    rows = [(name, path, path.exists()) for name, path, _ in rows]
    beads = root / '.beads'
    if main_checkout(root) != root and beads.is_dir():
        target = redirect_target(beads)
        linked = (beads / 'dolt-server.port').exists() or (target is not None and target.is_dir())
        rows.append(('bd server link', beads, linked))
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--check', action='store_true', help='List each shared default and whether it resolves.')
    ap.add_argument('--fix', action='store_true', help='Link a worktree .beads to the main one.')
    ap.add_argument('--root', type=Path, default=ROOT, help=argparse.SUPPRESS)
    args = ap.parse_args()
    if args.fix and link_beads(args.root):
        print('linked .beads to the main checkout')
    if not args.check:
        print(main_checkout(args.root))
        return 0
    rows = check(args.root)
    for name, path, ok in rows:
        print(f'{"ok     " if ok else "MISSING"} {name}: {path}')
    return 0 if all(ok for _, _, ok in rows) else 1


if __name__ == '__main__':
    sys.exit(main())
