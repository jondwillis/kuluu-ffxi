import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import pair_audio
import pair_drive


def ref_play(hash="1234abcd", size=64, time=1):
    return f"[sound] t={time} play hash={hash} bytes={size}\n"


def kuluu_sink(id=2, empty="false"):
    return ('TRACE audio::diagnostics: sink added diagnostic_schema=1 '
            f'event_kind="sfx_sink_added" se_id={id} empty={empty}\n')


def kuluu_request(id=2):
    return f"INFO audio::sfx: sfx requested se_id={id} muted=true\n"


class State:
    def state(self):
        return {"zone": 139}


class AudioWindowTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        self.ref, self.kuluu = self.dir / "ref.log", self.dir / "kuluu.log"
        for path in (self.ref, self.kuluu):
            path.touch()

    def append(self, ref="", kuluu=""):
        for path, text in ((self.ref, ref), (self.kuluu, kuluu)):
            with path.open("a") as log:
                log.write(text)

    def marks(self, pair, action=("", ""), *, kuluu_mode="start", omit_post_health=False):
        logs, health, cue = {}, {}, {}
        if pair.ref:
            logs["ref"], health["ref"], cue["ref"] = str(self.ref), "1234abcd", "deadbeef"
        if pair.kuluu:
            logs["kuluu"], health["kuluu"], cue["kuluu"] = str(self.kuluu), 2, 3
        step = {"do": "audio", "phase": "calibrate", "logs": logs, "health": health,
                "cue": cue, "kuluu_mode": kuluu_mode}
        pair_drive.run_step(pair, step)
        positive = kuluu_sink() if kuluu_mode == "start" else kuluu_request()
        self.append(ref_play(), positive)
        pair_drive.run_step(pair, {"do": "audio", "phase": "start"})
        self.append(*action)
        pair_drive.run_step(pair, {"do": "audio", "phase": "end"})
        self.append(ref_play(), "" if omit_post_health else positive)
        pair_drive.run_step(pair, {"do": "audio", "phase": "verify"})

    def test_paired_compare_and_kuluu_only_golden(self):
        pair = pair_drive.Pair(State(), State())
        self.marks(pair, (ref_play("deadbeef") + ref_play("f00baaaa"),
                          kuluu_sink(3) + kuluu_sink(6) + kuluu_sink(9, empty="true")))
        self.assertEqual(pair.compare(["zone", "audio.start_count", "audio.cue_start_count"]),
                         {"match": True, "paths": 3, "diffs": []})
        ref_state = pair_drive.run_step(pair, {"do": "state", "path": "audio.starts", "side": "ref"})
        row = ref_state["state"]["ref"][0]
        self.assertEqual(row["fingerprint"], "deadbeef")
        self.assertEqual(row["identification"], "unresolved")
        self.assertNotIn("se_id", row)
        self.assertNotIn("timestamp_ms", row)
        golden = {"do": "golden", "name": "trove-cue", "paths": ["audio.cue_start_count"],
                  "dir": str(self.dir), "require_match": True}
        self.assertTrue(pair_drive.run_step(pair, golden)["golden"]["match"])
        playback = pair_drive.Pair(kuluu=State())
        self.marks(playback, ("", kuluu_sink(3)), omit_post_health=False)
        self.assertTrue(pair_drive.run_step(playback, golden)["golden"]["match"])

    def test_verified_quiet_window(self):
        pair = pair_drive.Pair(State(), State())
        self.marks(pair, (ref_play().replace("play", "stop"), kuluu_sink(3, empty="true")))
        for value in pair_drive.run_step(pair, {"do": "state", "path": "audio"})["state"].values():
            self.assertEqual(value["start_count"], 0)
            self.assertFalse(value["cue_start_present"])

    def test_request_mode_keeps_requests_separate(self):
        pair = pair_drive.Pair(State(), State())
        self.marks(pair, (ref_play("deadbeef"), kuluu_request(3)), kuluu_mode="request")
        result = pair_drive.run_step(pair, {"do": "state", "path": "audio"})["state"]
        self.assertEqual(result["ref"]["cue_start_count"], 1)
        self.assertEqual(result["kuluu"]["cue_request_count"], 1)
        self.assertNotIn("cue_start_count", result["kuluu"])
        self.assertEqual(result["kuluu"]["requests"], [{"se_id": 3, "muted": True}])

    def test_incomplete_or_absent_capture_fails_closed(self):
        pair = pair_drive.Pair(State(), State())
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "calibrate"):
            pair.compare(["audio.start_count"])
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "post-action"):
            self.marks(pair, omit_post_health=True)
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "complete window"):
            pair.compare(["audio.start_count"])
        self.ref.unlink()
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "cannot read audio log"):
            self.marks(pair)

    def test_present_request_cannot_calibrate_playback(self):
        capture = pair_audio.AudioCapture({"kuluu": self.kuluu}, {"kuluu": 2})
        self.append(kuluu=kuluu_request())
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "pre-action health cue"):
            capture.advance("start")

    def test_malformed_window_fails_closed(self):
        pair = pair_drive.Pair(State(), State())
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "no usable buffer fingerprint"):
            self.marks(pair, (ref_play("unknown"), kuluu_sink(3)))
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "no usable empty flag"):
            self.marks(pair, ("", kuluu_sink(3, empty="unknown")))

    def test_rotation_invalidates_marks(self):
        capture = pair_audio.AudioCapture({"ref": self.ref}, {"ref": "1234abcd"})
        self.ref.rename(self.dir / "old.log")
        self.ref.write_text(ref_play())
        with self.assertRaisesRegex(pair_audio.AudioUnavailable, "rotated"):
            capture.advance("start")

    def test_script_reports_unavailable_audio(self):
        pair = pair_drive.Pair(State(), State())
        output = []
        with patch.object(pair_drive.trial_timing, "record"):
            rc = pair_drive.run_script(pair, ['{"do":"compare","paths":["audio.start_count"]}'],
                                       emit=output.append)
        self.assertEqual(rc, pair_drive.EXIT_ERROR)
        result = json.loads(output[0])
        self.assertFalse(result["ok"])
        self.assertIn("calibrate", result["error"])


if __name__ == "__main__":
    unittest.main()
