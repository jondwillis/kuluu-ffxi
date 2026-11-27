import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("audio_event_log", Path(__file__).parents[1] / "audio-event-log.py")
log = importlib.util.module_from_spec(spec)
spec.loader.exec_module(log)


class AudioEventLogTests(unittest.TestCase):
    def test_reference_retains_ambiguous_candidates_and_cached_unknowns(self):
        events = log.normalize_reference([
            r"[sound] t=1000 open C:\sound\se000002.spw handle=10",
            r"[sound] t=1001 open C:\sound\se000003.spw handle=11",
            "[sound] t=1002 play buf=1 hash=abcd1234 vol=-298",
            "[sound] t=2000 play buf=2 hash=abcd1234 vol=-298",
            "[sound] t=3000 play buf=3 hash=ffffffff vol=-298",
            "[sound] t=3001 stop buf=3 hash=ffffffff vol=-298",
        ])
        self.assertEqual(events[0]["file_id"], {"kind": "sfx", "id": 2})
        self.assertEqual(events[2]["nearby_file_candidates"], [2, 3])
        self.assertEqual(events[3]["nearby_file_candidates"], [])
        self.assertEqual(events[3]["session_hash_candidates"], [2, 3])
        self.assertEqual(events[4]["session_hash_candidates"], [])
        self.assertEqual(events[5]["nearby_file_candidates"], [])
        self.assertTrue(all(event["identification"] == "unresolved" for event in events[2:]))

    def test_music_and_unknown_paths_do_not_seed_effect_candidates(self):
        events = log.normalize_reference([
            r"[sound] t=1000 open C:\music107.bgw handle=10",
            r"[sound] t=1001 open C:\unknown.spw handle=11",
            "[sound] t=1002 play buf=1 hash=00000001 bytes=32 rate=48000 ch=1",
        ])
        self.assertEqual(events[0]["file_id"], {"kind": "music", "id": 107})
        self.assertIsNone(events[1]["file_id"])
        self.assertEqual(events[2]["nearby_file_candidates"], [])
        self.assertEqual(events[2]["fields"]["hash"], "00000001")

    def test_enriched_phases_keep_request_identity_and_coordinates(self):
        lines = [
            '\x1b[35m2026-11-27T18:00:00Z TRACE audio::diagnostics: sound request diagnostic_schema=1 event_kind="sfx_request" ordinal=42 se_id=2 emitter=Some([1.0, 2.0, 3.0]) listener=None\x1b[0m',
            '2026-11-27T18:00:00.033Z TRACE audio::diagnostics: decoded sound spawned diagnostic_schema=1 event_kind="sfx_spawn" ordinal=42 se_id=2 selected_gain=1.0 output_gain=0.0',
            '2026-11-27T18:00:00.066Z TRACE audio::diagnostics: sound sink added diagnostic_schema=1 event_kind="sfx_sink_added" ordinal=42 se_id=2 empty=false',
        ]
        events = log.normalize_kuluu(lines)
        self.assertEqual([event["phase"] for event in events], ["sfx_request", "sfx_spawn", "sfx_sink_added"])
        self.assertEqual([event["fields"]["ordinal"] for event in events], [42] * 3)
        self.assertEqual(events[0]["fields"]["emitter"], "Some([1.0, 2.0, 3.0])")
        self.assertEqual(events[1]["fields"]["output_gain"], 0.0)
        self.assertFalse(events[2]["fields"]["empty"])
        self.assertAlmostEqual(events[2]["timestamp_ms"] - events[0]["timestamp_ms"], 66, places=3)

    def test_compact_or_unknown_records_do_not_become_played_events(self):
        events = log.normalize_kuluu([
            "INFO audio::sfx: sfx requested se_id=2 volume=1.0",
            'TRACE audio::diagnostics: diagnostic_schema=2 event_kind="future"',
        ])
        self.assertEqual([event["phase"] for event in events], ["compact_record", "unknown_diagnostic"])
        self.assertTrue(all("timestamp_ms" not in event for event in events))


if __name__ == "__main__":
    unittest.main()
