#!/usr/bin/env python3
"""Tiered store for artifact directories on removable volumes.

Each offloaded directory has an index entry in artifacts/.index and a hash manifest.
The entry lists the tiers that hold a verified copy. artifacts/<name> becomes a symlink
to the first available tier, so existing paths keep working. `relink` fails over
between tiers when a volume comes or goes.

Commands: status, plan, init, offload, archive, replicate, relink, fetch, publish, share-index, stage-workers,
locate, evidence-dir.

`stage-workers` moves idle worker directories from build/<actor> to artifacts/build-<actor> and links the
old path there, so the tiering below also covers worker evidence.

`archive` packs a directory into one name.tar.zst on a tier. One large sequential write
beats many small SMB writes, and the link points at the archive file. `fetch` unpacks it.

The kuluu tier also holds a shared index in <tier root>/.index, which every host reads. `publish` archives
a directory there and keeps the local copy. `fetch NAME` on a host without NAME unpacks it from the shared
index and verifies the archive hash and the manifest. `share-index` copies existing local entries into it.

A tier with an `ssh` host in the config receives `archive` and `publish` over ssh, without the mount.

Evidence lives in the main checkout's artifacts/<actor>, so a worktree removal cannot take it.
`evidence-dir` prints that directory and links a worktree's artifacts/<actor> to it. `locate PATH` reads where
an old cited path went: a live worktree, build/worktree-archive, artifacts/worktree-archive-*, or the shared index.
"""
import argparse
import contextlib
import errno
import fcntl
import fnmatch
import glob
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import socket
import stat
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import uuid
from concurrent.futures import ThreadPoolExecutor

import build_storage
import lsof_deadline

ARTIFACTS = build_storage.PRIMARY / 'artifacts'
WORKTREE_ARTIFACTS = build_storage.ROOT / 'artifacts'  # equals ARTIFACTS in the main checkout
LOCK_WAIT_SECONDS = 120
BUILD = build_storage.PRIMARY / 'build'
INDEX_NAME = '.index'
MARKER = '.kuluu-tier-id'
PARTIAL = '.partial'
ARCHIVE = '.tar.zst'
DEFAULT_TIERS = [
    {'name': 'kuluu', 'mount': '/Volumes/Kuluu', 'root': '/Volumes/Kuluu/src/kuluu/artifacts/.store'},
]
SHARED_TIER = 'kuluu'
PUBLISH_REFUSED = {'network'}  # holds login credentials
CREDENTIAL_FILE = re.compile(r'(creds|credentials)[^/]*\.json$', re.I)  # a worker's private login file
IDLE_HOURS = 48
MIN_BYTES = 64 << 20
# Worker actors are `<session>-wN` or `<session>-rN`. Each name belongs to one worker, so nothing writes there again.
WORKER_DIR = re.compile(r'^[a-z][a-z0-9-]*-[wr][0-9]+$')
WORKER_PREFIX = 'build-'
WORKER_IDLE_HOURS = 24
OPEN_HANDLES_WAIT = 120.0
FINDER_FILE = '.DS_Store'
# lsof prints this about a share that does not answer. The directories checked here are on the local disk.
HUNG_SHARE_WARNING = re.compile(r"can't stat\(\) smbfs file system|^\s*Output information may be incomplete\.$"
                                r'|^\s*assuming "dev=[0-9a-f]+" from mount table$')
OUTBOX = 'outbox'  # artifacts/.index/outbox holds packed archives until their upload ends
OUTBOX_RESERVE = 15 << 30  # local space that packing leaves free for builds and trials
SSH = ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', '-o', 'ServerAliveInterval=5',
       '-o', 'ServerAliveCountMax=4']
UPLOAD_STALLS = 6
UPLOAD_RETRY_SECONDS = 10
INDEX_LOCK_TRIES = 1200  # about one per second; a publish through a mount holds the lock for its whole copy
NO_MARKER = 93  # exit status of a remote command that finds no matching tier marker
RETIRED = 'worktree-archive'  # build/worktree-archive/<branch> holds the ignored files of retired worktrees


def fail(message):
    raise RuntimeError(message)


def index_dir():
    return ARTIFACTS / INDEX_NAME


def load_config():
    path = index_dir() / 'config.json'
    saved = json.loads(path.read_text()) if path.exists() else {}
    return {'tiers': saved.get('tiers', DEFAULT_TIERS), 'ids': saved.get('ids', {})}


def save_config(config):
    index_dir().mkdir(exist_ok=True)
    write_json(index_dir() / 'config.json', config)


def write_json(path, value):
    fd, temporary = tempfile.mkstemp(dir=path.parent, prefix='.tmp-')
    try:
        with os.fdopen(fd, 'w') as output:
            json.dump(value, output, indent=1, sort_keys=True)
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)


@contextlib.contextmanager
def store_lock(wait_seconds=0):
    """Hold the store lock. Poll for up to wait_seconds while another process holds it, then refuse."""
    index_dir().mkdir(exist_ok=True)
    deadline = None
    with (index_dir() / 'store.lock').open('a') as handle:
        while True:
            try:
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except OSError:
                deadline = deadline or time.monotonic() + wait_seconds
                if time.monotonic() >= deadline:
                    fail(f'another artifact_store process is running (waited {wait_seconds:g} s; raise --wait)')
                time.sleep(0.5)
        yield


def mounted(mount):
    """A tier exists only on a distinct, mounted filesystem, never a plain directory at the mount path."""
    mount = Path(mount)
    try:
        return (not mount.is_symlink() and os.path.ismount(mount)
                and mount.stat().st_dev != mount.parent.stat().st_dev)
    except OSError:
        return False


def unanswered(mount):
    """Why the share at `mount` is unavailable when it does not answer, else None.

    Every other call on a hung share blocks, `os.path.ismount` included, so ask this first."""
    if lsof_deadline.answers(mount):
        return None
    return f'{mount} is unavailable: the share does not answer'


def hung_mount(path):
    """The reason when `path` passes through an artifacts link into a share that does not answer, else None."""
    path = Path(path)
    if not path.is_relative_to(ARTIFACTS) or path == ARTIFACTS:
        return None
    link = ARTIFACTS / path.relative_to(ARTIFACTS).parts[0]
    if not link.is_symlink():
        return None
    target = Path(os.readlink(link))
    for tier in load_config()['tiers']:
        if target.is_relative_to(tier['mount']):
            return unanswered(tier['mount'])
    return None


def tier_available(tier, config):
    """Return None when the tier is usable, otherwise the reason it is not."""
    reason = unanswered(tier['mount'])
    if reason:
        return reason
    if not mounted(tier['mount']):
        return f"{tier['mount']} is not mounted"
    root = Path(tier['root'])
    expected = config['ids'].get(tier['name'])
    try:
        found = (root / MARKER).read_text().strip()
    except OSError:
        return f"{root} has no tier marker (run init)"
    if not expected:
        return (f"this host has no recorded id for the {tier['name']} tier; run `artifact_store.py init {tier['name']}`, "
                f"which reads the marker in {root} and does not change it")
    if found != expected:
        return f"{root} tier marker does not match"
    return None


def tier_named(config, name):
    for tier in config['tiers']:
        if tier['name'] == name:
            return tier
    fail(f'unknown tier: {name}')


def init_tier(name):
    config = load_config()
    tier = tier_named(config, name)
    if unanswered(tier['mount']):
        fail(unanswered(tier['mount']))
    if not mounted(tier['mount']):
        fail(f"{tier['mount']} is not a mounted volume; refusing to create {tier['root']}")
    root = Path(tier['root'])
    root.mkdir(parents=True, exist_ok=True)
    marker = root / MARKER
    if marker.exists():
        config['ids'][name] = marker.read_text().strip()
    else:
        config['ids'][name] = str(uuid.uuid4())
        marker.write_text(config['ids'][name] + '\n')
    save_config(config)
    return {'tier': name, 'root': str(root), 'id': config['ids'][name]}


def entry_path(name):
    return index_dir() / f'{name}.json'


def load_entry(name):
    path = entry_path(name)
    return json.loads(path.read_text()) if path.exists() else None


def load_manifest(name):
    with gzip.open(index_dir() / f'{name}.manifest.json.gz', 'rt') as handle:
        return json.load(handle)


def save_entry(entry, manifest=None):
    index_dir().mkdir(exist_ok=True)
    if manifest is not None:
        fd, temporary = tempfile.mkstemp(dir=index_dir(), prefix='.tmp-')
        with os.fdopen(fd, 'wb') as raw, gzip.GzipFile(fileobj=raw, mode='wb') as zipped:
            zipped.write(json.dumps(manifest, sort_keys=True).encode())
        os.replace(temporary, index_dir() / f"{entry['name']}.manifest.json.gz")
    write_json(entry_path(entry['name']), entry)


def hash_file(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as handle:
        for block in iter(lambda: handle.read(4 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


def manifest_of(root, *, with_mode=True, workers=4):
    """Map each relative path to its type, size, hash or link target, and mode."""
    root = Path(root)
    entries, files = {}, []
    for directory, dirs, names in os.walk(root, followlinks=False):
        dirs.sort()
        for name in sorted(dirs + names):
            path = Path(directory) / name
            st = path.lstat()
            relative = str(path.relative_to(root))
            if stat.S_ISLNK(st.st_mode):
                entries[relative] = {'type': 'link', 'target': os.readlink(path)}
            elif stat.S_ISDIR(st.st_mode):
                if os.path.ismount(path):
                    fail(f'nested filesystem: {path}')
                entries[relative] = {'type': 'dir', 'mode': stat.S_IMODE(st.st_mode)}
            elif stat.S_ISREG(st.st_mode):
                entries[relative] = {'type': 'file', 'size': st.st_size, 'mode': stat.S_IMODE(st.st_mode)}
                files.append((relative, path, st))
            else:
                fail(f'unsupported file type: {path}')
    def work(item):
        relative, path, st = item
        digest = hash_file(path)
        after = path.lstat()
        if (st.st_size, st.st_mtime_ns) != (after.st_size, after.st_mtime_ns):
            fail(f'changed while hashing: {path}')
        return relative, digest
    with ThreadPoolExecutor(workers) as pool:
        for relative, digest in pool.map(work, files):
            entries[relative]['sha256'] = digest
    return entries


def comparable(manifest):
    """Drop the mode: SMB volumes do not keep it, and the index restores it on fetch."""
    return {path: {k: v for k, v in item.items() if k != 'mode'} for path, item in manifest.items()}


def content(manifest):
    """The comparable manifest without the files Finder writes into each directory a person opens."""
    return {path: value for path, value in comparable(manifest).items() if os.path.basename(path) != FINDER_FILE}


def total_bytes(manifest):
    return sum(item.get('size', 0) for item in manifest.values())


def newest_change(path, hours):
    # A Finder file also updates the time of its directory, so only the other entries show activity.
    result = subprocess.run(['find', str(path), '!', '-type', 'd', '!', '-name', FINDER_FILE,
                             '-newermt', f'-{hours} hours', '-print', '-quit'],
                            capture_output=True, text=True)
    return result.stdout.strip()


def open_handles(path):
    """Return the first holder as `command pid`, or None. One retry skips short-lived readers such as indexers."""
    for attempt in range(2):
        try:
            # `+D` reads every file of the directory, so this deadline is longer than a port lookup's.
            result = lsof_deadline.lsof('-n', '-P', '+D', str(path), wait=OPEN_HANDLES_WAIT)
        except lsof_deadline.NoAnswer as error:
            fail(f'could not establish open handles: {error}')
        problem = '\n'.join(line for line in result.stderr.splitlines() if not HUNG_SHARE_WARNING.search(line)).strip()
        if result.returncode not in (0, 1) or problem:
            fail(f'could not establish open handles: {problem or result.returncode}')
        lines = result.stdout.strip().splitlines()[1:]
        if not lines:
            return None
        if attempt == 0:
            time.sleep(5)
    fields = lines[0].split()
    return f'{fields[0]} pid {fields[1]}'


def tracked_names():
    result = subprocess.run(['git', '-C', str(build_storage.PRIMARY), 'ls-files', 'artifacts'],
                            capture_output=True, text=True, check=True)
    return {line.split('/')[1] for line in result.stdout.splitlines() if line.count('/') >= 2}


def lease_conflict(name, owner=None):
    """Refuse a directory that any live lease mentions, since lease names are free text. `owner`'s own leases pass."""
    import lease
    path = lease.lease_dir() / 'leases.json'
    if not path.exists():
        return None
    for resource, record in json.loads(path.read_text()).items():
        expires = record.get('expires') if isinstance(record, dict) else None
        if isinstance(expires, (int, float)) and expires <= time.time():
            continue
        if owner and (resource == f'active:{owner}'
                      or isinstance(record, dict) and record.get('owner') == owner):
            continue
        if name in resource or name in json.dumps(record):
            return resource
    return None


def eligible(name, *, idle_hours=IDLE_HOURS, tracked=None):
    """Return None when the directory can move, otherwise the reason it cannot."""
    path = ARTIFACTS / name
    if path.is_symlink() or not path.is_dir():
        return 'not a local directory'
    if name.startswith('.'):
        return 'hidden'
    if name in (tracked if tracked is not None else tracked_names()):
        return 'contains tracked files'
    recent = newest_change(path, idle_hours)
    if recent:
        return f'active within {idle_hours} h: {Path(recent).relative_to(ARTIFACTS)}'
    leased = lease_conflict(name)
    if leased:
        return f'live lease: {leased}'
    holder = open_handles(path)
    if holder:
        return f'open handles: {holder}'
    return None


def rsync(source, destination):
    destination.mkdir(parents=True, exist_ok=True)
    subprocess.run(['rsync', '-rlt', '--delete', f'{source}/', f'{destination}/'], check=True)


def copy_verified(source, destination, manifest):
    """Copy to a partial path, compare it with the manifest, then rename it into place."""
    if destination.exists() or destination.is_symlink():
        fail(f'destination exists: {destination}')
    partial = destination.with_name(destination.name + PARTIAL)
    rsync(source, partial)  # tops up an interrupted copy; the manifest comparison decides whether it is complete
    copied = manifest_of(partial, workers=8)
    if comparable(copied) != comparable(manifest):
        fail(f'copy does not match its manifest; kept for inspection: {partial}')
    os.rename(partial, destination)


def copy_archive(source, destination, sha256):
    """Copy one archive file to a partial path, check its hash, then rename it into place."""
    if destination.exists() or destination.is_symlink():
        fail(f'destination exists: {destination}')
    partial = destination.with_name(destination.name + PARTIAL)
    shutil.copyfile(source, partial)
    if hash_file(partial) != sha256:
        partial.unlink()
        fail(f'archive copy does not match its hash: {destination.name}')
    os.rename(partial, destination)


def unpack(archive, staged):
    staged.mkdir()
    with subprocess.Popen(['zstd', '-dc', '-q', str(archive)], stdout=subprocess.PIPE) as zstd:
        tar = subprocess.run(['tar', '-xpf', '-', '--strip-components', '1', '-C', str(staged)], stdin=zstd.stdout)
        zstd.stdout.close()
    if tar.returncode or zstd.returncode:
        fail(f'could not unpack {archive.name}')


def best_path(entry, config):
    for tier in config['tiers']:
        path = entry['tiers'].get(tier['name'])
        if path and tier_available(tier, config) is None and Path(path).exists():
            return Path(path)
    return None


def replace_link(link, target):
    temporary = link.with_name(link.name + '.link-tmp')
    temporary.unlink(missing_ok=True)
    os.symlink(target, temporary)
    os.replace(temporary, link)


def offload(name, tier_name='kuluu', *, idle_hours=IDLE_HOURS):
    config = load_config()
    tier = tier_named(config, tier_name)
    reason = tier_available(tier, config)
    if reason:
        fail(reason)
    reason = eligible(name, idle_hours=idle_hours)
    if reason:
        fail(f'{name}: {reason}')
    source = ARTIFACTS / name
    before = manifest_of(source)
    destination = Path(tier['root']) / name
    if shutil.disk_usage(tier['root']).free < total_bytes(before) * 1.05:
        fail(f'{tier_name} has too little free space for {name}')
    copy_verified(source, destination, before)
    if comparable(manifest_of(source)) != comparable(before):
        # A writer touched the source during the copy. Keep the copy as a partial that the next run tops up.
        os.rename(destination, destination.with_name(destination.name + PARTIAL))
        fail(f'{name} changed during the copy; the copy is kept as a partial in {tier_name} and the local directory is kept')
    entry = {'name': name, 'bytes': total_bytes(before), 'files': len(before),
             'tiers': {tier_name: str(destination)}, 'created': time.time()}
    save_entry(entry, before)
    retire_local(source, destination)
    return entry


def retire_local(source, destination, *, through_mount=True):
    """Replace the local directory with a link to its verified copy; undo the link when it does not resolve.

    A copy that was verified over ssh needs no mount, so its link may dangle until the share is mounted."""
    retired = source.with_name(source.name + '.offloading')
    os.rename(source, retired)
    try:
        os.symlink(destination, source)
        if through_mount and source.resolve(strict=True) != destination.resolve(strict=True):
            fail('link verification failed')
    except BaseException:
        if source.is_symlink():
            source.unlink()
        os.rename(retired, source)
        raise
    for attempt in range(3):
        try:
            shutil.rmtree(retired)
            break
        except OSError:
            # Finder can write a .DS_Store into the directory while it is deleted. The verified copy is already live.
            time.sleep(2)


def touched_since(path, started_ns):
    """True when any file or directory under path changed after started_ns. Reads only metadata."""
    for directory, dirs, names in os.walk(path, followlinks=False):
        for name in dirs + names + ['.']:
            st = os.lstat(os.path.join(directory, name))
            if max(st.st_mtime_ns, st.st_ctime_ns) > started_ns:
                return True
    return False


def changed_since(path, started_ns, before):
    """True when the contents of path differ from `before`. Hashes them only when a timestamp moved."""
    return touched_since(path, started_ns) and content(manifest_of(path)) != content(before)


def manifest_from_archive(archive, name):
    """Stream an archive through its hash check and return the manifest of its contents."""
    entries = {}
    with subprocess.Popen(['zstd', '-dc', '-q', str(archive)], stdout=subprocess.PIPE) as proc:
        with tarfile.open(fileobj=proc.stdout, mode='r|') as tar:
            for member in tar:
                relative = os.path.normpath(member.name)
                if relative == name:
                    continue
                if not relative.startswith(name + os.sep):
                    fail(f'unexpected path in archive: {member.name}')
                relative = relative[len(name) + 1:]
                if member.isdir():
                    entries[relative] = {'type': 'dir'}
                elif member.issym():
                    entries[relative] = {'type': 'link', 'target': member.linkname}
                elif member.islnk():
                    # A hard link repeats the contents of an earlier member, which the manifest lists as a plain file.
                    first = os.path.normpath(member.linkname)[len(name) + 1:]
                    if first not in entries:
                        fail(f'hard link before its target: {member.name}')
                    entries[relative] = dict(entries[first])
                elif member.isreg():
                    digest, size = hashlib.sha256(), 0
                    handle = tar.extractfile(member)
                    for block in iter(lambda: handle.read(4 << 20), b''):
                        digest.update(block)
                        size += len(block)
                    entries[relative] = {'type': 'file', 'size': size, 'sha256': digest.hexdigest()}
                else:
                    fail(f'unsupported archive member: {member.name}')
        proc.stdout.read()
    if proc.returncode:
        fail(f'zstd could not read {archive}')
    return entries


def pack(source, archive):
    """Write source as a zstd tar. Level 3 skips incompressible PNG data quickly and shrinks logs and raw frames."""
    environment = {**os.environ, 'COPYFILE_DISABLE': '1'}
    with open(archive, 'wb') as out:
        tar = subprocess.Popen(['tar', '--no-xattrs', '-cf', '-', '-C', str(source.parent), source.name],
                               stdout=subprocess.PIPE, env=environment)
        zstd = subprocess.run(['zstd', '-T0', '-3', '-q'], stdin=tar.stdout, stdout=out)
        tar.stdout.close()
        if tar.wait() or zstd.returncode:
            fail(f'could not pack {source.name}')


def pack_checked(source, archive, before, started):
    """Pack source and prove that the archive holds the `before` manifest. A failure leaves no archive."""
    try:
        pack(source, archive)
        if content(manifest_from_archive(archive, source.name)) != content(before):
            fail(f'{source.name}: the archive does not match its manifest')
        if changed_since(source, started, before):
            fail(f'{source.name} changed while it was packed; the local directory is kept')
    except BaseException:
        archive.unlink(missing_ok=True)
        raise


def store_archive(source, destination, before, started):
    """Write the verified archive of source through the mount. Return its size and SHA-256."""
    partial = destination.with_name(destination.name + PARTIAL)
    partial.unlink(missing_ok=True)
    pack_checked(source, partial, before, started)
    os.replace(partial, destination)
    return destination.stat().st_size, hash_file(destination)


def still_holds(archive, name, before):
    """Whether an archive kept from an interrupted upload still matches the directory."""
    try:
        return content(manifest_from_archive(archive, name)) == content(before)
    except (RuntimeError, OSError, tarfile.TarError):
        return False


def remote(host, command, stdin=subprocess.DEVNULL):
    """Run a shell command on the tier's host. A dead connection ends it in about 20 seconds."""
    return subprocess.run([*SSH, host, command], stdin=stdin, capture_output=True)


class SshTier:
    """Writes to a tier over ssh, so a hung or missing share mount does not stop them.

    Each byte crosses the network once: the archive is packed and checked on the local disk, then uploaded.
    Through a mount, the same checks read the whole archive back twice.
    """

    def __init__(self, tier, config):
        self.host, self.root = tier['ssh'], Path(tier['root'])
        self.id = config['ids'].get(tier['name'], '')
        self.index = self.root / INDEX_NAME

    def run(self, command, stdin=subprocess.DEVNULL):
        # The marker proves that the volume is mounted on the host, not an empty directory at its path.
        marker = shlex.quote(str(self.root / MARKER))
        guard = f'[ "$(cat {marker})" = {shlex.quote(self.id or "unset")} ] || exit {NO_MARKER}; '
        # The host's login shell can be zsh, which reserves names such as `status`.
        return remote(self.host, f'sh -c {shlex.quote(guard + command)}', stdin)

    def check(self, command, stdin=subprocess.DEVNULL):
        result = self.run(command, stdin)
        if result.returncode == NO_MARKER:
            fail(f'{self.host}: {self.root} tier marker does not match')
        if result.returncode:
            fail(f'{self.host}: {result.stderr.decode(errors="replace").strip() or result.returncode}')
        return result.stdout

    def unavailable(self):
        try:
            self.check('true')
        except RuntimeError as error:
            return str(error)
        return None

    def free(self):
        return int(self.check(f'df -Pk {shlex.quote(str(self.root))} | tail -1').split()[3]) * 1024

    def read(self, path):
        """The bytes of a file on the tier, or None when it does not exist."""
        quoted = shlex.quote(str(path))
        return self.check(f'if [ -e {quoted} ]; then cat {quoted}; fi') or None

    def shared_entry(self, name):
        text = self.read(self.index / f'{name}.json')
        return json.loads(text) if text else None

    def shared_manifest(self, name):
        return json.loads(gzip.decompress(self.read(self.index / f'{name}.manifest.json.gz')))

    def share(self, entry, manifest):
        """List an archive in the shared index, under the same exclusive-create lock as `tier_lock`."""
        name = entry['name']
        lock = shlex.quote(str(self.index / 'share.lock.owner'))
        stale = SHARE_LOCK_STALE_SECONDS // 60
        body = {f'{name}.manifest.json.gz': gzip.compress(json.dumps(manifest, sort_keys=True).encode()),
                f'{name}.json': json.dumps(entry, indent=1, sort_keys=True).encode()}
        token = uuid.uuid4().hex
        sent = []
        for file, data in body.items():
            temporary = shlex.quote(str(self.index / f'.tmp-{token}-{file}'))
            with tempfile.TemporaryFile() as handle:
                handle.write(data)
                handle.seek(0)
                self.check(f'mkdir -p {shlex.quote(str(self.index))} && cat > {temporary}', handle)
            sent.append(f'mv -f {temporary} {shlex.quote(str(self.index / file))}')
        self.check(f'n=0; until (set -C; echo {token} > {lock}) 2>/dev/null; do n=$((n+1)); '
                   f'find {lock} -mmin +{stale} -delete 2>/dev/null; '
                   f'[ $n -lt {INDEX_LOCK_TRIES} ] || {{ echo "another host holds the shared index lock" >&2; exit 5; }}; sleep 1; done; '
                   f'{" && ".join(sent)}; rc=$?; rm -f {lock}; exit $rc')

    def store(self, source, destination, before, started):
        """Pack source locally, upload it, and return its size and SHA-256."""
        outbox = index_dir() / OUTBOX
        outbox.mkdir(parents=True, exist_ok=True)
        staged = outbox / destination.name
        if not (staged.is_file() and still_holds(staged, source.name, before)):
            staged.unlink(missing_ok=True)
            if shutil.disk_usage(outbox).free < total_bytes(before) + OUTBOX_RESERVE:
                fail(f'{source.name}: too little local space to pack it before the upload')
            partial = outbox / (destination.name + PARTIAL)
            pack_checked(source, partial, before, started)
            os.replace(partial, staged)
        size, sha256 = staged.stat().st_size, hash_file(staged)
        self.upload(staged, destination, sha256)
        if changed_since(source, started, before):
            fail(f'{source.name} changed while it was uploaded; the local directory is kept')
        staged.unlink()
        return size, sha256

    def upload(self, archive, destination, sha256):
        """Send an archive, resume it after a lost connection, and rename it once the remote hash matches.

        The partial name carries the hash, so a resumed upload never continues the bytes of another archive.
        """
        size = archive.stat().st_size
        partial = shlex.quote(str(destination.with_name(f'{destination.name}.{sha256[:12]}{PARTIAL}')))
        final = shlex.quote(str(destination))
        stored = self.check(f'if [ -f {final} ] && [ "$(wc -c < {final})" -eq {size} ]; then shasum -a 256 < {final}; fi')
        if stored.split()[:1] == [sha256.encode()]:
            return  # an earlier run uploaded it and stopped before the index entry
        best, stalled, reason = -1, 0, ''
        while stalled < UPLOAD_STALLS:
            if stalled:
                time.sleep(UPLOAD_RETRY_SECONDS)
            probe = self.run(f'if [ -f {partial} ]; then wc -c < {partial}; else echo 0; fi')
            if probe.returncode == NO_MARKER:
                fail(f'{self.host}: {self.root} tier marker does not match')
            if probe.returncode:
                stalled, reason = stalled + 1, probe.stderr.decode(errors='replace').strip()
                continue
            offset = int(probe.stdout)
            if offset >= size:
                break
            stalled = 0 if offset > best else stalled + 1
            best = max(best, offset)
            with open(archive, 'rb', buffering=0) as handle:
                handle.seek(offset)
                sent = self.run(f'cat >> {partial}', handle)
            reason = sent.stderr.decode(errors='replace').strip()
        else:
            fail(f'{archive.name}: the upload to {self.host} stalled at {max(best, 0)} of {size} bytes; '
                 f'the next run resumes it: {reason}')
        self.check(f'sum=$(shasum -a 256 < {partial}) || exit 1; '
                   f'if [ "${{sum%% *}}" = {sha256} ]; then mv -f {partial} {final}; '
                   f'else rm -f {partial}; echo "{archive.name}: hash mismatch after the upload" >&2; exit 4; fi')


def ssh_tier(name, config):
    """The ssh writer of a tier, or None when this host writes to it through the mount."""
    tier = tier_named(config, name)
    return SshTier(tier, config) if tier.get('ssh') else None


def write_blocked(tier, config):
    """Why this host cannot write to the tier now, else None."""
    writer = ssh_tier(tier['name'], config)
    return writer.unavailable() if writer else tier_available(tier, config)


def tier_free(tier, config):
    writer = ssh_tier(tier['name'], config)
    return writer.free() if writer else shutil.disk_usage(tier['root']).free


def drop_dead_sockets(path):
    """Remove the Unix sockets and FIFOs a dead worker's clients left. Return the live ones, which keep the directory."""
    live = []
    for candidate in path.rglob('*'):
        mode = candidate.lstat().st_mode
        if stat.S_ISSOCK(mode):
            with socket.socket(socket.AF_UNIX) as probe:
                try:
                    probe.connect(str(candidate))
                    live.append(str(candidate))
                except OSError:
                    candidate.unlink()
        elif stat.S_ISFIFO(mode):
            # A non-blocking open for writing fails with ENXIO when no process reads the FIFO.
            try:
                os.close(os.open(candidate, os.O_WRONLY | os.O_NONBLOCK))
                live.append(str(candidate))
            except OSError as error:
                if error.errno != errno.ENXIO:
                    raise
                candidate.unlink()
    return live


def archive(name, tier_name='kuluu', *, idle_hours=IDLE_HOURS):
    config = load_config()
    tier = tier_named(config, tier_name)
    writer = ssh_tier(tier_name, config)
    reason = write_blocked(tier, config)
    if reason:
        fail(reason)
    reason = eligible(name, idle_hours=idle_hours)
    if reason:
        fail(f'{name}: {reason}')
    source = ARTIFACTS / name
    if name.startswith((WORKER_PREFIX, f'{RETIRED}-')):
        live = drop_dead_sockets(source)
        if live:
            fail(f'{name}: a process still listens on {live[0]}')
    started = time.time_ns()
    before = manifest_of(source)
    if tier_free(tier, config) < total_bytes(before) * 1.05:
        fail(f'{tier_name} has too little free space for {name}')
    destination = Path(tier['root']) / (name + ARCHIVE)
    root = Path(tier['root'])
    shared = None
    if tier_name == SHARED_TIER:
        shared = writer.shared_entry(name) if writer else shared_entry(name, root)
    if shared and (writer or destination.is_file()):
        # A published directory keeps its local copy. When that copy still matches the shared archive, retire it.
        if content(writer.shared_manifest(name) if writer else shared_manifest(name, root)) != content(before):
            fail(f'{name}: the local directory differs from its published archive; publish it with --replace')
        save_entry(shared, before)
        retire_local(source, destination, through_mount=not writer)
        return shared
    # An archive that no shared entry lists, beside a local directory that was never retired, is left from a run
    # that failed after packing. Packing again replaces it.
    leftover = not writer and tier_name == SHARED_TIER and destination.is_file()
    if not writer and (destination.exists() or destination.is_symlink()) and not leftover:
        fail(f'destination exists: {destination}')
    archive_bytes, sha256 = (writer.store if writer else store_archive)(source, destination, before, started)
    entry = {'name': name, 'bytes': total_bytes(before), 'files': len(before), 'format': 'tar.zst',
             'archive_bytes': archive_bytes, 'archive_sha256': sha256,
             'archive': destination.name, 'tiers': {tier_name: str(destination)}, 'created': time.time(),
             **origin_stamp()}
    save_entry(entry, before)
    if tier_name == SHARED_TIER:
        writer.share(entry, before) if writer else share_entry(entry, before)
    retire_local(source, destination, through_mount=not writer)
    return entry


def replicate(name, tier_name):
    config = load_config()
    entry = load_entry(name)
    if not entry:
        fail(f'{name} is not in the index')
    if tier_name in entry['tiers']:
        return entry
    tier = tier_named(config, tier_name)
    reason = tier_available(tier, config)
    if reason:
        fail(reason)
    source = best_path(entry, config)
    if source is None:
        fail(f'{name}: no tier with a copy is available')
    manifest = load_manifest(name)
    if shutil.disk_usage(tier['root']).free < entry.get('archive_bytes', entry['bytes']) * 1.05:
        fail(f'{tier_name} has too little free space for {name}')
    if entry.get('format') == 'tar.zst':
        destination = Path(tier['root']) / (name + ARCHIVE)
        copy_archive(source, destination, entry['archive_sha256'])
    else:
        destination = Path(tier['root']) / name
        copy_verified(source, destination, manifest)
    entry['tiers'][tier_name] = str(destination)
    save_entry(entry)
    return entry


def fetch(name):
    """Bring a copy back to local disk and verify it, then replace the link."""
    link = ARTIFACTS / name
    if not os.path.lexists(link):
        return fetch_shared(name)
    if not link.is_symlink():
        fail(f'{name} is already a local directory')
    config = load_config()
    entry = load_entry(name)
    if not entry:
        fail(f'{name} is not in the index')
    source = best_path(entry, config)
    if source is None:
        fail(f'{name}: no tier with a copy is available')
    manifest = load_manifest(name)
    if shutil.disk_usage(ARTIFACTS).free < entry['bytes'] * 1.05:
        fail('not enough local free space')
    staged = ARTIFACTS / (name + '.fetching')
    if entry.get('format') == 'tar.zst':
        shutil.rmtree(staged, ignore_errors=True)
        unpack(source, staged)
        if comparable(manifest_of(staged, workers=8)) != comparable(manifest):
            fail(f'{name}: the unpacked directory does not match its manifest; kept for inspection: {staged}')
    else:
        copy_verified(source, staged, manifest)
    for relative, item in manifest.items():
        if 'mode' in item:
            os.chmod(staged / relative, item['mode'])
    link.unlink()
    os.rename(staged, link)
    return entry


def shared_root():
    """Return the directory of the kuluu tier, where the shared index lives.

    On a host where the tier is a plain local directory, not a mount, set KULUU_ARTIFACT_SHARED_ROOT to that
    directory. The override still needs the tier marker, so a wrong path cannot receive archives.
    """
    override = os.environ.get('KULUU_ARTIFACT_SHARED_ROOT')
    if override:
        root = Path(override)
        if unanswered(root):
            fail(unanswered(root))
        if not (root / MARKER).is_file():
            fail(f'{root} has no tier marker')
        return root
    config = load_config()
    tier = tier_named(config, SHARED_TIER)
    reason = tier_available(tier, config)
    if reason:
        fail(reason)
    return Path(tier['root'])


def shared_index(root=None):
    return (root or shared_root()) / INDEX_NAME


def shared_entry(name, root=None):
    path = shared_index(root) / f'{name}.json'
    return json.loads(path.read_text()) if path.is_file() else None


def shared_has(name):
    """True when the shared index lists NAME. False when the tier is unreachable or has no such entry."""
    try:
        return shared_entry(name) is not None
    except (RuntimeError, OSError, ValueError):
        return False


# A live holder refreshes the lock file this often, so a lock file older than the stale limit
# belongs to a holder that died, even when the holder packs a large archive under the lock.
SHARE_LOCK_STALE_SECONDS = 600
SHARE_LOCK_REFRESH_SECONDS = 60


@contextlib.contextmanager
def tier_lock(root, *, wait_seconds=60):
    """Serialise index writes from every host that reaches the tier.

    flock does not exclude across hosts on an SMB share, and a lock it leaks there fails with EIO
    until the share is mounted again. An exclusive create works on the server for every host.
    """
    directory = shared_index(root)
    directory.mkdir(exist_ok=True)
    path = directory / 'share.lock.owner'
    deadline = time.monotonic() + wait_seconds
    while True:
        try:
            descriptor = os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o644)
            break
        except FileExistsError:
            try:
                age = time.time() - path.stat().st_mtime
            except FileNotFoundError:
                continue
            if age > SHARE_LOCK_STALE_SECONDS:
                path.unlink(missing_ok=True)
                continue
            if time.monotonic() > deadline:
                fail(f'another host holds the shared index lock: {path.read_text(errors="replace").strip()}')
            time.sleep(1)
    token = json.dumps({'host': socket.gethostname(), 'pid': os.getpid(), 'at': time.time(),
                        'id': uuid.uuid4().hex}) + '\n'
    with os.fdopen(descriptor, 'w') as handle:
        handle.write(token)

    def held():
        try:
            return path.read_text(errors='replace') == token
        except FileNotFoundError:
            return False

    released = threading.Event()

    def refresh():
        while not released.wait(SHARE_LOCK_REFRESH_SECONDS) and held():
            try:
                os.utime(path)
            except FileNotFoundError:
                return

    refresher = threading.Thread(target=refresh, name='share-lock-refresh', daemon=True)
    refresher.start()
    try:
        yield
    finally:
        released.set()
        refresher.join()
        if held():
            path.unlink(missing_ok=True)


def save_shared(root, entry, manifest):
    directory = shared_index(root)
    directory.mkdir(exist_ok=True)
    fd, temporary = tempfile.mkstemp(dir=directory, prefix='.tmp-')
    with os.fdopen(fd, 'wb') as raw, gzip.GzipFile(fileobj=raw, mode='wb') as zipped:
        zipped.write(json.dumps(manifest, sort_keys=True).encode())
    os.replace(temporary, directory / f"{entry['name']}.manifest.json.gz")
    write_json(directory / f"{entry['name']}.json", entry)
    for path in directory.glob(f"{entry['name']}.*json*"):
        path.chmod(0o644)  # mkstemp makes them 0600, which another host's account may not read


def shared_manifest(name, root=None):
    with gzip.open(shared_index(root) / f'{name}.manifest.json.gz', 'rt') as handle:
        return json.load(handle)


def origin_stamp():
    return {'origin_host': socket.gethostname(), 'published': time.time()}


def publish(name, *, replace=False, wait_seconds=LOCK_WAIT_SECONDS):
    """Archive artifacts/NAME to the kuluu tier now and list it in the shared index. The local copy stays.

    Only the shared index lock guards it. Publishing changes no local index entry or link, so a long offload
    sweep that holds the local store lock does not block it.
    """
    if name in PUBLISH_REFUSED or name.startswith('.') or '/' in name:
        fail(f'{name}: not publishable (credentials or hidden)')
    source = ARTIFACTS / name
    local = WORKTREE_ARTIFACTS / name
    # A worker writes evidence under its own worktree, so that copy wins over one in the main checkout.
    if local != source and local.is_dir() and not local.is_symlink():
        source = local
    if source.is_symlink():
        fail(f'{name}: not a local directory (a link already points into a tier; run share-index)')
    if not source.is_dir():
        stranded = sorted(str(path) for path in (ARTIFACTS.parent / '.claude/worktrees').glob(f'*/artifacts/{name}')
                          if path.is_dir())
        hint = f'; found it in {stranded[0]}, run publish from that worktree' if stranded else ''
        fail(f'{name}: no directory {source}{hint}')
    if not any(path.is_file() for path in source.rglob('*')):
        fail(f'{name}: {source} holds no files; find where the evidence went before you publish')
    private = sorted(str(path.relative_to(source)) for path in source.rglob('*') if CREDENTIAL_FILE.search(path.name))
    if private:
        fail(f'{name}: holds login files; remove them, then publish: {", ".join(private[:5])}')
    # Publishing copies and keeps the local directory, so the publishing worker's own leases do not block it.
    leased = lease_conflict(name, os.environ.get('BEADS_ACTOR'))
    if leased:
        fail(f'{name}: live lease: {leased}')
    config = load_config()
    writer = None if os.environ.get('KULUU_ARTIFACT_SHARED_ROOT') else ssh_tier(SHARED_TIER, config)
    if writer:
        return publish_over_ssh(name, source, writer, replace)
    root = shared_root()
    destination = root / (name + ARCHIVE)
    with tier_lock(root, wait_seconds=wait_seconds):
        if (destination.exists() or shared_entry(name, root)) and not replace:
            fail(f'{name}: already published; use --replace')
        started = time.time_ns()
        before = manifest_of(source)
        if shutil.disk_usage(root).free < total_bytes(before) * 1.05:
            fail(f'the kuluu tier has too little free space for {name}')
        archive_bytes, sha256 = store_archive(source, destination, before, started)
        entry = {'name': name, 'bytes': total_bytes(before), 'files': len(before), 'format': 'tar.zst',
                 'archive': destination.name, 'archive_bytes': archive_bytes,
                 'archive_sha256': sha256, 'tiers': {SHARED_TIER: str(destination)},
                 'created': time.time(), **origin_stamp()}
        save_shared(root, entry, before)
    return entry


def publish_over_ssh(name, source, writer, replace):
    """Publish through the ssh writer. Only the index write takes the shared lock, not the long upload."""
    if writer.shared_entry(name) and not replace:
        fail(f'{name}: already published; use --replace')
    started = time.time_ns()
    before = manifest_of(source)
    if writer.free() < total_bytes(before) * 1.05:
        fail(f'the kuluu tier has too little free space for {name}')
    destination = writer.root / (name + ARCHIVE)
    archive_bytes, sha256 = writer.store(source, destination, before, started)
    entry = {'name': name, 'bytes': total_bytes(before), 'files': len(before), 'format': 'tar.zst',
             'archive': destination.name, 'archive_bytes': archive_bytes, 'archive_sha256': sha256,
             'tiers': {SHARED_TIER: str(destination)}, 'created': time.time(), **origin_stamp()}
    writer.share(entry, before)
    return entry


def share_entry(entry, manifest):
    """List a fresh kuluu-tier archive in the shared index, so other hosts can fetch it."""
    root = Path(tier_named(load_config(), SHARED_TIER)['root'])
    with tier_lock(root):
        save_shared(root, entry, manifest)


def share_index():
    """Copy local index entries that sit on the kuluu tier into the shared index. Archives are not moved."""
    root = shared_root()
    report = {'shared': [], 'present': [], 'skipped': {}}
    with tier_lock(root):
        for path in sorted(index_dir().glob('*.json')):
            if path.name == 'config.json':
                continue
            entry = json.loads(path.read_text())
            name = entry['name']
            location = entry['tiers'].get(SHARED_TIER)
            if not location or not (root / Path(location).name).exists():
                report['skipped'][name] = 'no copy on the kuluu tier'
            elif shared_entry(name, root):
                report['present'].append(name)
            else:
                shared = {**entry, 'archive': Path(location).name, **origin_stamp()}
                shared['tiers'] = {SHARED_TIER: str(root / Path(location).name)}
                save_shared(root, shared, load_manifest(name))
                report['shared'].append(name)
    return report


def fetch_shared(name):
    """Unpack NAME from the shared index into local artifacts/NAME after checking archive hash and manifest."""
    root = shared_root()
    entry = shared_entry(name, root)
    if not entry:
        fail(f'{name} is not in the shared index')
    local = ARTIFACTS / name
    if local.exists() or local.is_symlink():
        fail(f'{name} already exists locally')
    source = root / entry.get('archive', Path(next(iter(entry['tiers'].values()))).name)
    if not source.exists():
        fail(f'{name}: the tier has no {source.name}')
    manifest = shared_manifest(name, root)
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(ARTIFACTS).free < entry['bytes'] * 1.05:
        fail('not enough local free space')
    staged = ARTIFACTS / (name + '.fetching')
    shutil.rmtree(staged, ignore_errors=True)
    if entry.get('format') == 'tar.zst':
        if hash_file(source) != entry['archive_sha256']:
            fail(f'{name}: the archive does not match its recorded hash')
        unpack(source, staged)
        if comparable(manifest_of(staged, workers=8)) != comparable(manifest):
            fail(f'{name}: the unpacked directory does not match its manifest; kept for inspection: {staged}')
    else:
        copy_verified(source, staged, manifest)
    for relative, item in manifest.items():
        if 'mode' in item:
            os.chmod(staged / relative, item['mode'])
    os.rename(staged, local)
    return entry


def relink():
    """Point each link at the first available tier; report the volumes a dangling entry needs."""
    config = load_config()
    report = {'relinked': [], 'unavailable': {}, 'ok': 0}
    for path in sorted(index_dir().glob('*.json')):
        if path.name == 'config.json':
            continue
        entry = json.loads(path.read_text())
        link = ARTIFACTS / entry['name']
        if not link.is_symlink() and link.exists():
            continue
        best = best_path(entry, config)
        if best is None:
            needs = [t['mount'] for t in config['tiers'] if t['name'] in entry['tiers']]
            report['unavailable'][entry['name']] = needs
        elif not link.is_symlink() or Path(os.readlink(link)) != best:
            replace_link(link, best)
            report['relinked'].append(entry['name'])
        else:
            report['ok'] += 1
    return report


def worker_blocked(path, idle_hours):
    """Return None when build/<actor> can move to artifacts, otherwise the reason it cannot."""
    if path.is_symlink() or not path.is_dir() or not WORKER_DIR.match(path.name):
        return 'not a worker directory'
    if any(child.name.startswith('target') for child in path.iterdir()):
        return 'holds a Cargo target, which storage hygiene owns'
    if os.path.lexists(ARTIFACTS / (WORKER_PREFIX + path.name)):
        return 'artifacts already has this name'
    if newest_change(path, idle_hours):
        return f'active within {idle_hours} h'
    leased = lease_conflict(path.name)
    return f'live lease: {leased}' if leased else None


def stage_workers(*, apply=True, idle_hours=WORKER_IDLE_HOURS):
    """Move idle build/<actor> worker directories to artifacts/build-<actor> and link the old path there.

    The move is a rename on one filesystem, so it is fast and frees nothing itself. The tiering that follows
    archives the moved directories like any other artifact, and build/<actor> keeps resolving through both links.
    """
    staged = []
    if not BUILD.is_dir():
        return staged
    for path in sorted(BUILD.iterdir()):
        if worker_blocked(path, idle_hours):
            continue
        staged.append(path.name)
        if apply:
            destination = ARTIFACTS / (WORKER_PREFIX + path.name)
            os.rename(path, destination)
            os.symlink(Path('..') / ARTIFACTS.name / destination.name, path)
    return staged


def live_worktree_names():
    """Names a live worktree can have as an entry of build/worktree-archive: its branch with `/` as `_`, and its directory."""
    result = subprocess.run(['git', '-C', str(build_storage.PRIMARY), 'worktree', 'list', '--porcelain'],
                            capture_output=True, text=True)
    names = set()
    for line in result.stdout.splitlines():
        if line.startswith('branch '):
            names.add(line.split('/', 2)[2].replace('/', '_'))
        elif line.startswith('worktree '):
            names.add(Path(line[9:]).name)
    return names


def retired_blocked(path, idle_hours, live):
    """Return None when a build/worktree-archive entry can move to artifacts, otherwise the reason it cannot."""
    if path.is_symlink() or not path.is_dir() or path.name.startswith('.'):
        return 'not a local directory'
    if path.name in live:
        return 'live worktree'
    if os.path.lexists(ARTIFACTS / f'{RETIRED}-{path.name}'):
        return 'artifacts already has this name'
    found = subprocess.run(['find', str(path), '-maxdepth', '4', '-name', 'target*', '-print', '-quit'],
                           capture_output=True, text=True).stdout.strip()
    if found:
        return 'holds a Cargo target, which storage hygiene owns'
    if newest_change(path, idle_hours):
        return f'active within {idle_hours} h'
    leased = lease_conflict(path.name)
    if leased:
        return f'live lease: {leased}'
    holder = open_handles(path)
    return f'open handles: {holder}' if holder else None


def stage_retired(*, apply=True, idle_hours=IDLE_HOURS):
    """Move idle build/worktree-archive/<branch> entries to artifacts/worktree-archive-<branch>, largest first.

    Each old path becomes a link to the new one, so cited paths resolve. The tiering that follows archives
    the moved directories like any other artifact. The result lists the entry names, the largest first.
    """
    root = BUILD / RETIRED
    if not root.is_dir():
        return []
    live = live_worktree_names()
    rows = []
    for path in root.iterdir():
        if retired_blocked(path, idle_hours, live):
            continue
        size = int(subprocess.run(['du', '-sk', str(path)], capture_output=True, text=True)
                   .stdout.split()[0]) * 1024
        rows.append((size, path))
    rows.sort(key=lambda row: (-row[0], row[1].name))
    if apply:
        for _, path in rows:
            destination = ARTIFACTS / f'{RETIRED}-{path.name}'
            os.rename(path, destination)
            os.symlink(os.path.relpath(destination, path.parent), path)
    return [path.name for _, path in rows]


def plan(min_bytes=MIN_BYTES, idle_hours=IDLE_HOURS):
    tracked = tracked_names()
    rows = []
    for child in sorted(ARTIFACTS.iterdir()):
        if child.is_symlink() or not child.is_dir() or child.name.startswith('.'):
            continue
        size = int(subprocess.run(['du', '-sk', str(child)], capture_output=True, text=True)
                   .stdout.split()[0]) * 1024
        if size >= min_bytes:
            rows.append({'name': child.name, 'bytes': size,
                         'blocked': eligible(child.name, idle_hours=idle_hours, tracked=tracked)})
    return sorted(rows, key=lambda row: -row['bytes'])


def offload_until(free_target_gib, tier_name, idle_hours, jobs=1, exclude=(), move=None, deadline=None, progress=True):
    """Offload the largest idle directories, `jobs` at a time, until the local free target is met.

    Small files make one SMB copy latency-bound, so concurrent copies raise throughput.
    The stop test counts bytes still being copied as pending, so the run does not overshoot.
    """
    rows = plan(idle_hours=idle_hours)
    results = [{'name': r['name'], 'skipped': r['blocked']} for r in rows if r['blocked']]
    queue = [r for r in rows if not r['blocked'] and r['name'] not in exclude]
    pending, guard = [0], threading.Lock()

    config = load_config()
    tier = tier_named(config, tier_name)

    def work(row):
        with guard:
            if shutil.disk_usage(ARTIFACTS).free + pending[0] >= free_target_gib * 2 ** 30:
                return None
            if deadline is not None and time.monotonic() > deadline:
                return None
            free = tier_free(tier, config) if move is archive else shutil.disk_usage(tier['root']).free
            if free - pending[0] < row['bytes'] * 1.05:
                outcome = {'name': row['name'], 'skipped': f'does not fit in {tier_name}'}
                if progress:
                    print(json.dumps(outcome), flush=True)
                return outcome
            pending[0] += row['bytes']
        try:
            entry = (move or offload)(row['name'], tier_name, idle_hours=idle_hours)
            outcome = {'name': row['name'], 'offloaded': entry['bytes']}
        except (RuntimeError, OSError, subprocess.SubprocessError) as error:
            outcome = {'name': row['name'], 'failed': str(error)}
        with guard:
            pending[0] -= row['bytes']
        if progress:
            print(json.dumps(outcome), flush=True)
        return outcome

    with ThreadPoolExecutor(jobs) as pool:
        results += [r for r in pool.map(work, queue) if r]
    return results


def tier_until(free_target_bytes, *, apply, tier_name, idle_hours, jobs, minutes):
    """Gate for the storage sweep: archive idle directories until the local free-space target is met.

    The sweep passes the same free-space target it uses for Cargo caches. A missing tier or a busy store
    gives a reason in the result instead of an error, so the sweep can go on to its next strategy.
    A report-only call plans from the same eligibility checks and changes nothing.
    """
    config = load_config()
    tier = tier_named(config, tier_name)
    reason = write_blocked(tier, config)
    if reason:
        return {'tier': tier_name, 'unavailable': reason, 'planned_bytes': 0}
    if not apply:
        workers = stage_workers(apply=False)
        retired = stage_retired(apply=False, idle_hours=idle_hours)
        needed = max(0, free_target_bytes - shutil.disk_usage(ARTIFACTS).free)
        room, planned, names = tier_free(tier, config), 0, []
        for row in plan(idle_hours=idle_hours):
            if planned >= needed:
                break
            if not row['blocked'] and row['bytes'] * 1.05 <= room:
                planned, room = planned + row['bytes'], room - row['bytes']
                names.append(row['name'])
        return {'tier': tier_name, 'planned_bytes': planned, 'directories': names, 'worker_directories': len(workers),
                'retired_entries': len(retired)}
    try:
        with store_lock():
            workers = stage_workers()
            retired = stage_retired(idle_hours=idle_hours)
            outcomes = offload_until(free_target_bytes / 2 ** 30, tier_name, idle_hours, jobs, move=archive,
                                     deadline=time.monotonic() + minutes * 60, progress=False)
    except RuntimeError as error:
        return {'tier': tier_name, 'unavailable': str(error), 'planned_bytes': 0}
    done = [o for o in outcomes if 'offloaded' in o]
    return {'tier': tier_name, 'staged_workers': len(workers), 'staged_retired': len(retired), 'archived': len(done),
            'archived_bytes': sum(o['offloaded'] for o in done),
            'failed': [{'name': o['name'], 'reason': o['failed']} for o in outcomes if 'failed' in o],
            'blocked': sum(1 for o in outcomes if 'skipped' in o)}


# A cited path: absolute, or relative to a checkout below one of the roots that evidence uses.
CITED_PATH = re.compile(r"(?<![\w./~-])(?:/[^\s,;|()'\"`<>\[\]]+|(?:\./)?(?:\.claude/worktrees|build|artifacts|docs)"
                        r"/[^\s,;|()'\"`<>\[\]]*)")
WILDCARD = re.compile(r'[{*?\[]')
WORKTREES = '.claude/worktrees/'


def cited_paths(text):
    """Return the path tokens in free evidence text, without a `#section`, a `:line` suffix, or end punctuation."""
    found = []
    for match in CITED_PATH.finditer(text):
        path = re.sub(r':[0-9][0-9-]*$', '', match.group().split('#', 1)[0].rstrip('.:'))
        found.append(path.removeprefix('./'))
    return found


def checkout_relative(path, root=None):
    """Return a cited path relative to a checkout, or None for an absolute path outside every checkout.

    A path inside a worktree keeps its `.claude/worktrees/<name>/` prefix, whichever host's checkout holds it.
    """
    if not path.startswith('/'):
        return path
    if '/' + WORKTREES in path:
        return WORKTREES + path.split('/' + WORKTREES, 1)[1]
    for checkout in (ARTIFACTS.parent, Path(root or build_storage.ROOT)):
        prefix = str(checkout).rstrip('/') + '/'
        if path.startswith(prefix):
            return path[len(prefix):]
    return None


def before_wildcard(path):
    """The part of a path that names real directories: everything before the component with a wildcard."""
    found = WILDCARD.search(path)
    return path if not found else path[:path.rfind('/', 0, found.start()) + 1]


def present(path):
    """True when the path exists, or when a wildcard path matches something."""
    path = str(path)
    if not WILDCARD.search(path):
        return os.path.lexists(path)
    if '{' in path:
        return os.path.lexists(before_wildcard(path))
    return bool(glob.glob(path))


def durability_problems(text, root=None):
    """Return one `(path, reason)` pair for each path in evidence text that a later reader may not find.

    Paths under build/ or in a worktree do not last. A cited artifacts/ path must be in the main checkout or
    the shared index, and a cited docs/ path must exist in this checkout. Text without such paths passes.
    """
    root = Path(root or build_storage.ROOT)
    problems, shared = [], {}
    for cited in cited_paths(text):
        relative = checkout_relative(cited, root)
        if relative is None:
            continue
        if relative.startswith(WORKTREES):
            problems.append((cited, 'inside a worktree, which the hourly prune removes'))
        elif relative.startswith('build/'):
            problems.append((cited, 'under build/, which is scratch'))
        elif relative.startswith('docs/') and not present(root / relative):
            problems.append((cited, 'no such file in this checkout'))
        elif relative.startswith('artifacts/') and relative.split('/')[1]:
            name = relative.split('/')[1]
            local = ARTIFACTS / name
            if local.is_symlink():
                continue  # the local index lists it; `fetch` brings it back
            if local.is_dir():
                if not present(ARTIFACTS.parent / relative):
                    problems.append((cited, f'{local} has no such file'))
                continue
            if name not in shared:
                try:
                    shared[name] = shared_entry(name) is not None
                except (RuntimeError, OSError, ValueError) as error:
                    shared[name] = f'the shared index is not reachable: {error}'
            if shared[name] is True or tracked(root, relative):
                continue
            reason = f'not in {ARTIFACTS} or the shared index'
            if isinstance(shared[name], str):
                reason += f' ({shared[name]})'
            if (root / 'artifacts' / name).is_dir():
                reason += f'; it is only in {root / "artifacts" / name}'
            problems.append((cited, reason))
    return problems


def tracked(root, relative):
    result = subprocess.run(['git', '-C', str(root), 'ls-files', '--', before_wildcard(relative)],
                            capture_output=True, text=True)
    return result.returncode == 0 and bool(result.stdout.strip())


def durability_fix():
    return ('Fix: copy the files to your evidence directory; `python3 scripts/artifact_store.py evidence-dir` prints it.\n'
            'Cite them as artifacts/<actor>/..., and publish <actor> when the run ends.\n'
            'Name a Kuluu build by its commit, not its path.\n'
            '`python3 scripts/artifact_store.py locate PATH` finds where an old cited path went.')


def evidence_actor(actor, root):
    """Return the owner of the evidence that a command in the checkout `root` writes.

    A worker inherits its coordinator's BEADS_ACTOR. In the worktree of worker `<actor>-wN` the evidence is the
    worker's, whatever the inherited name says.
    """
    root = Path(root)
    owns = root.parent.as_posix().endswith(WORKTREES.rstrip('/')) and root.name.startswith(f'{actor}-')
    return root.name if owns else actor


def evidence_dir(actor):
    import checkout_root
    return checkout_root.evidence_dir(actor, build_storage.ROOT, ARTIFACTS)


def manifest_has(manifest, inner):
    inner = inner.rstrip('/')
    if not inner:
        return True
    if WILDCARD.search(inner):
        return any(fnmatch.fnmatchcase(key, inner) for key in manifest)
    return inner in manifest


def locate(cited):
    """Find where a cited evidence path is now. Change nothing.

    Return a dict with `status` and the search. `here` gives `path` on this host. `archived` and `shared` give
    the store `name` to fetch, the `path` it then has, and for `shared` the host that published it.
    `missing` lists the places searched.
    """
    path = cited_paths(cited)
    path = path[0] if path else cited.removeprefix('./')
    relative = checkout_relative(path)
    if relative is None or (path.startswith('/') and present(path)):
        return {'cited': cited, 'status': 'here' if present(path) else 'missing', 'path': path, 'searched': [path]}
    main = ARTIFACTS.parent
    tree = None
    if relative.startswith(WORKTREES):
        tree, _, relative = relative[len(WORKTREES):].partition('/')
    relative = relative.rstrip('/')
    branches = [tree, f'worktree-{tree}'] if tree else ['*']
    places = [main / WORKTREES / tree / relative] if tree else [main / relative, main / WORKTREES / '*' / relative]
    for branch in branches:
        places += [BUILD / RETIRED / branch / relative, ARTIFACTS / f'{RETIRED}-{branch}' / relative]
    searched = [str(place) for place in places]
    hung = None
    for place in places:
        reason = hung_mount(before_wildcard(str(place)))
        if reason:
            hung = reason
            continue
        if WILDCARD.search(str(place)):
            hits = sorted(glob.glob(str(place)))
            if hits:
                return {'cited': cited, 'status': 'here', 'path': hits[0], 'more': hits[1:5], 'searched': searched}
        elif place.exists():
            return {'cited': cited, 'status': 'here', 'path': str(place), 'searched': searched}
    # Store entries that may hold the file, with the path inside each entry.
    candidates = [(f'{RETIRED}-{branch}', relative) for branch in branches if branch != '*']
    head, _, rest = relative.partition('/')
    name, _, inner = rest.partition('/')
    if head == 'artifacts' and name:
        candidates.append((name, inner))
    elif head == 'build' and name:
        # A worker's build/<actor> usually sat in the worktree named for the actor.
        candidates += [(WORKER_PREFIX + name, inner), (f'{RETIRED}-{name}', relative)]
    try:
        shared, unreachable = shared_root(), None
    except (RuntimeError, OSError) as error:
        shared, unreachable = None, str(error)
    if not tree:
        known = {path.name[:-5] for path in index_dir().glob(f'{RETIRED}-*.json')}
        if shared is not None:
            known |= {path.name[:-5] for path in shared_index(shared).glob(f'{RETIRED}-*.json')}
        candidates += [(entry, relative) for entry in sorted(known) if (entry, relative) not in candidates]
    for entry, inner in candidates:
        searched.append(f'store entry {entry}: {inner}')
        local = load_entry(entry)
        if local and (ARTIFACTS / entry).is_symlink():
            try:
                if manifest_has(load_manifest(entry), inner):
                    return {'cited': cited, 'status': 'archived', 'name': entry,
                            'path': str(ARTIFACTS / entry / inner), 'searched': searched}
            except (OSError, ValueError):
                pass
        try:
            remote = shared_entry(entry, shared) if shared is not None else None
            if remote and manifest_has(shared_manifest(entry, shared), inner):
                return {'cited': cited, 'status': 'shared', 'name': entry, 'host': remote.get('origin_host'),
                        'path': str(ARTIFACTS / entry / inner), 'searched': searched}
        except (OSError, ValueError):
            pass
    result = {'cited': cited, 'status': 'missing', 'searched': searched}
    unreachable = unreachable or hung
    if unreachable:
        result['shared_index'] = f'not reachable: {unreachable}'
    return result


def locate_lines(result):
    """Describe one locate result for a reader."""
    fetch_command = f"python3 scripts/artifact_store.py fetch {result.get('name')}"
    if result['status'] == 'here':
        return [f"{result['cited']}: here: {result['path']}"] + [f'  also: {more}' for more in result.get('more', [])]
    if result['status'] == 'archived':
        return [f"{result['cited']}: archived on a tier as {result['name']}",
                f"  run `{fetch_command}`, then read {result['path']}"]
    if result['status'] == 'shared':
        host = result.get('host') or 'an unknown host'
        where = 'this host' if host == socket.gethostname() else f'the other host ({host})'
        return [f"{result['cited']}: published from {where} as {result['name']}",
                f"  run `{fetch_command}`, then read {result['path']}"]
    lines = [f"{result['cited']}: missing on this host"]
    if result.get('shared_index'):
        lines.append(f"  the shared index is {result['shared_index']}; mount Kuluu and run locate again")
    else:
        lines.append('  the shared index does not list it; it may be unpublished on the other host')
    entries = [place for place in result['searched'] if place.startswith('store entry ')]
    lines += [f'  searched {place}' for place in result['searched'] if place not in entries]
    lines += [f'  searched {place}' for place in entries[:2]]
    if len(entries) > 2:
        lines.append(f'  searched {len(entries) - 2} more store entries')
    return lines


def status():
    config = load_config()
    tiers = {t['name']: tier_available(t, config) or 'available' for t in config['tiers']}
    entries = [json.loads(p.read_text()) for p in sorted(index_dir().glob('*.json')) if p.name != 'config.json']
    dangling = [e['name'] for e in entries if (ARTIFACTS / e['name']).is_symlink() and best_path(e, config) is None]
    by_tier = {}
    for entry in entries:
        key = '+'.join(sorted(entry['tiers']))
        by_tier[key] = by_tier.get(key, 0) + entry['bytes']
    return {'tiers': tiers, 'entries': len(entries), 'bytes_by_tiers': by_tier, 'dangling': dangling,
            'local_free_gib': shutil.disk_usage(ARTIFACTS).free >> 30}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--artifacts', type=Path, help='use this artifacts directory instead of the checkout one')
    sub = parser.add_subparsers(dest='command', required=True)
    for name in ('status', 'relink'):
        sub.add_parser(name)
    sub.add_parser('init').add_argument('tier')
    planner = sub.add_parser('plan')
    planner.add_argument('--idle-hours', type=float, default=IDLE_HOURS)
    for name in ('offload', 'archive', 'replicate'):
        command = sub.add_parser(name)
        command.add_argument('names', nargs='*')
        command.add_argument('--tier', required=name == 'replicate', default=None if name == 'replicate' else 'kuluu')
        command.add_argument('--idle-hours', type=float, default=IDLE_HOURS)
        if name != 'replicate':
            command.add_argument('--until-free-gib', type=float, help='offload largest idle directories until this much is free')
            command.add_argument('--jobs', type=int, default=1, help='directories to copy at the same time')
            command.add_argument('--exclude', action='append', default=[], help='directory to leave in place, such as one a live session writes')
    sub.add_parser('share-index')
    stager = sub.add_parser('stage-workers')
    stager.add_argument('--idle-hours', type=float, default=WORKER_IDLE_HOURS)
    stager.add_argument('--dry-run', action='store_true')
    publisher = sub.add_parser('publish')
    publisher.add_argument('names', nargs='+')
    parser.add_argument('--wait', type=float, default=LOCK_WAIT_SECONDS,
                        help='seconds to wait for another artifact_store process before refusing (0 refuses at once)')
    publisher.add_argument('--replace', action='store_true', help='overwrite a name that is already published')
    publisher.add_argument('--wait', type=float, default=argparse.SUPPRESS, help='the same as --wait before the subcommand')
    sub.add_parser('fetch').add_argument('names', nargs='+')
    sub.add_parser('locate').add_argument('paths', nargs='+', help='paths as a Bead or scorecard row cites them')
    sub.add_parser('evidence-dir').add_argument(
        '--actor', help="default: BEADS_ACTOR, or the worker's name in the worktree of one of its workers")
    args = parser.parse_args(argv)
    if args.artifacts:
        global ARTIFACTS, WORKTREE_ARTIFACTS
        ARTIFACTS = WORKTREE_ARTIFACTS = args.artifacts.resolve()
    try:
        if args.command == 'locate':
            results = [locate(path) for path in args.paths]
            for result in results:
                print('\n'.join(locate_lines(result)))
            return 0 if all(result['status'] != 'missing' for result in results) else 1
        if args.command == 'evidence-dir':
            inherited = os.environ.get('BEADS_ACTOR')
            if not args.actor and not inherited:
                fail('set BEADS_ACTOR or pass --actor')
            print(evidence_dir(args.actor or evidence_actor(inherited, build_storage.ROOT)))
            return 0
        if args.command == 'status':
            result = status()
        elif args.command == 'plan':
            result = plan(idle_hours=args.idle_hours)
        elif args.command == 'publish':
            result = [publish(n, replace=args.replace, wait_seconds=args.wait) for n in args.names]
        else:
            with store_lock(args.wait):
                if args.command == 'init':
                    result = init_tier(args.tier)
                elif args.command == 'relink':
                    result = relink()
                elif args.command in ('offload', 'archive') and args.until_free_gib:
                    result = offload_until(args.until_free_gib, args.tier, args.idle_hours, args.jobs, args.exclude,
                                           move=archive if args.command == 'archive' else offload)
                elif args.command in ('offload', 'archive'):
                    move = archive if args.command == 'archive' else offload
                    result = [move(n, args.tier, idle_hours=args.idle_hours) for n in args.names]
                elif args.command == 'replicate':
                    result = [replicate(n, args.tier) for n in args.names]
                elif args.command == 'share-index':
                    result = share_index()
                elif args.command == 'stage-workers':
                    result = stage_workers(apply=not args.dry_run, idle_hours=args.idle_hours)
                else:
                    result = [fetch(n) for n in args.names]
        print(json.dumps(result, indent=1))
        if args.command == 'publish':
            for entry in result:
                print(f"published {entry['name']}: {entry['files']} files, {entry['archive_bytes']} bytes "
                      f"to the {SHARED_TIER} tier", file=sys.stderr)
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        print(f'artifact_store refused: {error}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
