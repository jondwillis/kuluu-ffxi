#!/usr/bin/env python3
"""Count kuluu-render module references that the planned crate layers forbid.

scripts/render-layers.json assigns each top-level module of kuluu-render to a
layer (a planned crate) and lists the layers each one may use. This check reads
`crate::<module>` paths and reports three counts per source file. A name that
the crate root re-exports counts as its source module. A name that the crate
root defines counts as layer `top`, which no layer may use.
A module may also have layer `top`: it stays in the thin kuluu-render crate, for
example a test module that composes plugins from several layers.

  forbidden   a reference to a module in a layer the file's layer may not use
  restricted  a reference across layers to a `pub(crate)` or `pub(super)` name
  test_only   a reference across layers to a `#[cfg(test)]` item or test module

After the split, `sources` lists the source directory of kuluu-render and of each
layer crate, and a `kuluu_render_<layer>::<module>` path counts like `crate::<module>`.

It also checks each layer crate's Cargo.toml: a dependency on another layer crate must be in that layer's `may_use`.
`forbidden_closure` in the map names packages whose normal dependency closure must not contain a listed package.

`forbidden` must reach 0 before the crate can split. scripts/check-source-shape.py
ratchets it, so it can only fall. The other two are estimates from names. They
can rise when a module changes layer, so they are reported and not ratcheted;
the compiler decides them in the split rehearsal.
"""

import argparse
import importlib.util
import json
import re
import subprocess
import sys
import tomllib
from collections import Counter
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
LAYER_MAP = "scripts/render-layers.json"
TOP = "top"
KINDS = ("forbidden", "restricted", "test_only")
DESCRIPTIONS = {
    "forbidden": "kuluu-render references to a module in a layer that scripts/render-layers.json forbids",
    "restricted": "kuluu-render references across layers to a pub(crate) or pub(super) name (estimate)",
    "test_only": "kuluu-render references across layers to a cfg(test) item or test module (estimate)",
}

ITEM = r"(?:async\s+|const\s+|unsafe\s+|extern\s+\"[^\"]*\"\s+)*(?:fn|struct|enum|union|trait|type|const|static|mod)\s+(\w+)"
RESTRICTED_RE = re.compile(r"\bpub\s*\(\s*(crate|super|in\s+crate)\s*\)\s+" + ITEM)
TEST_ITEM_RE = re.compile(
    r"#\[cfg\((?:test|any\([^\]]*\btest\b[^\]]*\))\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\s*\([^)]*\))?\s+)?" + ITEM
)
ROOT_USE_RE = re.compile(r"(?m)^(?:pub(?:\s*\([^)]*\))?\s+)?use\s+(?=[\w{])")
ROOT_ITEM_RE = re.compile(r"(?m)^(?:pub(?:\s*\([^)]*\))?\s+)?(?!mod\b)" + ITEM)
ROOT_RE = re.compile(r"(?<![\w:])(crate|kuluu_render_\w+|(?:super\s*::\s*)*super)\s*::\s*(?=[\w{*])")
TEST_NAME_RE = re.compile(r"(?:^test_|_for_tests?$|^tests?$|^test_support$)")


def load_mask():
    """Borrow the comment and string masker from check-source-shape.py."""
    spec = importlib.util.spec_from_file_location("check_source_shape", SCRIPTS / "check-source-shape.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.mask


def expand(text, i, prefix, out):
    """Parse one use tree at text[i:], add (offset, path, alias) to out, return the end offset."""
    path = list(prefix)
    start = i
    n = len(text)
    while i < n:
        while i < n and text[i].isspace():
            i += 1
        if i < n and text[i] == "{":
            i += 1
            while i < n:
                while i < n and (text[i].isspace() or text[i] == ","):
                    i += 1
                if i >= n or text[i] == "}":
                    return i + 1
                before = i
                i = expand(text, i, path, out)
                if i == before:
                    return i
            return i
        if i < n and text[i] == "*":
            out.append((start, path + ["*"], None))
            return i + 1
        m = re.compile(r"(?:r#)?\w+").match(text, i)
        if not m:
            break
        path.append(m.group())
        i = m.end()
        m = re.compile(r"\s*::\s*(?=[\w{*])").match(text, i)
        if not m:
            break
        i = m.end()
    if len(path) > len(prefix):
        alias = re.compile(r"\s+as\s+(\w+)").match(text, i)
        if alias:
            i = alias.end()
        out.append((start, path, alias.group(1) if alias else None))
    return i


def depth_zero(text):
    """Blank every brace body in text, so only crate-root items and uses remain."""
    out = []
    depth = 0
    for ch in text:
        if ch == "}":
            depth -= 1
        out.append(ch if depth == 0 or ch == "\n" else " ")
        if ch == "{":
            depth += 1
    return "".join(out)


class Layers:
    """Collect per-file facts, then resolve them against the layer map."""

    def __init__(self, root, config=None):
        self.root = Path(root)
        self.config = config or json.loads((self.root / LAYER_MAP).read_text())
        self.source = self.config["source"].rstrip("/") + "/"
        self.sources = [s.rstrip("/") + "/" for s in self.config.get("sources", [self.source])]
        self.crates = {entry["package"].replace("-", "_") for entry in self.config["layers"].values()}
        self.modules = dict(self.config["modules"])
        self.may_use = {name: set(entry["may_use"]) for name, entry in self.config["layers"].items()}
        self.refs = {}
        self.restricted = {}
        self.test_only = {}
        self.seen = set()
        self.root_uses = {}
        self.root_items = set()

    @classmethod
    def for_root(cls, root):
        return cls(root) if (Path(root) / LAYER_MAP).is_file() else None

    def module_path(self, path):
        """Return the module path of a source file, or None when it is the crate root."""
        source = next((s for s in self.sources if path.startswith(s)), None)
        if source is None:
            return None
        parts = path[len(source):][:-3].split("/")
        if parts[-1] == "mod":
            parts.pop()
        if parts in (["lib"], ["main"]) or parts[0] == "bin":
            return []
        return parts

    def feed(self, path, masked):
        parts = self.module_path(path)
        if parts is None:
            return
        module = parts[0] if parts else None
        if module:
            self.seen.add(module)
            names = self.restricted.setdefault(module, set())
            for m in RESTRICTED_RE.finditer(masked):
                # `pub(super)` reaches the crate root only from the module's own top file.
                if m.group(1) != "super" or len(parts) == 1:
                    names.add(m.group(2))
            self.test_only.setdefault(module, set()).update(m.group(1) for m in TEST_ITEM_RE.finditer(masked))
        if parts == []:
            self.feed_root(masked)
        found = []
        for m in ROOT_RE.finditer(masked):
            if m.group(1).startswith("kuluu_render_") and m.group(1) not in self.crates:
                continue
            supers = m.group(1).count("super")
            if supers and supers != len(parts):
                continue
            paths = []
            expand(masked, m.end(), [], paths)
            line = masked.count("\n", 0, m.start()) + 1
            found.extend((line, p) for _, p, _ in paths if p)
        self.refs[path] = (module, found)

    def feed_root(self, masked):
        """Record the names that the crate root file re-exports or defines."""
        for m in ROOT_USE_RE.finditer(masked):
            paths = []
            expand(masked, m.end(), [], paths)
            for _, path, alias in paths:
                if path[0] in ("crate", "self"):
                    path = path[1:]
                if path and path[-1] != "*":
                    self.root_uses[alias or path[-1]] = path
        flat = depth_zero(masked)
        self.root_items.update(m.group(1) for m in ROOT_ITEM_RE.finditer(flat))

    def resolve(self, ref):
        """Follow crate-root re-exports until the path starts at a module or a root item."""
        for _ in range(4):
            via = self.root_uses.get(ref[0])
            if ref[0] in self.modules or via is None or via == ref[:1]:
                break
            ref = via + ref[1:]
        return ref

    def layer_of(self, module):
        return TOP if module is None else self.modules.get(module)

    def problems(self):
        """Return map errors: modules with no layer, layers that do not exist, entries with no module."""
        out = [f"module {m} has no layer in {LAYER_MAP}" for m in sorted(self.seen - set(self.modules))]
        out += [f"{LAYER_MAP} names module {m}, which has no source file" for m in sorted(set(self.modules) - self.seen)]
        out += [f"module {m} names unknown layer {layer}" for m, layer in sorted(self.modules.items()) if layer not in self.may_use and layer != TOP]
        for layer, uses in sorted(self.may_use.items()):
            out += [f"layer {layer} may use unknown layer {u}" for u in sorted(uses - set(self.may_use))]
        return out + self.manifest_problems() + self.closure_problems()

    def manifest_problems(self):
        """Return Cargo.toml edges between layer crates that the may_use table forbids.

        A manifest that does not exist is skipped, so a tree before the split has no edges to check.
        The check covers dependencies, dev-dependencies, and build-dependencies.
        """
        owner = {entry["package"]: name for name, entry in self.config["layers"].items()}
        out = []
        for layer, entry in sorted(self.config["layers"].items()):
            manifest = self.root / entry["package"] / "Cargo.toml"
            if not manifest.is_file():
                continue
            data = tomllib.loads(manifest.read_text())
            for table in ("dependencies", "dev-dependencies", "build-dependencies"):
                for package in sorted(data.get(table, {})):
                    target = owner.get(package)
                    if target and target != layer and target not in self.may_use[layer]:
                        out.append(f"{entry['package']}/Cargo.toml [{table}] depends on {package}; layer {layer} may not use layer {target}")
        return out

    def normal_closure(self, package):
        """Return the package names reachable from `package` through normal dependencies.

        Reads `[dependencies]` and `[target.*.dependencies]` of each workspace manifest, and follows
        path dependencies. An optional dependency counts, because a feature can turn it on.
        A package with no manifest under the root is a leaf.
        """
        seen, todo = set(), [package]
        while todo:
            name = todo.pop()
            manifest = self.root / name / "Cargo.toml"
            if name in seen or not manifest.is_file():
                seen.add(name)
                continue
            seen.add(name)
            data = tomllib.loads(manifest.read_text())
            tables = [data.get("dependencies", {})]
            tables += [t.get("dependencies", {}) for t in data.get("target", {}).values()]
            for table in tables:
                for dep, spec in table.items():
                    path = spec.get("path") if isinstance(spec, dict) else None
                    todo.append(Path(path).name if path else spec.get("package", dep) if isinstance(spec, dict) else dep)
        return seen - {package}

    def closure_problems(self):
        """Return forbidden packages found in a package's normal dependency closure.

        `forbidden_closure` in the map lists `{"package", "forbids", "reason"}` entries.
        A change to a forbidden package rebuilds the dependent crate when the closure holds it.
        """
        out = []
        for entry in self.config.get("forbidden_closure", []):
            for hit in sorted(self.normal_closure(entry["package"]) & set(entry["forbids"])):
                out.append(f"{entry['package']} normal dependency closure contains {hit}: {entry.get('reason', 'forbidden')}")
        return out

    def sites(self):
        """Yield (kind, path, line, from_module, to_module, text) for every counted reference."""
        for path, (module, found) in sorted(self.refs.items()):
            here = self.layer_of(module)
            if here is None:
                continue
            for line, written in found:
                ref = self.resolve(written)
                target = ref[0]
                text = "crate::" + "::".join(written)
                there = self.modules.get(target)
                if there is None and target in self.root_items and here != TOP:
                    yield "forbidden", path, line, module, None, text
                if there is None or there == here or target == module:
                    continue
                if here != TOP and there not in self.may_use.get(here, ()):
                    yield "forbidden", path, line, module, target, text
                tail = ref[1:]
                if any(name in self.restricted.get(target, ()) for name in tail):
                    yield "restricted", path, line, module, target, text
                if any(name in self.test_only.get(target, ()) or TEST_NAME_RE.search(name) for name in tail):
                    yield "test_only", path, line, module, target, text

    def metrics(self):
        """Return {metric name: (description, {path: count})} for check-source-shape.py."""
        counts = Counter(path for kind, path, *_ in self.sites() if kind == "forbidden")
        return {"render_layer_forbidden_refs": (DESCRIPTIONS["forbidden"], dict(counts))}


def analyze(root):
    layers = Layers(root)
    mask = load_mask()
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
         *(source + "*.rs" for source in layers.sources)],
        cwd=root, check=True, capture_output=True, text=True,
    ).stdout
    for path in sorted(set(filter(None, listed.split("\0")))):
        file = Path(root) / path
        if file.is_file():
            layers.feed(path, mask(file.read_text(encoding="utf-8", errors="replace")))
    return layers


def lines_by_module(layers):
    sizes = Counter()
    for path, (module, _) in layers.refs.items():
        if module:
            sizes[module] += (layers.root / path).read_text(encoding="utf-8", errors="replace").count("\n")
    return sizes


def print_summary(layers, sites):
    sizes = lines_by_module(layers)
    print("layer        modules   lines  may use")
    for layer, uses in layers.may_use.items():
        members = [m for m, name in layers.modules.items() if name == layer]
        total = sum(sizes[m] for m in members)
        print(f"{layer:<12} {len(members):>7} {total:>7}  {', '.join(sorted(uses)) or '-'}")
    for kind in KINDS:
        chosen = [s for s in sites if s[0] == kind]
        print(f"\n{kind}: {len(chosen)} references")
        pairs = Counter((layers.layer_of(s[3]), layers.layer_of(s[4])) for s in chosen)
        for (here, there), count in pairs.most_common():
            edges = Counter((s[3] or "lib", s[4] or "lib") for s in chosen if (layers.layer_of(s[3]), layers.layer_of(s[4])) == (here, there))
            top = ", ".join(f"{a}->{b} {c}" for (a, b), c in edges.most_common(3))
            print(f"  {here:>8} -> {there:<8} {count:>5}   {top}")


def print_module(layers, sites, module):
    """Show one module's forbidden references and the count under each other layer."""
    if module not in layers.modules:
        print(f"{module} is not in {LAYER_MAP}", file=sys.stderr)
        return 2
    print(f"{module}: layer {layers.modules[module]}")
    for label, index, other in (("uses", 3, 4), ("used by", 4, 3)):
        edges = Counter((s[other] or "lib", s[5].split("::")[-1]) for s in sites if s[0] == "forbidden" and s[index] == module)
        print(f"  forbidden, {label}: {sum(edges.values())}")
        for (name, symbol), count in edges.most_common(25):
            print(f"    {name}::{symbol} {count}")
    original = layers.modules[module]
    print("  forbidden total if this module moves:")
    for layer in layers.may_use:
        layers.modules[module] = layer
        total = sum(1 for s in layers.sites() if s[0] == "forbidden")
        print(f"    {layer:<10} {total}{'  (now)' if layer == original else ''}")
    layers.modules[module] = original
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=SCRIPTS.parent)
    parser.add_argument("--sites", metavar="KIND", choices=KINDS, help="list each reference of this kind")
    parser.add_argument("--pair", metavar="FROM:TO", help="with --sites, keep one layer pair, for example actors:effects")
    parser.add_argument("--module", help="show one module's forbidden references and the total under each layer")
    parser.add_argument("--json", action="store_true", help="print the counts per layer pair as JSON")
    parser.add_argument("--zero", action="store_true", help="exit 1 unless the forbidden count is 0")
    args = parser.parse_args(argv)
    layers = analyze(args.root.resolve())
    problems = layers.problems()
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if problems:
        return 2
    sites = list(layers.sites())
    if args.module:
        return print_module(layers, sites, args.module)
    if args.sites:
        for kind, path, line, module, target, text in sites:
            pair = f"{layers.layer_of(module)}:{layers.layer_of(target)}"
            if kind == args.sites and args.pair in (None, pair):
                print(f"{path}:{line}: {pair} {text}")
    elif args.json:
        out = {kind: Counter() for kind in KINDS}
        for kind, _, _, module, target, _ in sites:
            out[kind][f"{layers.layer_of(module)}:{layers.layer_of(target)}"] += 1
        print(json.dumps({kind: dict(sorted(c.items())) for kind, c in out.items()}, indent=1))
    else:
        print_summary(layers, sites)
    forbidden = sum(1 for s in sites if s[0] == "forbidden")
    return 1 if args.zero and forbidden else 0


if __name__ == "__main__":
    sys.exit(main())
