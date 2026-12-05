import hashlib
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_model_draws as md  # noqa: E402
from test_reference_packet_tap import serve  # noqa: E402
from test_reference_readback import image_word_reader  # noqa: E402

PIN = md.PINS["30261102_0"]
SIG = [word for _, word in PIN["signature"]]
INFO = dict(PIN["addresses"], build=PIN["build"], reloc=0, max_calls=1024, max_frames=16)
ACTOR = 0x20000000


def call(site, count, limit, prims, index, actor=ACTOR, joins=1, **kw):
    ret = {"budget": PIN["addresses"]["budget_ret"], "exempt": PIN["addresses"]["exempt_ret"]}.get(site, 0x10000000)
    return dict(site=site, ret=ret, actor=actor, model=actor + 0x674, count=count, limit=limit, prims=prims,
                index=index, joins=joins, server_id=0x01000000 + index, target_index=index, name=f"e{index}", **kw)


class Templates(unittest.TestCase):
    def test_probe_reads_every_signature_word_and_writes_nothing(self):
        code = md.probe_code(PIN)
        for addr, _ in PIN["signature"]:
            self.assertIn(str(addr), code)
        for word in md.FORBIDDEN:
            self.assertNotIn(word, code)

    def test_arm_takes_only_a_frame_count_in_range(self):
        self.assertIn("capture(4)", md.arm_code(4))
        for bad in (0, 17, "1) os.exit(", 2.5):
            with self.assertRaises(md.ModelDrawError):
                md.arm_code(bad)

    def test_fixed_code_passes_the_guard(self):
        md.guard(md.STATE_CODE)
        md.guard(md.FRAMES_CODE)

    def test_unknown_game_refused(self):
        with self.assertRaises(md.ModelDrawError):
            md.lookup_pin("30260903_0")

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


class Probe(unittest.TestCase):
    def test_matching_probe_returns_host_info(self):
        self.assertEqual(md.check_probe(PIN, {"sig": SIG, "info": INFO})["build"], "2026-11-02")

    def test_wrong_code_bytes_refused_before_anything_else(self):
        with self.assertRaisesRegex(md.ModelDrawError, "0x100ccdc1"):
            md.check_probe(PIN, {"sig": SIG[:6] + [0] + SIG[7:], "error": "no xi.models"})

    def test_unpatched_build_reports_the_patch(self):
        with self.assertRaisesRegex(md.ModelDrawError, "model-draws.patch"):
            md.check_probe(PIN, {"sig": SIG, "error": "this build has no xi.models; build it with model-draws.patch"})

    def test_host_address_or_relocation_mismatch_refused(self):
        with self.assertRaisesRegex(md.ModelDrawError, "budget_ret"):
            md.check_probe(PIN, {"sig": SIG, "info": dict(INFO, budget_ret=1)})
        with self.assertRaisesRegex(md.ModelDrawError, "relocated"):
            md.check_probe(PIN, {"sig": SIG, "info": dict(INFO, reloc=0x1000)})
        with self.assertRaises(md.ModelDrawError):
            md.check_probe(PIN, {"sig": SIG, "info": dict(INFO, build="2026-09-03")})


class Classify(unittest.TestCase):
    def test_classes_follow_site_and_counter(self):
        self.assertEqual(md.classify(call("exempt", 30, 25, 9, 1), PIN)["class"], "exempt")
        self.assertEqual(md.classify(call("budget", 24, 25, 9, 2), PIN)["class"], "admitted")
        self.assertEqual(md.classify(call("budget", 25, 25, 0, 3), PIN)["class"], "over_limit")
        self.assertEqual(md.classify(call("other", 1, 25, 9, 4), PIN)["class"], "other")

    def test_submission_needs_primitives(self):
        self.assertTrue(md.classify(call("budget", 1, 25, 120, 2), PIN)["submitted"])
        self.assertFalse(md.classify(call("budget", 1, 25, 0, 2), PIN)["submitted"])

    def test_join_and_model_checks(self):
        c = md.classify(call("budget", 1, 25, 1, 5), PIN)
        self.assertTrue(c["joined"] and c["model_matches_actor"])
        self.assertEqual(c["actor"], "0x20000000")
        self.assertFalse(md.classify(call("budget", 1, 25, 1, -1, joins=0), PIN)["joined"])
        self.assertFalse(md.classify(call("budget", 1, 25, 1, 5, joins=2), PIN)["joined"])
        bad = dict(call("budget", 1, 25, 1, 5), model=ACTOR + 4)
        self.assertFalse(md.classify(bad, PIN)["model_matches_actor"])


class Summary(unittest.TestCase):
    def frames(self):
        f1 = {"frame": 1, "count": 27, "limit": 25, "dropped": 0, "entities": [0, 1, 2, 3, 9],
              "calls": [call("exempt", 0, 25, 300, 0, actor=ACTOR),
                        call("budget", 2, 25, 200, 1, actor=ACTOR + 0x1000),
                        call("budget", 26, 25, 0, 2, actor=ACTOR + 0x2000)]}
        f2 = {"frame": 2, "count": 27, "limit": 25, "dropped": 3, "entities": [0, 1, 2, 3],
              "calls": [call("exempt", 0, 25, 300, 0, actor=ACTOR),
                        call("budget", 2, 25, 0, 1, actor=ACTOR + 0x1000),
                        call("budget", 26, 25, 0, -1, actor=ACTOR + 0x3000, joins=0)]}
        return [f1, f2]

    def test_per_frame_counts_and_roster(self):
        out = md.summarize(self.frames(), PIN)
        first = out["per_frame"][0]
        self.assertEqual(first["calls"], {"exempt": 1, "admitted": 1, "over_limit": 1, "other": 0})
        self.assertEqual(first["submitted"], {"exempt": 1, "admitted": 1, "over_limit": 0, "other": 0})
        self.assertEqual(first["not_called"], [3, 9])
        self.assertEqual(first["entities_with_actor"], 5)
        self.assertEqual(out["per_frame"][1]["not_called"], [2, 3])

    def test_entities_count_frames(self):
        out = md.summarize(self.frames(), PIN)
        by_index = {e["index"]: e for e in out["entities"]}
        self.assertEqual((by_index[0]["frames_called"], by_index[0]["frames_submitted"]), (2, 2))
        self.assertEqual((by_index[1]["frames_called"], by_index[1]["frames_submitted"]), (2, 1))
        self.assertEqual(by_index[2]["classes"], {"over_limit": 1})
        self.assertEqual(by_index[-1]["frames_called"], 1)

    def test_problems_name_drops_and_failed_joins(self):
        problems = md.summarize(self.frames(), PIN)["problems"]
        self.assertTrue(any("3 calls dropped" in p for p in problems))
        self.assertTrue(any("0x20003000 has 0 entity map joins" in p for p in problems))
        self.assertEqual(len(problems), 2)

    def test_empty_lua_tables_arrive_as_objects(self):
        out = md.summarize([{"frame": 1, "count": 0, "limit": 50, "dropped": 0, "entities": {}, "calls": {}}], PIN)
        self.assertEqual(out["per_frame"][0]["calls"]["admitted"], 0)
        self.assertEqual(out["frames"][0]["calls"], [])


class OverControlPort(unittest.TestCase):
    def test_probe_arm_wait_fetch(self):
        frames = Summary().frames()
        polls = iter(["recording", "done"])

        def reply(code):
            if "out.info" in code:
                return json.dumps({"sig": SIG, "info": INFO, "state": ["idle", 0, 0]})
            if "capture(" in code:
                return json.dumps({"armed": True})
            if "xi.models.state()" in code:
                return json.dumps({"state": next(polls), "frames": 2, "wanted": 2})
            return json.dumps({"frames": frames})

        port, seen = serve(reply)
        info, raw = md.capture(md.Control(port), PIN, 2, sleep=lambda s: None)
        self.assertEqual(info["build"], "2026-11-02")
        self.assertEqual(len(raw), 2)
        self.assertEqual(len(seen), 5)
        self.assertIn("capture(2)", seen[1])

    def test_refused_capture_is_an_error(self):
        def reply(code):
            if "out.info" in code:
                return json.dumps({"sig": SIG, "info": INFO})
            return json.dumps({"armed": False, "why": "build 2026-11-02 has no model draw addresses"})

        port, _ = serve(reply)
        with self.assertRaisesRegex(md.ModelDrawError, "capture refused"):
            md.capture(md.Control(port), PIN, 2)

    def test_capture_that_never_ends_times_out(self):
        def reply(code):
            if "out.info" in code:
                return json.dumps({"sig": SIG, "info": INFO})
            if "capture(" in code:
                return json.dumps({"armed": True})
            return json.dumps({"state": "waiting", "frames": 0, "wanted": 1})

        ticks = iter(range(100))
        port, _ = serve(reply)
        with self.assertRaisesRegex(md.ModelDrawError, "not done"):
            md.capture(md.Control(port), PIN, 1, timeout=3, sleep=lambda s: None, clock=lambda: next(ticks))


class PatchRecord(unittest.TestCase):
    def test_patch_metadata_matches_the_patch_file(self):
        here = Path(__file__).parent / "reference-patches"
        meta = json.loads((here / "model-draws.json").read_text())
        data = (here / "model-draws.patch").read_bytes()
        self.assertEqual(meta["sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(meta["pin"], md.BASE_PIN)
        self.assertIn(meta["commit"], md.PATCH_COMMITS)
        self.assertIn(meta["commit"].encode(), data)
        for name in meta["files"]:
            self.assertIn(f"b/{name}".encode(), data)


if __name__ == "__main__":
    unittest.main()
