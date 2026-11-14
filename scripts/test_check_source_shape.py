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


if __name__ == "__main__":
    unittest.main()
