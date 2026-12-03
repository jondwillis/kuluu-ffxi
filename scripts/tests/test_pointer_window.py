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

    def test_interpolate_ends_at_target(self):
        pts = pw.interpolate((0, 0), (10, 20), 4)
        self.assertEqual(len(pts), 4)
        self.assertEqual(pts[-1], (10, 20))


if __name__ == "__main__":
    unittest.main()
