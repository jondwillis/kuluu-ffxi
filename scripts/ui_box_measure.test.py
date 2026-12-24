#!/usr/bin/env python3
"""Checks ui_box_measure.py on a synthetic frame with known edges."""

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

try:
    from PIL import Image, ImageDraw
except ImportError:
    Image = None


@unittest.skipIf(Image is None, 'Pillow is not installed')
class MeasureTest(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location('ui_box_measure', Path(__file__).with_name('ui_box_measure.py'))
        self.tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.tool)
        self.image = Image.new('RGB', (1280, 720), (40, 70, 30))
        draw = ImageDraw.Draw(self.image)
        draw.rectangle([100, 50, 219, 149], fill=(30, 30, 90))
        for top in (60, 76, 92):
            draw.rectangle([110, top, 159, top + 8], fill=(240, 240, 240))
        draw.rectangle([82, 62, 95, 69], fill=(200, 160, 110))

    def test_panel_box_is_exact(self):
        self.assertEqual(self.tool.panel_box(self.image, [60, 30, 260, 170]), [100, 50, 220, 150])

    def test_rows_give_pitch_cap_and_padding(self):
        rows = self.tool.measure_part(self.image, 'rows', [100, 55, 220, 110], True)
        self.assertEqual((rows['row_pitch'], rows['cap_height'], rows['text_left'], rows['text_width']), (16, 9, 110, 50))
        parts = {'panel': self.tool.measure_part(self.image, 'panel', [60, 30, 260, 170], False), 'rows': rows}
        self.assertEqual(self.tool.derived(parts), {'padding_left': 10, 'padding_top': 10})

    def test_cursor_box(self):
        self.assertEqual(self.tool.cursor_box(self.image, [70, 55, 100, 80]), [82, 62, 96, 70])

    def test_ratio_outside_tolerance_is_flagged(self):
        out = self.tool.ratios({'width': 100}, {'width': 130})
        self.assertEqual((out['width']['ratio'], out['width']['outside']), (1.3, True))

    def test_stored_reference_and_missing_kuluu_frame_are_reported(self):
        spec = {'windows': {'w': {'frame': 'f', 'ref_file': 'stored.png', 'parts': {
            'panel': {'kind': 'panel', 'ref': [60, 30, 260, 170]}}}}}
        with tempfile.TemporaryDirectory() as tmp:
            self.image.save(Path(tmp) / 'stored.png')
            row = self.tool.measure(spec, Path(tmp) / 'frames', ref_root=tmp)['w']
        self.assertEqual(row['measured']['ref']['panel']['box'], [100, 50, 220, 150])
        self.assertEqual((row['missing_frames'], row['unread']), (['kuluu'], ['kuluu:panel']))
        self.assertNotIn('not_detected', row)

    def test_window_filter_rejects_unknown_name(self):
        spec = {'windows': {'w': {'frame': 'f', 'parts': {}}}}
        with self.assertRaises(ValueError):
            self.tool.measure(spec, '.', only=['x'])
        self.assertEqual(list(self.tool.measure(spec, '.', only=['w'])), ['w'])


class CommittedSpecTest(unittest.TestCase):
    def test_marked_parts_carry_no_kuluu_box(self):
        path = Path(__file__).parent.parent / 'docs/ui-size-alignment-spec-implement-084c-w87-20261224.json'
        stale = [f'{name}:{part}' for name, window in json.loads(path.read_text())['windows'].items()
                 for part, cfg in window['parts'].items() if cfg['kind'] == 'marked' and 'kuluu' in cfg]
        self.assertEqual(stale, [])


if __name__ == '__main__':
    unittest.main()
