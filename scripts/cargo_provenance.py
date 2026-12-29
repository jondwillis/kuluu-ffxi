"""Protect shared Cargo outputs from older source files in another checkout.

Cargo's timestamp freshness can accept another checkout's output. Fingerprint
invalidation preserves compiled outputs while forcing local packages to rebuild.
All participating builds must use this guard; direct Cargo bypasses its locks.

Receipts record one digest per local package root and one global digest.
A changed package invalidates itself, packages whose files refer into it, and
every package that depends on any of those. Manifests, lockfiles, Cargo and
Clippy configuration and toolchain files are global inputs. A global change, a
changed package layout, or incomplete metadata invalidates every local package
and its dependents, as the aggregate guard did.

The package names come from workspace metadata and from `Cargo.lock`, which lists every path dependency
and patch, so they stay covered when full metadata does not resolve. A local package outside the workspace
prevents scoping; its files then join the aggregate digest.

A file outside every package root is an input only of the packages that may read
it at compile time; `external_reads` defines that rule. Other such files, such as
most of `docs/` and `scripts/`, are in no digest. Their edits keep fingerprints
and receipts valid. Tests that open files at run time read current bytes on each
run, so the guard does not certify those reads.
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
import unicodedata


class ProvenanceError(RuntimeError):
    pass


SCHEMA = 3
# Cargo, rustup and clippy-driver read these files to resolve, configure, select or lint the build.
GLOBAL_NAMES = frozenset({"Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml",
                          "clippy.toml", ".clippy.toml"})
SCAN_LIMIT = 8 * 1024 * 1024
# A path token with a parent segment, such as `../other/src/x.rs` or `..\\x`.
ESCAPE_RE = re.compile(r"""[^\s"'`<>()\[\]{},;*?|=]*\.\.[/\\][^\s"'`<>()\[\]{},;*?|=]*""")
# `escapes` uses these to find where each such token starts.
CLIMB_RE = re.compile(r"""\.\.[/\\]""")
TOKEN_STOP_RE = re.compile(r"""[\s"'`<>()\[\]{},;*?|=]""")
# Compile-time code with these constructs can reach paths that tokens do not name.
DYNAMIC_RE = re.compile(r"""\.parent\s*\(|\.ancestors\s*\(|"\.\."|ParentDir|CARGO_WORKSPACE_DIR""")
# Compile-time code that starts a process can read any file.
SPAWN_RE = re.compile(r"""\bCommand\s*::\s*new\b|\bprocess\s*::\s*Command\b""")
# Data and media formats. No compiler or macro follows a path inside them, so a read of one reaches that file only.
# Source, header, template, shader and Markdown files can name further files, as doctests and includes do.
INERT = frozenset({"json", "jsonl", "txt", "csv", "tsv", "hex", "bin", "dat", "der", "sig", "spki", "pem",
                   "png", "jpg", "jpeg", "gif", "bmp", "ico", "icns", "svg", "ttf", "otf", "woff", "woff2",
                   "wav", "ogg", "mp3", "desktop", "webmanifest", "yaml", "yml"})
# The selector of every file outside the package roots.
EVERYTHING = ("all", "")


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


def locked_local_packages(lockfile):
    """Return the names of the `Cargo.lock` packages with no source: members, path dependencies and patches."""
    try:
        text = lockfile.read_text(encoding="utf-8")
    except FileNotFoundError:
        return set()
    names = set()
    for table in re.split(r"^(?=\[)", text, flags=re.MULTILINE):
        name = re.search(r'^name = "([^"]+)"', table, re.MULTILINE)
        if table.startswith("[[package]]") and name and not re.search(r"^source = ", table, re.MULTILINE):
            names.add(name.group(1))
    return names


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
    source = Path(data["workspace_root"])
    packages = {p["name"] for p in data["packages"]} | locked_local_packages(source / "Cargo.lock")
    return source, roots, sorted(packages)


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
        """Return the deepest package root that owns `name`, or None for a global or unowned file."""
        parts = PurePosixPath(name).parts
        if not parts or global_input(name):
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

    def builds(self, root):
        """Return whether `root` has build-script or procedural-macro code, which runs during compilation."""
        return any("custom-build" in kind or "proc-macro" in kind for kind, _ in self.targets[root])

    def candidates(self, stop, name, token):
        """Yield the workspace paths a token in file `name` may name.

        A relative token is resolved against each directory from the file's own up to `stop`,
        because a macro may resolve it against the file or against `CARGO_MANIFEST_DIR`.
        """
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
            if directory.as_posix() in ("", ".") or directory.as_posix() == stop:
                break
            directory = directory.parent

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

        for (reader, name), text in texts.items():
            # rustc and C compilers include files; only executed build code enumerates directories.
            executed = name.endswith(".rs") and self.compile_time_code(reader, name)
            if executed and DYNAMIC_RE.search(text):
                for root in readers:
                    if root != reader:
                        readers[root].add(reader)
            for token in escapes(text):
                for target in self.candidates(reader, name, token):
                    record(reader, target, executed)
        for (reader, name), target in links.items():
            for resolved in self.candidates(reader, name, target):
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


def outside_roots(data, source):
    """Return the roots of the local packages that are not below the workspace root."""
    base = Path(source).resolve()
    roots = {Path(p["manifest_path"]).resolve().parent for p in data["packages"] if p.get("source") is None}
    return {root for root in roots if not root.is_relative_to(base)}


def layout(arguments, workspace, source, outside=None):
    """Return the package layout, or None when complete local ownership cannot be established.

    The guard's own query never updates `Cargo.lock` or the network caches. A stale
    lockfile makes it fail, and the caller then invalidates the whole workspace.
    `outside` receives the roots that `outside_roots` finds.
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
        if outside is not None:
            outside.update(outside_roots(data, source))
        return Layout(data, source)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, ProvenanceError):
        return None


def area(posix):
    """The top-level directory of a global input, or `<root>` for a file in the workspace root."""
    head, _, rest = posix.partition("/")
    return head if rest else "<root>"


def escapes(text):
    """Return `ESCAPE_RE.findall(text)`. Matching from the start of each token avoids a slow scan of every position."""
    tokens, end = [], 0
    for climb in CLIMB_RE.finditer(text):
        if climb.start() < end:
            continue
        start = climb.start()
        while start > end and not TOKEN_STOP_RE.match(text, start - 1):
            start -= 1
        token = ESCAPE_RE.match(text, start)
        tokens.append(token.group())
        end = token.end()
    return tokens


def global_input(name):
    """Return whether every local package reads `name`: a manifest, lockfile, toolchain, Clippy or Cargo configuration."""
    parts = PurePosixPath(name).parts
    return bool(parts) and (parts[-1] in GLOBAL_NAMES or ".cargo" in parts)


def fold(name):
    """Compare paths as the default macOS and Windows file systems resolve them: without case."""
    return unicodedata.normalize("NFC", name).casefold()


def inert(name):
    return PurePosixPath(name).suffix[1:].casefold() in INERT


class Unowned:
    """The listed files outside every package root, compared by folded path.

    A selector names the files one read reaches: `("file", path)`, `("area", top-level directory)`
    or `EVERYTHING`.
    """

    def __init__(self, names, links):
        self.files = {fold(name) for name in names}
        self.links = {fold(name) for name in links}
        self.directories = {parent.as_posix() for name in self.files for parent in PurePosixPath(name).parents}

    def select(self, target, follow):
        """Return the selector of the files that a read of `target` may reach, or None when none is listed there.

        Set `follow` when the reader may open paths it finds in the target, as build code can with its data.
        A followed read, a read of code or a directory, reaches the target's whole top-level directory.
        A file in the workspace root can name any path without a parent segment, so it reaches everything.
        So does the workspace root itself, or a listed symlink on the way.
        """
        key = fold(target.as_posix())
        parts = PurePosixPath(key).parts
        if key == "." or any("/".join(parts[:end]) in self.links for end in range(1, len(parts) + 1)):
            return EVERYTHING
        if key in self.files:
            if not follow and inert(key):
                return ("file", key)
            return ("area", parts[0]) if len(parts) > 1 else EVERYTHING
        if key in self.directories:
            return ("area", parts[0])
        return None


def external_reads(scope, texts, links, unscanned, unowned, contents):
    """Return the unowned files each package may read at compile time, and the package reads found through them.

    Path tokens and symlinks are resolved as `Layout.readers` resolves them. Each one that reaches a listed
    unowned path adds a selector. Build-script and procedural-macro code follows what it reads, so each of
    its reads reaches a whole top-level directory. So does a symlink, or a read of code that may include more.
    Rust code with an inert data path, such as `include_str!("../../docs/x.json")`, reaches that file only.

    A reached directory's own files are scanned in turn, so a header that includes a file in another
    directory adds that directory. `contents(area)` yields `(name, text, link)` for each listed file
    in a top-level directory; `text` is None when the file was not decoded.

    Path tokens in a data file of a package without build code are not reads.

    These reads reach everything: build code that constructs paths or starts a process, a file that names
    the absolute workspace root, and a package file that was not decoded and is not inert data.

    Returns `(reach, edges)`. `reach` maps each package root to its selectors.
    `edges` maps a package root to the further roots that read it through unowned files.
    """
    reach = {root: set() for root in scope.roots}
    root_text = scope.base.as_posix()
    for (reader, name), text in texts.items():
        if inert(name) and not scope.builds(reader):
            # Only build code follows paths in data, and this package has none.
            continue
        executed = name.endswith(".rs") and scope.compile_time_code(reader, name)
        if root_text in text or executed and (DYNAMIC_RE.search(text) or SPAWN_RE.search(text)):
            reach[reader].add(EVERYTHING)
        for token in escapes(text):
            for target in scope.candidates(reader, name, token):
                if scope.owner(target.as_posix() + "/_") is None:
                    reach[reader].add(unowned.select(target, executed))
    for (reader, name), link in links.items():
        for target in scope.candidates(reader, name, link):
            if scope.owner(target.as_posix() + "/_") is None:
                reach[reader].add(unowned.select(target, True))
    for reader in unscanned:
        reach[reader].add(EVERYTHING)

    found = {}
    pending = {selector[1] for selectors in reach.values() for selector in selectors
               if selector and selector[0] == "area"}
    while pending:
        current = pending.pop()
        selectors, packages = set(), set()
        for name, text, link in contents(current):
            if text is None and link is None and not inert(name):
                selectors.add(EVERYTHING)
            tokens = escapes(text) if text is not None else []
            for token in tokens + ([link] if link is not None else []):
                for target in scope.candidates(PurePosixPath(name).parts[0], name, token):
                    prefix = "" if target == PurePosixPath(".") else target.as_posix() + "/"
                    packages |= {root for root in scope.roots if (root + "/").startswith(prefix)}
                    owner = scope.owner(target.as_posix() + "/_")
                    if owner is not None:
                        packages.add(owner)
                    else:
                        selectors.add(unowned.select(target, True))
        found[current] = (selectors, packages)
        pending |= {selector[1] for selector in selectors if selector and selector[0] == "area"} - set(found)

    edges = {root: set() for root in scope.roots}
    for reader, selectors in reach.items():
        selectors.discard(None)
        stack = [selector[1] for selector in selectors if selector[0] == "area"]
        seen = set()
        while stack:
            current = stack.pop()
            if current in seen:
                continue
            seen.add(current)
            further, packages = found[current]
            selectors |= further - {None}
            stack.extend(selector[1] for selector in further if selector and selector[0] == "area")
            for root in packages - {reader}:
                edges[root].add(reader)
        if EVERYTHING in selectors:
            for root in set(scope.roots) - {reader}:
                edges[root].add(reader)
    return reach, edges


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


def file_record(name, path, decode):
    """Return a listed file's digest record, its UTF-8 text when `decode` is set and it decodes, and its link."""
    record = os.fsencode(name) + b"\0"
    text = link = None
    if path.is_symlink():
        link = os.readlink(path)
        record += b"symlink\0" + os.fsencode(link)
        link = Path(link).as_posix()
    if path.is_file():
        record += b"file\0"
        content = hashlib.sha256()
        with path.open("rb") as source:
            if decode and os.fstat(source.fileno()).st_size <= SCAN_LIMIT:
                data = source.read()
                content.update(data)
                with contextlib.suppress(UnicodeDecodeError):
                    text = data.decode("utf-8")
            else:
                for chunk in iter(lambda: source.read(1024 * 1024), b""):
                    content.update(chunk)
        record += content.digest()
    else:
        record += b"absent-or-directory\0"
    return record + b"\0", text, link


def listed_files(directory, excluded):
    """Return the sorted relative names of the files in `directory` that can be build inputs."""
    result = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=directory, capture_output=True, timeout=30,
    )
    if result.returncode == 0 and result.stdout:
        return sorted({os.fsdecode(p) for p in result.stdout.split(b"\0") if p})
    paths = []
    for parent, dirs, files in os.walk(directory):
        dirs[:] = sorted(d for d in dirs if d not in {".git", ".beads"} and not d.startswith("target")
                         and not any((Path(parent) / d).is_relative_to(root) for root in excluded))
        paths.extend(str((Path(parent) / name).relative_to(directory)) for name in sorted(files))
    return paths


class Snapshot:
    """Byte identity of a source root's build inputs, optionally partitioned by package ownership.

    Without a scope every listed file is an input. With one, the inputs are package files, global
    inputs, and the unowned files that `external_reads` selects. Other files are in no digest.
    A reader's selected unowned files are part of its package digest.
    The files of `outside` roots are inputs of an unscoped digest.
    """

    def __init__(self, workspace, omitted=(), excluded=(), scope=None, outside=()):
        entries = []
        for name in listed_files(workspace, excluded):
            if name in omitted or Path(name).parts[0] == ".beads":
                continue
            path = workspace / name
            if not any(path.is_relative_to(root) for root in excluded):
                entries.append((name, Path(name).as_posix(), path))
        identity = str(workspace.resolve()).encode()
        self.texts, self.links, self.edges, self.owners, self.shared, self.configured = {}, {}, {}, {}, None, False
        self.parts = {}
        if scope is None:
            aggregate = hashlib.sha256(identity)
            for name, _, path in entries:
                aggregate.update(file_record(name, path, False)[0])
            for root in sorted(outside):
                for name in listed_files(root, excluded):
                    path = root / name
                    if not any(path.is_relative_to(output) for output in excluded):
                        aggregate.update(file_record(path.as_posix(), path, False)[0])
            self.digest = aggregate.hexdigest()
            return
        records, unowned, unscanned = {}, {}, set()
        for name, posix, path in entries:
            owner = scope.owner(posix)
            # Cargo configuration can pass package paths to builds through `[env]` or flags.
            self.configured |= ".cargo" in PurePosixPath(posix).parts
            if owner is None and not global_input(posix):
                unowned[posix] = (name, path)
                continue
            # Manifests are global inputs but still name the paths their package reads.
            reader = scope.owner(posix + "/_") if posix.endswith("/Cargo.toml") else owner
            records[posix], text, link = file_record(name, path, reader is not None)
            if reader is None:
                continue
            if text is not None:
                self.texts[(reader, posix)] = text
            elif path.is_file() and not inert(posix):
                unscanned.add(reader)
            if link is not None:
                self.links[(reader, posix)] = link

        groups = {}
        for posix in unowned:
            key = fold(posix)
            if "/" in key:
                groups.setdefault(key.partition("/")[0], []).append(posix)

        def contents(top):
            for posix in groups.get(top, ()):
                name, path = unowned[posix]
                records[posix], text, link = file_record(name, path, True)
                yield posix, text, link

        if self.configured:
            # Cargo configuration can give a package any path through `[env]`, so every package may read every file.
            unscanned = set(scope.roots)
        listing = Unowned(unowned,[posix for posix, (_, path) in unowned.items() if path.is_symlink()])
        reach, self.edges = external_reads(scope, self.texts, self.links, unscanned, listing, contents)
        everywhere = sorted(root for root, selectors in reach.items() if EVERYTHING in selectors)
        selected = {}
        for root, selectors in reach.items():
            for selector in selectors - {EVERYTHING}:
                selected.setdefault(selector, []).append(root)

        aggregate = hashlib.sha256(identity)
        shared = hashlib.sha256(b"schema\0%d\0" % SCHEMA + identity + b"\0" + scope.identity.encode())
        owners = {root: hashlib.sha256() for root in scope.roots}
        parts = {}
        for name, posix, path in entries:
            owner = scope.owner(posix)
            if posix in unowned:
                key = fold(posix)
                readers = set(everywhere) | set(selected.get(("file", key), ()))
                if "/" in key:
                    readers |= set(selected.get(("area", key.partition("/")[0]), ()))
                if not readers:
                    continue
                if posix not in records:
                    records[posix] = file_record(name, path, False)[0]
                for reader in readers:
                    owners[reader].update(records[posix])
            elif owner is None:
                shared.update(records[posix])
            else:
                owners[owner].update(records[posix])
            aggregate.update(records[posix])
            if owner is None:
                parts.setdefault(area(posix), hashlib.sha256()).update(records[posix])
        self.digest = aggregate.hexdigest()
        self.parts = {name: hasher.hexdigest() for name, hasher in parts.items()}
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
    readers = scope.readers(snapshot.texts, snapshot.links)
    for root, further in snapshot.edges.items():
        readers.setdefault(root, set()).update(further)
    return scope.affected(changed, readers)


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
    outside = set()
    scope = layout(arguments, workspace, source, outside)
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
        before = Snapshot(source, omitted, roots, scope, outside)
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
        # The check covers the same inputs as the receipt, so an edit to a file that no package reads passes.
        after = Snapshot(source, omitted, roots, scope, outside)
        if after.digest != before.digest:
            for root in roots:
                (root / ".kuluu-provenance.json").unlink(missing_ok=True)
            raise ProvenanceError("Sources changed during Cargo; repeat verification with stable sources")
        final = Snapshot(source, excluded=roots, scope=scope, outside=outside) if omitted else after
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
