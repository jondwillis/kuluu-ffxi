#!/usr/bin/env python3
"""Copy inactive artifact directories to a verified Sidecar volume, then link them.

The default is read-only. --prepare copies and verifies; --commit installs a link.
The local rollback directory is never deleted by this tool.
"""
import argparse
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import stat
import subprocess
import sys
import time

import lease

ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / 'artifacts'
SIDECAR = Path('/Volumes/Sidecar')


def fail(message):
    raise RuntimeError(message)


def no_links(path):
    path = Path(os.path.abspath(path))
    for item in (path, *path.parents):
        if item.is_symlink():
            fail(f'symlink path component: {item}')
    return path


def check_source(path):
    path = no_links(path)
    base = no_links(ARTIFACTS)
    if path.parent != base or not path.is_dir():
        fail('source must be an existing direct child directory of artifacts')
    return path


def volume(expected_uuid):
    if not expected_uuid:
        fail('supply the independently verified Sidecar volume UUID')
    result = subprocess.run(['diskutil', 'info', '-plist', str(SIDECAR)],
                            capture_output=True, check=True)
    info = plistlib.loads(result.stdout)
    if (info.get('MountPoint') != str(SIDECAR) or info.get('Mounted', True) is not True
            or info.get('VolumeUUID', '').lower() != expected_uuid.lower()):
        fail('Sidecar mount point or UUID does not match')
    no_links(SIDECAR)
    if not os.path.ismount(SIDECAR) or SIDECAR.stat().st_dev == SIDECAR.parent.stat().st_dev:
        fail('Sidecar is not a distinct mounted filesystem')
    return {'uuid': info['VolumeUUID'], 'device': info.get('DeviceIdentifier'),
            'mount': info['MountPoint']}


@contextlib.contextmanager
def lease_snapshot(source, owner, inventory=None, expected=None):
    directory = lease.lease_dir()
    lock = directory / 'leases.lock'
    registry = directory / 'leases.json'
    if not lock.is_file() or not registry.is_file():
        fail('lease registry or lock is unavailable')
    with lock.open('rb') as handle:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        try:
            data = json.loads(registry.read_text())
            if not isinstance(data, dict):
                fail('invalid lease registry')
            active = {}
            for key, value in data.items():
                if not isinstance(value, dict) or not isinstance(value.get('expires'), (int, float)):
                    fail(f'ambiguous lease: {key}')
                if value['expires'] > time.time():
                    active[key] = value
            resource = 'artifact:' + str(source)
            owned = active.get(resource)
            if not owner or not owned or owned.get('owner') != owner:
                fail('a live, owned artifact lease is required: ' + resource)
            others = {key: value for key, value in active.items() if key != resource}
            if others:
                if inventory is None:
                    fail('review live leases and provide an inventory: ' + ', '.join(sorted(others)))
                reviewed = json.loads(Path(inventory).read_text())
                if reviewed.get('source') != str(source) or reviewed.get('leases') != others:
                    fail('lease inventory does not match the current source and other live lease records')
                if sorted(reviewed.get('unrelated', [])) != sorted(others):
                    fail('lease inventory must classify every other live lease as unrelated')
            if expected is not None and active != expected:
                fail('lease snapshot changed during offload')
            yield active
        finally:
            fcntl.flock(handle, fcntl.LOCK_UN)


def check_open_handles(path):
    result = subprocess.run(['lsof', '-n', '-P', '+D', str(path)], capture_output=True, text=True)
    if result.returncode not in (0, 1) or result.stderr.strip():
        fail('could not establish open handles: ' + result.stderr.strip())
    if result.returncode == 0 or result.stdout.strip():
        fail('source or destination has open handles')


def attrs(path):
    # xattr and ls expose macOS metadata that this Python build cannot read directly.
    xattr = subprocess.run(['/usr/bin/xattr', '-l', str(path)], capture_output=True, check=True).stdout
    acl = subprocess.run(['/bin/ls', '-lde', str(path)], capture_output=True, check=True).stdout
    return {'xattr': hashlib.sha256(xattr).hexdigest(),
            'acl': hashlib.sha256(b'\n'.join(acl.splitlines()[1:])).hexdigest()}


def copy_tree(source, dest):
    subprocess.run(['ditto', '--rsrc', '--extattr', '--acl', str(source), str(dest)], check=True)


def manifest(root):
    root = no_links(root)
    entries = {}
    total = 0
    root_device = root.stat().st_dev
    def scan_error(error):
        raise error
    for directory, dirs, files in os.walk(root, followlinks=False, onerror=scan_error):
        dirs.sort(); files.sort()
        for path in [Path(directory), *(Path(directory) / name for name in files)]:
            st = path.lstat()
            if st.st_dev != root_device or (path != root and os.path.ismount(path)):
                fail(f'nested filesystem: {path}')
            if stat.S_ISLNK(st.st_mode) or not (stat.S_ISREG(st.st_mode) or stat.S_ISDIR(st.st_mode)):
                fail(f'unsupported file type: {path}')
            if stat.S_ISREG(st.st_mode) and st.st_nlink != 1:
                fail(f'hard-linked file requires manual handling: {path}')
            item = {'type': 'dir' if stat.S_ISDIR(st.st_mode) else 'file',
                    'mode': stat.S_IMODE(st.st_mode), 'uid': st.st_uid, 'gid': st.st_gid,
                    'flags': getattr(st, 'st_flags', 0), 'size': st.st_size if stat.S_ISREG(st.st_mode) else 0,
                    'mtime_ns': st.st_mtime_ns, 'xattrs': attrs(path)}
            if item['type'] == 'file':
                h = hashlib.sha256()
                with path.open('rb') as f:
                    for block in iter(lambda: f.read(1024 * 1024), b''):
                        h.update(block)
                after = path.stat()
                if (st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns) != (after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns):
                    fail(f'source changed while hashing: {path}')
                item['sha256'] = h.hexdigest()
                total += st.st_size
            entries[str(path.relative_to(root))] = item
        for name in dirs:
            p = Path(directory) / name
            if p.is_symlink():
                fail(f'symlink in source: {p}')
    return entries, total


def destination(source):
    return SIDECAR / 'kuluu-artifacts' / source.name


def run(source, uuid, mode, inventory=None, owner=None, target=None):
    source = check_source(source)
    dest = Path(os.path.abspath(target)) if target else destination(source)
    if not dest.is_relative_to(SIDECAR) or dest == SIDECAR:
        fail('destination must be below Sidecar')
    no_links(dest)
    backup = source.with_name(source.name + '.offload-rollback')
    if backup.exists() or backup.is_symlink():
        fail('rollback path already exists')
    with lease_snapshot(source, owner, inventory) as snapshot:
        pass
    ident = volume(uuid)
    if dest.parent.exists() and dest.parent.stat().st_dev != SIDECAR.stat().st_dev:
        fail('destination is on a different mounted filesystem')
    check_open_handles(source)
    initial, size = manifest(source)
    free = shutil.disk_usage(SIDECAR).free
    if mode != 'commit' and free < size:
        fail('Sidecar has insufficient free space for a complete copy')
    if mode == 'plan':
        if dest.exists() or dest.is_symlink():
            fail('destination already exists')
        with lease_snapshot(source, owner, inventory, snapshot):
            pass
        return {'mode': mode, 'source': str(source), 'destination': str(dest),
                'volume': ident, 'bytes': size, 'free_bytes': free}
    if mode == 'prepare':
        if dest.exists() or dest.is_symlink():
            fail('destination already exists')
        dest.parent.mkdir(exist_ok=True)
        no_links(dest.parent)
        copy_tree(source, dest)
        copied, _ = manifest(dest)
        again, _ = manifest(source)
        if initial != again or initial != copied or volume(uuid) != ident:
            fail('copy verification or source stability failed; destination retained for inspection')
        with lease_snapshot(source, owner, inventory, snapshot):
            pass
        return {'mode': mode, 'destination': str(dest), 'verified': True}
    if not dest.is_dir() or dest.is_symlink():
        fail('prepared destination missing or symlinked')
    check_open_handles(dest)
    copied, _ = manifest(dest)
    again, _ = manifest(source)
    if initial != copied or initial != again or volume(uuid) != ident:
        fail('prepared destination or source changed')
    check_open_handles(source)
    check_open_handles(dest)
    # Keep the registry locked through the short rename and link transaction.
    with lease_snapshot(source, owner, inventory, snapshot):
        os.rename(source, backup)
        try:
            os.symlink(dest, source, target_is_directory=True)
            if source.resolve(strict=True) != dest.resolve(strict=True):
                fail('link verification failed')
        except BaseException:
            if source.is_symlink():
                source.unlink()
            os.rename(backup, source)
            raise
    return {'mode': mode, 'link': str(source), 'destination': str(dest), 'rollback': str(backup)}

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('source', type=Path)
    p.add_argument('--volume-uuid', required=True)
    p.add_argument('--lease-owner', required=True, help='owner of the artifact:<absolute source> lease')
    p.add_argument('--destination', type=Path, help='destination directory below the verified Sidecar mount')
    p.add_argument('--lease-inventory', type=Path, help='reviewed JSON with source, exact live leases, and unrelated lease names')
    modes = p.add_mutually_exclusive_group()
    modes.add_argument('--prepare', action='store_true')
    modes.add_argument('--commit', action='store_true')
    a = p.parse_args()
    try:
        print(json.dumps(run(a.source, a.volume_uuid, 'prepare' if a.prepare else 'commit' if a.commit else 'plan', a.lease_inventory, a.lease_owner, a.destination), indent=2))
    except (OSError, ValueError, subprocess.SubprocessError, RuntimeError) as e:
        print(f'offload refused: {e}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
