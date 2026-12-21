#!/usr/bin/env python3
"""Split kuluu-render into the layer crates that scripts/render-layers.json names.

The script does only mechanical work, in this order:

  1. `git mv` each top-level module (its `.rs` file and its directory) into
     `kuluu-render-<layer>/src/`, with the shaders and test data it owns.
  2. Rewrite `crate::<module>` paths to the owning layer crate, the relative
     `include_str!` and `include_bytes!` paths, and the crate name in embedded
     shader paths and shader imports.
  3. Write each layer `Cargo.toml` and `lib.rs`. Replace each moved module in
     `kuluu-render/src/lib.rs` with a `pub use` re-export, so the old paths stay.
  4. Add the workspace members, update the files that name source paths, and
     update `Cargo.lock` through scripts/cargo.py.

Run it from a clean tree. Preparation commits must make the result build; the
script never edits code by judgment. `--dry-run` prints the plan and changes nothing.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import textwrap
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LAYER_MAP = "scripts/render-layers.json"
OLD = "kuluu-render"
TOP = "top"
TEST_SUPPORT = "test-support"
# Crate-level attributes that every layer keeps from the original crate root.
CRATE_ATTRIBUTES = (
    "#![forbid(unsafe_code)]\n"
    "#![cfg_attr(not(test), deny(clippy::disallowed_methods))]\n"
    "#![allow(clippy::type_complexity, clippy::too_many_arguments)]\n"
)
SUMMARIES = {
    "core": "Contracts that every render layer shares: components, scene sources, the entity table, system "
            "sets, shared settings and config values, Vana'diel time, and test support.",
    "gfx": "DAT to GPU assets, materials, render passes, and graphics settings.",
    "ui": "The UI kit: the element atlas, fonts, style tokens, input mode, menu navigation, list views, "
          "catalogue art, and byte-space UI.",
    "actors": "Actor rendering: looks, skeletons, motion, stance, and scene entity tracking.",
    "effects": "The particle simulator, the routine scheduler, audio, and weapon and weather particles.",
    "world": "Zone features: doors, transport, weather, sky, camera, cutscenes, picking, and nameplates.",
    "windows": "The HUD windows: the `hud` module, the minimap, the combat popup, and Mog House views.",
}
# Text files outside the crates that name source paths and describe the current tree.
# Dated records under docs/ describe the tree at their date and keep their paths.
LIVE_TEXT = ("AGENTS.md", "REVIEW.md", "CONTRIBUTING.md", "LEGAL.md")
LIVE_DIRS = (".agents", ".codex/agents", ".claude/agents", "docs")
DATED = re.compile(r"20\d\d[01]\d[0-3]\d")
# Script tests whose `kuluu-render/...` paths are fixtures, not files in the tree.
FIXTURE_SCRIPTS = ("scripts/test_changed_crates.py", "scripts/test_hub_push.py", "scripts/test_review_triage.py",
                   "scripts/test_render_layers.py", "scripts/test_split_render.py", "scripts/split_render.py")

WORD = re.compile(r"(?:r#)?\w+")
MOD_DECL = re.compile(r"^(pub(?:\s*\([^)]*\))?\s+)?mod\s+(\w+)\s*;\s*$")
CRATE_PATH = re.compile(r"(?<![\w$:])crate\s*::\s*")
INCLUDE = re.compile(r"\binclude_(?:str|bytes)!\(\s*\"([^\"]+)\"")
REGISTER = re.compile(r"\b(?:embedded_asset|load_shader_library)!\([^,()]*,\s*\"([\w/.-]+\.wesl)\"")
EMBEDDED = re.compile(r"embedded://kuluu_render/([\w/.-]+\.wesl)")
WESL_IMPORT = re.compile(r"(\bimport\s+)kuluu_render::(\w+)")
FEATURE_CFG = re.compile(r"\bfeature\s*=\s*\"([\w-]+)\"")
DEP_LINE = re.compile(r"^([\w-]+)\s*=")


class SplitError(Exception):
    pass


def ident(package):
    return package.replace("-", "_")


def package_of(layer):
    return OLD if layer == TOP else f"{OLD}-{layer}"


def classify(text):
    """Return a string as long as text: `c` for code, `m` for comment, `s` for a string or char literal."""
    kinds = ["c"] * len(text)
    n = len(text)
    i = 0

    def mark(a, b, kind):
        for k in range(a, min(b, n)):
            kinds[k] = kind

    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            mark(i, j, "m")
            i = j
        elif two == "/*":
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            mark(i, j, "m")
            i = j
        elif c in "rb" and re.match(r"b?r#*\"", text[i:i + 12]) and not (i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            m = re.match(r"b?r(#*)\"", text[i:i + 12])
            end = text.find('"' + m.group(1), i + m.end())
            j = n if end < 0 else end + 1 + len(m.group(1))
            mark(i, j, "s")
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            mark(i, j + 1, "s")
            i = j + 1
        elif c == "'":
            # A char literal closes within a few characters; a lifetime does not.
            if text[i + 1:i + 2] == "\\":
                j = text.find("'", i + 3)
                j = i + 1 if j < 0 else j + 1
                mark(i, j, "s")
                i = j
            elif text[i + 2:i + 3] == "'":
                mark(i, i + 3, "s")
                i += 3
            else:
                i += 1
        else:
            i += 1
    return "".join(kinds)


def group_end(text, kinds, start):
    """Return the offset after the brace that closes the group opening at text[start]."""
    depth = 0
    for k in range(start, len(text)):
        if kinds[k] != "c":
            continue
        if text[k] == "{":
            depth += 1
        elif text[k] == "}":
            depth -= 1
            if depth == 0:
                return k + 1
    raise SplitError(f"unclosed use group at offset {start}")


def split_entries(text, kinds, start, end):
    """Split the use group text[start:end] (braces included) at its top-level commas."""
    entries = []
    depth = 0
    begin = start + 1
    for k in range(start + 1, end - 1):
        if kinds[k] != "c":
            continue
        if text[k] == "{":
            depth += 1
        elif text[k] == "}":
            depth -= 1
        elif text[k] == "," and depth == 0:
            entries.append(text[begin:k])
            begin = k + 1
    entries.append(text[begin:end - 1])
    return [e.strip() for e in entries if e.strip()]


def rewrite_crate_paths(text, here, owners):
    """Point `crate::<module>` at the layer crate that owns the module.

    `owners` maps each module to its layer. A path stays when its module is in layer
    `here`, in layer `top`, or unknown. A `crate::{...}` group with modules in several
    layers becomes one group per crate. Comments change too; strings never do.
    """
    kinds = classify(text)
    out = []
    last = 0
    for m in CRATE_PATH.finditer(text):
        if m.start() < last or kinds[m.start()] == "s":
            continue
        if re.search(r"\(\s*in\s+$", text[max(0, m.start() - 12):m.start()]):
            continue
        after = m.end()
        if text.startswith("{", after):
            if kinds[m.start()] != "c":
                continue
            end = group_end(text, kinds, after)
            entries = split_entries(text, kinds, after, end)
            groups = {}
            for entry in entries:
                head = WORD.match(entry)
                layer = owners.get(head.group()) if head else None
                crate = "crate" if layer in (None, here, TOP) else ident(package_of(layer))
                groups.setdefault(crate, []).append(entry)
            if list(groups) == ["crate"]:
                continue
            if len(groups) == 1:
                out.append(text[last:m.start()])
                out.append(next(iter(groups)))
                last = m.start() + len("crate")
                continue
            parts = [f"{crate}::{{{', '.join(items)}}}" for crate, items in groups.items()]
            out.append(text[last:m.start()])
            out.append("{" + ", ".join(parts) + "}")
            last = end
            continue
        head = WORD.match(text, after)
        layer = owners.get(head.group()) if head else None
        if layer in (None, here, TOP):
            continue
        out.append(text[last:m.start()])
        out.append(ident(package_of(layer)))
        last = m.start() + len("crate")
    out.append(text[last:])
    return "".join(out)


def rewrite_includes(text, old_file, new_file, moved):
    """Recompute each relative `include_str!`/`include_bytes!` path for the file's new place.

    `old_file` and `new_file` are paths from the repository root. `moved` maps each
    moved file's old path to its new path; any other target keeps its place.
    """
    old_dir = os.path.dirname(old_file)
    new_dir = os.path.dirname(new_file)

    def fix(m):
        target = os.path.normpath(os.path.join(old_dir, m.group(1)))
        target = moved.get(target, target)
        path = os.path.relpath(target, new_dir)
        return m.group(0)[:m.start(1) - m.start(0)] + path + '"'

    return INCLUDE.sub(fix, text)


def rewrite_shader_names(text, shader_owner):
    """Rename the crate in embedded shader paths and shader imports after the shader's owner."""

    def embedded(m):
        return f"embedded://{ident(package_of(shader_owner(m.group(1))))}/{m.group(1)}"

    def imported(m):
        return f"{m.group(1)}{ident(package_of(shader_owner(m.group(2) + '.wesl')))}::{m.group(2)}"

    return WESL_IMPORT.sub(imported, EMBEDDED.sub(embedded, text))


def parse_lib(text):
    """Return (blocks, other) for a crate root.

    Each block is (start_line, end_line, name, visibility, attribute_lines) for a
    depth-zero `mod name;` and the attribute and doc lines directly above it.
    """
    lines = text.split("\n")
    blocks = []
    for index, line in enumerate(lines):
        m = MOD_DECL.match(line)
        if not m:
            continue
        start = index
        while start > 0 and re.match(r"^\s*(#\[|///)", lines[start - 1]):
            start -= 1
        blocks.append((start, index, m.group(2), (m.group(1) or "").strip(), lines[start:index]))
    return blocks, lines


def is_doc(line):
    return line.lstrip().startswith("///")


def inner_cfgs(text):
    """The `#![cfg(...)]` lines at the head of a module file, as outer attributes."""
    found = []
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("#![cfg("):
            found.append("#[" + stripped[3:])
        elif stripped and not stripped.startswith(("//", "#![")):
            break
    return found


def top_lib(text, owners, file_cfgs=None):
    """Replace each moved module of the crate root with a re-export of its layer module.

    A module file whose head holds `#![cfg(...)]` gets the same cfg on its re-export.
    """
    file_cfgs = file_cfgs or {}
    blocks, lines = parse_lib(text)
    out = []
    cursor = 0
    for start, end, name, visibility, attributes in blocks:
        out.extend(lines[cursor:start])
        cursor = end + 1
        layer = owners.get(name)
        if layer in (None, TOP):
            out.extend(lines[start:end + 1])
            continue
        if not visibility:
            continue
        out.extend(a for a in attributes if not is_doc(a))
        out.extend(c for c in file_cfgs.get(name, []) if c not in attributes)
        out.append(f"{visibility} use {ident(package_of(layer))}::{name};")
    out.extend(lines[cursor:])
    return "\n".join(out)


def layer_lib(text, owners, layer):
    """Write the crate root of one layer: its summary, the crate attributes, and its module declarations."""
    blocks, lines = parse_lib(text)
    summary = textwrap.wrap(SUMMARIES[layer], 96)
    out = [f"//! {line}" for line in summary]
    out += ["//!", "//! `kuluu-render` re-exports every module here under its old path.", CRATE_ATTRIBUTES]
    for start, end, name, _, _ in blocks:
        if owners.get(name) == layer:
            out.extend(lines[start:end + 1])
    return "\n".join(out) + "\n"


def manifest_sections(text):
    """Split a Cargo.toml into [(header, lines)]; the first header is None."""
    sections = [(None, [])]
    for line in text.split("\n"):
        if re.match(r"^\[[^\]]+\]\s*$", line):
            sections.append((line.strip(), []))
        else:
            sections[-1][1].append(line)
    return sections


def dependency_entries(lines):
    """Return [(name, lines)] for each `name = ...` line with the comment lines directly above it."""
    entries = []
    pending = []
    for line in lines:
        m = DEP_LINE.match(line)
        if m:
            entries.append((m.group(1), pending + [line]))
            pending = []
        elif line.startswith("#"):
            pending.append(line)
        else:
            pending = []
    return entries


def feature_entries(lines):
    """Return [(name, items, comment_lines)] for the [features] section."""
    entries = []
    pending = []
    for line in lines:
        m = re.match(r"^([\w-]+)\s*=\s*(\[.*\])\s*$", line)
        if m:
            items = json.loads(m.group(2))
            entries.append((m.group(1), items, pending))
            pending = []
        elif line.startswith("#"):
            pending.append(line)
        else:
            pending = []
    return entries


def features_for(entries, used, deps, forwards):
    """Return the [features] lines of one crate.

    `entries` comes from the original manifest. The crate defines each feature in
    `used`. Each definition keeps `bevy/...` items, `dep:` items for its own `deps`,
    and local features it defines, then adds `forwards[feature]` items.
    """
    lines = ["[features]", "default = []"]
    for name, items, comments in entries:
        if name not in used or name == "default":
            continue
        if comments and lines[-1] != "default = []":
            lines.append("")
        kept = []
        for item in items:
            if item.startswith("dep:"):
                if item[4:] in deps:
                    kept.append(item)
            elif "/" in item:
                if item.split("/", 1)[0].rstrip("?") in deps or item.startswith("bevy/"):
                    kept.append(item)
            elif item in used:
                kept.append(item)
        kept.extend(forwards.get(name, []))
        if name == TEST_SUPPORT:
            comments = ["# Exports the test fixtures that the tests of other crates use."]
        lines.extend(comments)
        lines.append(f"{name} = {json.dumps(kept)}")
    return lines


def layer_manifest(package_lines, entries, sections, layer, used_features, uses, layer_deps, forwards, dev_uses):
    """Write the Cargo.toml of one layer crate.

    `package_lines` is the original [package] body. `sections` is the original
    manifest split by manifest_sections. `uses` names the external packages the
    layer's code uses, `layer_deps` the layer packages, and `dev_uses` the original
    dev-dependencies its tests use. Dependency comments stay in kuluu-render/Cargo.toml.
    """
    out = ["[package]", f'name = "{package_of(layer)}"']
    out.extend(line for line in package_lines if re.match(r"^[\w.-]+\s*=", line) and not line.startswith("name"))
    out.append("")
    out.extend(features_for(entries, used_features, uses, forwards))
    first = True
    for header, lines in sections:
        if header is None or not header.endswith("dependencies]") or header == "[dev-dependencies]":
            continue
        kept = [e[-1] for name, e in dependency_entries(lines) if name in uses]
        if header == "[dependencies]":
            kept.extend(f'{p} = {{ path = "../{p}" }}' for p in layer_deps)
        if kept:
            out.extend(["", header])
            if first:
                out.append(f"# {OLD}/Cargo.toml gives the reason for each external dependency.")
                first = False
            out.extend(kept)
    dev = [e[-1] for name, e in dependency_entries(dict(sections_by_header(sections)).get("[dev-dependencies]", []))
           if name in dev_uses]
    dev.extend(f'{p} = {{ path = "../{p}", features = ["{TEST_SUPPORT}"] }}' for p in layer_deps)
    if dev:
        out.extend(["", "[dev-dependencies]"])
        out.extend(dev)
    return "\n".join(out) + "\n"


def sections_by_header(sections):
    return [(header, lines) for header, lines in sections if header]


def top_manifest(text, layer_packages, forwards):
    """Edit the kuluu-render manifest in place: forward each feature and depend on every layer."""
    lines = text.split("\n")
    header = None
    last_dep = {}
    out = []
    for index, line in enumerate(lines):
        if re.match(r"^\[[^\]]+\]\s*$", line):
            header = line.strip()
        m = re.match(r"^([\w-]+)\s*=\s*(\[.*\])\s*$", line)
        if header == "[features]" and m and forwards.get(m.group(1)):
            items = json.loads(m.group(2)) + forwards[m.group(1)]
            line = f"{m.group(1)} = {json.dumps(items)}"
        if header in ("[dependencies]", "[dev-dependencies]") and DEP_LINE.match(line):
            last_dep[header] = len(out)
        out.append(line)
    additions = {
        "[dependencies]": ["# The layer crates; this crate composes their plugins."]
        + [f'{p} = {{ path = "../{p}" }}' for p in layer_packages],
        "[dev-dependencies]": ["# The test fixtures of each layer, for the tests in this crate."]
        + [f'{p} = {{ path = "../{p}", features = ["{TEST_SUPPORT}"] }}' for p in layer_packages],
    }
    for section in sorted(last_dep, key=last_dep.get, reverse=True):
        at = last_dep[section] + 1
        out[at:at] = additions[section]
    return "\n".join(out)


def used_words(texts):
    words = set()
    for text in texts:
        kinds = classify(text)
        code = "".join(ch if kind == "c" else " " for ch, kind in zip(text, kinds))
        words.update(WORD.findall(code))
    return words


def used_cfg_features(texts):
    found = set()
    for text in texts:
        found.update(FEATURE_CFG.findall(text))
    return found


def git(*args, cwd=ROOT):
    """Run git, and wait out an index lock that another process holds."""
    for attempt in range(20):
        done = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
        if done.returncode == 0:
            return done.stdout
        if "index.lock" not in done.stderr or attempt == 19:
            raise subprocess.CalledProcessError(done.returncode, done.args, done.stdout, done.stderr)
        time.sleep(0.5)


class Plan:
    """Decide where every file goes before anything moves."""

    def __init__(self, root):
        self.root = Path(root)
        self.config = json.loads((self.root / LAYER_MAP).read_text())
        self.source = self.config["source"].rstrip("/")
        if "sources" in self.config:
            raise SplitError(f"{LAYER_MAP} already lists the layer sources; the split already ran")
        self.owners = dict(self.config["modules"])
        self.layers = list(self.config["layers"])
        self.may_use = {name: entry["may_use"] for name, entry in self.config["layers"].items()}
        self.files = sorted(git("ls-files", "--", f"{self.source}/", cwd=self.root).split())
        self.moved = {}
        self.layer_of_file = {}
        self.shader_owners = {}
        self.plan_modules()
        self.plan_assets()

    def module_of(self, path):
        rest = path[len(self.source) + 1:]
        head = rest.split("/", 1)[0]
        return head[:-3] if head.endswith(".rs") and "/" not in rest else head

    def plan_modules(self):
        for path in self.files:
            rest = path[len(self.source) + 1:]
            if rest == "lib.rs" or not (path.endswith(".rs") or "/" in rest):
                continue
            module = self.module_of(path)
            layer = self.owners.get(module)
            if layer is None:
                # Binary targets stay in kuluu-render; test data moves with its readers.
                if "/" in rest and module in ("bin", "testdata"):
                    continue
                raise SplitError(f"{path}: module {module} has no layer in {LAYER_MAP}")
            if layer == TOP:
                continue
            self.place(path, layer, rest)

    def place(self, path, layer, rest):
        self.moved[path] = f"{package_of(layer)}/src/{rest}"
        self.layer_of_file[path] = layer

    def plan_assets(self):
        """Give each shader and test data file to the layer of the modules that load it."""
        registrants = {}
        readers = {}
        for path, layer in self.layer_of_file.items():
            if not path.endswith(".rs"):
                continue
            text = (self.root / path).read_text()
            for m in REGISTER.finditer(text):
                registrants.setdefault(m.group(1), set()).add(layer)
            for m in INCLUDE.finditer(text):
                target = os.path.normpath(os.path.join(os.path.dirname(path), m.group(1)))
                readers.setdefault(target, set()).add(layer)
        for path in self.files:
            rest = path[len(self.source) + 1:]
            if path in self.moved or path.endswith(".rs"):
                continue
            if path.endswith(".wesl") and "/" not in rest:
                layers = registrants.get(rest) or readers.get(path)
            elif rest.startswith("testdata/"):
                layers = readers.get(path)
            else:
                raise SplitError(f"{path}: no rule places this file")
            if not layers or len(layers) != 1:
                raise SplitError(f"{path}: loaded by layers {sorted(layers or [])}; it needs exactly one")
            layer = layers.pop()
            self.place(path, layer, rest)
            if path.endswith(".wesl"):
                self.shader_owners[rest] = layer

    def shader_owner(self, name):
        if name not in self.shader_owners:
            raise SplitError(f"no layer owns shader {name}")
        return self.shader_owners[name]

    def summary(self):
        counts = {}
        for path, layer in self.layer_of_file.items():
            counts.setdefault(layer, 0)
            counts[layer] += 1
        return counts


def apply(plan, run_cargo=True):
    root = plan.root
    lib_path = root / plan.source / "lib.rs"
    lib_text = lib_path.read_text()
    manifest_path = root / OLD / "Cargo.toml"
    manifest_text = manifest_path.read_text()

    for old, new in sorted(plan.moved.items()):
        (root / new).parent.mkdir(parents=True, exist_ok=True)
        git("mv", old, new, cwd=root)
    # git mv leaves the emptied module directories behind on disk.
    for directory in sorted((root / plan.source).rglob("*"), reverse=True):
        if directory.is_dir() and not any(directory.iterdir()):
            directory.rmdir()

    shader_names = set(plan.shader_owners)
    for old, new in sorted(plan.moved.items()):
        if not (new.endswith(".rs") or new.endswith(".wesl")):
            continue
        file = root / new
        text = file.read_text()
        changed = text
        if new.endswith(".rs"):
            changed = rewrite_crate_paths(changed, plan.layer_of_file[old], plan.owners)
            changed = rewrite_includes(changed, old, new, plan.moved)
        if shader_names:
            changed = rewrite_shader_names(changed, plan.shader_owner)
        if changed != text:
            file.write_text(changed)
    for path in sorted(git("ls-files", "--", f"{OLD}/", cwd=root).split()):
        if path.endswith(".rs"):
            file = root / path
            text = file.read_text()
            changed = rewrite_includes(text, path, path, plan.moved)
            if changed != text:
                file.write_text(changed)

    # Manifests and crate roots.
    sections = manifest_sections(manifest_text)
    package_lines = dict(sections_by_header(sections))["[package]"]
    entries = feature_entries(dict(sections_by_header(sections))["[features]"])
    external = {name for header, lines in sections
                if header and header.endswith("dependencies]") and header != "[dev-dependencies]"
                for name, _ in dependency_entries(lines)}
    dev_external = {name for name, _ in dependency_entries(dict(sections_by_header(sections))["[dev-dependencies]"])}

    texts = {layer: [] for layer in plan.layers}
    for old, new in plan.moved.items():
        if new.endswith(".rs"):
            texts[plan.layer_of_file[old]].append((root / new).read_text())
    for layer in plan.layers:
        texts[layer].append(layer_lib(lib_text, plan.owners, layer))
    layer_deps = {}
    used_features = {}
    uses = {}
    dev_uses = {}
    feature_names = {name for name, _, _ in entries}
    for layer in plan.layers:
        words = used_words(texts[layer])
        layer_deps[layer] = [package_of(other) for other in plan.layers
                             if other != layer and ident(package_of(other)) in words]
        for dep in layer_deps[layer]:
            if dep[len(OLD) + 1:] not in plan.may_use[layer]:
                raise SplitError(f"layer {layer} uses {dep}, which {LAYER_MAP} does not allow")
        uses[layer] = {name for name in external if ident(name) in words} | {"bevy"}
        dev_uses[layer] = {name for name in dev_external if ident(name) in words}
        used_features[layer] = (used_cfg_features(texts[layer]) & feature_names) | {TEST_SUPPORT}
    # A layer feature also turns on the same feature in the lower layers that define it.
    for layer in plan.layers:
        forwards = {}
        for feature in used_features[layer]:
            forwards[feature] = [f"{dep}/{feature}" for dep in layer_deps[layer]
                                 if feature in used_features[dep[len(OLD) + 1:]]]
        manifest = layer_manifest(package_lines, entries, sections, layer, used_features[layer], uses[layer],
                                  layer_deps[layer], forwards, dev_uses[layer])
        (root / package_of(layer)).mkdir(exist_ok=True)
        (root / package_of(layer) / "Cargo.toml").write_text(manifest)
        (root / package_of(layer) / "src" / "lib.rs").write_text(layer_lib(lib_text, plan.owners, layer))

    file_cfgs = {}
    for name, layer in plan.owners.items():
        src = root / package_of(layer) / "src"
        for candidate in (src / f"{name}.rs", src / name / "mod.rs"):
            if candidate.exists():
                file_cfgs[name] = inner_cfgs(candidate.read_text())
    lib_path.write_text(top_lib(lib_text, plan.owners, file_cfgs))
    top_forwards = {name: [f"{package_of(layer)}/{name}" for layer in plan.layers if name in used_features[layer]]
                    for name in feature_names}
    layer_packages = [package_of(layer) for layer in plan.layers]
    manifest_path.write_text(top_manifest(manifest_text, layer_packages, top_forwards))
    git("add", "--", *layer_packages, f"{OLD}/Cargo.toml", f"{OLD}/src/lib.rs", cwd=root)

    update_workspace(root, layer_packages)
    update_path_files(root, plan)
    update_tools(root, plan)
    # main() starts from a clean tree, so every change in it is the split's own.
    git("add", "-A", cwd=root)
    if run_cargo:
        fmt = [str(root / p) for p in git("diff", "--cached", "--name-only", "--diff-filter=AMR", cwd=root).split()
               if p.endswith(".rs")]
        subprocess.run([sys.executable, str(root / "scripts/rust_format.py"), "--fix", *fmt], cwd=root, check=True)
        subprocess.run([sys.executable, str(root / "scripts/cargo.py"), "metadata", "--format-version", "1",
                        "--offline"], cwd=root, check=True, stdout=subprocess.DEVNULL)
    git("add", "-A", cwd=root)


def update_workspace(root, packages):
    path = root / "Cargo.toml"
    text = path.read_text()
    members = tomllib.loads(text)["workspace"]["members"]
    merged = sorted(set(members) | set(packages))
    m = re.search(r"(?m)^members\s*=\s*\[[^\]]*\]", text)
    if not m:
        raise SplitError("Cargo.toml has no one-line members list")
    path.write_text(text[:m.start()] + "members = " + json.dumps(merged).replace('","', '", "') + text[m.end():])


def path_map(plan):
    """Map each moved path to its new path, plus each moved module directory to its new directory."""
    out = dict(plan.moved)
    for old, new in plan.moved.items():
        rest = old[len(plan.source) + 1:]
        if "/" in rest:
            head = rest.split("/", 1)[0]
            out[f"{plan.source}/{head}"] = f"{new.split('/src/', 1)[0]}/src/{head}"
    return out


def rewrite_path_text(text, mapping):
    """Replace each `kuluu-render/src/<path>` that names a moved file or module directory."""
    pattern = re.compile(re.escape(OLD) + r"/src/([\w./-]*[\w])")

    def fix(m):
        path = m.group(0)
        probe = path
        while probe:
            if probe in mapping:
                return mapping[probe] + path[len(probe):]
            if "/" not in probe[len(OLD) + 5:]:
                break
            probe = probe.rsplit("/", 1)[0]
        return path

    return pattern.sub(fix, text)


def live_files(root):
    listed = git("ls-files", "--", *LIVE_DIRS, "scripts", "*.rs", cwd=root).split()
    out = [p for p in listed if p.endswith((".md", ".py", ".rs", ".toml"))]
    out = [p for p in out if not (p.startswith("docs/") and DATED.search(p))]
    out = [p for p in out if p not in FIXTURE_SCRIPTS]
    return sorted(set(out) | {p for p in LIVE_TEXT if (root / p).exists()})


def update_path_files(root, plan):
    mapping = path_map(plan)
    for path in live_files(root):
        file = root / path
        if not file.is_file():
            continue
        text = file.read_text()
        changed = rewrite_path_text(text, mapping)
        if changed != text:
            file.write_text(changed)
    baseline = root / "scripts/source-shape-baseline.json"
    data = json.loads(baseline.read_text())
    for entry in data["metrics"].values():
        files = {}
        for path, count in entry["files"].items():
            files[rewrite_path_text(path, mapping)] = count
        entry["files"] = dict(sorted(files.items()))
        crates = {}
        for path, count in entry["files"].items():
            crate = path.split("/", 1)[0]
            crates[crate] = crates.get(crate, 0) + count
        entry["crates"] = dict(sorted(crates.items()))
    allows = data["metrics"].get("clippy_complexity_allows")
    if allows is not None:
        count = len(re.findall(r"clippy::(?:too_many_arguments|too_many_lines|type_complexity)\b", CRATE_ATTRIBUTES))
        for layer in plan.layers:
            allows["files"][f"{package_of(layer)}/src/lib.rs"] = count
        allows["files"] = dict(sorted(allows["files"].items()))
        crates = {}
        for path, n in allows["files"].items():
            crates[path.split("/", 1)[0]] = crates.get(path.split("/", 1)[0], 0) + n
        allows["crates"] = dict(sorted(crates.items()))
    baseline.write_text(json.dumps(data, indent=1) + "\n")


def update_tools(root, plan):
    """Point the scripts that list crates or source roots at the layer crates."""
    packages = [package_of(layer) for layer in plan.layers]
    shape = root / "scripts/check-source-shape.py"
    text = shape.read_text()
    m = re.search(r"LINT_CRATES = \(([^)]*)\)", text)
    names = [n.strip().strip('"') for n in m.group(1).split(",") if n.strip()]
    for package in packages:
        if package not in names:
            names.append(package)
    listed = "".join(f'    "{n}",\n' for n in sorted(names))
    text = text[:m.start()] + "LINT_CRATES = (\n" + listed + ")" + text[m.end():]
    shape.write_text(text)

    contracts = root / "scripts/check-contracts.py"
    text = contracts.read_text()
    for m in re.finditer(r"\(\[([^\]]*)\], (\w+), \[(.*?)\]\)", text, re.S):
        listed = [n.strip().strip('"') for n in m.group(1).split(",") if n.strip()]
        if OLD not in listed:
            continue
        names = re.findall(r"\"(\w+)::", m.group(3))
        layers = sorted({plan.owners[n] for n in names if plan.owners.get(n) not in (None, TOP)},
                        key=plan.layers.index)
        replaced = []
        for n in listed:
            replaced.extend([package_of(layer) for layer in layers] if n == OLD else [n])
        start, end = m.span(1)
        text = text[:start] + ", ".join(f'"{n}"' for n in replaced) + text[end:]
        break
    contracts.write_text(text)

    config_path = root / LAYER_MAP
    text = config_path.read_text()
    m = re.search(r'(?m)^ "source": "[^"]*",\n', text)
    sources = json.dumps([f"{OLD}/src"] + [f"{p}/src" for p in packages])
    config_path.write_text(text[:m.end()] + f' "sources": {sources},\n' + text[m.end():])


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--dry-run", action="store_true", help="print the planned file count per layer")
    parser.add_argument("--no-cargo", action="store_true", help="skip rust_format.py and the Cargo.lock update")
    args = parser.parse_args(argv)
    root = args.root.resolve()
    try:
        if git("status", "--porcelain", cwd=root).strip():
            raise SplitError("the tree has uncommitted changes or untracked files")
        plan = Plan(root)
        for layer, count in sorted(plan.summary().items(), key=lambda item: plan.layers.index(item[0])):
            print(f"{package_of(layer)}: {count} files")
        if args.dry_run:
            return 0
        apply(plan, run_cargo=not args.no_cargo)
    except (SplitError, subprocess.CalledProcessError) as error:
        print(f"split_render: {error}", file=sys.stderr)
        return 1
    print("Split done. Run cargo.py check --workspace --all-targets next.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
