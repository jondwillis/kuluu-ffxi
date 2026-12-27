"""A synthetic zone: a director walks an actor, then sends a more urgent request."""
import struct
import unittest

import event_dat_preempt_scan as scan
from event_dat_flag_scan import Widths

DIRECTOR, WALKER = 0x01000001, 0x01000002
WALK_TAG, URGENT_TAG = 1, 2
EVENT = 20


def request(op, priority, tag):
    return bytes([op, priority]) + struct.pack('<I', WALKER) + bytes([tag])


def hits(between, urgent_priority=8):
    fixed = [0] * 256
    for op, width in ((0x1C, 3), (0x27, 7), (0x28, 7), (0x29, 7), (0x2A, 6), (0x32, 3)):
        fixed[op] = width
    widths = Widths({'fixed': fixed, 'sub': {str(0x5A): {'0': 8, '1': 2}}})
    director = request(0x27, 11, WALK_TAG) + between + request(0x29, urgent_priority, URGENT_TAG) + b'\0'
    walk = b'\x5A\0' + bytes(6) + b'\x5A\x01\0'
    walker = b'\0' + walk + b'\0'
    blocks = [(DIRECTOR, [(0, EVENT, 0)], [], director),
              (WALKER, [(0, 1, 0), (1, 0xFFFF, 1), (2, 0xFFFF, 1 + len(walk))], [], walker)]
    return scan.Zone(1, blocks, widths, 0x5A).scan(EVENT)[1]


class PreemptScan(unittest.TestCase):
    def test_urgent_request_after_a_timed_wait_is_sequential(self):
        found = hits(b'\x1C\0\x80')
        self.assertEqual([h['class'] for h in found], ['sequential'])
        self.assertEqual((found[0]['walker'], found[0]['walk_tag'], found[0]['urgent_tag']),
                         (WALKER, WALK_TAG, URGENT_TAG))

    def test_waits_for_the_walk_clear_it(self):
        self.assertEqual(hits(b'\x2A\x0B' + struct.pack('<I', WALKER)), [])
        self.assertEqual(hits(request(0x29, 11, WALK_TAG)), [])

    def test_less_urgent_request_does_not_preempt(self):
        self.assertEqual(hits(b'', urgent_priority=11), [])


if __name__ == '__main__':
    unittest.main()
