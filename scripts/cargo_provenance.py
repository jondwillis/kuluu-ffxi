"""Protect shared Cargo outputs from older source files in another checkout.

Cargo's timestamp freshness can accept another checkout's output. Fingerprint
invalidation preserves compiled outputs while forcing local packages to rebuild.
All participating builds must use this guard; direct Cargo bypasses its locks.
"""

import contextlib
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile


class ProvenanceError(RuntimeError):
    pass


def metadata(arguments, workspace):
    options = []
    override = None
    args = iter(arguments)
    for argument in args:
        if argument == "--":
            break
        if argument in ("--manifest-path", "--config", "--target-dir"):
            value = next(args, None)
            if value is None:
                raise ProvenanceError(f"Missing value for {argument}")
            if argument == "--target-dir":
                override = value
            else:
                options.extend((argument, value))
        elif argument.startswith("--target-dir="):
            override = argument.split("=", 1)[1]
        elif argument.startswith(("--manifest-path=", "--config=")):
            options.append(argument)
        elif argument in ("--locked", "--frozen", "--offline"):
            options.append(argument)
    result = subprocess.run(
        ["cargo", *([arguments[0]] if arguments and arguments[0].startswith("+") else []),
         "metadata", "--no-deps", "--format-version", "1", *options],
        cwd=workspace, check=True, capture_output=True, text=True, timeout=30,
    )
    data = json.loads(result.stdout)
    target = Path(data["target_directory"])
    build = Path(data.get("build_directory", target))
    if override is not None:
        replacement = Path(override)
        if not replacement.is_absolute():
            replacement = workspace / replacement
        if build == target:
            build = replacement
        target = replacement
    roots = sorted({target.absolute(), build.absolute()})
    return Path(data["workspace_root"]), roots, sorted(p["name"] for p in data["packages"])


def source_digest(workspace, omitted=(), excluded=()):
    result = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=workspace, capture_output=True, timeout=30,
    )
    if result.returncode == 0 and result.stdout:
        paths = sorted({os.fsdecode(p) for p in result.stdout.split(b"\0") if p})
    else:
        paths = []
        for parent, dirs, files in os.walk(workspace):
            dirs[:] = sorted(d for d in dirs if d not in {".git", ".beads"} and not d.startswith("target")
                             and not any((Path(parent) / d).is_relative_to(root) for root in excluded))
            paths.extend(str((Path(parent) / name).relative_to(workspace)) for name in sorted(files))
    digest = hashlib.sha256(str(workspace.resolve()).encode())
    for name in paths:
        if name in omitted or Path(name).parts[0] == ".beads":
            continue
        path = workspace / name
        if any(path.is_relative_to(root) for root in excluded):
            continue
        digest.update(os.fsencode(name) + b"\0")
        if path.is_symlink():
            digest.update(b"symlink\0" + os.fsencode(os.readlink(path)))
        if path.is_file():
            digest.update(b"file\0")
            content = hashlib.sha256()
            with path.open("rb") as source:
                for chunk in iter(lambda: source.read(1024 * 1024), b""):
                    content.update(chunk)
            digest.update(content.digest())
        else:
            digest.update(b"absent-or-directory\0")
        digest.update(b"\0")
    return digest.hexdigest()


@contextlib.contextmanager
def locked(path):
    if os.name == "nt":
        from cargo_provenance_windows import locked as windows_locked

        with windows_locked(path):
            yield
        return
    if os.name != "posix":
        raise ProvenanceError("Source provenance locking requires POSIX or Windows")
    import fcntl

    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ProvenanceError(f"Not a regular lock file: {path}")
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


LOCKS = (".cargo-build-lock", ".cargo-lock", ".cargo-artifact-lock")


def profiles(root):
    for parent, dirs, _ in os.walk(root, followlinks=False):
        parent = Path(parent)
        if (parent / ".fingerprint").is_symlink():
            raise ProvenanceError(f"Refusing symlinked fingerprints: {parent}")
        if ".fingerprint" in dirs or ("build" in dirs and any((parent / name).exists() for name in LOCKS)):
            dirs[:] = []
            yield parent
        elif len(parent.relative_to(root).parts) < 2:
            # Nested target roots own separate locks and source receipts.
            dirs[:] = sorted(d for d in dirs if not d.startswith(".") and not (parent / d).is_symlink()
                             and not (parent / d / ".kuluu-provenance.lock").exists()
                             and not (parent / d / ".rustc_info.json").exists())
        else:
            dirs[:] = []


def fingerprint_units(profile, packages):
    """Yield the fingerprint directories of `packages` in either Cargo layout.

    Cargo before 1.100 keeps `.fingerprint/<package>-<hash>`.
    Later versions keep `build/<package>/<hash>/fingerprint`.
    """
    hexadecimal = set("0123456789abcdef")
    legacy = profile / ".fingerprint"
    if legacy.is_dir():
        for entry in legacy.iterdir():
            package, separator, suffix = entry.name.rpartition("-")
            if separator and package in packages and suffix and set(suffix) <= hexadecimal:
                yield entry
    for package in sorted(packages):
        units = profile / "build" / package
        if units.is_symlink():
            raise ProvenanceError(f"Refusing symlinked build units: {units}")
        if units.is_dir():
            for unit in units.iterdir():
                if set(unit.name) <= hexadecimal and (unit / "fingerprint").exists():
                    yield unit / "fingerprint"


def invalidate(root, packages):
    count = 0
    for profile in profiles(root):
        with contextlib.ExitStack() as locks:
            found = False
            for name in LOCKS:
                path = profile / name
                if path.exists() or path.is_symlink():
                    locks.enter_context(locked(path))
                    found = True
            if not found:
                raise ProvenanceError(f"No Cargo lock protects {profile}")
            for unit in fingerprint_units(profile, packages):
                if unit.is_symlink() or not unit.is_dir():
                    raise ProvenanceError(f"Invalid fingerprint directory: {unit}")
                for marker in unit.iterdir():
                    if marker.is_symlink() or not marker.is_file():
                        raise ProvenanceError(f"Invalid fingerprint marker: {marker}")
                    marker.unlink()
                    count += 1
    return count


@contextlib.contextmanager
def source_session(arguments, workspace):
    source, roots, packages = metadata(arguments, workspace)
    with contextlib.ExitStack() as locks:
        for root in roots:
            # Reject aliases before locking so each output directory has one owner.
            if root.is_symlink() or root.resolve() != root:
                raise ProvenanceError(f"Use a canonical, nonsymlinked Cargo directory: {root}")
            root.mkdir(parents=True, exist_ok=True)
            locks.enter_context(locked(root / ".kuluu-provenance.lock"))
        new_lock = not (source / "Cargo.lock").exists()
        # Cargo may create its first lockfile while compiling a new workspace.
        omitted = {"Cargo.lock"} if new_lock else set()
        digest = source_digest(source, omitted, roots)
        for root in roots:
            receipt = root / ".kuluu-provenance.json"
            if receipt.is_symlink():
                raise ProvenanceError(f"Refusing symlinked receipt: {receipt}")
            previous = json.loads(receipt.read_text()) if receipt.exists() else {}
            if previous.get("digest") != digest:
                invalidate(root, set(packages) | set(previous.get("packages", [])))
        yield
        if source_digest(source, omitted, roots) != digest:
            for root in roots:
                (root / ".kuluu-provenance.json").unlink(missing_ok=True)
            raise ProvenanceError("Sources changed during Cargo; repeat verification with stable sources")
        final_digest = source_digest(source, excluded=roots)
        for root in roots:
            receipt = root / ".kuluu-provenance.json"
            with tempfile.NamedTemporaryFile(mode="w", dir=root, prefix=".kuluu-provenance-", delete=False) as pending:
                try:
                    pending.write(json.dumps({"digest": final_digest, "packages": packages}) + "\n")
                    pending.close()
                    os.replace(pending.name, receipt)
                finally:
                    Path(pending.name).unlink(missing_ok=True)
