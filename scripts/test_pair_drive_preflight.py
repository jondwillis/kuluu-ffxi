import contextlib
import io
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive as pd
import reference_readback as rb

PIN = next(iter(rb.PINS.values()))
CLOCK_CODE = rb.build_clock_code(PIN)
MOON_CODE = rb.build_moon_code(PIN)
OPTION_CODE = rb.build_code(PIN, [pd.EFFECTS_OPTION])
CLIPPING_CODE = rb.build_code(PIN, [pd.CLIPPING_OPTION])
KEYBOARD_CODE = rb.build_code(PIN, [pd.KEYBOARD_OPTION])
TICKS_PER_MINUTE = 3600


def clock_reply(hour, minute):
    return {"sig": list(PIN["signature"][1:]), "sync": 1, "scene": (hour * 60 + minute) * TICKS_PER_MINUTE,
            "logical": 0, "override": -1}


def moon_reply(proj5):
    proj = [0.0] * 16
    proj[5] = proj5
    return {"sig": [w for _, w in PIN["sun"]["signature"]], "moonsig": [w for _, w in PIN["moon"]["signature"]],
            "proj": proj}


class FakeRef(pd.Reference):
    """A Reference whose control port answers state and each readback template from a table."""

    def __init__(self, zone=230, focal=242.0, hour=16, minute=30, effects=0x3FFFF, clipping=25, keyboard=2, broken=()):
        super().__init__(1)
        self.broken = set(broken)
        self.lua = {
            CLOCK_CODE: clock_reply(hour, minute),
            MOON_CODE: moon_reply(focal / pd.FOCAL_PER_PROJECTION),
            OPTION_CODE: {"sig": list(PIN["signature"][1:]), "options": {str(pd.EFFECTS_OPTION): effects}},
            CLIPPING_CODE: {"sig": list(PIN["signature"][1:]), "options": {str(pd.CLIPPING_OPTION): clipping}},
            KEYBOARD_CODE: {"sig": list(PIN["signature"][1:]), "options": {str(pd.KEYBOARD_OPTION): keyboard}},
        }
        self.zone = zone

    def call(self, cmd, args=None):
        if cmd == "state":
            return {"zone": self.zone}
        if cmd == "lua":
            code = args["code"]
            if code in self.broken:
                raise pd.DriveError("lua refused")
            return self.lua[code]
        raise AssertionError(cmd)


class FakeKuluu(pd.Kuluu):
    def __init__(self, zone=230, focal=242.0, hour=16.5, clipping=25, status="ok", effects=0x3FFFF):
        super().__init__(None, None)
        options = {key: effects >> bit & 1 for bit, key in enumerate(pd.KULUU_EFFECT_KEYS)}
        self.replies = {
            "world_input": {"status": status, "zone_id": zone, "self_char_id": 7, "camera": {"view_focal": focal}},
            "sun_screen": {"status": "ok", "hour": hour},
            "config": {"status": "ok", "options": {"clipping_plane": clipping, **options}},
            "clock_hold": {"status": "ok", "weekday": "Iceday"},
            "entities": {"status": "ok", "entities": [{"id": 3, "anonymous": False}, {"id": 7, "anonymous": True}]},
        }

    def query(self, name, **fields):
        return self.replies[name]

    def drive(self, msgs, pause=0.05, read=0.0, sleep=None):
        for m in msgs:
            if isinstance(m, dict) and "camera" in m:
                self.replies["world_input"]["camera"]["view_focal"] = m["camera"]["focal"]
        return []


def by_field(rows):
    return {r["field"]: r for r in rows}


class PreflightTests(unittest.TestCase):
    def setUp(self):
        patch = mock.patch.object(pd.pair_state, "_default_pin", return_value=PIN)
        patch.start()
        self.addCleanup(patch.stop)

    def run_pair(self, ref, kuluu, **kwargs):
        return pd.Pair(ref, kuluu).preflight(**kwargs)

    def test_matching_sides_pass_and_report_unrouted_fields_unavailable(self):
        result = self.run_pair(FakeRef(), FakeKuluu())
        rows = by_field(result["rows"])
        self.assertTrue(result["ok"])
        for name in ("zone", "focal", "vana_hour", "clipping"):
            self.assertEqual(rows[name]["status"], "match", name)
        self.assertEqual(rows["focal"]["ref"], 242.0)
        self.assertEqual(rows["vana_hour"]["ref"], 16.5)
        for name in ("weekday", "anon"):
            self.assertEqual(rows[name]["status"], "unavailable", name)
            self.assertTrue(rows[name]["ref"].startswith("unavailable"), name)
        self.assertEqual((rows["weekday"]["kuluu"], rows["anon"]["kuluu"]), ("Iceday", True))
        self.assertEqual((rows["effects"]["status"], rows["effects"]["ref"], rows["effects"]["kuluu"]),
                         ("match", 0x3FFFF, 0x3FFFF))
        self.assertEqual((rows["keyboard"]["status"], rows["keyboard"]["ref"]), ("unavailable", "Compact 2"))

    def test_an_effects_row_difference_fails(self):
        result = self.run_pair(FakeRef(effects=1 << 17), FakeKuluu(effects=1))
        self.assertEqual(result["failed"], ["effects"])
        row = by_field(result["rows"])["effects"]
        self.assertEqual((row["ref"], row["kuluu"]), (1 << 17, 1))

    def test_an_older_kuluu_reports_the_new_fields_unavailable(self):
        kuluu = FakeKuluu()
        kuluu.replies["clock_hold"] = {"status": "ok"}
        kuluu.replies["entities"] = {"status": "ok", "entities": [{"id": 7}]}
        kuluu.replies["config"] = {"status": "ok", "options": {"clipping_plane": 25}}
        rows = by_field(self.run_pair(FakeRef(), kuluu)["rows"])
        for name in ("weekday", "anon", "effects"):
            self.assertTrue(rows[name]["kuluu"].startswith("unavailable"), name)

    def test_clipping_plane_difference_fails(self):
        result = self.run_pair(FakeRef(clipping=13), FakeKuluu())
        self.assertEqual(by_field(result["rows"])["clipping"]["status"], "differ")
        self.assertIn("clipping", result["failed"])

    def test_focal_difference_fails(self):
        result = self.run_pair(FakeRef(focal=242.0), FakeKuluu(focal=350.0))
        self.assertFalse(result["ok"])
        self.assertEqual(result["failed"], ["focal"])

    def test_match_focal_sets_kuluu_to_the_reference_focal_first(self):
        kuluu = FakeKuluu(focal=350.0)
        result = self.run_pair(FakeRef(focal=566.0), kuluu, match_focal=True)
        self.assertTrue(result["ok"])
        self.assertEqual(by_field(result["rows"])["focal"]["kuluu"], 566.0)

    def test_match_focal_leaves_kuluu_when_the_reference_focal_is_unavailable(self):
        ref = FakeRef()
        ref.lua[MOON_CODE]["moonsig"] = [0] * len(ref.lua[MOON_CODE]["moonsig"])
        kuluu = FakeKuluu(focal=350.0)
        self.run_pair(ref, kuluu, match_focal=True)
        self.assertEqual(kuluu.replies["world_input"]["camera"]["view_focal"], 350.0)

    def test_focal_within_tolerance_matches(self):
        self.assertTrue(self.run_pair(FakeRef(focal=242.0), FakeKuluu(focal=242.6))["ok"])
        self.assertFalse(self.run_pair(FakeRef(focal=242.0), FakeKuluu(focal=242.6), focal_tol=0.1)["ok"])

    def test_time_tolerance_flag(self):
        ref, kuluu = FakeRef(hour=16, minute=27), FakeKuluu(hour=16.84)
        self.assertEqual(self.run_pair(ref, kuluu)["failed"], ["vana_hour"])
        self.assertTrue(self.run_pair(ref, kuluu, time_tol=0.5)["ok"])

    def test_time_compares_across_midnight(self):
        self.assertTrue(self.run_pair(FakeRef(hour=23, minute=57), FakeKuluu(hour=0.02))["ok"])

    def test_reference_zone_object_compares_by_id(self):
        ref = FakeRef()
        ref.zone = {"id": 230, "name": "Southern San d'Oria"}
        self.assertEqual(by_field(self.run_pair(ref, FakeKuluu())["rows"])["zone"]["status"], "match")

    def test_zone_difference_fails(self):
        self.assertEqual(self.run_pair(FakeRef(zone=230), FakeKuluu(zone=231))["failed"], ["zone"])

    def test_failed_read_is_unavailable_and_strict_fails_it(self):
        ref = FakeRef(broken=[CLOCK_CODE])
        loose = self.run_pair(ref, FakeKuluu())
        self.assertTrue(loose["ok"])
        self.assertEqual(by_field(loose["rows"])["vana_hour"]["status"], "unavailable")
        strict = self.run_pair(ref, FakeKuluu(), strict=True)
        self.assertFalse(strict["ok"])
        self.assertIn("vana_hour", strict["failed"])

    def test_kuluu_query_status_not_ok_is_unavailable(self):
        rows = by_field(self.run_pair(FakeRef(), FakeKuluu(status="resources_unavailable"))["rows"])
        self.assertEqual(rows["zone"]["status"], "unavailable")
        self.assertEqual(rows["vana_hour"]["status"], "match")

    def test_signature_mismatch_is_unavailable(self):
        ref = FakeRef()
        ref.lua[MOON_CODE]["moonsig"] = [0] * len(ref.lua[MOON_CODE]["moonsig"])
        self.assertEqual(by_field(self.run_pair(ref, FakeKuluu())["rows"])["focal"]["status"], "unavailable")

    def test_one_side_missing_is_a_drive_error(self):
        with self.assertRaises(pd.DriveError):
            pd.Pair(FakeRef(), None).preflight()


class PreflightCliTests(unittest.TestCase):
    def run_verb(self, **kwargs):
        args = pd.build_parser().parse_args(["preflight"])
        args.side = "both"
        out, err = io.StringIO(), io.StringIO()
        pair = mock.Mock()
        pair.preflight.return_value = kwargs["result"]
        with mock.patch.object(pd, "build_pair", return_value=pair), contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(err):
            code = pd._run_verb(args)
        return code, out.getvalue(), err.getvalue()

    def test_prints_one_line_per_field_and_exits_mismatch(self):
        rows = [{"field": "focal", "ref": 242.0, "kuluu": 350.0, "status": "differ"},
                {"field": "anon", "ref": "unavailable (x)", "kuluu": "unavailable (y)", "status": "unavailable"}]
        code, out, err = self.run_verb(result={"ok": False, "failed": ["focal"], "rows": rows})
        self.assertEqual(code, pd.EXIT_MISMATCH)
        self.assertEqual(len(out.strip().splitlines()), 2)
        self.assertIn("focal: ref=242.0 kuluu=350.0 differ", out)
        self.assertIn("preflight failed: focal", err)

    def test_passing_result_exits_zero(self):
        rows = [{"field": "zone", "ref": 1, "kuluu": 1, "status": "match"}]
        code, _, _ = self.run_verb(result={"ok": True, "failed": [], "rows": rows})
        self.assertEqual(code, pd.EXIT_OK)


if __name__ == "__main__":
    unittest.main()
