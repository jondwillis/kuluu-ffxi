import struct
import tempfile
import unittest

import ak76_00e_packets as gen


class Ak76PacketTest(unittest.TestCase):
    def test_header_and_size(self):
        data = gen.packet('smoke', gen.POSITIONS[0])
        self.assertEqual(len(data), 96)
        self.assertEqual(struct.unpack_from('<H', data, 0)[0], 0x300E)

    def test_smoke_matches_the_w21_v1_actor(self):
        data = gen.packet('smoke', gen.POSITIONS[0])
        self.assertEqual(struct.unpack_from('<IH', data, 4), (17740776, 1000))
        self.assertEqual(data[10], 0x1F)
        self.assertEqual(data[52], 1)
        self.assertEqual(data[53:59], b'Turner')
        for got, want in zip(struct.unpack_from('<fff', data, 12), gen.POSITIONS[0]):
            self.assertAlmostEqual(got, want, places=3)
        self.assertEqual(struct.unpack_from('<HH', data, 48), (0, 2712))

    def test_long24_name_and_distinct_actors(self):
        ids = {struct.unpack_from('<H', gen.packet('long24', p, s), 8)[0] for s, p in enumerate(gen.POSITIONS)}
        self.assertEqual(ids, {1001, 1002, 1003})
        data = gen.packet('long24', gen.POSITIONS[1], 1)
        self.assertEqual(data[53:77], gen.LONG_NAME.encode())
        self.assertEqual(data[77], 0)

    def test_door_is_kind_two_with_dynamic_index(self):
        data = gen.packet('door', gen.POSITIONS[0])
        self.assertEqual(struct.unpack_from('<H', data, 48)[0], 2)
        self.assertEqual(struct.unpack_from('<IH', data, 4), (gen.unique_no(2033), 2033))
        self.assertGreaterEqual(2033, 0x700)

    def test_positions_are_in_view_range_and_names_bounded(self):
        self.assertTrue(all(gen.distance_ok(p) for p in gen.POSITIONS))
        self.assertFalse(gen.distance_ok((0.0, 0.0, 0.0)))
        with self.assertRaises(ValueError):
            gen.packet('smoke', gen.POSITIONS[0], name='x' * 25)

    def test_cli_writes_inject_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            gen.main(['smoke', '--out-dir', tmp])
            self.assertEqual(len(open(f'{tmp}/ak76-00e-smoke-0.bin', 'rb').read()), 100)


if __name__ == '__main__':
    unittest.main()
