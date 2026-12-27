#!/usr/bin/env python3
"""Run: python3 docs/runsheet-scripts/test_title_scene_install_survey_b64a_w34.py"""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import title_scene_install_survey_b64a_w34 as t  # noqa: E402


def stage(opcode, name):
    return struct.pack('<BHBI', opcode, 3, 0, 0) + name


def chunk(name, stages):
    body = bytes(t.SCHEDULER_HEADER) + b''.join(stages) + bytes(4)
    body += bytes(-len(body) % 16)
    units = (t.CHUNK_HEADER + len(body)) // 16
    return name + struct.pack('<II', t.SCHEDULER_KIND | units << 7, 0) + bytes(4) + body


class TitleSceneTest(unittest.TestCase):
    def setUp(self):
        self.data = chunk(b'main', [stage(0x73, b'loop')]) + chunk(
            b'loop', [stage(0x3B, b'mov1'), stage(0xAF, b'\x01\0\0\0'), stage(0x3B, b'ex1c')])

    def test_every_movie_stage_names_the_chosen_movie(self):
        patched, names = t.one_scene(self.data, b'ex1c')
        self.assertEqual(names, [b'mov1', b'ex1c'])
        self.assertEqual(len(patched), len(self.data))
        self.assertNotIn(b'mov1', patched)
        self.assertEqual(patched.count(b'ex1c'), 2)
        self.assertIn(stage(0xAF, b'\x01\0\0\0'), patched)

    def test_unlisted_movie_is_refused(self):
        with self.assertRaises(ValueError):
            t.one_scene(self.data, b'zzzz')


if __name__ == '__main__':
    unittest.main()
