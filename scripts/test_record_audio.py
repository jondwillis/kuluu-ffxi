import contextlib
import io
import json
import math
import os
import sys
import tempfile
import unittest
import wave

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capture_windows
import record_audio


def tone(frames, rate=48000, channels=2, amplitude=16384, frequency=None):
    frequency = frequency or max(1, rate // 4)
    samples = []
    for i in range(frames):
        value = int(amplitude * math.sin(2 * math.pi * frequency * i / rate))
        samples.extend([value] * channels)
    return samples


def silence(frames, channels=2):
    return [0] * (frames * channels)


def write_wav(path, samples, rate=48000, channels=2):
    data = bytearray()
    for value in samples:
        data.extend(int(value).to_bytes(2, "little", signed=True))
    with wave.open(str(path), "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(bytes(data))


class LevelAndEventTests(unittest.TestCase):
    def test_dbfs_floor_and_full_scale(self):
        self.assertEqual(record_audio.dbfs(0), record_audio.SILENCE_DBFS)
        self.assertEqual(record_audio.dbfs(1.0), 0.0)
        self.assertAlmostEqual(record_audio.dbfs(0.5), -6.02, places=2)

    def test_level_summary_of_silence(self):
        levels = record_audio.level_summary([0, 0, 0, 0], 2)
        self.assertEqual(levels, {"peak_dbfs": -120.0, "rms_dbfs": -120.0})

    def test_detect_events_uses_frame_offsets_and_merges_short_gaps(self):
        rate = 1000
        samples = silence(400, 2) + tone(100, rate, 2) + silence(20, 2) + tone(50, rate, 2) + silence(500, 2)
        events = record_audio.detect_events(samples, 2, rate, threshold_dbfs=-60, merge_gap_s=0.05, window_s=0.01)
        self.assertEqual(len(events), 1)
        event = events[0]
        self.assertEqual(event["start_sample"], 400)
        self.assertEqual(event["end_sample"], 570)
        self.assertAlmostEqual(event["duration_s"], 0.17, places=2)
        self.assertGreater(event["peak_dbfs"], -10.0)

    def test_detect_events_splits_long_gaps_and_keeps_short_clicks(self):
        rate = 1000
        samples = silence(100, 2) + tone(10, rate, 2) + silence(100, 2) + tone(10, rate, 2) + silence(100, 2)
        events = record_audio.detect_events(samples, 2, rate, threshold_dbfs=-60, merge_gap_s=0.05, window_s=0.01)
        self.assertEqual([(e["start_sample"], e["end_sample"]) for e in events], [(100, 110), (210, 220)])

    def test_detect_events_threshold_ignores_quiet_sound(self):
        rate = 1000
        quiet = tone(100, rate, 2, amplitude=10)
        self.assertEqual(record_audio.detect_events(silence(50, 2) + quiet, 2, rate, threshold_dbfs=-60), [])


class TimingTests(unittest.TestCase):
    def test_sample_time_maps_buffer_offsets(self):
        buffers = [{"sample_offset": 0, "samples": 100, "t_mono": 10.0},
                   {"sample_offset": 100, "samples": 100, "t_mono": 10.01}]
        self.assertAlmostEqual(record_audio.sample_time(buffers, 10000, 0), 10.0)
        self.assertAlmostEqual(record_audio.sample_time(buffers, 10000, 150), 10.015)
        self.assertAlmostEqual(record_audio.sample_time(buffers, 10000, 199), 10.0199)
        with self.assertRaises(ValueError):
            record_audio.sample_time(buffers, 10000, 250)

    def test_timing_summary_reports_gap_overlap_and_drift(self):
        rate = 1000
        buffers = [{"sample_offset": 0, "samples": 100, "t_mono": 1.0},
                   {"sample_offset": 100, "samples": 100, "t_mono": 1.12}]
        summary = record_audio.timing_summary(buffers, rate)
        self.assertAlmostEqual(summary["max_gap_s"], 0.02)
        self.assertAlmostEqual(summary["max_overlap_s"], 0.0)
        self.assertAlmostEqual(summary["drift_s"], 0.02)
        overlapping = [{"sample_offset": 0, "samples": 100, "t_mono": 1.0},
                       {"sample_offset": 100, "samples": 100, "t_mono": 1.08}]
        self.assertAlmostEqual(record_audio.timing_summary(overlapping, rate)["max_overlap_s"], 0.02)
        with self.assertRaises(ValueError):
            record_audio.timing_summary([], rate)

    def test_summarize_reads_wav_and_timestamps(self):
        rate = 1000
        frames = 500
        samples = silence(100, 2) + tone(200, rate, 2) + silence(200, 2)
        buffers = [{"sample_offset": start, "samples": 100, "t_mono": 50.0 + start / rate}
                   for start in range(0, frames, 100)]
        with tempfile.TemporaryDirectory() as d:
            write_wav(os.path.join(d, "audio.wav"), samples, rate, 2)
            with open(os.path.join(d, "timestamps.json"), "w") as handle:
                json.dump({"sample_rate": rate, "channels": 2, "bits": 16, "frames": frames,
                           "buffers": buffers}, handle)
            summary = record_audio.summarize(d, threshold_dbfs=-60, merge_gap_s=0.05, window_s=0.02)
        self.assertEqual(summary["frames"], frames)
        self.assertEqual(summary["sample_rate"], rate)
        self.assertEqual(summary["max_gap_s"], 0.0)
        self.assertEqual(len(summary["events"]), 1)
        event = summary["events"][0]
        self.assertEqual((event["start_sample"], event["end_sample"]), (100, 300))
        self.assertAlmostEqual(event["start_mono"], 50.1, places=3)
        self.assertAlmostEqual(event["end_mono"], 50.3, places=3)

    def test_summarize_rejects_empty_buffers_and_rate_mismatch(self):
        with tempfile.TemporaryDirectory() as d:
            write_wav(os.path.join(d, "audio.wav"), silence(100, 2), 1000, 2)
            with open(os.path.join(d, "timestamps.json"), "w") as handle:
                json.dump({"sample_rate": 1000, "channels": 2, "frames": 100, "buffers": []}, handle)
            with self.assertRaises(ValueError):
                record_audio.summarize(d)
            with open(os.path.join(d, "timestamps.json"), "w") as handle:
                json.dump({"sample_rate": 48000, "channels": 2, "frames": 100,
                           "buffers": [{"sample_offset": 0, "samples": 100, "t_mono": 1.0}]}, handle)
            with self.assertRaises(ValueError):
                record_audio.summarize(d)


class CaptureWindowsAudioTest(unittest.TestCase):
    def run_main(self, argv, write_audio=True):
        import unittest.mock as m
        fake = m.Mock(returncode=0)
        fake.wait.return_value = 0
        with tempfile.TemporaryDirectory() as d, \
             m.patch.object(capture_windows, "session_state", return_value=[]), \
             m.patch.object(capture_windows, "helper_binary", return_value="x"), \
             m.patch.object(capture_windows, "helper_lock"), \
             m.patch.object(capture_windows.subprocess, "Popen", return_value=fake), \
             m.patch.object(sys, "argv", ["c", "--out", d, "--audio", "--seconds", "1"] + argv), \
             contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            audio_dir = os.path.join(d, "audio")
            os.makedirs(audio_dir)
            if write_audio:
                write_wav(os.path.join(audio_dir, "audio.wav"), silence(200, 2), 1000, 2)
                with open(os.path.join(audio_dir, "timestamps.json"), "w") as handle:
                    json.dump({"sample_rate": 1000, "channels": 2, "frames": 200,
                               "buffers": [{"sample_offset": 0, "samples": 200, "t_mono": 5.0}]}, handle)
            code = 0
            try:
                capture_windows.main()
            except SystemExit as e:
                code = e.code
            with open(os.path.join(d, "capture.json")) as handle:
                doc = json.load(handle)
            return code, doc

    def test_audio_only_capture_writes_summary(self):
        code, doc = self.run_main([])
        self.assertEqual(code, 0)
        self.assertEqual(doc["captures"], {})
        self.assertEqual(doc["audio"]["frames"], 200)
        self.assertEqual(doc["audio"]["sample_rate"], 1000)

    def test_missing_audio_recording_fails(self):
        code, doc = self.run_main([], write_audio=False)
        self.assertEqual(code, 4)
        self.assertIn("error", doc["audio"])


if __name__ == "__main__":
    unittest.main()
