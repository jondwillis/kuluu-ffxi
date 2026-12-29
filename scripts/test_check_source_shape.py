"""The source-shape ratchet fails on growth and names the file that grew."""

import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent / "check-source-shape.py"
spec = importlib.util.spec_from_file_location("check_source_shape", SCRIPT)
shape = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shape)


class Ratchet(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.baseline = self.root / "baseline.json"
        (self.root / "kuluu/src").mkdir(parents=True)
        (self.root / "kuluu/Cargo.toml").write_text("[package]\nname = \"kuluu\"\n")
        (self.root / "kuluu/src/ui.rs").write_text("pub fn a() { let _ = Val::Px(1.0); }\n")
        self.git("init", "-q")
        self.git("add", ".")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True)

    def run_check(self, *extra):
        return shape.main(["--root", str(self.root), "--baseline", str(self.baseline), *extra])

    def test_growth_fails_and_names_file(self):
        self.assertEqual(self.run_check("--update"), 0)
        self.assertEqual(self.run_check(), 0)
        ui = self.root / "kuluu/src/ui.rs"
        ui.write_text(ui.read_text() + "pub fn b() { let _ = Val::Px(2.0); }\n")
        self.git("add", ".")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        self.assertEqual(self.run_check(), 1)
        self.assertTrue(any("val_px_lines" in r and "kuluu/src/ui.rs" in r for r in rises))

    def test_function_over_300_lines_names_file(self):
        self.assertEqual(self.run_check("--update"), 0)
        (self.root / "kuluu/src/long.rs").write_text("pub fn long() {\n" + "    let _ = 0;\n" * 299 + "}\n")  # 301 lines
        self.git("add", ".")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        self.assertEqual(self.run_check(), 1)
        self.assertTrue(any("functions_over_300_lines" in r and "kuluu/src/long.rs" in r for r in rises))

    def test_untracked_source_is_counted_before_staging(self):
        self.assertEqual(self.run_check("--update"), 0)
        (self.root / "kuluu/src/new.rs").write_text("pub fn b() { let _ = Val::Px(2.0); }\n")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        self.assertEqual(self.run_check(), 1)
        self.assertTrue(any("val_px_lines" in r and "kuluu/src/new.rs" in r for r in rises))

    def test_tracked_source_is_counted_once(self):
        sources = list(shape.tracked_sources(self.root))
        self.assertEqual(sources.count(("kuluu/src/ui.rs", "kuluu")), 1)
        self.assertEqual(shape.measure(self.root)["val_px_lines"]["files"]["kuluu/src/ui.rs"], 1)

    def test_ignored_and_excluded_sources_are_omitted(self):
        (self.root / ".gitignore").write_text("kuluu/src/ignored.rs\n")
        excluded = (
            "kuluu/src/ignored.rs",
            "vendor/copied.rs",
            "artifacts/generated.rs",
            "build/generated.rs",
            "target-cache/src/generated.rs",
            "reference/fixture/src/generated.rs",
        )
        for path in excluded:
            file = self.root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text("pub fn b() { let _ = Val::Px(2.0); }\n")
        subprocess.run(["git", "check-ignore", "-q", excluded[0]], cwd=self.root, check=True)
        sources = {path for path, _ in shape.tracked_sources(self.root)}
        self.assertTrue(sources.isdisjoint(excluded))

    def test_fall_passes(self):
        self.assertEqual(self.run_check("--update"), 0)
        (self.root / "kuluu/src/ui.rs").write_text("pub fn a() {}\n")
        self.assertEqual(self.run_check(), 0)

    def test_strings_and_comments_are_not_counted(self):
        self.assertEqual(self.run_check("--update"), 0)
        (self.root / "kuluu/src/ui.rs").write_text(
            'pub fn a() { let _ = Val::Px(1.0); }\n// Val::Px(2.0)\nconst S: &str = "Val::Px(3.0)";\n'
        )
        self.assertEqual(self.run_check(), 0)

    def test_new_tagged_line_outside_a_diagnostic_sink_fails(self):
        path = "kuluu/src/ui.rs"
        self.write(path, 'fn a() {}\n')
        self.assertEqual(self.run_check("--update"), 0)
        self.write(path, 'fn a() { push_debug_chat_line(s, "[trade] no".into()); }\n')
        self.assertEqual(self.run_check(), 0)
        self.write(path, 'fn a() { push_system_chat_line(s, "[trade] no".into()); }\n')
        self.assertEqual(self.run_check(), 1)

    def test_new_failure_line_in_the_baseline_log_fails(self):
        path = "kuluu/src/ui.rs"
        self.write(path, 'fn a() {}\n')
        self.assertEqual(self.run_check("--update"), 0)
        self.write(path, 'fn a() { push_debug_chat_line(s, format!("sort dropped: {e}")); }\n')
        self.assertEqual(self.run_check(), 0)
        self.write(path, 'fn a() { push_system_chat_line(s, format!("/copy: failed: {e}")); }\n')
        self.assertEqual(self.run_check(), 0)
        self.write(path, 'fn a() { push_system_chat_line(s, format!("sort failed: {e}")); }\n')
        self.assertEqual(self.run_check(), 1)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def chrome_rises(self):
        self.git("add", ".")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        return [r for r in rises if r.startswith("window_chrome_outside_shared")]

    def test_new_chrome_use_outside_shared_components_fails(self):
        self.write("kuluu-render-windows/Cargo.toml", "[package]\n")
        hud = "kuluu-render-windows/src/hud"
        self.write(f"{hud}/old.rs", "fn a() { framed_box(); }\n")
        self.assertEqual(self.run_check("--update"), 0)
        uses = (
            "fn b() { let _ = window_frame(); }\n",
            "fn b() { framed_box(); }\n",
            "fn b() { let _ = BackgroundColor(theme::FRAME_BG); }\n",
            "fn b() { let _ = BorderColor::all(style::theme::CELL_EDGE); }\n",
            "const FILL: Color = theme::CURSOR_BG;\n",
            "use theme::{CELL_BG};\n",
        )
        for path in (f"{hud}/new.rs", "kuluu/src/view_native/new.rs"):
            for use in uses:
                self.write(path, use)
                self.assertEqual(self.run_check(), 1, use)
                self.assertTrue(any(path in r for r in self.chrome_rises()), use)
                (self.root / path).unlink()

    def test_hand_built_row_and_item_card_outside_shared_components_fail(self):
        self.write("kuluu-render-windows/Cargo.toml", "[package]\n")
        hud = "kuluu-render-windows/src/hud"
        self.assertEqual(self.run_check("--update"), 0)
        cases = (
            ("fn a() { let _ = list_view::row_bar(); }\n", 1),
            ("fn a() { let _ = menu_list::focus_cell(false); }\n", 1),
            ("fn a() { let _ = item_ui::focus_detail(x); }\n", 1),
            ("fn a() { item_ui::focus_detail(x); detail_card_text(y); }\n", 0),
        )
        for use, want in cases:
            self.write(f"{hud}/new.rs", use)
            self.assertEqual(self.run_check(), want, use)
            (self.root / f"{hud}/new.rs").unlink()
        self.write(f"{hud}/list_view.rs", "fn a() { let _ = row_bar(); }\n")
        self.assertEqual(self.run_check(), 0)

    def test_chrome_use_moved_between_files_of_a_crate_fails(self):
        self.assertEqual(self.run_check("--update"), 0)
        self.write("kuluu/src/view_native/a.rs", "fn a() { framed_box(); }\n")
        self.assertEqual(self.run_check("--update"), 0)
        (self.root / "kuluu/src/view_native/a.rs").unlink()
        self.write("kuluu/src/view_native/b.rs", "fn a() { framed_box(); }\n")
        self.assertEqual(self.run_check(), 1)

    def test_shared_owners_exempt_views_and_tests_are_not_counted(self):
        self.write("kuluu-render-windows/Cargo.toml", "[package]\n")
        self.assertEqual(self.run_check("--update"), 0)
        use = "fn a() { let _ = BackgroundColor(theme::FRAME_BG); framed_box(); }\n"
        for path in (
            "kuluu-render-windows/src/hud/chrome.rs",
            "kuluu-render-windows/src/hud/menu_list/slot_pill.rs",
            "kuluu-render-windows/src/hud/list_view.rs",
            "kuluu-render-windows/src/hud/menu_cell_art/owned.rs",
            "kuluu-render-windows/src/hud/mesh_debug.rs",
            "kuluu-render-windows/src/hud/trade/tests.rs",
            "kuluu/src/view_native/launcher_ui/lobby.rs",
            "kuluu/src/ui_outside_view_native.rs",
        ):
            self.write(path, use)
        self.write("kuluu/src/view_native/a.rs", f"#[cfg(test)]\nmod tests {{\n    {use}}}\n")
        self.git("add", ".")
        self.assertEqual(self.chrome_rises(), [])

    def test_new_absolute_hud_node_fails_and_names_file(self):
        self.write("kuluu-render-windows/Cargo.toml", "[package]\n")
        hud = "kuluu-render-windows/src/hud"
        node = "fn a() { let _ = PositionType::Absolute; }\n"
        self.write(f"{hud}/panel.rs", node)
        self.git("add", ".")
        self.assertEqual(self.run_check("--update"), 0)
        self.assertEqual(self.run_check(), 0)
        for path, text in ((f"{hud}/panel.rs", node + node), (f"{hud}/new.rs", node)):
            before = (self.root / path).read_text() if (self.root / path).exists() else None
            self.write(path, text)
            self.git("add", ".")
            rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
            self.assertEqual(self.run_check(), 1, path)
            self.assertTrue(any(r.startswith(f"hud_absolute_nodes {path}:") for r in rises), rises)
            if before is None:
                self.git("rm", "-qf", path)
            else:
                self.write(path, before)

    def test_absolute_nodes_in_tests_and_outside_hud_are_not_counted(self):
        self.write("kuluu-render-windows/Cargo.toml", "[package]\n")
        node = "fn a() { let _ = PositionType::Absolute; }\n"
        self.write("kuluu-render-windows/src/hud/a.rs", f"#[cfg(test)]\nmod tests {{\n    {node}}}\n")
        self.write("kuluu-render-windows/src/hud/a/tests.rs", node)
        self.write("kuluu/src/view_native/a.rs", node)
        self.git("add", ".")
        self.assertEqual(shape.measure(self.root)["hud_absolute_nodes"]["files"], {})

    def test_every_permanent_absolute_entry_still_has_nodes(self):
        root = SCRIPT.parent.parent
        for path, reason in shape.ABSOLUTE_NODE_REASONS.items():
            self.assertTrue(reason, path)
            text = (root / path).read_text()
            self.assertGreater(shape.metric_hud_absolute(path, "", text, shape.mask(text)), 0, path)

    def test_lower_chrome_count_passes(self):
        self.write("kuluu/src/view_native/a.rs", "fn a() { framed_box(); framed_box(); }\n")
        self.git("add", ".")
        self.assertEqual(self.run_check("--update"), 0)
        self.write("kuluu/src/view_native/a.rs", "fn a() { framed_box(); }\n")
        self.assertEqual(self.run_check(), 0)

    def test_new_ignored_path_citation_in_a_test_comment_fails(self):
        self.assertEqual(self.run_check("--update"), 0)
        self.write("kuluu/src/tests.rs", "    /// Measured (artifacts/a/b.png).\n// build/game-installs/x\n")
        self.git("add", ".")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        self.assertEqual(rises, ["comment_ignored_path_citations kuluu/src/tests.rs: 0 -> 2"])

    def test_a_file_that_git_tracks_can_be_cited(self):
        (self.root / ".gitignore").write_text("artifacts/*\n")
        self.write("artifacts/kept/audit.json", "{}\n")
        self.write("artifacts/kept/local.json", "{}\n")
        self.git("add", "-f", "artifacts/kept/audit.json")
        self.write(
            "kuluu/src/ui.rs",
            "// See artifacts/kept/audit.json.\n"
            "// artifacts/kept/audit.json.bak\n"
            "// artifacts/kept/local.json\n"
            "// artifacts/kept/audit.json and artifacts/kept/local.json\n",
        )
        metric = shape.measure(self.root)["comment_ignored_path_citations"]
        self.assertEqual(metric["files"], {"kuluu/src/ui.rs": 3})

    def test_paths_in_strings_and_prose_are_not_citations(self):
        self.write(
            "kuluu/src/ui.rs",
            'const A: &str = "artifacts/a";\n// this build/machine, a serial-build/read path, docs/build/x\n',
        )
        metric = shape.measure(self.root)["comment_ignored_path_citations"]
        self.assertEqual(metric["files"], {})

    def test_new_task_id_comment_line_fails(self):
        self.assertEqual(self.run_check("--update"), 0)
        self.write("kuluu/src/ui.rs", "/* kuluu-next-abc.1\n kuluu-next-abc.2 */\n")
        rises, _ = shape.compare(json.loads(self.baseline.read_text()), shape.measure(self.root))
        self.assertEqual(rises, ["comment_task_id_lines kuluu/src/ui.rs: 0 -> 2"])


if __name__ == "__main__":
    unittest.main()
