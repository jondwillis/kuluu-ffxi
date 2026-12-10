"""Exercise scoped particle waits, comparisons and goldens through the paired adapters."""

import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive as drive
import pair_state as state
import reference_particle_census as census


PIN = next(iter(census.PINS.values()))
SIGNATURES = [[w0, w1] for _, w0, w1 in PIN["signatures"]]
PATHS = [
    f"particles.m_up.{generator}.{field}"
    for generator in ("up10", "up20")
    for field in ("running", "live")
]


def reference_row(generator, running=0, live=0, directory="m_up"):
    return {"id": generator, "directory": directory, "nodes": 1, "clones": 0,
            "instances": int(bool(running or live)), "running": running, "live_particles": live}


def kuluu_row(generator, emitting=0, live=0, directory=None, kind="routine"):
    return {"id": generator, "directory": directory, "kind": kind, "emitting": emitting,
            "live_particles": live}


class Reference(drive.Reference):
    def __init__(self):
        self.raw = {"sig": SIGNATURES, "root": 1, "rows": {}, "generators": 0}
        self.filters = []

    def call(self, cmd, args=None):
        if cmd == "state":
            return {"menu": "world"}
        self.filters.append(args["code"])
        return self.raw


class Kuluu(drive.Kuluu):
    def __init__(self):
        self.raw = {generator: {"status": "ok", "generators": []} for generator in ("up10", "up20")}
        self.ids = []

    def state(self):
        return {"menu": "world"}

    def query(self, name, *, id):
        if name != "particle_census":
            raise AssertionError(f"unexpected query {name!r}")
        self.ids.append(id)
        return self.raw[id]


class ParticleStateTest(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.object(state, "_default_menu_pin", side_effect=OSError("no window stamp")))
        self.enterContext(patch.object(state, "_default_particle_pin", return_value=PIN))
        self.enterContext(patch.object(drive.trial_timing, "record"))
        self.ref, self.kuluu = Reference(), Kuluu()
        self.pair = drive.Pair(self.ref, self.kuluu, sleep=self.quiet)

    def quiet(self, _seconds=0):
        self.ref.raw["rows"] = {}
        self.kuluu.raw["up10"]["generators"] = [kuluu_row("up10", 5, 5, directory="else", kind="zone")]
        self.kuluu.raw["up20"]["generators"] = []

    def active(self):
        self.ref.raw["rows"] = [
            reference_row("up10", running=1),
            reference_row("up10", live=3),
            reference_row("up20", running=1, live=2),
        ]
        self.kuluu.raw["up10"]["generators"] = [
            kuluu_row("up10", emitting=1),
            kuluu_row("up10", live=4, directory="m_up", kind="unlabelled"),
        ]
        self.kuluu.raw["up20"]["generators"] = [kuluu_row("up20", emitting=1, live=2)]

    def script(self, steps, pair=None):
        lines = []
        exit_code = drive.run_script(pair or self.pair, map(json.dumps, steps), emit=lines.append)
        return exit_code, [json.loads(line) for line in lines]

    def test_compare_uses_one_reference_read_and_each_kuluu_id(self):
        self.active()
        out = self.pair.compare(["menu", *PATHS], require_match=True)
        self.assertEqual(out, {"match": True, "paths": 5, "diffs": []})
        self.assertEqual(len(self.ref.filters), 1)
        self.assertIn('local filter = "m_up"', self.ref.filters[0])
        self.assertEqual(self.kuluu.ids, ["up10", "up20"])

    def test_absent_scoped_id_is_quiet_after_a_successful_census(self):
        self.ref.raw["rows"] = [reference_row("up10", 5, 5, directory="else")]
        self.kuluu.raw["up10"]["generators"] = [kuluu_row("up10", 5, 5, kind="actor")]
        for side in ("ref", "kuluu"):
            self.assertEqual(self.pair.side_values(side, PATHS), dict.fromkeys(PATHS, False))
        self.assertTrue(self.pair.compare(["menu"])["match"])
        self.assertEqual(self.kuluu.ids, ["up10", "up20"])

    def test_wait_compare_and_golden_then_replay_kuluu_alone(self):
        self.active()
        with TemporaryDirectory() as directory:
            name = "d1kl-quiet"
            code, report = self.script([
                {"do": "wait", "expr": f"{PATHS[0]} == true"},
                {"do": "compare", "paths": PATHS, "require_match": True},
                {"do": "sleep", "s": 1},
                {"do": "wait", "expr": f"{PATHS[1]}==false"},
                {"do": "golden", "name": name, "dir": directory, "paths": PATHS, "require_match": True},
            ])
            self.assertEqual(code, drive.EXIT_OK)
            self.assertTrue(report[-1]["golden"]["match"])
            golden = json.loads((Path(directory) / f"{name}.json").read_text())
            self.assertEqual(golden["ref"], dict.fromkeys(PATHS, False))
            self.assertEqual(golden["ref_missing"], [])
            replay = {"do": "golden", "name": name, "dir": directory, "require_match": True}
            kuluu_only = drive.Pair(None, self.kuluu)
            self.assertEqual(self.script([replay], kuluu_only)[0], drive.EXIT_OK)
            self.active()
            self.assertEqual(self.script([replay], kuluu_only)[0], drive.EXIT_MISMATCH)

    def test_failed_reference_never_records_quiet_golden(self):
        with TemporaryDirectory() as directory:
            step = {"do": "golden", "name": "quiet", "dir": directory, "paths": PATHS}
            for broken in ({"sig": [[0, 0]] * len(SIGNATURES)}, {"root": 0}, {"rows": None}):
                with self.subTest(broken=broken), patch.dict(self.ref.raw, broken):
                    code, report = self.script([step])
                    self.assertEqual(code, drive.EXIT_ERROR)
                    self.assertIn("reference particle census failed", report[0]["error"])
            with patch.object(state, "_default_particle_pin", side_effect=OSError("no stamp")):
                self.assertEqual(self.script([step])[0], drive.EXIT_ERROR)
            self.assertEqual(list(Path(directory).iterdir()), [])

    def test_failed_or_malformed_kuluu_probe_cannot_satisfy_wait(self):
        invalid = (
            {"status": "resources_unavailable", "generators": []},
            {"status": "ok"},
            {"status": "ok", "generators": [kuluu_row("up10", emitting=None)]},
        )
        pair = drive.Pair(None, self.kuluu)
        for broken in invalid:
            with self.subTest(broken=broken):
                self.kuluu.raw["up10"] = broken
                code, report = self.script([
                    {"do": "wait", "side": "kuluu", "timeout": 0.01, "expr": f"{PATHS[0]} == false"}
                ], pair)
                self.assertEqual(code, drive.EXIT_TIMEOUT)
                self.assertIn("particle census", report[0]["error"])


if __name__ == "__main__":
    unittest.main()
