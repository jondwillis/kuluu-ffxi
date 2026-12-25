#!/usr/bin/env python3
"""Tests for scripts/reel.py."""
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reel  # noqa: E402

PNG = b"\x89PNG\r\n\x1a\n" + struct.pack(">I", 13) + b"IHDR" + struct.pack(">II", 1280, 720) + b"\x08\x02\x00\x00\x00"
JPEG = (b"\xff\xd8" + b"\xff\xe0" + struct.pack(">H", 4) + b"\x00\x00"
        + b"\xff\xc0" + struct.pack(">H", 11) + b"\x08" + struct.pack(">HH", 374, 640) + b"\x03\x01\x11\x00")


class ReelTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.root = self.base / "reel"
        reel.TRACKED = [self.base / "reel-shots.json"]
        reel.init(self.root)
        data = reel.load(self.root)
        data["shots"]["ice-cluster"] = {"title": "Ice", "what": "Ice cluster", "sides": ["kuluu", "reference"],
                                        "status": "planned", "takes": [], "stills": []}
        reel.save(self.root, data)

    def tearDown(self):
        reel.TRACKED = None
        self.tmp.cleanup()

    def burst(self, name, step, count=10, repeat=1):
        """A capture_keydrive.py burst directory: PNG frames with readback times `step` seconds apart.

        Each picture is written `repeat` times in a row, as a recorder does when the client draws slower.
        """
        directory = self.base / name
        directory.mkdir()
        frames = []
        for i in range(count):
            (directory / f"f{i:06d}.png").write_bytes(PNG + bytes([i // repeat]))
            frames.append({"file": f"f{i:06d}.png", "index": i, "readback_s": i * step})
        (directory / "timestamps.json").write_text(json.dumps({"frames": frames, "started_unix_s": 100.5}))
        return directory

    def window_capture(self, step=1 / 30, count=10):
        """A capture_windows.py output directory with one `ref` label of JPEG frames."""
        capture = self.base / "cap"
        (capture / "ref").mkdir(parents=True)
        frames = []
        for i in range(count):
            (capture / "ref" / f"f{i:06d}.jpg").write_bytes(JPEG + bytes([i]))
            frames.append({"file": f"f{i:06d}.jpg", "t_mono": 5000 + i * step, "t_wall": 100.0 + i * step})
        (capture / "ref" / "timestamps.json").write_text(json.dumps({"frames": frames, "frame_size": [640, 374]}))
        (capture / "capture.json").write_text(json.dumps({"captures": {"ref": {"frame_count": count}}}))
        return capture

    def test_init_makes_the_editor_layout_and_the_marker(self):
        for name in reel.DIRECTORIES:
            self.assertTrue((self.root / name).is_dir())
        self.assertTrue((self.root / ".metadata_never_index").exists())

    def test_image_size_reads_png_and_jpeg_headers(self):
        png, jpeg = self.base / "a.png", self.base / "a.jpg"
        png.write_bytes(PNG)
        jpeg.write_bytes(JPEG)
        self.assertEqual(tuple(reel.image_size(png)), (1280, 720))
        self.assertEqual(tuple(reel.image_size(jpeg)), (640, 374))

    def test_a_smooth_pair_is_video_and_records_the_sync_offset(self):
        sources = {"kuluu": self.burst("k", 1 / 30), **reel.capture_sides(self.window_capture())}
        record = reel.take(self.root, "ice-cluster", sources, kuluu_commit="abc1234", note="first")
        self.assertEqual({s: i["use"] for s, i in record["sides"].items()}, {"kuluu": "video", "reference": "video"})
        self.assertEqual(record["sides"]["kuluu"]["size"], [1280, 720])
        self.assertEqual(record["sync_offset_s"], {"kuluu": 0.5, "reference": 0.0})
        take_dir = self.root / "footage" / "ice-cluster" / record["take"]
        self.assertTrue((take_dir / "kuluu" / "f000009.png").exists())
        self.assertTrue((take_dir / "reference" / "frames.ffconcat").exists())
        self.assertEqual(json.loads((take_dir / "take.json").read_text())["identities"]["kuluu_commit"], "abc1234")
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "captured")
        self.assertTrue((self.base / "k" / "f000000.png").exists(), "a take copies unless --move is given")

    def test_a_slow_burst_is_kept_as_stills_with_the_reason(self):
        record = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("slow", 0.14)})
        side = record["sides"]["kuluu"]
        self.assertEqual(side["use"], "stills")
        self.assertIn("below 24", side["reasons"][0])
        self.assertIn("largest gap 140 ms", side["reasons"][1])
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "stills")

    def test_a_burst_is_timed_by_the_drawn_frame_not_by_its_late_readback(self):
        meta = {"frames": [{"client_elapsed_s": 5.0, "readback_s": 0.1}, {"client_elapsed_s": 5.033, "readback_s": 3.4}]}

        self.assertEqual(reel.frame_times(meta), [5.0, 5.033])

    def test_takes_of_one_day_get_rising_numbers(self):
        first = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("a", 1 / 30)})["take"]
        second = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("b", 1 / 30)})["take"]
        self.assertTrue(first.endswith("-01") and second.endswith("-02"))

    def test_concat_list_keeps_real_frame_durations(self):
        directory = self.base / "c"
        directory.mkdir()
        reel.write_concat(directory, ["f0.png", "f1.png", "f2.png"], [0.0, 0.05, 0.08])
        lines = (directory / "frames.ffconcat").read_text().splitlines()
        self.assertEqual(lines[:5], ["ffconcat version 1.0", "file 'f0.png'", "duration 0.050000",
                                     "file 'f1.png'", "duration 0.030000"])
        self.assertEqual(lines[-1], "file 'f2.png'")

    def test_stills_are_filed_under_the_shot_with_their_side(self):
        frame = self.base / "pair.png"
        frame.write_bytes(PNG)
        self.assertEqual(reel.still(self.root, "ice-cluster", [frame], side="reference"), ["reference__pair.png"])
        self.assertTrue((self.root / "stills" / "ice-cluster" / "reference__pair.png").exists())
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "stills")

    def test_repeated_pictures_do_not_count_toward_the_rate(self):
        slow = self.burst("slow", 1 / 36, count=72, repeat=3)
        side = reel.take(self.root, "ice-cluster", {"kuluu": slow})["sides"]["kuluu"]
        self.assertEqual((side["use"], side["new_pictures"]), ("stills", 24))
        self.assertGreater(side["fps"], 30)
        self.assertLess(side["content_fps"], 13)
        self.assertIn("new pictures a second", side["reasons"][0])
        held = reel.take(self.root, "ice-cluster", {"kuluu": slow}, static=True)
        self.assertEqual(held["sides"]["kuluu"]["use"], "video")
        listed = (self.root / "footage" / "ice-cluster" / held["take"] / "kuluu" / "frames.ffconcat").read_text()
        self.assertEqual(listed.count("duration"), 24)
        self.assertIn(f"duration {3 / 36:.6f}", listed)
        self.assertNotIn("f000001.png", listed)

    def test_shot_definitions_come_from_the_tracked_list_and_host_state_stays_local(self):
        reel.TRACKED[0].write_text(json.dumps({"shots": {
            "ice-cluster": {"title": "Ice, retitled", "what": "w", "sides": ["kuluu"]},
            "new-shot": {"title": "New", "what": "n", "sides": ["kuluu", "reference"]}}}))
        (self.base / "s.png").write_bytes(PNG)
        reel.still(self.root, "new-shot", [self.base / "s.png"])
        shots = reel.load(self.root)["shots"]
        self.assertEqual((shots["ice-cluster"]["title"], shots["new-shot"]["status"]), ("Ice, retitled", "stills"))
        path = reel.define({"third": {"title": "Third", "what": "t", "takes": [{"take": "x"}]}})
        tracked = json.loads(path.read_text())["shots"]
        self.assertEqual(sorted(tracked), ["ice-cluster", "new-shot", "third"])
        self.assertNotIn("takes", tracked["third"])
        self.assertNotIn("stills", json.dumps(tracked))

    def test_two_stills_of_one_name_are_both_kept_and_a_repeat_adds_no_entry(self):
        (self.base / "a").mkdir()
        (self.base / "b").mkdir()
        (self.base / "a" / "frame.png").write_bytes(PNG)
        (self.base / "b" / "frame.png").write_bytes(PNG + b"other")
        first = reel.still(self.root, "ice-cluster", [self.base / "a" / "frame.png"], side="kuluu", note="one")
        second = reel.still(self.root, "ice-cluster", [self.base / "b" / "frame.png"], side="kuluu")
        again = reel.still(self.root, "ice-cluster", [self.base / "a" / "frame.png"], side="kuluu", note="better")
        self.assertEqual((first, second, again), (["kuluu__frame.png"], ["kuluu__frame-2.png"], ["kuluu__frame.png"]))
        stills = reel.load(self.root)["shots"]["ice-cluster"]["stills"]
        self.assertEqual([(s["file"], s["note"]) for s in stills],
                         [("kuluu__frame.png", "better"), ("kuluu__frame-2.png", None)])
        self.assertEqual((self.root / "stills" / "ice-cluster" / "kuluu__frame-2.png").read_bytes(), PNG + b"other")

    def test_an_excerpt_files_only_its_seconds_and_shifts_the_start(self):
        record = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("long", 1 / 30, count=90)}, start=1.0, end=2.0)
        side = record["sides"]["kuluu"]
        self.assertEqual((side["frames"], side["first"], side["excerpt_s"]), (31, "f000030.png", [1.0, 2.0]))
        self.assertAlmostEqual(side["start_wall"], 101.5, places=3)
        filed = self.root / "footage" / "ice-cluster" / record["take"] / "kuluu"
        self.assertEqual(len(list(filed.glob("f*.png"))), 31)
        self.assertFalse((filed / "timestamps.json").exists())
        self.assertTrue((filed / "frames.ffconcat").exists())
        with self.assertRaises(SystemExit):
            reel.take(self.root, "ice-cluster", {"kuluu": self.base / "long"}, start=9.0)

    def test_drop_moves_a_take_or_still_to_rejected_and_resets_the_status(self):
        record = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("k", 1 / 30), "reference": self.burst("r", 1 / 30)})
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "captured")
        moved = reel.drop(self.root, "ice-cluster", take_id=record["take"])
        self.assertTrue((moved / "kuluu" / "f000000.png").exists())
        self.assertFalse((self.root / "footage" / "ice-cluster" / record["take"]).exists())
        shot = reel.load(self.root)["shots"]["ice-cluster"]
        self.assertEqual((shot["takes"], shot["status"]), ([], "planned"))
        (self.base / "s.png").write_bytes(PNG)
        reel.still(self.root, "ice-cluster", [self.base / "s.png"])
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "stills")
        self.assertTrue(reel.drop(self.root, "ice-cluster", still_file="s.png").exists())
        self.assertEqual(reel.load(self.root)["shots"]["ice-cluster"]["status"], "planned")
        with self.assertRaises(SystemExit):
            reel.drop(self.root, "ice-cluster", still_file="s.png")

    def test_encode_uses_the_concat_list_and_skips_stills(self):
        record = reel.take(self.root, "ice-cluster", {"kuluu": self.burst("k", 1 / 30)})
        side_dir = self.root / "footage" / "ice-cluster" / record["take"] / "kuluu"
        command = reel.ffmpeg_command(side_dir, record["sides"]["kuluu"], Path("out.mov"), "prores", 30)
        self.assertIn(str(side_dir / "frames.ffconcat"), command)
        self.assertIn(f"fps=30,{reel.COLOUR}", command)
        (side_dir / "frames.ffconcat").unlink()
        command = reel.ffmpeg_command(side_dir, record["sides"]["kuluu"], Path("out.mov"), "prores", 30)
        self.assertIn(str(side_dir / "f%06d.png"), command)

    def test_encode_names_the_cause_when_ffmpeg_does_not_run(self):
        with self.assertRaises(SystemExit) as stop:
            reel.encode(self.root, ffmpeg="no-such-ffmpeg-binary")
        self.assertIn("not on PATH", str(stop.exception.code))

    def test_an_unknown_shot_or_an_empty_directory_stops(self):
        with self.assertRaises(SystemExit):
            reel.take(self.root, "missing", {"kuluu": self.burst("k", 1 / 30)})
        (self.base / "empty").mkdir()
        with self.assertRaises(SystemExit):
            reel.measure(self.base / "empty")


if __name__ == "__main__":
    unittest.main()
