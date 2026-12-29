#!/usr/bin/env python3
"""Budget Cargo intermediates across explicitly enrolled repositories and worktrees."""

import argparse
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import plistlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time

import storage_hygiene as hygiene

ROOT = hygiene.ROOT


def shared_root(workspace):
    """Use the Git common directory so linked worktrees share policy and locks."""
    result = subprocess.run(
        ['git', '-C', str(workspace), 'rev-parse', '--path-format=absolute', '--git-common-dir'],
        capture_output=True, text=True, timeout=20,
    )
    common = Path(result.stdout.strip())
    if result.returncode == 0 and common.name == '.git':
        return common.parent
    return pointer_root(workspace) or workspace


def pointer_root(workspace):
    """Find the main checkout from a linked worktree's .git file when the git command is unavailable."""
    try:
        text = (Path(workspace) / '.git').read_text()
    except OSError:
        return None
    match = re.match(r'gitdir:\s*(.+?)\s*$', text)
    if not match:
        return None
    gitdir = Path(workspace) / match.group(1)  # an absolute pointer replaces the workspace prefix
    # A linked worktree points at <main>/.git/worktrees/<name>.
    if gitdir.parent.name == 'worktrees' and gitdir.parent.parent.name == '.git':
        return gitdir.parent.parent.parent
    return None


PRIMARY = shared_root(ROOT)
STATE_NAME = 'artifacts/storage-hygiene'
# Copies of these scripts from before the rename name this directory, so it stays the real one.
OLD_STATE_NAME = 'artifacts/target-hygiene'


def state_directory(primary):
    """The state directory to read. It has only the old name until the first write."""
    new = primary / STATE_NAME
    return new if os.path.lexists(new) else primary / OLD_STATE_NAME


def link_state(primary):
    """Give the state directory its new name before a write, as a link that old copies do not need.

    A real directory under the new name is used as it is.
    """
    new = primary / STATE_NAME
    if new.is_symlink() or not new.exists():
        old = primary / OLD_STATE_NAME
        old.mkdir(parents=True, exist_ok=True)
        with contextlib.suppress(FileExistsError):
            new.symlink_to(old.name)
    return new


STATE = state_directory(PRIMARY)
RUNNING_TESTS = 'running-tests'
LABEL = 'com.kuluu.storage-hygiene'
LEGACY_LABELS = ('com.kuluu.target-hygiene',)
INTERMEDIATES = ('incremental', 'deps', '.fingerprint', 'build')
DEFAULTS = {'cap_gib': 100, 'target_gib': 80, 'min_free_gib': 60,
            'incremental_cap_gib': 16,
            'retire_idle_hours': 12, 'warm_hours': 3,
            'artifact_tiering': True, 'artifact_tier': 'kuluu', 'artifact_idle_hours': 6,
            'artifact_jobs': 2, 'artifact_minutes': 60,
            'worktree_sources': [str(PRIMARY), '/Users/jon/src/ffxi'],
            'protected': ['/Users/jon/src/ffxi']}


def read_json(path, default):
    try:
        return json.loads(path.read_text())
    except FileNotFoundError:
        return default


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(dir=path.parent, prefix='.storage-')
    try:
        with os.fdopen(fd, 'w') as output:
            json.dump(value, output, indent=2)
            output.write('\n')
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)


def configuration(state=STATE, overrides=None):
    saved = read_json(state / 'config.json', {})
    if not isinstance(saved, dict):
        raise ValueError('Storage configuration must be a JSON object')
    config = DEFAULTS | saved | (overrides or {})
    for key in ('worktree_sources', 'protected'):
        values = config[key]
        if not isinstance(values, list) or any(not isinstance(p, str) or not Path(p).is_absolute() for p in values):
            raise ValueError(f'{key} must contain absolute directory paths')
    for key in ('cap_gib', 'target_gib', 'min_free_gib', 'incremental_cap_gib'):
        config[key] = float(os.environ.get('KULUU_' + key.upper(), config[key]))
        hygiene.gib_bytes(config[key])
    config['retire_idle_hours'] = float(os.environ.get('KULUU_RETIRE_IDLE_HOURS', config['retire_idle_hours']))
    if config['retire_idle_hours'] < 0:
        raise ValueError('retire_idle_hours must be nonnegative')
    config['warm_hours'] = float(os.environ.get('KULUU_WARM_HOURS', config['warm_hours']))
    for key in ('artifact_idle_hours', 'artifact_jobs', 'artifact_minutes', 'warm_hours'):
        if not isinstance(config[key], (int, float)) or config[key] < 0:
            raise ValueError(f'{key} must be nonnegative')
    if config['target_gib'] > config['cap_gib']:
        raise ValueError('Cleanup target must not exceed the aggregate cap')
    return config


def git(workspace, *arguments):
    return subprocess.run(['git', '-C', str(workspace), *arguments], check=True,
                          capture_output=True, text=True, timeout=20).stdout.strip()


def registered_worktrees(source):
    output = git(source, 'worktree', 'list', '--porcelain', '-z')
    return [Path(field[9:]) for field in output.split('\0') if field.startswith('worktree ')]


def cargo_profiles(root, owner, depth=0):
    hygiene.contained(root, owner)
    if not root.is_dir():
        return
    if any((root / name).exists() or (root / name).is_symlink() for name in hygiene.LOCKS):
        yield root
        return
    if depth < 3:
        for child in sorted(root.iterdir()):
            if child.name not in hygiene.EXCLUDED and child.is_dir() and not child.is_symlink():
                yield from cargo_profiles(child, owner, depth + 1)


def protected_paths(config):
    return {Path(p).resolve() for p in [*config['protected'], '/Users/jon/src/ffxi']}


def protected_overlap(path, protected):
    path = Path(os.path.abspath(path))
    return next((p for p in sorted(protected)
                 if path == p or path.is_relative_to(p) or p.is_relative_to(path)), None)


def eligible_workspaces(config):
    """Discover source owners before validating external shared output paths."""
    skipped = []
    owners = {ROOT}
    protected = protected_paths(config)
    for source in map(Path, config['worktree_sources']):
        if not source.is_dir():
            continue
        try:
            owners.update(registered_worktrees(source))
            common = Path(git(source, 'rev-parse', '--path-format=absolute', '--git-common-dir')).resolve()
            for child in (source / '.claude/worktrees').glob('*'):
                if child.is_dir() and not child.is_symlink():
                    child_common = Path(git(child, 'rev-parse', '--path-format=absolute', '--git-common-dir')).resolve()
                    if child_common == common:
                        owners.add(child)
        except (OSError, subprocess.SubprocessError) as error:
            skipped.append({'path': str(source), 'reason': str(error)})
    owners = {owner.resolve() for owner in owners}
    owners = sorted(owner for owner in owners
                    if not any(owner == p or owner.is_relative_to(p) for p in protected)
                    and (owner / 'Cargo.toml').is_file())
    return owners, skipped


def worker_targets(owner):
    """The `build/<name>/target*` paths of `owner`, without a stat through a symlinked `build/<name>`.

    Tiered artifact directories are symlinks into the store, which can be a network share. A stat of
    each one took most of a 30 s scan on a host with 860 of them.
    """
    try:
        entries = [entry.path for entry in os.scandir(owner / 'build') if entry.is_dir(follow_symlinks=False)]
    except OSError:
        return []
    return [target for entry in entries for target in Path(entry).glob('target*')]


def discover(config, arguments=None):
    """Enroll Cargo profiles without following worktree target symlinks."""
    owners, skipped = eligible_workspaces(config)
    protected = protected_paths(config)
    # A worker can set its target directory to `build/<worker>/target`. No other rule enrolls that directory.
    targets_by_owner = {owner: {*owner.glob('target*'), *worker_targets(owner)} for owner in owners}
    for target in hygiene.cargo_roots(arguments or (), owners=owners):
        owner = max((owner for owner in owners if target.is_relative_to(owner)),
                    key=lambda owner: len(owner.parts))
        targets_by_owner[owner].add(target)
    candidates = {}
    roots = set()
    for owner in owners:
        for target in sorted(targets_by_owner[owner]):
            try:
                hygiene.contained(target, owner)
                protection = protected_overlap(target, protected)
                if protection is not None:
                    skipped.append({'path': str(target), 'reason': f'Protected cache overlap: {protection}',
                                    'protected_cache': True})
                    continue
                for profile in cargo_profiles(target, owner):
                    rank = 2 if profile == PRIMARY / 'target/debug' else 0 if owner == PRIMARY else 1
                    candidates[profile] = {'path': str(profile), 'owner': str(owner), 'rank': rank}
                    roots.add(target)
            except (OSError, ValueError) as error:
                skipped.append({'path': str(target), 'reason': str(error)})
    return list(candidates.values()), sorted(roots), skipped


def receipt_path(state, profile):
    return state / 'receipts' / (hashlib.sha256(str(profile).encode()).hexdigest() + '.json')


def record_use(state, candidates, arguments, *, config=None):
    protected = protected_paths(config or DEFAULTS)
    candidates = [entry for entry in candidates
                  if protected_overlap(entry['path'], protected) is None]
    if not candidates:
        return
    owners, _ = eligible_workspaces(config or DEFAULTS)
    roots = [root for root in hygiene.cargo_roots(arguments, owners=owners)
             if protected_overlap(root, protected) is None]
    args = list(arguments).copy()
    args = args[:args.index('--')] if '--' in args else args
    profile_name = 'release' if '--release' in args or '-r' in args or args[:1] == ['bench'] else 'debug'
    targets = []
    for index, arg in enumerate(args):
        if arg == '--profile' and index + 1 < len(args):
            profile_name = args[index + 1]
        elif arg.startswith('--profile='):
            profile_name = arg.split('=', 1)[1]
        elif arg == '--target' and index + 1 < len(args):
            targets.append(args[index + 1])
        elif arg.startswith('--target='):
            targets.append(arg.split('=', 1)[1])
    profile_name = {'dev': 'debug', 'test': 'debug', 'bench': 'release'}.get(profile_name, profile_name)
    if not targets and os.environ.get('CARGO_BUILD_TARGET'):
        targets = [os.environ['CARGO_BUILD_TARGET']]
    used = {root / target / profile_name for root in roots for target in targets} if targets else {root / profile_name for root in roots}
    for candidate in candidates:
        profile = Path(candidate['path'])
        if profile in used:
            hygiene.contained(profile, Path(candidate['owner']))
            write_json(receipt_path(state, profile), {'path': str(profile), 'last_used': time.time()})


def allocated_many(paths):
    """Use native physical traversal; retain Python fallback for large argument lists."""
    paths = [Path(p) for p in paths if os.path.lexists(p)]
    if not paths:
        return 0
    if len(paths) <= 128 and shutil.which('du'):
        environment = os.environ | {'LC_ALL': 'C', 'BLOCKSIZE': '512', 'DU_BLOCK_SIZE': '512'}
        try:
            result = subprocess.run(['du', '-s', '-c', '-P', '--', *map(str, paths)],
                                    env=environment, capture_output=True, text=True, check=True, timeout=60)
            return int(result.stdout.splitlines()[-1].split()[0]) * 512
        except subprocess.CalledProcessError:
            # Cargo may remove a file during traversal. Retry with race-tolerant counting.
            pass
    return python_allocated(paths)


def python_allocated(paths):
    """Count allocated blocks once per inode without following directory symlinks."""
    seen = set()
    total = 0
    pending = list(paths)
    while pending:
        path = pending.pop()
        try:
            info = path.lstat()
            key = (info.st_dev, info.st_ino)
            if key in seen:
                continue
            seen.add(key)
            total += info.st_blocks * 512
            if stat.S_ISDIR(info.st_mode):
                pending.extend(path.iterdir())
        except FileNotFoundError:
            continue
    return total


def runtime_library(path):
    name = path.name.lower()
    return name.endswith(('.dylib', '.so', '.dll', '.framework', '.bundle', '.app')) or '.so.' in name


def incremental_names(profile):
    """Name the profile's incremental caches, including the `incremental.kache-auto` that kache selects."""
    names = ['incremental']
    if profile.is_dir():
        names += sorted(child.name for child in profile.iterdir()
                        if child.name.startswith('incremental.') and child.is_dir() and not child.is_symlink())
    return names


def idle_incremental_units(profile, before):
    """Select kache incremental units that no build has written since `before`.

    A unit's key covers the checkout path, so each removed worktree leaves its units behind.
    An active profile never goes idle as a whole, so these units would stay until disk pressure.
    """
    units = []
    for name in incremental_names(profile)[1:]:
        for lock in (profile / name).glob('*/*/unit.lock'):
            unit = lock.parent
            if unit.is_symlink() or unit.parent.is_symlink():
                continue
            if newest(path for path in unit.rglob('*') if not path.is_symlink()) < before:
                units.append(unit)
    return units


def removable(path):
    """Retain dynamic libraries and their ancestors for existing runnable outputs."""
    if runtime_library(path):
        return []
    if path.is_symlink():
        return []
    if not path.is_dir():
        return [path] if path.exists() else []
    children = list(path.iterdir())
    pieces = [item for child in children for item in removable(child)]
    if len(pieces) == len(children) and all(p == c for p, c in zip(pieces, children)):
        return [path]
    return pieces


OBJECT = re.compile(r'(.+-[0-9a-f]{16})\..+\.([0-9a-z]+)\.rcgu\.o')


def stale_objects(profile):
    """Select unpacked debug objects that a later rustc invocation of the same unit replaced.

    rustc 1.88 and later name these objects with a per-invocation suffix and keep every set.
    A set newer than the unit's other outputs can belong to a failed invocation, so the set
    before it also stays.
    """
    stale = []
    size = 0
    for directory in [profile / 'deps', *profile.glob('build/*/*/out')]:
        if directory.is_symlink() or not directory.is_dir():
            continue
        units = {}
        outputs = {}
        with os.scandir(directory) as entries:
            for entry in entries:
                if not entry.is_file(follow_symlinks=False):
                    continue
                info = entry.stat(follow_symlinks=False)
                match = OBJECT.fullmatch(entry.name)
                if match:
                    files = units.setdefault(match[1], {}).setdefault(match[2], [])
                    files.append((info.st_mtime, Path(entry.path), info.st_blocks * 512))
                else:
                    unit = re.match(r'(?:lib)?(.+-[0-9a-f]{16})(?:\.|$)', entry.name)
                    if unit:
                        outputs[unit[1]] = max(outputs.get(unit[1], 0), info.st_mtime)
        for unit, invocations in units.items():
            newest_first = sorted(invocations.values(), key=max, reverse=True)
            keep = 2 if max(newest_first[0])[0] > outputs.get(unit, math.inf) else 1
            for files in newest_first[keep:]:
                stale.extend(path for _, path, _ in files)
                size += sum(blocks for _, _, blocks in files)
    return stale, size


LEGACY_UNIT = re.compile(r'.+-[0-9a-f]{16}')


def newest(paths):
    return max((path.lstat().st_mtime for path in paths), default=None)


def superseded_layout(profile):
    """Select the pre-1.100 Cargo layout of a profile that last built in the current layout.

    Cargo 1.100 keeps each unit in `build/<package>/<hash>`. It no longer reads `deps`,
    `.fingerprint`, or `build/<package>-<hash>`, so these stay behind after a toolchain update.
    An older toolchain that builds into the profile again makes its own layout the newer one.
    """
    build = profile / 'build'
    legacy = profile / '.fingerprint'
    if build.is_symlink() or legacy.is_symlink() or not build.is_dir() or not legacy.is_dir():
        return []
    current = newest(build.glob('*/*/fingerprint'))
    previous = newest(legacy.iterdir())
    if current is None or (previous is not None and previous >= current):
        return []
    units = [entry for entry in build.iterdir() if LEGACY_UNIT.fullmatch(entry.name)]
    return [path for path in (legacy, profile / 'deps', *units) if not path.is_symlink() and path.exists()]


def profile_activity(state, profile):
    """Return the newest sign of use: the wrapper receipt or an mtime on the profile or its children."""
    profile = Path(profile)
    times = [read_json(receipt_path(state, profile), {}).get('last_used') or 0]
    try:
        times.append(profile.lstat().st_mtime)
        for child in profile.iterdir():
            times.append(child.lstat().st_mtime)
    except OSError:
        pass
    return max(times)


def running_command_lines():
    """List the command lines of all processes, so a running executable pins its profile."""
    result = subprocess.run(['ps', '-axww', '-o', 'command='], capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise ValueError('Cannot list processes')
    return result.stdout.splitlines()


def prune_shell(profile, owner):
    """Remove the isolated target directory that a retired profile leaves with only small files."""
    parent = profile.parent
    while parent != owner and not parent.name.startswith('target') and parent.parent != owner:
        children = list(parent.iterdir())
        if any(child.is_symlink() or (child.is_dir() and any(child.iterdir()))
               or (child.is_file() and child.lstat().st_size > 65536) for child in children):
            return
        hygiene.remove_cache(hygiene.contained(parent, owner), owner)
        parent = parent.parent


def ordered(candidates, state):
    def key(entry):
        last = read_json(receipt_path(state, entry['path']), {}).get('last_used')
        return entry['rank'], last is not None, last or 0, -entry['bytes'], entry['path']
    return sorted(candidates, key=key)


def build_lease_directory(owner):
    """Resolve the same common registry used by lease.py, including its override."""
    override = os.environ.get('KULUU_LEASE_DIR')
    if override:
        return Path(override)
    return Path(git(owner, 'rev-parse', '--path-format=absolute', '--git-common-dir')) / 'kuluu-leases'


@contextlib.contextmanager
def pin_outputs(target, owner=ROOT):
    """Keep every profile below `target` from eviction while this block runs.

    Cargo holds no profile lock while it runs tests, so a sweep from another session could remove
    a test binary that the run has built and not yet started.
    """
    with contextlib.ExitStack() as stack:
        try:
            stack.enter_context(hygiene.marker(build_lease_directory(owner) / RUNNING_TESTS,
                                               f'{time.time_ns()}-{os.getpid()}', str(Path(target).resolve())))
        except (OSError, subprocess.SubprocessError) as error:  # the pin must never fail a test run
            print(f'storage hygiene: test outputs not pinned ({error})', file=sys.stderr)
        yield


@contextlib.contextmanager
def build_lease_guard(profile, owner, *, apply):
    """Serialize lease grants against a profile's eligibility check and deletion."""
    with contextlib.ExitStack() as stack:
        try:
            directory = build_lease_directory(owner)
            running = [target for _, target in hygiene.live_markers(directory / RUNNING_TESTS, remove=apply)
                       if profile.is_relative_to(target)]
            leases = {}
            if apply or directory.exists():
                if apply:
                    directory.mkdir(parents=True, exist_ok=True)
                stack.enter_context(hygiene.exclusive(directory / 'leases.lock', create=apply))
                leases = read_json(directory / 'leases.json', {})
            if not isinstance(leases, dict):
                raise ValueError('Lease registry must contain an object')
            now = time.time()
            components = profile.relative_to(owner).parts
            names = set(components[1:-1]) if components[0].startswith('target') else set()
            active = []
            for resource, record in leases.items():
                expiry = record.get('expires') if isinstance(record, dict) else None
                if (not isinstance(expiry, (int, float)) or isinstance(expiry, bool)
                        or not math.isfinite(expiry)):
                    raise ValueError(f'Invalid lease expiration: {resource}')
                if expiry <= now or not resource.startswith('build:'):
                    continue
                name = resource[6:]
                leased = Path(name)
                if leased.is_absolute():
                    leased = Path(os.path.abspath(leased))
                    matches = leased.is_relative_to(owner) and profile.is_relative_to(leased)
                else:
                    matches = name in names
                if matches:
                    active.append(resource)
        except (OSError, ValueError, subprocess.SubprocessError, hygiene.Busy) as error:
            raise ValueError(f'Build lease registry unavailable: {error}') from error
        if active:
            yield f'Active build lease: {", ".join(sorted(active))}'
        else:
            yield f'A test run uses {running[0]}' if running else None


def sweep(candidates, *, config, state, apply=False, skipped=(), artifact_phase=None):
    if os.name != 'posix':
        raise ValueError('Shared cache cleanup requires POSIX file locks')
    cap = hygiene.gib_bytes(config['cap_gib'])
    target = hygiene.gib_bytes(config['target_gib'])
    min_free = hygiene.gib_bytes(config['min_free_gib'])
    inc_cap = hygiene.gib_bytes(config['incremental_cap_gib'])
    protected = protected_paths(config)
    result = {'apply': apply, 'cap_bytes': cap, 'target_bytes': target, 'min_free_bytes': min_free,
              'profiles': [], 'skipped': list(skipped), 'removed_bytes': 0, 'planned_bytes': 0,
              'stale_object_bytes': 0, 'superseded_layout_bytes': 0, 'idle_incremental_bytes': 0,
              'pressure_phase_bytes': 0, 'retains_runtime_libraries_and_symlinks': True}
    with contextlib.ExitStack() as stack:
        if apply:
            state.mkdir(parents=True, exist_ok=True)
            try:
                stack.enter_context(hygiene.exclusive(state / 'maintenance.lock', create=True))
            except hygiene.Busy:
                result.update(free_before=shutil.disk_usage(state).free,
                              free_after=shutil.disk_usage(state).free, limits_unmet=True)
                result['skipped'].append({'reason': 'Another maintenance process is active'})
                return result
        initial_free = shutil.disk_usage(ROOT).free
        entries = []
        earlier_paths = []
        earlier_bytes = 0
        for candidate in candidates:
            entry = dict(candidate, actions=[], activity=profile_activity(state, candidate['path']))
            profile, owner = Path(entry['path']), Path(entry['owner'])
            try:
                hygiene.contained(profile, owner)
                protection = protected_overlap(profile, protected)
                if protection is not None:
                    result['skipped'].append({'path': str(profile), 'reason': f'Protected cache overlap: {protection}',
                                              'protected_cache': True})
                    continue
                if profile.stat().st_dev != ROOT.stat().st_dev:
                    raise ValueError('Profile is on a different filesystem')
                if apply and not hygiene.local_filesystem(profile):
                    raise ValueError('Refusing network or unrecognized filesystem')
                try:
                    # No step here removes anything the profile's latest build reads, so a build lease does not apply.
                    with hygiene.profile_locks(profile, owner):
                        pieces = [piece for path in superseded_layout(profile)
                                  for piece in removable(hygiene.contained(path, owner))]
                        if pieces:
                            size = allocated_many(pieces)
                            entry['actions'].append({'kind': 'superseded-layout', 'items': len(pieces), 'bytes': size,
                                                     'preserves_runtime_libraries_and_symlinks': True})
                            result['superseded_layout_bytes'] += size
                            earlier_paths.extend(pieces)
                            earlier_bytes += size
                            if apply:
                                for path in pieces:
                                    hygiene.remove_cache(path, owner)
                                result['removed_bytes'] += size
                        units = idle_incremental_units(
                            profile, time.time() - config.get('retire_idle_hours', 12) * 3600)
                        if units:
                            size = allocated_many(units)
                            entry['actions'].append({'kind': 'idle-incremental', 'items': len(units), 'bytes': size})
                            result['idle_incremental_bytes'] += size
                            earlier_paths.extend(units)
                            earlier_bytes += size
                            if apply:
                                for path in units:
                                    hygiene.remove_cache(hygiene.contained(path, owner), owner)
                                result['removed_bytes'] += size
                        objects, _ = stale_objects(profile)
                        objects = [path for path in objects if not any(path.is_relative_to(piece) for piece in pieces)]
                        size = sum(path.lstat().st_blocks * 512 for path in objects)
                        if objects:
                            entry['actions'].append({'kind': 'stale-objects', 'items': len(objects), 'bytes': size})
                            result['stale_object_bytes'] += size
                            earlier_paths.extend(objects)
                            earlier_bytes += size
                            if apply:
                                for path in objects:
                                    hygiene.contained(path, owner).unlink(missing_ok=True)
                                result['removed_bytes'] += size
                except hygiene.Busy:
                    pass
                entry['bytes'] = allocated_many([profile])
                entry['incremental_bytes'] = allocated_many([profile / name for name in incremental_names(profile)])
                entries.append(entry)
            except (OSError, ValueError) as error:
                result['skipped'].append({'path': str(profile), 'reason': str(error)})
        result['profiles'] = entries
        paths = [Path(e['path']) for e in entries]
        before = allocated_many(paths)
        free = shutil.disk_usage(ROOT).free
        result.update(bytes_before=before, free_before=initial_free)
        total = before
        incremental = sum(e['incremental_bytes'] for e in entries)
        pressured = before > cap or initial_free < min_free
        emergency = min_free > 0 and initial_free * 2 < min_free
        free_target = min_free * 6 // 5 if emergency else min_free
        result.update(emergency_pressure=emergency, free_target_bytes=free_target)
        if not apply:
            total = max(0, total - earlier_bytes)
            free += earlier_bytes
        planned = set()
        # A profile built in the last few hours is likely to build again soon, and an evicted one rebuilds cold.
        # Under ordinary pressure, every build's sweep would otherwise evict the caches of the other active worktrees.
        warm = time.time() - config.get('warm_hours', 0) * 3600
        result['kept_warm'] = []
        for phase in ('incremental', 'intermediates'):
            for entry in ordered(entries, state):
                pressure = pressured and (total > target or free < free_target)
                need = (incremental > inc_cap or pressure) if phase == 'incremental' else pressure
                if not need:
                    continue
                if not emergency and entry['activity'] > warm:
                    if entry['path'] not in result['kept_warm']:
                        result['kept_warm'].append(entry['path'])
                    continue
                profile, owner = Path(entry['path']), Path(entry['owner'])
                try:
                    with hygiene.profile_locks(profile, owner), build_lease_guard(profile, owner, apply=apply) as leased:
                        if leased:
                            entry['skipped'] = leased
                            continue
                        caches = incremental_names(profile)
                        names = caches if phase == 'incremental' else caches + list(INTERMEDIATES[1:])
                        pieces = []
                        for name in names:
                            path = hygiene.contained(profile / name, owner)
                            if path not in planned:
                                pieces.extend(removable(path))
                        size = allocated_many(pieces)
                        if not size:
                            continue
                        entry['actions'].append({'kind': phase,
                                                 'paths': [str(profile / name) for name in names],
                                                 'items': len(pieces), 'bytes': size,
                                                 'preserves_runtime_libraries_and_symlinks': True})
                        result['pressure_phase_bytes'] += size
                        if not apply:
                            overlap = [p for p in earlier_paths
                                       if any(p == piece or p.is_relative_to(piece) for piece in pieces)]
                            size -= allocated_many(overlap)
                        result['planned_bytes'] += size
                        planned.update(pieces)
                        if apply:
                            for path in pieces:
                                hygiene.remove_cache(path, owner)
                            result['removed_bytes'] += size
                            total = allocated_many(paths)
                            free = shutil.disk_usage(ROOT).free
                        else:
                            total -= size
                            free += size
                        if phase == 'incremental':
                            planned.update(profile / name for name in caches)
                            incremental -= entry['incremental_bytes']
                            entry['incremental_bytes'] = 0
                except (OSError, ValueError, hygiene.Busy) as error:
                    entry['skipped'] = 'Cargo profile is busy' if isinstance(error, hygiene.Busy) else str(error)
        result.update(retired_profiles=[], retired_bytes=0, artifacts=None)
        if artifact_phase and pressured and min_free > 0 and free < free_target:
            # Tiering keeps every byte and costs no rebuild, so it runs before cold profiles are retired.
            result['artifacts'] = outcome = artifact_phase(free_target, apply)
            free = shutil.disk_usage(ROOT).free if apply else free + outcome.get('planned_bytes', 0)
        if pressured and min_free > 0 and free < free_target:
            grace = time.time() - config.get('retire_idle_hours', 12) * 3600
            commands = running_command_lines()
            for entry in sorted(entries, key=lambda e: (e['activity'], e['path'])):
                if free >= free_target:
                    break
                profile, owner = Path(entry['path']), Path(entry['owner'])
                if entry['activity'] > grace:
                    continue
                if any(str(profile) + '/' in line for line in commands):
                    entry['skipped'] = 'A running process uses this profile'
                    continue
                try:
                    with hygiene.profile_locks(profile, owner), build_lease_guard(profile, owner, apply=apply) as leased:
                        if leased:
                            entry['skipped'] = leased
                            continue
                        size = allocated_many([profile])
                        if not size:
                            continue
                        entry['actions'].append({'kind': 'retire', 'paths': [str(profile)], 'bytes': size})
                        result['retired_profiles'].append(str(profile))
                        result['retired_bytes'] += size
                        result['planned_bytes'] += size
                        if apply:
                            hygiene.remove_cache(profile, owner)
                            prune_shell(profile, owner)
                            result['removed_bytes'] += size
                            free = shutil.disk_usage(ROOT).free
                        else:
                            free += size
                        total -= size
                except (OSError, ValueError, hygiene.Busy) as error:
                    entry['skipped'] = 'Cargo profile is busy' if isinstance(error, hygiene.Busy) else str(error)
        result['planned_bytes'] += earlier_bytes
        result['pressure_skip_count'] = sum(
            1 for entry in entries if entry.get('skipped')
        )
        final_total = allocated_many(paths) if apply else max(0, total)
        final_free = shutil.disk_usage(ROOT).free
        if apply:
            free = final_free
        coverage_unproven = any(entry.get('protected_cache') for entry in result['skipped'])
        result.update(budget_coverage_unproven=coverage_unproven,
                      bytes_after=final_total if apply else before,
                      remaining_estimate=final_total, free_after=final_free,
                      incremental_remaining_estimate=max(0, incremental),
                      projected_free=free,
                      limits_unmet=coverage_unproven or final_total > cap or free < min_free or incremental > inc_cap,
                      cleanup_target_unmet=pressured and (final_total > target or free < free_target))
        return result


def save_report(state, result):
    # Keep two reports rather than an unbounded append-only background log.
    state.mkdir(parents=True, exist_ok=True)
    try:
        with hygiene.exclusive(state / 'reports.lock', create=True):
            latest = state / 'latest.json'
            if latest.exists():
                os.replace(latest, state / 'previous.json')
            write_json(latest, result)
    except hygiene.Busy:
        return


def artifact_tiering(config):
    def phase(free_target, apply):
        import artifact_store
        try:
            return artifact_store.tier_until(free_target, apply=apply, tier_name=config['artifact_tier'],
                                             idle_hours=config['artifact_idle_hours'], jobs=int(config['artifact_jobs']),
                                             minutes=config['artifact_minutes'])
        except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
            return {'error': str(error), 'planned_bytes': 0}
    return phase


def run(*, apply=False, arguments=None, state=STATE, overrides=None, artifacts=False):
    config = configuration(state, overrides)
    candidates, roots, skipped = discover(config, arguments)
    if apply and state == STATE:
        state = link_state(PRIMARY)
    if apply and arguments is not None:
        record_use(state, candidates, arguments, config=config)
    phase = artifact_tiering(config) if artifacts and config['artifact_tiering'] else None
    result = sweep(candidates, config=config, state=state, apply=apply, skipped=skipped, artifact_phase=phase)
    result['roots'] = [str(root) for root in roots]
    result['time'] = time.time()
    if apply and not any('active' in e.get('reason', '') for e in result['skipped']):
        save_report(state, result)
    return result


def launchagent(action, state=STATE):
    if sys.platform != 'darwin':
        raise ValueError('LaunchAgent management requires macOS')
    domain = f'gui/{os.getuid()}'
    directory = Path.home() / 'Library/LaunchAgents'
    path = directory / (LABEL + '.plist')

    def unload(label):
        unloaded = subprocess.run(['launchctl', 'bootout', domain + '/' + label], capture_output=True)
        if unloaded.returncode and not subprocess.run(['launchctl', 'print', domain + '/' + label], capture_output=True).returncode:
            raise ValueError(f'LaunchAgent {label} is still loaded; its plist was retained')
        (directory / (label + '.plist')).unlink(missing_ok=True)

    def retire_legacy():
        # A job installed under an earlier name would run beside the new one.
        for legacy in LEGACY_LABELS:
            unload(legacy)

    if action == 'remove':
        retire_legacy()
        unload(LABEL)
        return {'removed': str(path)}
    if state == STATE:
        state = link_state(PRIMARY)
    config = configuration(state)
    state.mkdir(parents=True, exist_ok=True)
    write_json(state / 'config.json', config)
    # CPU niceness preserves responsiveness without throttling metadata I/O into timeouts.
    payload = {'Label': LABEL, 'ProgramArguments': [sys.executable, str(PRIMARY / 'scripts/storage_hygiene.py'), '--apply', '--background'],
               'WorkingDirectory': str(PRIMARY), 'StartInterval': 3600, 'RunAtLoad': False,
               'EnvironmentVariables': {'PATH': str(Path.home() / '.cargo/bin') + ':/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin'},
               'StandardOutPath': '/dev/null', 'StandardErrorPath': '/dev/null', 'ProcessType': 'Standard', 'Nice': 10}
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(plistlib.dumps(payload))
    subprocess.run(['launchctl', 'bootout', domain + '/' + LABEL], capture_output=True)
    subprocess.run(['launchctl', 'bootstrap', domain, str(path)], check=True)
    status = subprocess.run(['launchctl', 'print', domain + '/' + LABEL], check=True, capture_output=True, text=True)
    retire_legacy()
    return {'installed': str(path), 'status': status.stdout}


def tidy_worktrees():
    """Prune finished worktrees from the hourly job, so it needs no agent session. A failure never stops the sweep."""
    try:
        claim_reap = [sys.executable, str(PRIMARY / 'scripts/claim_reap.py'), 'tidy']
        subprocess.run(claim_reap, cwd=PRIMARY, capture_output=True, timeout=1800)
    except (OSError, subprocess.SubprocessError):
        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--background', action='store_true', help=argparse.SUPPRESS)
    parser.add_argument('--cap-gib', type=float)
    parser.add_argument('--target-gib', type=float)
    parser.add_argument('--min-free-gib', type=float)
    parser.add_argument('--incremental-cap-gib', type=float)
    parser.add_argument('--no-artifacts', action='store_true', help='leave artifact directories in place')
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument('--install-launchagent', action='store_true')
    actions.add_argument('--remove-launchagent', action='store_true')
    args = parser.parse_args()
    try:
        if args.install_launchagent or args.remove_launchagent:
            result = launchagent('install' if args.install_launchagent else 'remove')
        else:
            overrides = {k: v for k, v in vars(args).items() if k.endswith('_gib') and v is not None}
            if args.background:
                tidy_worktrees()
            result = run(apply=args.apply, overrides=overrides, artifacts=not args.no_artifacts)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        if args.background:
            save_report(STATE, {'error': str(error), 'time': time.time(), 'limits_unmet': True})
        parser.exit(1, f'storage hygiene: {error}\n')
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
