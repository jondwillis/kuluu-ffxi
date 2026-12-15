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

    def test_members_come_from_the_workspace_manifest(self):
        self.assertIn("kuluu-render", changed_crates.members())
        self.assertTrue(changed_crates.WIDE <= set(changed_crates.members()))


if __name__ == "__main__":
    unittest.main()
