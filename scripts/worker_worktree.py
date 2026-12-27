#!/usr/bin/env python3
"""Create or reuse a bead-cycle worker's worktree, and print its absolute path on the last line.

The worktree is `<main checkout>/.claude/worktrees/<actor>` on branch `<actor>`, branched from `main`
or from `--base BRANCH`, such as a coordinator's stage branch that another worktree has checked out.
`claim_reap.py worktrees` prunes it after the merge, and its lease guard keeps it while the actor
holds a lease, because the path names the actor. `build_storage.py` enrolls it like any other
`.claude/worktrees/` child.

A second run reuses the worktree. A tree with no commits of its own moves to the base;
a tree with its own commits or local changes stays as it is. The `.beads` link is written each run.
So is the `artifacts/<actor>` link to the main checkout's evidence directory (`checkout_root.evidence_dir`).
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import checkout_root  # noqa: E402

ACTOR = re.compile(r'[A-Za-z][\w.-]*\Z')
PLACE = Path('.claude/worktrees')


def git(main, *args, cwd=None):
    return subprocess.run(['git', '-C', str(cwd or main), *args], capture_output=True, text=True, timeout=120)


def registered(main):
    """Map each registered worktree path to its branch ref, or '' for a detached tree."""
    trees, path = {}, None
    for line in git(main, 'worktree', 'list', '--porcelain').stdout.splitlines():
        if line.startswith('worktree '):
            path = Path(line[9:]).resolve()
            trees[path] = ''
        elif line.startswith('branch ') and path is not None:
            trees[path] = line[7:]
    return trees


def contained(main, ref, base='main'):
    """True when `main` or `base` holds every commit of `ref`."""
    return any(git(main, 'merge-base', '--is-ancestor', ref, holder).returncode == 0 for holder in {'main', base})


def ensure(actor, root=ROOT, base='main'):
    """Return the worker's worktree path, after it exists on branch `actor`. Raise RuntimeError on a conflict."""
    if not ACTOR.match(actor):
        raise RuntimeError(f'not an actor name: {actor!r}')
    main = checkout_root.main_checkout(root).resolve()
    path = main / PLACE / actor
    branch = f'refs/heads/{actor}'
    if git(main, 'rev-parse', '--verify', '-q', f'{base}^{{commit}}').returncode:
        raise RuntimeError(f'no such base: {base}')
    trees = registered(main)
    if path.resolve() in trees and not path.is_dir():
        git(main, 'worktree', 'prune')  # the directory is gone, so only its stale record goes
        trees = registered(main)
    if path.resolve() in trees:
        if trees[path.resolve()] != branch:
            raise RuntimeError(f'{path} holds {trees[path.resolve()] or "a detached HEAD"}, not {branch}')
        clean = not git(main, 'status', '--porcelain', '--untracked-files=no', cwd=path).stdout.strip()
        if clean and contained(main, branch, base):
            moved = git(main, 'reset', '--keep', '-q', base, cwd=path)
            if moved.returncode:
                raise RuntimeError(f'cannot move {path} to {base}: {moved.stderr.strip()[-300:]}')
    elif path.exists():
        raise RuntimeError(f'{path} exists but is not a worktree of {main}')
    else:
        if git(main, 'rev-parse', '--verify', '-q', branch).returncode == 0:
            if branch in trees.values():
                raise RuntimeError(f'branch {actor} is checked out in another worktree')
            if contained(main, branch, base):
                git(main, 'branch', '-f', actor, base)
            made = git(main, 'worktree', 'add', str(path), actor)
        else:
            made = git(main, 'worktree', 'add', '-b', actor, str(path), base)
        if made.returncode:
            raise RuntimeError((made.stderr or made.stdout).strip()[-300:])
    checkout_root.link_beads(path)
    try:
        checkout_root.evidence_dir(actor, path)
    except (RuntimeError, OSError) as error:  # the worker can still start; the scorecard check catches a bad path
        print(f'worker_worktree: evidence directory not linked: {error}', file=sys.stderr)
    return path


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--actor', required=True, help='The worker actor, for example implement-5ef9-w3.')
    ap.add_argument('--base', default='main', help='The branch or commit to start from (default main).')
    ap.add_argument('--root', type=Path, default=ROOT, help=argparse.SUPPRESS)
    args = ap.parse_args()
    try:
        path = ensure(args.actor, args.root, args.base)
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        print(f'worker_worktree: {error}', file=sys.stderr)
        return 1
    print(path)
    return 0


if __name__ == '__main__':
    sys.exit(main())
