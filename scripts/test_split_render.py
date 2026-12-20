"""The render split rewrites paths, crate roots, and manifests by rule; no test runs Cargo or git."""

import unittest

import split_render

OWNERS = {"components": "core", "ui_font": "ui", "camera": "world", "hud": "windows", "plugins": "top"}


def rewrite(text, here="world"):
    return split_render.rewrite_crate_paths(text, here, OWNERS)


class CratePathTests(unittest.TestCase):
    def test_a_path_into_another_layer_names_that_layer_crate(self):
        self.assertEqual(rewrite("use crate::components::Actor;"), "use kuluu_render_core::components::Actor;")

    def test_a_path_in_the_same_layer_or_the_top_crate_stays(self):
        text = "use crate::camera::Rig;\nuse crate::plugins::Group;\nuse crate::unknown::X;"
        self.assertEqual(rewrite(text), text)

    def test_a_path_after_a_for_loop_in_is_still_rewritten(self):
        text = "for run in crate::ui_font::runs(&text) {}"
        self.assertEqual(rewrite(text), "for run in kuluu_render_ui::ui_font::runs(&text) {}")

    def test_a_restricted_visibility_path_stays(self):
        text = "pub(in crate::components) fn reset() {}"
        self.assertEqual(rewrite(text, here="core"), text)
        self.assertEqual(rewrite(text), text)

    def test_a_string_never_changes(self):
        text = 'let path = "crate::components::Actor";'
        self.assertEqual(rewrite(text), text)

    def test_a_comment_path_changes(self):
        self.assertEqual(rewrite("// See crate::hud::Panel."), "// See kuluu_render_windows::hud::Panel.")

    def test_a_group_with_one_other_layer_names_that_crate(self):
        text = "use crate::{components::Actor, components::Pose};"
        self.assertEqual(rewrite(text), "use kuluu_render_core::{components::Actor, components::Pose};")

    def test_a_group_across_layers_becomes_one_group_per_crate(self):
        text = "use crate::{\n    camera::Rig,\n    components::{Actor, Pose},\n    ui_font::Font,\n};"
        self.assertEqual(
            rewrite(text),
            "use {crate::{camera::Rig}, kuluu_render_core::{components::{Actor, Pose}},"
            " kuluu_render_ui::{ui_font::Font}};",
        )

    def test_a_group_in_a_comment_stays(self):
        text = "// use crate::{camera::Rig, components::Actor};"
        self.assertEqual(rewrite(text), text)


class IncludeTests(unittest.TestCase):
    def test_a_target_that_stays_gets_a_path_from_the_new_place(self):
        text = 'include_bytes!("../assets/fonts/a.ttf")'
        out = split_render.rewrite_includes(
            text, "kuluu-render/src/ui_font.rs", "kuluu-render-ui/src/ui_font.rs", {}
        )
        self.assertEqual(out, 'include_bytes!("../../kuluu-render/assets/fonts/a.ttf")')

    def test_a_target_that_moves_with_the_file_keeps_its_path(self):
        moved = {"kuluu-render/src/testdata/wall.json": "kuluu-render-actors/src/testdata/wall.json"}
        text = 'include_str!("testdata/wall.json")'
        out = split_render.rewrite_includes(
            text, "kuluu-render/src/wall.rs", "kuluu-render-actors/src/wall.rs", moved
        )
        self.assertEqual(out, text)


class ShaderNameTests(unittest.TestCase):
    def test_embedded_paths_and_imports_name_the_shader_owner(self):
        text = 'load("embedded://kuluu_render/sky.wesl");\nimport kuluu_render::sky;'
        out = split_render.rewrite_shader_names(text, lambda name: "gfx")
        self.assertEqual(out, 'load("embedded://kuluu_render_gfx/sky.wesl");\nimport kuluu_render_gfx::sky;')


LIB = """//! Crate docs.
#![forbid(unsafe_code)]

/// The camera.
#[cfg(feature = "debug-menu")]
pub mod camera;
mod components;
pub mod plugins;
pub mod ui_font;
"""


class CrateRootTests(unittest.TestCase):
    def test_the_top_root_reexports_each_public_moved_module(self):
        out = split_render.top_lib(LIB, OWNERS)
        self.assertIn('#[cfg(feature = "debug-menu")]\npub use kuluu_render_world::camera;', out)
        self.assertIn("pub use kuluu_render_ui::ui_font;", out)
        self.assertIn("pub mod plugins;", out)
        self.assertNotIn("components", out)
        self.assertNotIn("/// The camera.", out)

    def test_a_module_file_cfg_moves_onto_its_reexport(self):
        cfgs = {"ui_font": split_render.inner_cfgs('//! Fonts.\n#![cfg(not(target_arch = "wasm32"))]\nuse x;\n')}
        out = split_render.top_lib(LIB, OWNERS, cfgs)
        self.assertIn('#[cfg(not(target_arch = "wasm32"))]\npub use kuluu_render_ui::ui_font;', out)

    def test_inner_cfgs_stop_at_the_first_item(self):
        text = "//! Docs.\n#![allow(dead_code)]\n#![cfg(test)]\nuse a;\n#![cfg(never)]\n"
        self.assertEqual(split_render.inner_cfgs(text), ["#[cfg(test)]"])

    def test_a_layer_root_holds_its_own_modules_and_short_doc_lines(self):
        out = split_render.layer_lib(LIB, OWNERS, "core")
        self.assertIn("mod components;", out)
        self.assertNotIn("ui_font", out)
        self.assertIn(split_render.CRATE_ATTRIBUTES, out)
        self.assertTrue(all(len(line) <= 100 for line in out.splitlines()))


MANIFEST = """[package]
name = "kuluu-render"
version.workspace = true
edition = "2021"

[features]
default = []
# Wraps the scene in DLSS.
dlss = ["dep:dlss_wgpu", "bevy/dlss", "other"]
other = []
test-support = []

[dependencies]
bevy = "0.20"
# The DLSS bindings.
dlss_wgpu = { version = "1", optional = true }
serde = "1"

[dev-dependencies]
tempfile = "3"
"""


class ManifestTests(unittest.TestCase):
    def entries(self):
        sections = split_render.manifest_sections(MANIFEST)
        features = dict(split_render.sections_by_header(sections))["[features]"]
        return sections, split_render.feature_entries(features)

    def test_a_feature_keeps_only_the_items_that_the_crate_can_name(self):
        _, entries = self.entries()
        lines = split_render.features_for(entries, {"dlss"}, {"bevy"}, {"dlss": ["kuluu-render-core/dlss"]})
        self.assertEqual(
            lines,
            ["[features]", "default = []", "# Wraps the scene in DLSS.",
             'dlss = ["bevy/dlss", "kuluu-render-core/dlss"]'],
        )

    def test_the_test_support_feature_gets_its_own_comment(self):
        _, entries = self.entries()
        lines = split_render.features_for(entries, {"test-support"}, set(), {})
        self.assertIn("# Exports the test fixtures that the tests of other crates use.", lines)

    def test_a_layer_manifest_names_its_package_deps_and_fixtures(self):
        sections, entries = self.entries()
        package = dict(sections)["[package]"]
        out = split_render.layer_manifest(
            package, entries, sections, "gfx", {"test-support"}, {"bevy"},
            ["kuluu-render-core"], {}, {"tempfile"},
        )
        self.assertIn('[package]\nname = "kuluu-render-gfx"\nversion.workspace = true\nedition = "2021"\n', out)
        self.assertIn('bevy = "0.20"\nkuluu-render-core = { path = "../kuluu-render-core" }\n', out)
        self.assertNotIn("serde", out)
        self.assertNotIn("The DLSS bindings", out)
        self.assertIn(
            '[dev-dependencies]\ntempfile = "3"\n'
            'kuluu-render-core = { path = "../kuluu-render-core", features = ["test-support"] }\n',
            out,
        )

    def test_the_top_manifest_forwards_features_and_adds_each_layer(self):
        out = split_render.top_manifest(
            MANIFEST, ["kuluu-render-core"], {"dlss": ["kuluu-render-core/dlss"]}
        )
        self.assertIn('dlss = ["dep:dlss_wgpu", "bevy/dlss", "other", "kuluu-render-core/dlss"]', out)
        self.assertIn(
            'serde = "1"\n# The layer crates; this crate composes their plugins.\n'
            'kuluu-render-core = { path = "../kuluu-render-core" }\n',
            out,
        )
        self.assertIn('tempfile = "3"\n# The test fixtures', out)
        self.assertIn("# The DLSS bindings.\ndlss_wgpu", out)


class PathTextTests(unittest.TestCase):
    MAPPING = {
        "kuluu-render/src/camera.rs": "kuluu-render-world/src/camera.rs",
        "kuluu-render/src/hud": "kuluu-render-windows/src/hud",
    }

    def test_a_moved_file_and_a_file_in_a_moved_directory_get_new_paths(self):
        text = "See kuluu-render/src/camera.rs and kuluu-render/src/hud/chat_panel.rs."
        self.assertEqual(
            split_render.rewrite_path_text(text, self.MAPPING),
            "See kuluu-render-world/src/camera.rs and kuluu-render-windows/src/hud/chat_panel.rs.",
        )

    def test_a_path_that_stays_keeps_its_text(self):
        text = "kuluu-render/src/lib.rs and kuluu-render/assets/fonts"
        self.assertEqual(split_render.rewrite_path_text(text, self.MAPPING), text)


if __name__ == "__main__":
    unittest.main()
