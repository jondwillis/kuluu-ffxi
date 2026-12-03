"""Check hook scheduling and isolation without judging comment prose."""

import contextlib
from concurrent.futures import ThreadPoolExecutor
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / ".agents/hooks/comment_review.py"


def load():
    spec = importlib.util.spec_from_file_location("comment_review", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ReviewScheduling(unittest.TestCase):
    def setUp(self):
        self.module = load()
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.payload = {"session_id": "test-session", "turn_id": "turn-1", "cwd": str(ROOT),
                        "hook_event_name": "PostToolUse", "tool_name": "apply_patch"}

    def handle(self, **changes):
        with patch.object(self.module.tempfile, "gettempdir", return_value=str(self.directory)):
            return self.module.handle({**self.payload, **changes})

    def assert_context(self, output):
        self.assertEqual(set(output), {"hookSpecificOutput"})
        specific = output["hookSpecificOutput"]
        self.assertEqual(specific["hookEventName"], "PostToolUse")
        self.assertTrue(specific["additionalContext"])
        self.assertLessEqual(len(specific["additionalContext"]), 6000)

    def test_edit_delivers_policy_and_suppresses_duplicate(self):
        self.assert_context(self.handle())
        self.assertIsNone(self.handle())
        self.assert_context(self.handle(turn_id="turn-2"))

    def test_prose_and_data_edits_leave_the_policy_for_a_source_edit(self):
        self.assertIsNone(self.handle(tool_name="Write", tool_input={"file_path": "/w/docs/notes.md"}))
        self.assertIsNone(self.handle(tool_name="Edit", tool_input={"file_path": "/w/docs/rows.JSON"}))
        self.assert_context(self.handle(tool_name="Edit", tool_input={"file_path": "/w/src/menu.rs"}))

    @unittest.skipUnless(os.name == "posix", "POSIX state serialization")
    def test_parallel_edits_deliver_once(self):
        with patch.object(self.module.tempfile, "gettempdir", return_value=str(self.directory)):
            with ThreadPoolExecutor(max_workers=8) as pool:
                outputs = list(pool.map(self.module.handle, [dict(self.payload) for _ in range(8)]))
        self.assertEqual(sum(output is not None for output in outputs), 1)

    def test_shell_and_edit_are_separate_delivery_categories(self):
        self.assert_context(self.handle(tool_name="Bash"))
        self.assertIsNone(self.handle(tool_name="Bash"))
        self.assert_context(self.handle())

    def test_claude_turn_boundary_resets_delivery_without_turn_id(self):
        self.assertIsNone(self.handle(hook_event_name="UserPromptSubmit", turn_id=None))
        self.assert_context(self.handle(turn_id=None, tool_name="Edit"))
        self.assertIsNone(self.handle(turn_id=None, tool_name="Edit"))
        self.assertIsNone(self.handle(hook_event_name="UserPromptSubmit", turn_id=None))
        self.assert_context(self.handle(turn_id=None, tool_name="Write"))

    def test_missing_identifiers_cannot_suppress_future_review(self):
        for _ in range(2):
            self.assert_context(self.handle(session_id=None, turn_id=None))

    def test_missing_turn_boundary_does_not_suppress(self):
        for _ in range(2):
            self.assert_context(self.handle(turn_id=None))

    def test_no_comment_or_command_classification(self):
        first = self.handle(tool_input={"command": "/// Cancel restores the previous selection."})
        second = self.handle(session_id="other", tool_input={"command": "// TODO(issue-id): investigate"})
        self.assertEqual(first, second)
        first = self.handle(tool_name="Bash", session_id="read", tool_input={"command": "git status"})
        second = self.handle(tool_name="Bash", session_id="write", tool_input={"command": "python3 edit_source.py"})
        self.assertEqual(first, second)

    def test_payload_source_text_is_not_injected(self):
        output = self.handle(tool_input={"content": "UNTRUSTED_SOURCE_01234"})
        self.assertNotIn("UNTRUSTED_SOURCE_01234", json.dumps(output))

    def test_unrelated_tools_events_and_workspaces_are_ignored(self):
        self.assertIsNone(self.handle(tool_name="Read"))
        self.assertIsNone(self.handle(hook_event_name="Stop"))
        self.assertIsNone(self.handle(cwd=str(self.directory)))

    def test_state_is_not_a_review_verdict_and_contains_no_source(self):
        self.handle(tool_input={"content": "SOURCE_NOT_TO_STORE"})
        states = list(self.directory.rglob("*.json"))
        self.assertEqual(len(states), 1)
        state = json.loads(states[0].read_text())
        self.assertEqual(set(state), {"turn_id", "boundary", "sent"})
        self.assertNotIn("SOURCE_NOT_TO_STORE", states[0].read_text())

    def test_corrupt_or_unavailable_state_still_delivers(self):
        self.handle()
        state = next(self.directory.rglob("*.json"))
        state.write_text("not json")
        self.assert_context(self.handle())
        with patch.object(self.module, "state_file", side_effect=OSError("unavailable")):
            self.assert_context(self.module.handle(self.payload))

    def test_session_id_cannot_escape_state_directory(self):
        self.assert_context(self.handle(session_id="../../outside"))
        self.assertEqual(len(list(self.directory.rglob("*.json"))), 1)

    def test_input_and_policy_files_are_not_modified(self):
        before = self.module.POLICY.read_bytes()
        source = self.directory / "source.rs"
        source.write_text("// keep this source intact\n")
        self.handle(tool_input={"file_path": str(source)})
        self.assertEqual(source.read_text(), "// keep this source intact\n")
        self.assertEqual(self.module.POLICY.read_bytes(), before)


class NativeAdapters(unittest.TestCase):
    def test_actual_codex_and_claude_commands(self):
        for client, file in [("codex", ".codex/hooks.json"), ("claude", ".claude/settings.json")]:
            hooks = json.loads((ROOT / file).read_text())["hooks"]
            with self.subTest(client=client), tempfile.TemporaryDirectory() as directory:
                environment = os.environ.copy()
                environment["TMPDIR"] = directory
                environment["CLAUDE_PROJECT_DIR"] = str(ROOT)
                for event, tool in [("UserPromptSubmit", ""), ("PostToolUse", "Edit")]:
                    handler = hooks[event][0]["hooks"][0]
                    payload = {"session_id": "adapter-test", "turn_id": "turn", "cwd": str(ROOT),
                               "hook_event_name": event, "tool_name": tool}
                    process = subprocess.run(["/bin/sh", "-c", handler["command"]], cwd=ROOT,
                                             input=json.dumps(payload), env=environment,
                                             capture_output=True, text=True, timeout=10)
                    self.assertEqual(process.returncode, 0, process.stderr)
                    if event == "PostToolUse":
                        output = json.loads(process.stdout)
                        self.assertEqual(set(output), {"hookSpecificOutput"})
                    else:
                        self.assertEqual(process.stdout, "")

    def test_existing_beads_hook_is_preserved_and_codex_injection_stays_disabled(self):
        claude = json.loads((ROOT / ".claude/settings.json").read_text())["hooks"]
        commands = [hook["command"] for group in claude["SessionStart"] for hook in group["hooks"]]
        self.assertIn("bd prime --hook-json", commands)
        codex = json.loads((ROOT / ".codex/hooks.json").read_text())["hooks"]
        for event, groups in codex.items():
            for group in groups:
                for handler in group["hooks"]:
                    if "comment_review.py" in handler["command"]:
                        self.assertIn(event, {"UserPromptSubmit", "PostToolUse"})
                        self.assertEqual(handler["type"], "command")
                    self.assertNotIn("bd prime", handler["command"])
                    self.assertNotIn("bd codex-hook", handler["command"])

    def test_malformed_input_is_nonblocking(self):
        process = subprocess.run(["python3", str(SCRIPT)], cwd=ROOT, input="not json",
                                 capture_output=True, text=True, timeout=10)
        self.assertEqual(process.returncode, 0)
        self.assertEqual(process.stdout, "")


if __name__ == "__main__":
    unittest.main()
