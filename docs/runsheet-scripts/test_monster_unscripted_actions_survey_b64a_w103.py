#!/usr/bin/env python3
"""Run: python3 docs/runsheet-scripts/test_monster_unscripted_actions_survey_b64a_w103.py"""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import monster_unscripted_actions_survey_b64a_w103 as m  # noqa: E402


def chunk(name, kind, body):
    body += b'\0' * (-len(body) % 16)
    return name + struct.pack('<I', kind | ((len(body) + 16) // 16) << 7) + b'\0' * 8 + body


def routine(name, *stages):
    """Stages are (opcode, reference name); each is three words."""
    body = b'\0' * 0x14 + struct.pack('<I', 0x30) + b'\0' * 8
    body += b''.join(struct.pack('<II4s', op | 3 << 8, 0, ref) for op, ref in stages)
    return chunk(name, m.ROUTINE, body + b'\0' * 4)


def generator(name, link, blend):
    blocks = struct.pack('<I', 0x01 | 9 << 8) + b'\0' * 29 + bytes([link]) + b'\0' * 2
    blocks += struct.pack('<IB3x', 0x1E | 2 << 8, blend)
    header = bytearray(0x80)
    struct.pack_into('<I', header, 0x74, 0x90)
    return chunk(name, m.GENERATOR, bytes(header) + blocks + b'\0' * 4)


class ActionsTest(unittest.TestCase):
    def setUp(self):
        self.dat = m.Dat(routine(b'init', (0x57, b'help')) + routine(b'sp00', (0x02, b'g000'), (0x03, b'stnm'))
                         + routine(b'help') + generator(b'g000', 0x0B, 0x48)
                         + chunk(b'sp00', m.CLIP, b'') + chunk(b'idl0', m.CLIP, b''))
        self.shared = m.Dat(routine(b'stnm', (0x29, b'none')))

    def test_reach_follows_generators_and_shared_calls(self):
        got = self.dat.reach(b'sp00', self.shared)
        self.assertTrue({'op:02', 'op:29', 'gen:link:0b', 'gen:blend:48', 'gen:s2:1e'} <= got)

    def test_special_roots_skip_generic_and_called_routines(self):
        self.assertEqual(m.special_roots(self.dat), [b'sp00'])

    def test_clip_no_routine_names_is_unattributed(self):
        self.assertEqual(m.orphan_clips(self.dat, {'sp', 'id'}), ['sp'])

    def test_classes(self):
        self.assertEqual(m.classify({'op:05'}, {'sp'}, [1]), 'c')
        self.assertEqual(m.classify(set(), {'sp'}, [1]), 'd')
        self.assertEqual(m.classify(set(), set(), [1]), 'b')
        self.assertEqual(m.classify(set(), set(), []), 'a')

    def test_cover_prefers_the_larger_gain(self):
        a = ('x', 1, 'routine', 'sp00', {'p'})
        b = ('y', 2, 'routine', 'sp00', {'p', 'q'})
        self.assertEqual(m.set_cover([a, b], {'p', 'q'}, 5), [(b, ['p', 'q'])])

    def test_file_bands_and_loop_kinds(self):
        self.assertEqual(m.banded(1500, m.NPC_BASES), 51795)
        self.assertEqual(m.banded(0x200, m.SKILL_BASES), 0x200 + 0xC1EF)
        self.assertEqual([m.loop_kind(v) for v in (0, 1, 4, 0x81)], ['loop0', 'loop1', 'loopn', 'loopbit7'])


if __name__ == '__main__':
    unittest.main()
