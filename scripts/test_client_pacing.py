#!/usr/bin/env python3
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import client_pacing


class Pacing(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        patch = mock.patch.object(client_pacing, 'ROOT', Path(self.temp.name) / 'pacing')
        patch.start()
        self.addCleanup(patch.stop)

    def test_a_slow_client_is_refused_and_a_fast_or_unknown_one_passes(self):
        client_pacing.record(9791, 'kuluu', 15)
        client_pacing.record('/tmp/kuluu-1.sock', 'kuluu', 60)
        self.assertIn('launched at 15 FPS and this capture needs 30', client_pacing.shortfall(9791, 30, 'burst'))
        self.assertIn('--timing', client_pacing.shortfall(9791, 30, 'burst'))
        self.assertIsNone(client_pacing.shortfall(9791, 15, 'burst'))
        self.assertIsNone(client_pacing.shortfall('/tmp/kuluu-1.sock', 60, 'burst'))
        self.assertIsNotNone(client_pacing.shortfall('/tmp/kuluu-1.sock', 120, 'burst'))
        self.assertIsNone(client_pacing.shortfall(4242, 30, 'burst'))

    def test_a_relaunch_replaces_the_record_and_require_exits(self):
        client_pacing.record(54300, 'reference', 15)
        with self.assertRaises(SystemExit) as raised:
            client_pacing.require([None, 54300], 30, 'motion_trace')
        self.assertIn('54300', str(raised.exception.code))
        client_pacing.record(54300, 'reference', 30)
        client_pacing.require([None, 54300], 30, 'motion_trace')

    def test_the_guard_can_be_switched_off(self):
        client_pacing.record(9791, 'kuluu', 10)
        with mock.patch.dict(os.environ, {'KULUU_PACING_GUARD': '0'}):
            self.assertIsNone(client_pacing.shortfall(9791, 30, 'burst'))


if __name__ == '__main__':
    unittest.main()
