#!/usr/bin/env python3
"""Verify which Cargo arguments changed_crates.py prints for a set of changed files."""

import unittest

import changed_crates

CRATES = {"ffxi-event", "ffxi-proto", "kuluu", "kuluu-render", "kuluu-snapshot"}


class ChangedCrates(unittest.TestCase):
    def test_only_changed_crates_are_named_in_order(self):
        files = ["kuluu-render/src/a.rs", "ffxi-event/tests/b.rs", "kuluu-render/src/c.rs", "docs/x.md"]
        self.assertEqual(changed_crates.arguments(files, CRATES), ["-p", "ffxi-event", "-p", "kuluu-render", "--lib"])

    def test_no_crate_change_gives_nothing(self):
        self.assertEqual(changed_crates.arguments(["docs/x.md", "scripts/goal", "kuluu"], CRATES), [])

    def test_wide_crates_and_workspace_files_give_the_workspace_unit_tests(self):
        for files in (["kuluu/src/a.rs", "kuluu-snapshot/src/lib.rs"], ["ffxi-proto/src/x.rs"],
                      ["Cargo.lock"], ["vendor/bevy_ui/src/lib.rs"], ["Cargo.toml", "kuluu/src/a.rs"]):
            self.assertEqual(changed_crates.arguments(files, CRATES), ["--workspace", "--lib"], files)

    def test_a_layer_crate_adds_the_render_crates_that_use_it(self):
        crates = CRATES | {"kuluu-render-core", "kuluu-render-gfx", "kuluu-render-ui", "kuluu-render-windows"}
        uses = {"kuluu-render-gfx": {"kuluu-render", "kuluu-render-core"}, "kuluu-render-ui": {"kuluu-render"}}
        self.assertEqual(changed_crates.arguments(["kuluu-render-gfx/src/a.rs"], crates, uses),
                         ["-p", "kuluu-render", "-p", "kuluu-render-core", "-p", "kuluu-render-gfx", "--lib"])
        self.assertEqual(changed_crates.arguments(["kuluu-render-windows/src/a.rs"], crates, uses),
                         ["-p", "kuluu-render-windows", "--lib"])

    def test_dependents_come_from_the_layer_map(self):
        found = changed_crates.render_dependents()
        self.assertEqual(found["kuluu-render-windows"], {"kuluu-render"})
        self.assertIn("kuluu-render-windows", found["kuluu-render-ui"])
        self.assertNotIn("kuluu-render-windows", found["kuluu-render-world"] | found["kuluu-render-effects"])
        self.assertEqual(found["kuluu-render-world"], {"kuluu-render"})
        self.assertIn("kuluu-render-world", found["kuluu-render-core"])

    def test_members_come_from_the_workspace_manifest(self):
        self.assertIn("kuluu-render", changed_crates.members())
        self.assertTrue(changed_crates.WIDE <= set(changed_crates.members()))


if __name__ == "__main__":
    unittest.main()
