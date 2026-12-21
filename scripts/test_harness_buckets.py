#!/usr/bin/env python3
"""Verify bucket resolution, provider profiles, goal rendering, and the hook mapping."""

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness_buckets  # noqa: E402


def load_hook():
    path = ROOT / ".agents/hooks/subagent_bucket.py"
    spec = importlib.util.spec_from_file_location("subagent_bucket", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Profiles(unittest.TestCase):
    def test_nexus_pins_every_claude_alias_and_the_main_model(self):
        rendered = harness_buckets.render("claude", "nexus", path="/nonexistent")
        self.assertEqual(rendered["model"], "auto[1m]")
        self.assertEqual(rendered["env"], {
            "ANTHROPIC_DEFAULT_HAIKU_MODEL": "auto[1m]",
            "ANTHROPIC_DEFAULT_SONNET_MODEL": "auto[1m]",
            "ANTHROPIC_DEFAULT_OPUS_MODEL": "auto[1m]",
            "ANTHROPIC_DEFAULT_FABLE_MODEL": "auto[1m]",
        })
        self.assertEqual(rendered["prompt"], "")

    def test_route_overrides_skip_native_and_tag_known_models(self):
        rendered = harness_buckets.render(
            "claude", "nexus", ["frontier=native", "deep=glm-latest", "light=glm-flash-latest"], path="/nonexistent")
        self.assertNotIn("ANTHROPIC_DEFAULT_FABLE_MODEL", rendered["env"])
        self.assertEqual(rendered["env"]["ANTHROPIC_DEFAULT_OPUS_MODEL"], "glm-latest[1m]")
        self.assertEqual(rendered["env"]["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "glm-flash-latest[1m]")

    def test_hybrid_keeps_the_main_on_native_claude(self):
        rendered = harness_buckets.render("claude", "hybrid", path="/nonexistent")
        self.assertEqual(rendered["model"], "claude-opus-5-5")
        self.assertEqual(set(rendered["env"].values()), {"auto[1m]"})
        self.assertEqual(len(rendered["env"]), 4)
        deep_native = harness_buckets.render("claude", "hybrid", ["deep=native"], path="/nonexistent")
        self.assertEqual(deep_native["model"], "opus")
        self.assertNotIn("ANTHROPIC_DEFAULT_OPUS_MODEL", deep_native["env"])
        tagged = harness_buckets.render("claude", "hybrid", main="sonnet[1m]", path="/nonexistent")
        self.assertEqual(tagged["model"], "claude-sonnet-5-5[1m]")
        unpinned = harness_buckets.render("claude", "hybrid", ["standard=native"], main="sonnet", path="/nonexistent")
        self.assertEqual(unpinned["model"], "sonnet")
        explicit = harness_buckets.render("claude", "nexus", main="glm-latest", path="/nonexistent")
        self.assertEqual(explicit["model"], "glm-latest")

    def test_native_pins_nothing(self):
        rendered = harness_buckets.render("claude", "native", path="/nonexistent")
        self.assertIsNone(rendered["model"])
        self.assertEqual(rendered["env"], {})

    def test_invalid_targets_and_names_are_rejected(self):
        for bad in ("firerouter", "firerouter/kimi-k3", "auto-instant", "claude-default", ""):
            with self.subTest(target=bad):
                with self.assertRaises(harness_buckets.ProfileError):
                    harness_buckets.resolve("nexus", [f"deep={bad}"], path="/nonexistent")
        with self.assertRaises(harness_buckets.ProfileError):
            harness_buckets.resolve("missing", path="/nonexistent")
        with self.assertRaises(harness_buckets.ProfileError):
            harness_buckets.resolve("nexus", ["bogus=auto"], path="/nonexistent")
        with self.assertRaises(harness_buckets.ProfileError):
            harness_buckets.resolve("nexus", ["deep"], path="/nonexistent")

    def test_user_profiles_merge_over_builtins(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "profiles.json"
            path.write_text(json.dumps({"profiles": {
                "mixed": {"main": "auto[1m]", "routes": {"light": "glm-flash-latest", "frontier": "native"}},
                "nexus": {"routes": {"frontier": "native"}},
            }}))
            mixed = harness_buckets.render("claude", "mixed", path=path)
            self.assertEqual(mixed["env"]["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "glm-flash-latest[1m]")
            self.assertNotIn("ANTHROPIC_DEFAULT_FABLE_MODEL", mixed["env"])
            self.assertNotIn("ANTHROPIC_DEFAULT_OPUS_MODEL", mixed["env"])
            override = harness_buckets.render("claude", "nexus", path=path)
            self.assertEqual(override["model"], "auto[1m]")
            self.assertNotIn("ANTHROPIC_DEFAULT_FABLE_MODEL", override["env"])

    def test_codex_prompt_names_the_bucket_routes(self):
        rendered = harness_buckets.render("codex", "nexus", ["frontier=native"], path="/nonexistent")
        self.assertIsNone(rendered["model"])
        self.assertIn("light=auto", rendered["prompt"])
        self.assertIn("frontier=native", rendered["prompt"])


class Integration(unittest.TestCase):
    def test_the_hook_uses_the_same_bucket_mapping(self):
        hook = load_hook()
        expected = {bucket: harness_buckets.HARNESS_MODELS["claude"][bucket] for bucket in harness_buckets.BUCKETS}
        self.assertEqual({bucket: model for bucket, (model, _, _) in hook.BUCKETS.items()}, expected)
        self.assertIsNone(hook.problem({"description": "[standard] x", "model": "sonnet", "effort": "medium"}))
        self.assertIsNotNone(hook.problem({"description": "[standard] x", "model": "opus", "effort": "medium"}))

    def test_environment_doc_points_at_the_resolver(self):
        text = (ROOT / ".agents/skills/bead-cycle/references/environment.md").read_text()
        harnesses = text[text.index("## Harnesses"):]
        self.assertIn("scripts/harness_buckets.py", harnesses)
        self.assertIn("Provider profiles", harnesses)
        self.assertNotIn("`light` haiku/low", harnesses)

    def test_goal_dry_run_renders_profile_and_routes(self):
        env = {**os.environ, "KULUU_GOAL_SYNCED": "1"}
        base = ["bash", str(ROOT / "scripts/goal"), "implement", "-n", "-f", "test"]
        nexus = subprocess.run(base + ["--profile", "nexus"], capture_output=True, text=True, env=env, cwd=ROOT)
        self.assertEqual(nexus.returncode, 0, nexus.stderr)
        self.assertIn("--model auto\\[1m\\]", nexus.stdout)
        for slot in ("HAIKU", "SONNET", "OPUS", "FABLE"):
            self.assertIn(f"ANTHROPIC_DEFAULT_{slot}_MODEL=auto\\[1m\\]", nexus.stdout)
        self.assertIn("--settings", nexus.stdout)
        mixed = subprocess.run(base + ["--profile", "nexus", "-r", "frontier=native", "-r", "deep=glm-latest"],
                               capture_output=True, text=True, env=env, cwd=ROOT)
        self.assertEqual(mixed.returncode, 0, mixed.stderr)
        self.assertNotIn("ANTHROPIC_DEFAULT_FABLE_MODEL", mixed.stdout)
        self.assertIn("ANTHROPIC_DEFAULT_OPUS_MODEL=glm-latest\\[1m\\]", mixed.stdout)
        for stray, hint in ((["-r", "frontier=native", "deep=native"], "-r deep=native"),
                            (["--route", "frontier=native", "deep=native"], "-r deep=native"),
                            (["go"], "after --")):
            refused = subprocess.run(base + stray, capture_output=True, text=True, env=env, cwd=ROOT)
            self.assertEqual(refused.returncode, 2, refused.stdout)
            self.assertIn(hint, refused.stderr)
        passed = subprocess.run(base + ["--", "--verbose"], capture_output=True, text=True, env=env, cwd=ROOT)
        self.assertEqual(passed.returncode, 0, passed.stderr)
        self.assertIn("--verbose", passed.stdout)
        native = subprocess.run(base, capture_output=True, text=True, env=env, cwd=ROOT)
        self.assertEqual(native.returncode, 0, native.stderr)
        self.assertNotIn("--model ", native.stdout)
        self.assertNotIn("ANTHROPIC_DEFAULT_", native.stdout)
        self.assertIn("KULUU_GOAL_PROFILE=native", native.stdout)


if __name__ == "__main__":
    unittest.main()
