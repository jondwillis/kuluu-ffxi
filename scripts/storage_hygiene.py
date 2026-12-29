#!/usr/bin/env python3
"""Maintain bounded Rust outputs, with an optional incremental-only policy."""

import argparse
import contextlib
import errno
import json
import math
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
GIB = 1024 ** 3
DEFAULT_CAP = 16 * GIB
DEFAULT_FREE = 32 * GIB
LOCKS = (".cargo-build-lock", ".cargo-lock", ".cargo-artifact-lock")
# Copies of this script from before the rename take only the second, so maintenance holds both.
GLOBAL_LOCKS = (".storage-hygiene.lock", ".target-hygiene.lock")
EXCLUDED = {"deps", "incremental", "examples", "build", ".fingerprint", "doc", "tmp", "cxxbridge"}


class Busy(Exception):
    pass


def contained(path, workspace):
    path = Path(os.path.abspath(path))
    workspace = workspace.resolve()
    if path == workspace or not path.is_relative_to(workspace):
        raise ValueError(f"Cache must be below this workspace: {path}")
    current = workspace
    for part in path.relative_to(workspace).parts:
        current /= part
        if current.is_symlink():
            raise ValueError(f"Refusing symlinked cache path: {current}")
    return path


def cargo_roots(arguments=(), *, owners=None):
    """Keep metadata bound to ROOT; callers may supply enrolled owners for shared outputs."""
    options = []
    override = None
    args = iter(arguments)
    for argument in args:
        if argument == "--":
            break
        if argument in ("--manifest-path", "--config", "--target-dir"):
            value = next(args, None)
            if value is None:
                raise ValueError(f"Missing value for {argument}")
            if argument == "--target-dir":
                override = value
            else:
                options.extend([argument, value])
        elif argument.startswith("--target-dir="):
            override = argument.split("=", 1)[1]
        elif argument.startswith(("--manifest-path=", "--config=")):
            options.append(argument)
    result = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline", "--locked", *options],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8", timeout=30,
    )
    metadata = json.loads(result.stdout)
    if Path(metadata["workspace_root"]).resolve() != ROOT:
        raise ValueError("Cargo resolved a different workspace")
    paths = [metadata["target_directory"], metadata.get("build_directory", metadata["target_directory"])]
    if override:
        target = Path(override)
        if not target.is_absolute():
            target = ROOT / target
        paths = [target, target if paths[1] == paths[0] else paths[1]]
    owners = [Path(owner).resolve() for owner in (owners if owners is not None else [ROOT])]
    roots = set()
    for path in paths:
        path = Path(os.path.abspath(path))
        eligible = [owner for owner in owners if path.is_relative_to(owner)]
        if not eligible:
            raise ValueError(f"Cache must be below an eligible workspace: {path}")
        roots.add(contained(path, max(eligible, key=lambda owner: len(owner.parts))))
    return sorted(roots)


def profiles(root, workspace, depth=0):
    root = contained(root, workspace)
    if not root.is_dir():
        return
    if any((root / name).exists() for name in LOCKS):
        if root.name == "debug":
            yield root
        return
    if depth < 3:
        for child in sorted(root.iterdir()):
            if child.name not in EXCLUDED and not child.is_symlink() and child.is_dir():
                yield from profiles(child, workspace, depth + 1)


def allocated(path):
    """Count allocated blocks once per inode, without following directory links."""
    seen = set()
    total = 0
    pending = [path]
    while pending:
        p = pending.pop()
        try:
            info = p.lstat()
            key = (info.st_dev, info.st_ino)
            if key in seen:
                continue
            seen.add(key)
            total += info.st_blocks * 512
            if stat.S_ISDIR(info.st_mode):
                pending.extend(p.iterdir())
        except FileNotFoundError:
            continue
    return total


def local_filesystem(path):
    result = subprocess.run(["df", "-P", str(path)], check=True, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, encoding="utf-8")
    lines = result.stdout.splitlines()
    source = lines[-1].split()[0] if len(lines) > 1 else ""
    return source.startswith("/dev/") or source in {"overlay", "tmpfs", "devtmpfs", "rootfs", "shm", "udev"}


def _lock(fd, blocking):
    """Lock an open descriptor for this process; the lock ends when the process exits."""
    if os.name == "nt":
        import msvcrt

        msvcrt.locking(fd, msvcrt.LK_LOCK if blocking else msvcrt.LK_NBLCK, 1)
        return
    import fcntl

    fcntl.flock(fd, fcntl.LOCK_EX if blocking else fcntl.LOCK_EX | fcntl.LOCK_NB)


@contextlib.contextmanager
def exclusive(path, create=False):
    flags = os.O_RDWR | os.O_NOFOLLOW | (os.O_CREAT if create else 0)
    fd = os.open(path, flags, 0o600)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ValueError(f"Not a regular lock file: {path}")
        try:
            _lock(fd, False)
        except OSError as error:
            if error.errno in (errno.EACCES, errno.EAGAIN):
                raise Busy(str(path)) from error
            raise
        yield
    finally:
        os.close(fd)


@contextlib.contextmanager
def marker(directory, name, text=""):
    """Publish `directory/name` while this block runs. Its lock ends with the process, so a crash leaves it unheld."""
    directory.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(dir=directory, prefix=".")
    try:
        _lock(fd, True)
        os.write(fd, text.encode())
        path = directory / name
        os.replace(temporary, path)  # readers never see the name without its lock
        try:
            yield path
        finally:
            path.unlink(missing_ok=True)
    finally:
        os.close(fd)
        Path(temporary).unlink(missing_ok=True)


def live_markers(directory, *, remove=True):
    """The (name, text) of each `marker` still held, sorted by name. `remove` deletes the unheld ones."""
    try:
        names = sorted(name for name in os.listdir(directory) if not name.startswith("."))
    except FileNotFoundError:
        return []
    live = []
    for name in names:
        path = directory / name
        try:
            with exclusive(path):
                if remove:
                    path.unlink(missing_ok=True)
        except Busy:
            try:
                live.append((name, path.read_text()))
            except FileNotFoundError:
                continue
        except FileNotFoundError:
            continue
    return live


@contextlib.contextmanager
def profile_locks(profile, workspace):
    contained(profile, workspace)
    with contextlib.ExitStack() as stack:
        found = False
        for name in LOCKS:
            path = profile / name
            if path.exists() or path.is_symlink():
                stack.enter_context(exclusive(path))
                found = True
        if not found:
            raise ValueError(f"No Cargo profile lock: {profile}")
        yield


def remove_cache(path, workspace):
    contained(path, workspace)
    if path.is_dir():
        if not shutil.rmtree.avoids_symlink_attacks:
            raise ValueError("This Python cannot safely remove directory trees")
        shutil.rmtree(path)
    elif path.exists():
        path.unlink()


def maintain(roots, *, workspace=ROOT, apply=False, cap=DEFAULT_CAP,
             min_free=DEFAULT_FREE, example_days=None):
    if os.name != "posix":
        raise ValueError("Cleanup currently supports local POSIX filesystems only")
    if cap < 0 or min_free < 0 or (example_days is not None and example_days < 0):
        raise ValueError("Thresholds must be nonnegative")
    roots = [contained(p, workspace) for p in roots]
    if apply:
        for root in roots:
            if root.exists() and not local_filesystem(root):
                raise ValueError(f"Refusing network or unrecognized filesystem: {root}")
    candidates = sorted({p for root in roots for p in profiles(root, workspace)})
    before_free = shutil.disk_usage(workspace).free
    sizes = {p: allocated(p / "incremental") for p in candidates}
    result = {"apply": apply, "free_before": before_free, "cap_bytes": cap,
              "min_free_bytes": min_free, "incremental_before": sum(sizes.values()),
              "profiles": [], "removed_bytes": 0, "skipped": []}
    total = sum(sizes.values())
    # Serialize maintenance sharing a root. Cargo's own profile locks protect
    # compilers, including older Cargo versions that use .cargo-lock alone.
    with contextlib.ExitStack() as global_lock:
        if apply and roots:
            lock_root = next((p for p in roots if p.is_dir()), None)
            if lock_root is not None:
                try:
                    for name in GLOBAL_LOCKS:
                        global_lock.enter_context(exclusive(lock_root / name, create=True))
                except Busy:
                    result["skipped"].append("Another maintenance process is active")
                    result["free_after"] = shutil.disk_usage(workspace).free
                    return result
        for profile in sorted(candidates, key=lambda p: sizes[p], reverse=True):
            entry = {"path": str(profile), "incremental_bytes": sizes[profile], "actions": []}
            result["profiles"].append(entry)
            try:
                with profile_locks(profile, workspace):
                    cache = profile / "incremental"
                    contained(cache, workspace)
                    if cache.exists() and not cache.is_dir():
                        raise ValueError(f"Not a cache directory: {cache}")
                    size = allocated(cache)
                    total += size - sizes[profile]
                    pressure = shutil.disk_usage(profile).free < min_free
                    if size and (total > cap or pressure):
                        entry["actions"].append({"path": str(cache), "bytes": size})
                        if apply:
                            remove_cache(cache, workspace)
                            result["removed_bytes"] += size
                        total -= size
                    examples = profile / "examples"
                    if example_days is not None and examples.exists():
                        contained(examples, workspace)
                        cutoff = time.time() - example_days * 86400
                        for item in sorted(examples.iterdir()):
                            contained(item, workspace)
                            if item.stat().st_mtime < cutoff:
                                size = allocated(item)
                                entry["actions"].append({"path": str(item), "bytes": size})
                                if apply:
                                    remove_cache(item, workspace)
                                    result["removed_bytes"] += size
            except Busy:
                entry["skipped"] = "Cargo profile is busy"
            except (OSError, ValueError) as error:
                entry["skipped"] = str(error)
        result["free_after"] = shutil.disk_usage(workspace).free
        result["incremental_remaining_estimate"] = total
    return result


SWEEP_INTERVAL = 600
SWEEP_DROP = 4 * GIB


def sweep_stamp():
    return ROOT / "build" / "storage-sweep.json"


def sweep_due(min_free, clock=time.time):
    """Whether this checkout needs a sweep now. The hourly background sweep covers the skipped ones.

    A sweep within `SWEEP_INTERVAL` is repeated only when it can help: free space is under `min_free`, and the
    last sweep removed something or free space has since fallen by `SWEEP_DROP`.
    """
    try:
        last = json.loads(sweep_stamp().read_text())
        if clock() - float(last["at"]) >= SWEEP_INTERVAL:
            return True
        free = shutil.disk_usage(ROOT).free
        return free < min_free and (last["removed"] > 0 or free < last["free"] - SWEEP_DROP)
    except (OSError, ValueError, KeyError, TypeError):
        return True


def record_sweep(result, clock=time.time):
    try:
        sweep_stamp().parent.mkdir(parents=True, exist_ok=True)
        sweep_stamp().write_text(json.dumps(
            {"at": clock(), "removed": result["removed_bytes"], "free": result["free_after"]}))
    except OSError:
        pass  # without a stamp the next command sweeps again


def automatic(arguments=()):
    """Opportunistic maintenance must preserve the wrapped Cargo exit status."""
    try:
        from build_storage import configuration, run
        if not sweep_due(gib_bytes(configuration()["min_free_gib"])):
            return
        result = run(apply=True, arguments=arguments)
        record_sweep(result)
        if result["removed_bytes"]:
            print(f"storage hygiene: reclaimed {result['removed_bytes'] / GIB:.1f} GiB of cache", file=sys.stderr)
        if result.get("budget_coverage_unproven"):
            print("storage hygiene: budget coverage unproven; protected caches were skipped; inspect the storage report", file=sys.stderr)
        elif result["limits_unmet"]:
            print(f"storage hygiene: limits unmet; {result['free_after'] / GIB:.1f} GiB free; inspect the storage report", file=sys.stderr)
    except subprocess.CalledProcessError as error:
        print(f"storage hygiene: skipped (metadata or filesystem query exited {error.returncode})", file=sys.stderr)
    except (OSError, ValueError, subprocess.SubprocessError, Busy) as error:
        print(f"storage hygiene: skipped ({error})", file=sys.stderr)


def gib_bytes(value):
    amount = float(value)
    if not math.isfinite(amount) or amount < 0:
        raise ValueError("Thresholds must be finite and nonnegative")
    return int(amount * GIB)


def configured_limits():
    return (gib_bytes(os.environ.get("KULUU_INCREMENTAL_CAP_GIB", DEFAULT_CAP / GIB)),
            gib_bytes(os.environ.get("KULUU_MIN_FREE_GIB", DEFAULT_FREE / GIB)))


@contextlib.contextmanager
def managed_session(arguments=(), enabled=True):
    if enabled:
        automatic(arguments)
    try:
        yield
    finally:
        if enabled:
            automatic(arguments)


def incremental_main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="Delete eligible caches; default reports only")
    parser.add_argument("--incremental-cap-gib", type=float, default=os.environ.get("KULUU_INCREMENTAL_CAP_GIB", DEFAULT_CAP / GIB))
    parser.add_argument("--min-free-gib", type=float, default=os.environ.get("KULUU_MIN_FREE_GIB", DEFAULT_FREE / GIB))
    parser.add_argument("--examples-days", type=float, help="Also prune example artifacts older than this age")
    args = parser.parse_args()
    try:
        result = maintain(cargo_roots(), apply=args.apply,
                          cap=gib_bytes(args.incremental_cap_gib),
                          min_free=gib_bytes(args.min_free_gib), example_days=args.examples_days)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"storage hygiene: {error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    if "--incremental-only" in sys.argv:
        sys.argv.remove("--incremental-only")
        incremental_main()
    else:
        from build_storage import main
        main()
