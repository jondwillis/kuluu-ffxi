"""Protect shared Cargo outputs from older source files in another checkout.

Cargo's timestamp freshness can accept another checkout's output. Fingerprint
invalidation preserves compiled outputs while forcing local packages to rebuild.
All participating builds must use this guard; direct Cargo bypasses its locks.

Receipts record one digest per local package root and one global digest.
A changed package invalidates itself, packages whose files refer into it, and
every package that depends on any of those. Files outside a package root,
manifests, lockfiles, Cargo configuration and toolchain files are global inputs.
A global change, a changed package layout, or incomplete metadata invalidates
every local package and its dependents, as the aggregate guard did.
"""

import contextlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import posixpath
import re
import stat
import subprocess
import tempfile


class ProvenanceError(RuntimeError):
    pass


SCHEMA = 2
# Cargo and rustup read these files to resolve, configure or select the build.
GLOBAL_NAMES = frozenset({"Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml"})
SCAN_LIMIT = 8 * 1024 * 1024
# A path token with a parent segment, such as `../other/src/x.rs` or `..\\x`.
ESCAPE_RE = re.compile(r"""[^\s"'`<>()\[\]{},;*?|=]*\.\.[/\\][^\s"'`<>()\[\]{},;*?|=]*""")
# Compile-time code with these constructs can reach paths that tokens do not name.
DYNAMIC_RE = re.compile(r"""\.parent\s*\(|\.ancestors\s*\(|"\.\."|ParentDir|CARGO_WORKSPACE_DIR""")


def resolution_options(arguments):
    """Return the toolchain, metadata options and `--target-dir` override from Cargo arguments."""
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
    toolchain = [arguments[0]] if arguments and arguments[0].startswith("+") else []
    return toolchain, options, override


def metadata(arguments, workspace):
    toolchain, options, override = resolution_options(arguments)
    result = subprocess.run(
        ["cargo", *toolchain, "metadata", "--no-deps", "--format-version", "1", *options],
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


class Layout:
    """Local package roots and the resolved dependency graph of one workspace.

    Roots are POSIX paths relative to the workspace root. Package names select
    the fingerprints that `invalidate` removes.
    """

    def __init__(self, data, source):
        base = Path(source).resolve()
        packages = {p["id"]: p for p in data["packages"]}
        self.roots = {}
        self.targets = {}
        self.ids = {}
        for package in packages.values():
            if package.get("source") is not None:
                continue
            root = Path(package["manifest_path"]).resolve().parent
            # The digest omits files outside the workspace, and a root package would own every global input.
            if not root.is_relative_to(base) or root == base:
                raise ProvenanceError(f"Package {package['name']} has no scoped source root: {root}")
            relative = PurePosixPath(root.relative_to(base).as_posix())
            key = relative.as_posix()
            self.roots.setdefault(key, set()).add(package["name"])
            self.ids.setdefault(key, set()).add(package["id"])
            self.targets.setdefault(key, []).extend(
                (tuple(target["kind"]), Path(target["src_path"]).resolve()) for target in package["targets"])
        self.names = {identity: package["name"] for identity, package in packages.items()}
        self.dependents = {}
        for node in data["resolve"]["nodes"]:
            for dependency in node["deps"]:
                self.dependents.setdefault(dependency["pkg"], set()).add(node["id"])
        self.base = base
        self.identity = hashlib.sha256(json.dumps({
            "roots": {key: sorted(names) for key, names in sorted(self.roots.items())},
            "targets": {key: sorted((list(kind), path.relative_to(base).as_posix() if path.is_relative_to(base)
                                     else str(path)) for kind, path in targets)
                        for key, targets in sorted(self.targets.items())},
            "graph": sorted((node["id"], sorted(d["pkg"] for d in node["deps"]))
                            for node in data["resolve"]["nodes"]),
        }, sort_keys=True).encode()).hexdigest()

    def owner(self, name):
        """Return the deepest package root that owns `name`, or None for a global input."""
        parts = PurePosixPath(name).parts
        if not parts or parts[-1] in GLOBAL_NAMES or ".cargo" in parts:
            return None
        for length in range(len(parts) - 1, 0, -1):
            prefix = "/".join(parts[:length])
            if prefix in self.roots:
                return prefix
        return None

    def compile_time_code(self, root, name):
        """Return whether `name` may be build-script or procedural-macro code of `root`."""
        targets = self.targets[root]
        if any("proc-macro" in kind for kind, _ in targets):
            return True
        scripts = [path for kind, path in targets if "custom-build" in kind]
        if not scripts:
            return False
        path = self.base / name
        if path in scripts:
            return True
        others = {path.parent for kind, path in targets if "custom-build" not in kind}
        if any(script.parent == other or script.parent.is_relative_to(other)
               for script in scripts for other in others):
            # Build-script modules may share a directory with other targets.
            return True
        return not any(path.is_relative_to(other) for other in others)

    def readers(self, texts, links):
        """Map each package root to the other roots whose files may read it at compile time.

        A path token with a parent segment is resolved against every directory
        from its file up to its package root. A token that reaches a file or
        directory inside another package records that package as read. Rust
        build-script and procedural-macro code, and symlinks, can also read a
        directory that contains packages, which records each contained package.
        Such Rust code with dynamic path construction reads every package.
        """
        readers = {root: set() for root in self.roots}
        nested = sorted(self.roots)

        def record(reader, target, containment):
            if target.parts and target.parts[0] == "..":
                return
            owner = self.owner(target.as_posix() + "/_")
            if owner is not None and owner != reader:
                readers[owner].add(reader)
            if not containment:
                return
            prefix = "" if target == PurePosixPath(".") else target.as_posix() + "/"
            for root in nested:
                if root != reader and root.startswith(prefix):
                    readers[root].add(reader)

        def candidates(reader, name, token):
            token = token.replace("\\\\", "/").replace("\\", "/")
            if token.startswith("/"):
                absolute = PurePosixPath(posixpath.normpath(token))
                base = PurePosixPath(self.base.as_posix())
                if absolute.is_relative_to(base):
                    yield absolute.relative_to(base)
                if not token.lstrip("/").startswith(".."):
                    return
                token = token.lstrip("/")
            directory = PurePosixPath(name).parent
            while True:
                yield PurePosixPath(posixpath.normpath((directory / token).as_posix()))
                if directory.as_posix() in ("", ".") or directory.as_posix() == reader:
                    break
                directory = directory.parent

        for (reader, name), text in texts.items():
            # rustc and C compilers include files; only executed build code enumerates directories.
            executed = name.endswith(".rs") and self.compile_time_code(reader, name)
            if executed and DYNAMIC_RE.search(text):
                for root in readers:
                    if root != reader:
                        readers[root].add(reader)
            for token in ESCAPE_RE.findall(text):
                for target in candidates(reader, name, token):
                    record(reader, target, executed)
        for (reader, name), target in links.items():
            for resolved in candidates(reader, name, target):
                record(reader, resolved, True)
        for root, targets in self.targets.items():
            for _, path in targets:
                if not path.is_relative_to(self.base):
                    continue
                relative = PurePosixPath(path.relative_to(self.base).as_posix())
                owner = self.owner(relative.as_posix())
                if owner is not None and owner != root:
                    readers[owner].add(root)
        return readers

    def everything(self):
        return self.affected(set(self.roots), {})

    def affected(self, changed, readers):
        """Return the package names to invalidate for changed roots, their readers and dependents."""
        roots = set(changed)
        for root in changed:
            roots |= readers.get(root, set())
        pending = [identity for root in roots for identity in self.ids[root]]
        seen = set(pending)
        while pending:
            for dependent in self.dependents.get(pending.pop(), ()):
                if dependent not in seen:
                    seen.add(dependent)
                    pending.append(dependent)
        return {self.names[identity] for identity in seen}


def layout(arguments, workspace, source):
    """Return the package layout, or None when complete local ownership cannot be established.

    The guard's own query never updates `Cargo.lock` or the network caches. A stale
    lockfile makes it fail, and the caller then invalidates the whole workspace.
    """
    toolchain, options, _ = resolution_options(arguments)
    options = [option for option in options if option not in ("--locked", "--frozen", "--offline")]
    options += ["--locked", "--offline"]
    try:
        result = subprocess.run(
            ["cargo", *toolchain, "metadata", "--format-version", "1", *options],
            cwd=workspace, check=True, capture_output=True, text=True, timeout=60,
        )
        data = json.loads(result.stdout)
        if data.get("resolve") is None:
            return None
        return Layout(data, source)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, ProvenanceError):
        return None


def area(posix):
    """The top-level directory of a global input, or `<root>` for a file in the workspace root."""
    head, _, rest = posix.partition("/")
    return head if rest else "<root>"


def invalidation_cause(previous, snapshot, scope):
    """Say why the receipt no longer matches, for the build record. It changes no decision.

    `package` names changed package roots only. `global` names the top-level areas whose unowned files changed.
    `layout` covers a changed package set, schema, or Cargo configuration, and metadata that did not resolve.
    """
    if not previous:
        return {"cause": "no-receipt"}
    if previous.get("digest") == snapshot.digest:
        return {"cause": "none"}
    recorded = previous.get("scope")
    if (scope is None or snapshot.configured or previous.get("schema") != SCHEMA or not isinstance(recorded, dict)
            or not isinstance(recorded.get("owners"), dict) or set(recorded["owners"]) != set(snapshot.owners)):
        return {"cause": "layout"}
    changed = sorted(root for root, digest in snapshot.owners.items() if recorded["owners"][root] != digest)
    if recorded.get("global") == snapshot.shared:
        return {"cause": "package", "packages": changed} if changed else {"cause": "layout"}
    before = previous.get("parts")
    if not isinstance(before, dict):
        return {"cause": "global", "packages": changed}
    areas = sorted(name for name in set(before) | set(snapshot.parts) if before.get(name) != snapshot.parts.get(name))
    return {"cause": "global", "areas": areas, "packages": changed}


class Snapshot:
    """Byte identity of a source root, optionally partitioned by package ownership."""

    def __init__(self, workspace, omitted=(), excluded=(), scope=None, scan=False):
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
        identity = str(workspace.resolve()).encode()
        aggregate = hashlib.sha256(identity)
        partitioned = scope is not None
        self.texts, self.links, self.owners, self.shared, self.configured = {}, {}, {}, None, False
        parts = {}
        if partitioned:
            shared = hashlib.sha256(b"schema\0%d\0" % SCHEMA + identity + b"\0" + scope.identity.encode())
            owners = {root: hashlib.sha256() for root in scope.roots}
        for name in paths:
            if name in omitted or Path(name).parts[0] == ".beads":
                continue
            path = workspace / name
            if any(path.is_relative_to(root) for root in excluded):
                continue
            posix = Path(name).as_posix()
            owner = scope.owner(posix) if partitioned else None
            # Cargo configuration can pass package paths to builds through `[env]` or flags.
            self.configured |= ".cargo" in PurePosixPath(posix).parts
            # Manifests are global inputs but still name the paths their package reads.
            reader = scope.owner(posix + "/_") if partitioned and posix.endswith("/Cargo.toml") else owner
            record = os.fsencode(name) + b"\0"
            if path.is_symlink():
                target = os.readlink(path)
                record += b"symlink\0" + os.fsencode(target)
                if scan and reader is not None:
                    self.links[(reader, posix)] = Path(target).as_posix()
            if path.is_file():
                record += b"file\0"
                content = hashlib.sha256()
                with path.open("rb") as source:
                    if scan and reader is not None and os.fstat(source.fileno()).st_size <= SCAN_LIMIT:
                        data = source.read()
                        content.update(data)
                        with contextlib.suppress(UnicodeDecodeError):
                            self.texts[(reader, posix)] = data.decode("utf-8")
                    else:
                        for chunk in iter(lambda: source.read(1024 * 1024), b""):
                            content.update(chunk)
                record += content.digest()
            else:
                record += b"absent-or-directory\0"
            record += b"\0"
            aggregate.update(record)
            if partitioned:
                (shared if owner is None else owners[owner]).update(record)
                if owner is None:
                    parts.setdefault(area(posix), hashlib.sha256()).update(record)
        self.digest = aggregate.hexdigest()
        self.parts = {name: hasher.hexdigest() for name, hasher in parts.items()}
        if partitioned:
            self.shared = shared.hexdigest()
            self.owners = {root: hasher.hexdigest() for root, hasher in owners.items()}

    def record(self):
        return None if self.shared is None else {"global": self.shared, "owners": self.owners}


def source_digest(workspace, omitted=(), excluded=()):
    return Snapshot(workspace, omitted, excluded).digest


def stale_packages(previous, snapshot, scope, packages):
    """Return the package names whose fingerprints can no longer be trusted."""
    full = set(packages) | set(previous.get("packages", []))
    if scope is None:
        return full
    full |= scope.everything()
    recorded = previous.get("scope")
    if (snapshot.configured or previous.get("schema") != SCHEMA or not isinstance(recorded, dict)
            or recorded.get("global") != snapshot.shared or not isinstance(recorded.get("owners"), dict)
            or set(recorded["owners"]) != set(snapshot.owners)):
        return full
    changed = {root for root, digest in snapshot.owners.items() if recorded["owners"][root] != digest}
    if not changed:
        # The aggregate differs, so an unpartitioned input changed.
        return full
    return scope.affected(changed, scope.readers(snapshot.texts, snapshot.links))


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
    scope = layout(arguments, workspace, source)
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
        before = Snapshot(source, omitted, roots, scope, scan=True)
        causes = []
        for root in roots:
            receipt = root / ".kuluu-provenance.json"
            if receipt.is_symlink():
                raise ProvenanceError(f"Refusing symlinked receipt: {receipt}")
            previous = json.loads(receipt.read_text()) if receipt.exists() else {}
            causes.append(invalidation_cause(previous, before, scope))
            if previous.get("digest") != before.digest:
                invalidate(root, stale_packages(previous, before, scope, packages))
        # With separate target and build directories, report the one that invalidated.
        report = next((cause for cause in causes if cause["cause"] != "none"), {"cause": "none"})
        yield report
        if source_digest(source, omitted, roots) != before.digest:
            for root in roots:
                (root / ".kuluu-provenance.json").unlink(missing_ok=True)
            raise ProvenanceError("Sources changed during Cargo; repeat verification with stable sources")
        final = Snapshot(source, excluded=roots, scope=scope)
        names = sorted(set(packages) | (scope.everything() if scope is not None else set()))
        content = {"schema": SCHEMA, "digest": final.digest, "packages": names, "scope": final.record(),
                   "parts": final.parts}
        for root in roots:
            receipt = root / ".kuluu-provenance.json"
            with tempfile.NamedTemporaryFile(mode="w", dir=root, prefix=".kuluu-provenance-", delete=False) as pending:
                try:
                    pending.write(json.dumps(content) + "\n")
                    pending.close()
                    os.replace(pending.name, receipt)
                finally:
                    Path(pending.name).unlink(missing_ok=True)
