"""The layer check counts wrong-way module references and rejects an incomplete map."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import render_layers

CONFIG = {
    "version": 1,
    "source": "kuluu-render/src",
    "layers": {
        "core": {"package": "kuluu-render-core", "may_use": []},
        "ui": {"package": "kuluu-render-ui", "may_use": ["core"]},
        "world": {"package": "kuluu-render-world", "may_use": ["core", "ui"]},
    },
    "modules": {"components": "core", "kit": "ui", "camera": "world"},
}


def layers(files, config=CONFIG):
    found = render_layers.Layers("/nonexistent", json.loads(json.dumps(config)))
    for path, text in files.items():
        found.feed("kuluu-render/src/" + path, text)
    return found


def counted(found, kind="forbidden"):
    return [(s[1].rsplit("/", 1)[-1], s[3], s[4], s[5]) for s in found.sites() if s[0] == kind]


class Forbidden(unittest.TestCase):
    def test_an_upward_reference_counts_and_a_downward_one_does_not(self):
        found = layers({
            "components.rs": "use crate::camera::Rig;\n",
            "kit.rs": "use crate::components::Tag;\n",
            "camera.rs": "use crate::kit::Atlas;\nuse crate::components::Tag;\n",
        })
        self.assertEqual(counted(found), [("components.rs", "components", "camera", "crate::camera::Rig")])

    def test_a_use_group_counts_each_leaf(self):
        found = layers({
            "components.rs": "use crate::{camera::{Rig, Yaw as Y}, kit::*, components::Tag};\n",
            "kit.rs": "",
            "camera.rs": "",
        })
        self.assertEqual(
            [site[3] for site in counted(found)],
            ["crate::camera::Rig", "crate::camera::Yaw", "crate::kit::*"],
        )

    def test_a_name_the_crate_root_re_exports_counts_as_its_source_module(self):
        found = layers({
            "lib.rs": "pub use camera::{Rig, Yaw as Turn};\npub use camera::lens as optics;\npub use optics::Zoom;\n",
            "components.rs": "use crate::{Rig, Turn};\nfn f() { crate::optics::wide(); crate::Zoom; }\n",
            "camera.rs": "use crate::Rig;\n",
            "kit.rs": "",
        })
        self.assertEqual([c[2:] for c in counted(found)], [
            ("camera", "crate::Rig"), ("camera", "crate::Turn"),
            ("camera", "crate::optics::wide"), ("camera", "crate::Zoom"),
        ])

    def test_a_name_the_crate_root_defines_is_forbidden_below_it(self):
        found = layers({
            "lib.rs": "pub enum Stage { A }\nmod tests {\n    struct Hidden;\n    fn f() { crate::Stage::A; }\n}\n",
            "camera.rs": "fn f() { crate::Stage::A; crate::Hidden; }\n",
            "components.rs": "",
            "kit.rs": "",
        })
        self.assertEqual(counted(found), [("camera.rs", "camera", None, "crate::Stage::A")])

    def test_a_module_in_layer_top_may_use_every_layer_and_serves_none(self):
        config = dict(CONFIG, modules=dict(CONFIG["modules"], composition_tests="top"))
        found = layers({
            "composition_tests.rs": "use crate::camera::Rig;\nuse crate::kit::Atlas;\n",
            "camera.rs": "use crate::composition_tests::app;\n",
            "components.rs": "",
            "kit.rs": "",
        }, config)
        self.assertEqual(found.problems(), [])
        self.assertEqual(counted(found), [("camera.rs", "camera", "composition_tests", "crate::composition_tests::app")])

    def test_a_path_in_an_expression_counts(self):
        found = layers({"kit.rs": "fn f() { let _ = crate::camera::yaw(); }\n", "camera.rs": "", "components.rs": ""})
        self.assertEqual(len(counted(found)), 1)

    def test_super_reaches_the_crate_root_only_at_the_right_depth(self):
        found = layers({
            "kit/mod.rs": "use super::camera::Rig;\n",
            "kit/list.rs": "use super::camera::Rig;\nuse super::super::camera::Yaw;\n",
            "camera.rs": "",
            "components.rs": "",
        })
        self.assertEqual(
            [(site[0], site[3]) for site in counted(found)],
            [("list.rs", "crate::camera::Yaw"), ("mod.rs", "crate::camera::Rig")],
        )

    def test_the_crate_root_and_bin_targets_may_use_every_layer(self):
        found = layers({
            "lib.rs": "pub use crate::camera::Rig;\n",
            "bin/tool.rs": "use crate::camera::Rig;\n",
            "camera.rs": "",
            "kit.rs": "",
            "components.rs": "",
        })
        self.assertEqual(counted(found), [])

    def test_after_the_split_a_layer_crate_path_counts_like_a_crate_path(self):
        config = dict(CONFIG, sources=["kuluu-render/src", "kuluu-render-core/src", "kuluu-render-world/src"])
        found = render_layers.Layers("/nonexistent", json.loads(json.dumps(config)))
        found.feed("kuluu-render-core/src/components.rs", "use kuluu_render_world::camera::Rig;\n")
        found.feed("kuluu-render-world/src/camera.rs", "use kuluu_render_core::components::Tag;\nuse crate::kit::A;\n")
        found.feed("kuluu-render/src/lib.rs", "pub use kuluu_render_world::camera;\n")
        self.assertEqual(
            counted(found), [("components.rs", "components", "camera", "crate::camera::Rig")]
        )

    def test_metrics_count_forbidden_references_per_file(self):
        found = layers({"kit.rs": "use crate::camera::{Rig, Yaw};\n", "camera.rs": "", "components.rs": ""})
        _, files = found.metrics()["render_layer_forbidden_refs"]
        self.assertEqual(files, {"kuluu-render/src/kit.rs": 2})


class Estimates(unittest.TestCase):
    def test_a_crate_private_name_used_from_another_layer_is_restricted(self):
        found = layers({
            "components.rs": "pub(crate) struct Tag;\npub struct Open;\n",
            "kit.rs": "use crate::components::{Tag, Open};\n",
            "camera.rs": "",
        })
        self.assertEqual([site[3] for site in counted(found, "restricted")], ["crate::components::Tag"])

    def test_pub_super_is_restricted_only_from_the_top_file_of_a_module(self):
        found = layers({
            "components/mod.rs": "pub(super) fn top() {}\n",
            "components/inner.rs": "pub(super) fn nested() {}\n",
            "kit.rs": "use crate::components::{top, inner::nested};\n",
            "camera.rs": "",
        })
        self.assertEqual([site[3] for site in counted(found, "restricted")], ["crate::components::top"])

    def test_a_test_only_item_used_from_another_layer_is_counted(self):
        found = layers({
            "components.rs": "#[cfg(test)]\npub(crate) fn fixture() {}\npub fn real() {}\n",
            "kit.rs": "use crate::components::{fixture, real, tests::helper};\n",
            "camera.rs": "",
        })
        self.assertEqual(
            [site[3] for site in counted(found, "test_only")],
            ["crate::components::fixture", "crate::components::tests::helper"],
        )


class Map(unittest.TestCase):
    def test_a_module_with_no_layer_is_an_error(self):
        found = layers({"kit.rs": "", "camera.rs": "", "components.rs": "", "fresh.rs": ""})
        self.assertEqual(found.problems(), ["module fresh has no layer in scripts/render-layers.json"])

    def test_a_stale_entry_and_an_unknown_layer_are_errors(self):
        config = json.loads(json.dumps(CONFIG))
        config["modules"]["camera"] = "sky"
        found = layers({"kit.rs": "", "camera.rs": ""}, config)
        self.assertEqual(
            found.problems(),
            [
                "scripts/render-layers.json names module components, which has no source file",
                "module camera names unknown layer sky",
            ],
        )


class CommandLine(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "scripts").mkdir()
        (self.root / "scripts/render-layers.json").write_text(json.dumps(CONFIG))
        source = self.root / "kuluu-render/src"
        source.mkdir(parents=True)
        (source / "components.rs").write_text("// use crate::camera::Rig;\npub struct Tag;\n")
        (source / "kit.rs").write_text("use crate::components::Tag;\n")
        (source / "camera.rs").write_text("use crate::kit::Atlas;\n")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True, capture_output=True)

    def test_zero_passes_on_a_clean_tree_and_ignores_comments(self):
        self.assertEqual(render_layers.main(["--root", str(self.root), "--zero"]), 0)

    def test_zero_fails_on_a_forbidden_reference(self):
        (self.root / "kuluu-render/src/kit.rs").write_text("use crate::camera::Rig;\n")
        self.assertEqual(render_layers.main(["--root", str(self.root), "--zero"]), 1)

    def test_an_unmapped_module_exits_2(self):
        (self.root / "kuluu-render/src/fresh.rs").write_text("")
        self.assertEqual(render_layers.main(["--root", str(self.root)]), 2)


class Manifests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def write(self, package, table):
        (self.root / package).mkdir(exist_ok=True)
        (self.root / package / "Cargo.toml").write_text(f"[package]\nname = \"{package}\"\n{table}\n")

    def problems(self):
        return render_layers.Layers(self.root, json.loads(json.dumps(CONFIG))).manifest_problems()

    def test_an_allowed_edge_and_a_missing_manifest_pass(self):
        self.write("kuluu-render-world", '[dependencies]\nkuluu-render-ui = { path = "../kuluu-render-ui" }\n')
        self.assertEqual(self.problems(), [])

    def test_a_forbidden_edge_is_named_in_every_dependency_table(self):
        self.write("kuluu-render-ui", '[dev-dependencies]\nkuluu-render-world = { path = "../kuluu-render-world" }\n')
        self.write("kuluu-render-core", '[dependencies]\nkuluu-render-ui = { path = "../kuluu-render-ui" }\n')
        found = self.problems()
        self.assertEqual(len(found), 2)
        self.assertTrue(any("kuluu-render-ui/Cargo.toml [dev-dependencies]" in p for p in found))
        self.assertTrue(any("kuluu-render-core/Cargo.toml [dependencies]" in p for p in found))


class Closure(Manifests):
    def layers(self, forbids=("ffxi-event",)):
        config = json.loads(json.dumps(CONFIG))
        config["forbidden_closure"] = [{"package": "kuluu-render-windows", "forbids": list(forbids), "reason": "test"}]
        return render_layers.Layers(self.root, config)

    def test_a_transitive_normal_dependency_is_found(self):
        self.write("kuluu-render-windows", '[dependencies]\nmid = { path = "../mid" }\n')
        self.write("mid", '[target.\'cfg(unix)\'.dependencies]\nffxi-event = { path = "../ffxi-event" }\n')
        self.write("ffxi-event", "")
        found = self.layers().closure_problems()
        self.assertEqual(len(found), 1)
        self.assertIn("ffxi-event", found[0])

    def test_a_dev_dependency_and_a_clean_closure_pass(self):
        self.write("kuluu-render-windows", '[dependencies]\nmid = { path = "../mid" }\n[dev-dependencies]\nffxi-event = { path = "../ffxi-event" }\n')
        self.write("mid", '[dependencies]\nffxi-vocab = { path = "../ffxi-vocab" }\n')
        self.write("ffxi-vocab", "")
        self.assertEqual(self.layers().closure_problems(), [])


if __name__ == "__main__":
    unittest.main()
