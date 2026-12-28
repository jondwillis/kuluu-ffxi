import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("pointer_window", Path(__file__).parents[1] / "pointer_window.py")
pw = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pw)

B = (100, 50, 400, 300)


class PointerWindowTests(unittest.TestCase):
    def test_content_math(self):
        self.assertEqual(pw.content_rect(B, 28), (100, 78, 400, 272))
        self.assertEqual(pw.content_to_screen(B, (10, 5), 28), (110, 83))

    def test_edges_are_outermost_pixel(self):
        self.assertEqual(pw.edge_point(B, "left"), (100, 200))
        self.assertEqual(pw.edge_point(B, "right"), (499, 200))
        self.assertEqual(pw.edge_point(B, "top", 28), (300, 78))
        self.assertEqual(pw.edge_point(B, "bottom"), (300, 349))

    def test_rect_contains_is_half_open(self):
        self.assertTrue(pw.rect_contains(B, 100, 50))
        self.assertFalse(pw.rect_contains(B, 500, 100))

    def test_occluders(self):
        front = {"id": 1, "owner": "Other", "alpha": 1.0, "bounds": (0, 0, 200, 200)}
        mine = {"id": 2, "owner": "Me", "alpha": 1.0, "bounds": B}
        self.assertEqual(pw.occluders([front, mine], 2, (150, 100)), [front])
        self.assertEqual(pw.occluders([front, mine], 2, (300, 100)), [])
        ghost = dict(front, alpha=0.0)
        self.assertEqual(pw.occluders([ghost, mine], 2, (150, 100)), [])
        self.assertTrue(pw.occluders([front], 2, (300, 100))[0]["missing"])

    def test_coverage_points_span_the_content_area(self):
        pts = pw.coverage_points(B, 28)
        self.assertEqual(len(pts), 20)
        self.assertTrue(all(pw.rect_contains(pw.content_rect(B, 28), *p) for p in pts))
        covering = {"id": 1, "owner": "Other", "alpha": 1.0, "bounds": (400, 250, 200, 200)}
        mine = {"id": 2, "owner": "Me", "alpha": 1.0, "bounds": B}
        centre = (300, 200)
        self.assertEqual(pw.occluders([covering, mine], 2, centre), [])
        self.assertTrue(any(pw.occluders([covering, mine], 2, p) for p in pts))

    def test_target_is_the_largest_window(self):
        small = {"id": 1, "pid": 7, "layer": 0, "bounds": (0, 0, 80, 80)}
        big = {"id": 2, "pid": 7, "layer": 0, "bounds": B}
        self.assertEqual(pw.target_window([small, big], 7)["id"], 2)

    def test_only_the_full_display_dock_overlay_is_click_through(self):
        display = (0, 0, 1920, 1080)
        self.assertTrue(pw.click_through_overlay("Dock", 20, display, display))
        self.assertFalse(pw.click_through_overlay("Dock", 20, (600, 1000, 700, 80), display))
        self.assertFalse(pw.click_through_overlay("Other", 20, display, display))

    def test_crop_takes_offset_as_y_then_x(self):
        self.assertEqual(pw.crop_args((320.0, 67.0, 1280.0, 748.0), "o.png"),
                         ["sips", "--cropOffset", "67", "320", "-c", "748", "1280", "o.png"])

    def test_locked_drag_keeps_the_location_and_carries_deltas(self):
        events = pw.drag_events((10, 20), (110, 20), 10, locked=True)
        self.assertEqual({at for at, _ in events}, {(10, 20)})
        self.assertEqual(sum(d[0] for _, d in events), 100)
        self.assertEqual(pw.drag_events((10, 20), (110, 20), 10, locked=False)[-1][0], (110, 20))

    def test_interpolate_ends_at_target(self):
        pts = pw.interpolate((0, 0), (10, 20), 4)
        self.assertEqual(len(pts), 4)
        self.assertEqual(pts[-1], (10, 20))


if __name__ == "__main__":
    unittest.main()
