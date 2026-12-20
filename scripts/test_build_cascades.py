import json
from pathlib import Path
import tempfile
import unittest

import build_cascades as cascades

METADATA = {"packages": [
    {"name": "kuluu-core", "dependencies": []},
    {"name": "kuluu-render-windows", "dependencies": [{"name": "kuluu-core", "path": "/x"}]},
    {"name": "kuluu", "dependencies": [{"name": "kuluu-render-windows", "path": "/x"}, {"name": "serde"},
                                       {"name": "kuluu-core", "path": "/x"}]},
    {"name": "tool", "dependencies": [{"name": "kuluu", "path": "/x", "kind": "dev"}]},
    {"name": "installer", "dependencies": []},
]}


def event(ts, crate, result, ms, session, root="/r/.claude/worktrees/w"):
    return {"ts": ts, "crate_name": crate, "result": result, "elapsed_ms": ms, "compile_time_ms": 999999,
            "session_id": session, "root": root}


class CascadeTest(unittest.TestCase):
    def test_depths_ignore_dev_and_external(self):
        self.assertEqual(cascades.workspace_depths(METADATA),
                         {"kuluu-core": 0, "kuluu-render-windows": 1, "kuluu": 2, "tool": 0, "installer": 0})

    def test_summary(self):
        hour = 3_600_000
        events = [
            event("2026-12-20T01:00:00Z", "kuluu_core", "miss", hour, "a"),
            event("2026-12-20T01:00:01Z", "kuluu_render_windows", "passthrough", 2 * hour, "a"),
            event("2026-12-20T01:00:02Z", "kuluu", "miss", hour, "a"),
            event("2026-12-20T02:00:00Z", "kuluu_render_windows", "miss", hour, "b", root="/main"),
            event("2026-12-20T02:00:01Z", "kuluu", "miss", hour, "b", root="/main"),
            event("2026-12-20T02:00:02Z", "serde", "miss", hour, "b"),
            event("2026-12-20T03:00:00Z", "kuluu", "local_hit", hour, "c"),
        ]
        depths, dependents = cascades.workspace_depths(METADATA), cascades.workspace_dependents(METADATA)
        rows, total = cascades.summarize([e for e in events if e["result"] in cascades.COUNTED], depths, dependents)
        by = {row["lowest_crate"]: row for row in rows}
        self.assertEqual(by["kuluu-core"]["sessions"], 1)
        self.assertAlmostEqual(by["kuluu-core"]["hours"], 4)
        self.assertAlmostEqual(by["kuluu-render-windows"]["kuluu-render-windows"], 1)
        self.assertEqual(total["sessions"], 2)
        self.assertAlmostEqual(total["hours"], 6)
        only, _ = cascades.summarize(events[:3] + events[3:5], depths, dependents, worktrees_only=True)
        self.assertEqual([row["lowest_crate"] for row in only], ["kuluu-core"])

    def test_an_unrelated_leaf_does_not_take_the_cascade(self):
        hour = 3_600_000
        events = [
            event("2026-12-20T01:00:00Z", "installer", "miss", hour, "a"),
            event("2026-12-20T01:00:01Z", "kuluu_render_windows", "miss", 2 * hour, "a"),
            event("2026-12-20T01:00:02Z", "kuluu", "miss", hour, "a"),
        ]
        depths, dependents = cascades.workspace_depths(METADATA), cascades.workspace_dependents(METADATA)
        rows, total = cascades.summarize(events, depths, dependents)
        self.assertEqual([row["lowest_crate"] for row in rows], ["kuluu-render-windows"])
        self.assertAlmostEqual(total["other"], 1)
        self.assertEqual(total["multi_root"], 1)

    def test_read_events_window(self):
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "events.jsonl"
            log.write_text("\n".join(json.dumps(e) for e in [
                event("2026-12-20T01:00:00Z", "kuluu", "miss", 1, "a"),
                event("2026-12-19T01:00:00.5Z", "kuluu", "miss", 1, "a"),
                event("2026-12-20T01:00:00Z", "kuluu", "local_hit", 1, "a"),
            ]) + "\nnot json\n")
            got = list(cascades.read_events(Path(folder), cascades.parse_time("2026-12-20T00:00:00Z"),
                                            cascades.parse_time("2026-12-21T00:00:00Z")))
            self.assertEqual(len(got), 1)


if __name__ == "__main__":
    unittest.main()
