#!/usr/bin/env python3
"""Ratchet structural debt counts so they can only fall.

The check counts source structure (function length, file length, lint allows,
literal UI values, registration calls, and window chrome, rows and item cards
built outside the shared components). It does not judge comment prose. Two ratchets count comment lines
that cite an ignored path (artifacts/, build/) or a task id; see
docs/comment-policy.md.

Baseline layout (scripts/source-shape-baseline.json):
  {"version": 1, "metrics": {<metric>: {"description": str,
     "crates": {<crate>: total}, "files": {<path>: count}}}}
A new ratchet adds one entry to METRICS. It shares this file and entry point.
render_layer_forbidden_refs comes from scripts/render_layers.py, which needs every
kuluu-render file before it can count one.
Metrics in PER_FILE_METRICS compare each file, not the crate total, so a new file
starts at 0.
hud_absolute_nodes counts PositionType::Absolute in HUD modules. A file in
ABSOLUTE_NODE_REASONS keeps its nodes for the stated reason; the baseline records it.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_layers  # noqa: E402

EXCLUDED = ("reference/", "vendor/", "artifacts/", "build/")
EXCLUDED_PREFIX = ("target",)
BASELINE = Path(__file__).resolve().parent / "source-shape-baseline.json"

FN_LINE_LIMIT = 300
FILE_LINE_LIMIT = 3000
LINT_CRATES = (
    "kuluu",
    "kuluu-render",
    "kuluu-render-actors",
    "kuluu-render-core",
    "kuluu-render-effects",
    "kuluu-render-gfx",
    "kuluu-render-ui",
    "kuluu-render-windows",
    "kuluu-render-world",
    "kuluu-session",
)
LINTS = ("too_many_arguments", "too_many_lines", "type_complexity")
REGISTRATION_FILES = (
    "kuluu/src/view_native/mod.rs",
    "kuluu/src/view_native/text_input/mod.rs",
    "kuluu-render-windows/src/hud/mod.rs",
    "kuluu-render/src/lib.rs",
)
REGISTRATION_RE = re.compile(
    r"\.(?:add_systems|add_plugins|init_resource|insert_resource|add_message|add_event"
    r"|init_state|insert_state|add_observer|register_type|configure_sets"
    r"|init_non_send_resource|insert_non_send_resource)\s*(?:::<[^\n]*?>)?\s*\("
)
ALLOW_RE = re.compile(r"#!?\[\s*(?:allow|expect)\s*\((.*?)\)\s*\]", re.S)
FN_RE = re.compile(r"\bfn\s+[A-Za-z_]\w*")
COLOR_RE = re.compile(r"\bColor::srgba?\s*\(")

CHROME_ROOTS = ("kuluu-render-windows/src/", "kuluu/src/view_native/")
# The shared chrome and row components, which draw these colours for every window.
CHROME_OWNERS = tuple(
    f"kuluu-render-windows/src/hud/{name}" for name in ("chrome", "menu_list", "menu_field", "list_view", "menu_cell_art")
)
# The launcher UI and the debug and tool HUDs are not game windows.
CHROME_EXEMPT = (
    "kuluu/src/view_native/launcher_ui",
    "kuluu/src/view_native/model_viewer",
    "kuluu/src/view_native/widgets",
    "kuluu/src/view_native/entity_list_hud",
    "kuluu/src/view_native/perf_hud",
    "kuluu/src/view_native/target_list_hud",
    "kuluu-render-windows/src/hud/diagnostics",
    "kuluu-render-windows/src/hud/graphics_debug",
    "kuluu-render-windows/src/hud/mesh_debug",
    "kuluu-render-windows/src/hud/stair_debug",
)
# HUD modules that keep absolute nodes, because the node takes its place from a
# coordinate or covers another node. Flex layout cannot express either one.
_HUD = "kuluu-render-windows/src/hud/"
ABSOLUTE_NODE_REASONS = {
    _HUD + name + ".rs": reason
    for name, reason in {
        "auction": "empty-list line drawn over the blank catalogue rows",
        "list_view": "cursor bar, pointer, item plate icon and scroll bar overlays, with the thumb at its scroll offset",
        "list_view/plates": "item art and stack count drawn over the slot plate",
        "chrome": "panel chrome layers and the title that straddles the top rule",
        "compass": "compass art placed from the heading",
        "compass/presence": "the leaving compass drawn at the place of the window that covers it",
        "entity_hover_card": "card follows the pointer",
        "equipment_screen": "slot, badge and icon overlays on their plates, and the scrollbar dock on the frame edge",
        "equipment_screen/captions": "caption glyph art drawn over its cell from glyph coordinates",
        "equipment_screen/cell_plates": "cell plate art layered over its cell",
        "equipment_screen/compare": "comparison card standing on the top edge of the item card",
        "equipment_screen/reticle": "reticle art over the selected cell",
        "equipment_screen/reticle/owned": "reticle art over the selected cell",
        "equipment_screen/wardrobe_badges": "badge art over the cell corner",
        "gauge": "fill and shading layers over the gauge track",
        "help_desk": "cursor pointer art overlaid on the cursor row",
        "help_desk_list": "scroll bar on the frame edge with its thumb at the scroll offset, and the cursor pointer art",
        "help_desk_page": "page picture placed at the reference's offset over the window",
        "item_grid": "slot name and stack count drawn over the cell's icon",
        "item_grid/count_art": "digit art drawn from its own coordinates",
        "macro_editor": "book Options window standing beside its list row",
        "map_party_markers": "pins placed at map coordinates",
        "map_screen": "map image and coordinate layer over the screen, and the markers and Wide Scan cursor at map coordinates",
        "map_screen/marker_menu": "page arrows and slot menu standing outside the Markers frame",
        "map_screen/no_map_stamp": "stamp covers the map",
        "map_screen/placed_marker": "markers placed at map coordinates",
        "map_screen/self_marker": "marker placed at map coordinates",
        "map_screen/widescan_dots": "dots placed at map coordinates",
        "map_teleport_markers": "icons placed at map coordinates, and their art",
        "menu_cell_art": "cell art layers and the pointer that overhangs the next cell",
        "party_frame": "invite icon on the frame corner, row pointer outside the row, MP and TP numerals over the MP gauge",
        "party_frame/owned_art": "pointer and invite sign art drawn from its own coordinates",
        "party_frame/pick_columns": "pick mark over the row pointer and job column outside the window",
        "pixel_shape": "shape art drawn from its own coordinates",
        "pool_marker": "mark drawn over its row",
        "status_ribbon": "countdowns drawn over the icon edge without taking row room, and a tooltip that follows the pointer",
        "target_panel": "lock frame, arrows and marker drawn over the panel and its edges",
        "view_house": "the container list covers the Commands box behind it",
        "window_effect": "ghost frame over a window",
    }.items()
}
# Test-only modules whose file name does not say so.
CHROME_TEST_FILES = tuple(
    f"kuluu-render-windows/src/hud/{name}.rs" for name in ("capture_harness", "chrome_audit", "quantity_capture")
)
CHROME_COLORS = r"(?:FRAME_BG|OPAQUE_FRAME_BG|MAP_BACKING|FRAME_EDGE|CELL_BG|CELL_EDGE|CURSOR_BG)\b"
CHROME_CALL_RE = re.compile(r"\b(?:window_frame|framed_box)\s*\(")
CHROME_COLOR_RE = re.compile(r"\btheme::" + CHROME_COLORS)
CHROME_IMPORT_RE = re.compile(r"\btheme::\{([^}]*)\}")
# A window calls these only to put a selection mark on a row it built itself.
HAND_ROW_RE = re.compile(r"(?<!fn )\b(?:row_bar|name_row_bar|focus_cell|spawn_list_pointer_anchor)\s*\(")
ITEM_DESCRIPTION_RE = re.compile(
    r"\b(?:focus_detail|focus_detail_page|focus_detail_with_footer|focus_card|focus_event_card|compose_item_detail)\s*\("
)
SHARED_CARD_RE = re.compile(r"\b(?:detail_card_text|detail_text_style|spawn_item_detail_card_as_child)\s*\(")
# The modules that compose an item description or own the shared card.
ITEM_CARD_OWNERS = tuple(
    f"kuluu-render-windows/src/hud/{name}" for name in ("item_ui", "item_meta", "item_detail", "item_screen")
)
ABSOLUTE_RE = re.compile(r"\bPositionType::Absolute\b")
# A path under an ignored directory. "build/" needs a "-", "_" or "/" in what follows, so
# prose such as "this build/machine" does not count.
IGNORED_PATH_RE = re.compile(r"(?<![\w/.-])(?:artifacts/[\w*{<]|build/[\w.]*[-_/]\w)")
TASK_ID_RE = re.compile(r"\bkuluu-next-\w")
TEST_MOD_RE = re.compile(
    r"#\[cfg\((?:test|all\(test\b[^\]]*)\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{"
)


def mask(text, comments=None):
    """Blank comments, strings and char literals, keeping offsets and newlines.

    Appends the (start, end) offsets of each comment to `comments` when a list is given.
    """
    out = list(text)
    n = len(text)
    i = 0

    def blank(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            if comments is not None:
                comments.append((i, j))
            blank(i, j)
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
            if comments is not None:
                comments.append((i, j))
            blank(i, j)
            i = j
        elif c in "rb" and re.match(r"b?r#*\"", text[i:i + 12]) and not (i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            m = re.match(r"b?r(#*)\"", text[i:i + 12])
            end = text.find('"' + m.group(1), i + m.end())
            j = n if end < 0 else end + 1 + len(m.group(1))
            blank(i, j)
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            blank(i, j + 1)
            i = j + 1
        elif c == "'":
            # A char literal closes within a few characters; a lifetime does not.
            if text[i + 1:i + 2] == "\\":
                j = text.find("'", i + 3)
                j = i + 1 if j < 0 else j + 1
                blank(i, j)
                i = j
            elif text[i + 2:i + 3] == "'":
                blank(i, i + 3)
                i += 3
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def long_functions(masked):
    """Return (start_line, length) for every function body over the limit."""
    found = []
    for m in FN_RE.finditer(masked):
        i, paren = m.end(), 0
        while i < len(masked):
            c = masked[i]
            if c in "([":
                paren += 1
            elif c in ")]":
                paren -= 1
            elif paren <= 0 and c in "{;":
                break
            i += 1
        if i >= len(masked) or masked[i] == ";":
            continue
        depth, j = 0, i
        while j < len(masked):
            if masked[j] == "{":
                depth += 1
            elif masked[j] == "}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        start = masked.count("\n", 0, m.start()) + 1
        length = masked.count("\n", m.start(), j) + 1
        if length > FN_LINE_LIMIT:
            found.append((start, length))
    return found


def metric_long_fn(path, crate, text, masked):
    return len(long_functions(masked))


def metric_long_file(path, crate, text, masked):
    return 1 if text.count("\n") + (not text.endswith("\n")) > FILE_LINE_LIMIT else 0


def metric_lint_allows(path, crate, text, masked):
    if crate not in LINT_CRATES:
        return 0
    return sum(
        len(re.findall(r"clippy::(?:%s)\b" % "|".join(LINTS), m.group(1)))
        for m in ALLOW_RE.finditer(masked)
    )


def metric_val_px(path, crate, text, masked):
    return sum(1 for line in masked.splitlines() if "Val::Px" in line)


def metric_color(path, crate, text, masked):
    return len(COLOR_RE.findall(masked))


def metric_registration(path, crate, text, masked):
    return len(REGISTRATION_RE.findall(masked)) if path in REGISTRATION_FILES else 0


def comment_lines_matching(text, pattern):
    """Count the comment lines that match; strings and code are not read."""
    if not pattern.search(text):
        return 0
    spans = []
    mask(text, spans)
    return sum(1 for a, b in spans for line in text[a:b].split("\n") if pattern.search(line))


def metric_ignored_path_citations(path, crate, text, masked):
    return comment_lines_matching(text, IGNORED_PATH_RE)


def metric_task_id_comments(path, crate, text, masked):
    return comment_lines_matching(text, TASK_ID_RE)


def without_test_modules(masked):
    """Cut the body of every inline test module."""
    while m := TEST_MOD_RE.search(masked):
        depth, j = 1, m.end()
        while j < len(masked) and depth:
            depth += {"{": 1, "}": -1}.get(masked[j], 0)
            j += 1
        masked = masked[: m.start()] + masked[j:]
    return masked


def is_module(path, prefix):
    return path == prefix + ".rs" or path.startswith(prefix + "/")


def is_test_file(path):
    name = path.rsplit("/", 1)[-1]
    return path in CHROME_TEST_FILES or name == "tests.rs" or name.endswith("_tests.rs") or "/tests/" in path


def metric_hud_absolute(path, crate, text, masked):
    if "/src/hud/" not in path or is_test_file(path):
        return 0
    return len(ABSOLUTE_RE.findall(without_test_modules(masked)))


def window_code(path, masked, owners):
    """The non-test code of a game window that owns none of the counted parts."""
    if (
        not path.startswith(CHROME_ROOTS)
        or any(is_module(path, p) for p in owners + CHROME_EXEMPT)
        or is_test_file(path)
    ):
        return ""
    return without_test_modules(masked)


def metric_hand_rows(path, crate, text, masked):
    return len(HAND_ROW_RE.findall(window_code(path, masked, CHROME_OWNERS)))


def metric_item_cards(path, crate, text, masked):
    code = window_code(path, masked, ITEM_CARD_OWNERS)
    return int(bool(ITEM_DESCRIPTION_RE.search(code)) and not SHARED_CARD_RE.search(code))


def metric_window_chrome(path, crate, text, masked):
    code = window_code(path, masked, CHROME_OWNERS)
    imported = sum(len(re.findall(r"\b" + CHROME_COLORS, m.group(1))) for m in CHROME_IMPORT_RE.finditer(code))
    return len(CHROME_CALL_RE.findall(code)) + len(CHROME_COLOR_RE.findall(code)) + imported


# A literal that opens a line with a tag such as "[trade] ". The chat filter already
# drops the menu and mog tags.
BRACKET_LINE_RE = re.compile(r'"\[(?!(?:menu|mog)\])[a-z][a-z _-]*\] (?!\[)')
# Sinks that keep a line out of the baseline chat log.
DIAGNOSTIC_SINK_RE = re.compile(r"push_debug_chat_line|client_diagnostic|AgentEvent::Error\b|tracing::|eprintln!")


# A literal that reports a client failure: an interpolated error or a dropped or
# failed request. A slash command's reply ("/name: ...") answers the player.
FAILURE_LINE_RE = re.compile(
    r'"(?![/\[])(?:[^"\\\n]|\\.)*?(?:\{(?:e|err|error)(?::[^}"]*)?\}|\bdropped\b|\bnot sent\b|\brequest failed\b)'
)
CHAT_SINK_RE = re.compile(r"push_system_chat_line|system_chat_line|ChatChannel::System\b")


def outside_tests(text, masked, matches):
    skipped = []
    mask(text, skipped)
    for m in TEST_MOD_RE.finditer(masked):
        depth, j = 1, m.end()
        while j < len(masked) and depth:
            depth += {"{": 1, "}": -1}.get(masked[j], 0)
            j += 1
        skipped.append((m.start(), j))
    return [m for m in matches if not any(a <= m.start() < b for a, b in skipped)]


def metric_bracket_lines(path, crate, text, masked):
    if crate not in LINT_CRATES or is_test_file(path) or not BRACKET_LINE_RE.search(text):
        return 0
    return sum(
        1
        for m in outside_tests(text, masked, BRACKET_LINE_RE.finditer(text))
        if not DIAGNOSTIC_SINK_RE.search(masked, masked.rfind(";", 0, m.start()) + 1, m.start())
    )


def metric_failure_lines(path, crate, text, masked):
    if crate not in LINT_CRATES or is_test_file(path) or not FAILURE_LINE_RE.search(text):
        return 0
    return sum(
        1
        for m in outside_tests(text, masked, FAILURE_LINE_RE.finditer(text))
        if CHAT_SINK_RE.search(masked, masked.rfind(";", 0, m.start()) + 1, m.start())
    )


# name -> (description, per-file counting function)
METRICS = {
    "functions_over_300_lines": ("Functions longer than 300 lines", metric_long_fn),
    "files_over_3000_lines": ("Files longer than 3,000 lines", metric_long_file),
    "clippy_complexity_allows": (
        "allow/expect of too_many_arguments, too_many_lines, type_complexity in kuluu, kuluu-render, kuluu-session",
        metric_lint_allows,
    ),
    "val_px_lines": ("Lines that use Val::Px", metric_val_px),
    "inline_color_srgb": ("Color::srgb and Color::srgba calls", metric_color),
    "registration_calls": ("Bevy registration calls in the four central registration files", metric_registration),
    "hud_absolute_nodes": ("PositionType::Absolute in HUD modules, test code excluded", metric_hud_absolute),
    "window_chrome_outside_shared": (
        "window_frame/framed_box calls and theme chrome colour uses outside the shared chrome and row components",
        metric_window_chrome,
    ),
    "hand_built_rows_outside_shared": (
        "Calls that mark a row's selection (row_bar, focus_cell, pointer anchor) outside the shared row components",
        metric_hand_rows,
    ),
    "item_cards_outside_shared": (
        "Window files that describe an item without the shared item card lettering",
        metric_item_cards,
    ),
    "comment_ignored_path_citations": (
        "Comment lines that cite a path under artifacts/ or build/, which Git ignores",
        metric_ignored_path_citations,
    ),
    "comment_task_id_lines": ("Comment lines that name a kuluu-next- task", metric_task_id_comments),
    "bracketed_client_lines": (
        "Tagged client line literals that no diagnostic sink (push_debug_chat_line, "
        "ChatLine::client_diagnostic) takes, so they can reach the baseline chat log",
        metric_bracket_lines,
    ),
    "client_failure_lines": (
        "Failure line literals (an interpolated error, a dropped or unsent request) passed to the "
        "baseline chat log; send them to push_debug_chat_line or ChatLine::client_diagnostic",
        metric_failure_lines,
    ),
}
PER_FILE_METRICS = (
    "hud_absolute_nodes",
    "window_chrome_outside_shared",
    "hand_built_rows_outside_shared",
    "item_cards_outside_shared",
    "comment_ignored_path_citations",
    "comment_task_id_lines",
    "bracketed_client_lines",
    "client_failure_lines",
)


def kept_ignored_paths(root):
    """Match a whole path that Git tracks below an ignored folder, or None when it tracks none.

    A checkout has such a file, so a comment can cite it.
    """
    out = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--", "artifacts", "build"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    paths = sorted(filter(None, out.split("\0")))
    if not paths:
        return None
    return re.compile(r"(?<![\w/.-])(?:%s)(?!\.?[\w/-])" % "|".join(map(re.escape, paths)))


def tracked_sources(root):
    out = subprocess.run(
        [
            "git",
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.rs",
        ],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    for path in sorted(set(filter(None, out.split("\0")))):
        top = path.split("/", 1)[0]
        if path.startswith(EXCLUDED) or top.startswith(EXCLUDED_PREFIX):
            continue
        if "/" not in path or not (root / top / "Cargo.toml").is_file():
            continue
        if (root / path).is_file():
            yield path, top


def measure(root, problems=None):
    """Count every metric. Layer map errors are added to `problems` when a list is given."""
    result = {name: {"description": d, "crates": {}, "files": {}} for name, (d, _) in METRICS.items()}
    layers = render_layers.Layers.for_root(root)
    kept = kept_ignored_paths(root)
    for path, crate in tracked_sources(root):
        text = (root / path).read_text(encoding="utf-8", errors="replace")
        masked = mask(text)
        if layers:
            layers.feed(path, masked)
        if kept:
            text = kept.sub(lambda m: " " * len(m.group()), text)
        for name, (_, fn) in METRICS.items():
            count = fn(path, crate, text, masked)
            if count:
                entry = result[name]
                entry["files"][path] = count
                entry["crates"][crate] = entry["crates"].get(crate, 0) + count
    if layers:
        if problems is not None:
            problems.extend(layers.problems())
        for name, (description, files) in layers.metrics().items():
            crates = {}
            for path, count in files.items():
                crate = path.split("/", 1)[0]
                crates[crate] = crates.get(crate, 0) + count
            result[name] = {"description": description, "crates": crates, "files": files}
    for entry in result.values():
        entry["crates"] = dict(sorted(entry["crates"].items()))
        entry["files"] = dict(sorted(entry["files"].items()))
    absolute = result["hud_absolute_nodes"]
    absolute["permanent"] = {p: r for p, r in sorted(ABSOLUTE_NODE_REASONS.items()) if p in absolute["files"]}
    return result


def compare(baseline, current):
    """Return (rises, falls) as lists of messages."""
    rises, falls = [], []
    for name, now in current.items():
        old = baseline.get("metrics", {}).get(name)
        if old is None:
            rises.append(f"{name}: no baseline entry; run with --update to record it")
            continue
        if name in PER_FILE_METRICS:
            for path in sorted(set(old["files"]) | set(now["files"])):
                before, after = old["files"].get(path, 0), now["files"].get(path, 0)
                if after > before:
                    rises.append(f"{name} {path}: {before} -> {after}")
                elif after < before:
                    falls.append(f"{name} {path}: {before} -> {after}")
            continue
        for crate in sorted(set(old["crates"]) | set(now["crates"])):
            before, after = old["crates"].get(crate, 0), now["crates"].get(crate, 0)
            if after > before:
                grew = [
                    f"    {p}: {old['files'].get(p, 0)} -> {c}"
                    for p, c in now["files"].items()
                    if c > old["files"].get(p, 0) and (p.split("/", 1)[0] == crate)
                ]
                rises.append(f"{name} [{crate}]: {before} -> {after}\n" + "\n".join(grew))
            elif after < before:
                falls.append(f"{name} [{crate}]: {before} -> {after}")
    return rises, falls


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--baseline", type=Path, default=BASELINE)
    parser.add_argument("--update", action="store_true", help="rewrite the baseline from the current tree")
    args = parser.parse_args(argv)
    root = args.root.resolve()
    problems = []
    current = measure(root, problems)
    if problems:
        for problem in problems:
            print(f"error: {problem}", file=sys.stderr)
        return 1
    if args.update:
        args.baseline.write_text(json.dumps({"version": 1, "metrics": current}, indent=1) + "\n")
        print(f"Wrote {args.baseline}")
        return 0
    baseline = json.loads(args.baseline.read_text())
    rises, falls = compare(baseline, current)
    for message in falls:
        print(f"note: {message}")
    if falls:
        print("note: counts fell. Run scripts/check-source-shape.py --update and commit the baseline with this change.")
    if rises:
        print("Source shape debt grew:", file=sys.stderr)
        for message in rises:
            print(f"  {message}", file=sys.stderr)
        return 1
    print("Source shape check passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
