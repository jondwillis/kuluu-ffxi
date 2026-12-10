import importlib.util
from pathlib import Path
import struct
import unittest

spec = importlib.util.spec_from_file_location(
    "event_dat_flag_scan", Path(__file__).parents[1] / "event_dat_flag_scan.py")
scan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scan)

ACTOR = 0x01035070


def widths():
    fixed = [1] * 0xDA
    fixed[0x33] = 2
    fixed[0x94] = 6
    fixed[0x1C] = 3
    fixed[0x9D] = 23
    fixed[0x5F] = 18
    fixed[0xCA] = 0
    return scan.Widths({
        "fixed": fixed,
        "sub": {str(0x9D): {"0": 8, "2": 6, "7": 6, "8": 23, "9": 9},
                str(0x5F): {"0": 2, "2": 6}},
    })


def op94(value, actor=scan.EVENT_ENTITY):
    return bytes([0x94, value]) + struct.pack("<I", actor)


def goto(target):
    return bytes([0x01]) + struct.pack("<H", target)


def walk(code, refs=()):
    return scan.walk(bytes(code), 0, widths(), list(refs), ACTOR)


class WalkTests(unittest.TestCase):
    def test_set_then_clear_on_the_event_entity(self):
        code = op94(1) + bytes([0x1C, 0x10, 0x00]) + op94(0) + b"\x00"
        writes, stc, problems = walk(code)
        self.assertEqual(stc, {(9, "0x94", ACTOR, 0)})
        self.assertEqual(writes[0], ("0x94", ACTOR, 1))
        self.assertEqual(problems, set())

    def test_a_clear_without_a_set_and_a_second_clear_are_not_reported(self):
        code = op94(0) + op94(1) + op94(0) + op94(0) + b"\x00"
        _, stc, _ = walk(code)
        self.assertEqual(stc, {(12, "0x94", ACTOR, 6)})

    def test_entities_are_kept_apart(self):
        code = op94(1, 0x01035071) + op94(0) + b"\x00"
        _, stc, _ = walk(code)
        self.assertEqual(stc, set())

    def test_opcode_33_writes_the_event_entity(self):
        code = bytes([0x33, 0x01, 0x33, 0x00, 0x00])
        _, stc, _ = walk(code)
        self.assertEqual(stc, {(2, "0x33", ACTOR, 0)})

    def test_range_rect_miss_target_is_followed(self):
        # 0x82 <rect u32> <miss u16>: the hit side ends, the miss side clears.
        code = op94(1) + bytes([0x82, 0, 0, 0, 0]) + struct.pack("<H", 14) + b"\x00" + op94(0) + b"\x00"
        _, stc, _ = walk(code)
        self.assertEqual(stc, {(14, "0x94", ACTOR, 0)})

    def test_string_compare_follows_both_sides(self):
        # 0x9D 08: a match advances 23, a mismatch jumps to the u16 at +21.
        # The match side stops at 29; only the mismatch side reaches the clear.
        compare = bytes([0x9D, 0x08]) + bytes(19) + struct.pack("<H", 30)
        code = op94(1) + compare + b"\x00" + op94(0) + b"\x00"
        _, stc, _ = walk(code)
        self.assertEqual(stc, {(30, "0x94", ACTOR, 0)})

    def test_indexed_call_with_a_constant_index_returns(self):
        # 0x9D 07 <table u16> <index ref>: the callee clears and returns.
        table_at, callee = 16, 20
        call = bytes([0x9D, 0x07]) + struct.pack("<HH", table_at, 0x8000)
        code = bytearray(op94(1) + call + goto(13) + b"\x00")
        code += bytes(table_at - len(code)) + struct.pack("<H", 99) + struct.pack("<H", callee)
        code += op94(0) + b"\x1B"
        writes, stc, problems = walk(code, refs=[1])
        self.assertEqual(stc, {(callee, "0x94", ACTOR, 0)})
        self.assertNotIn("guessed-call-table", problems)

    def test_missing_sub_width_marks_the_walk_incomplete(self):
        code = bytes([0x5F, 0x09, 0x00])
        _, _, problems = walk(code)
        self.assertEqual(problems, {"no width for 0x5f sub 9"})

    def test_sub_widths_come_from_the_table(self):
        code = bytes([0x5F, 0x02, 0, 0, 0, 0]) + op94(1) + op94(0) + b"\x00"
        _, stc, problems = walk(code)
        self.assertEqual(stc, {(12, "0x94", ACTOR, 6)})
        self.assertEqual(problems, set())

    def test_zero_width_opcode_stops_the_path(self):
        code = op94(1) + bytes([0xCA]) + op94(0)
        _, stc, problems = walk(code)
        self.assertEqual(stc, set())
        self.assertEqual(problems, set())


class OperandTests(unittest.TestCase):
    def test_actor_operands_resolve_like_the_reference(self):
        self.assertEqual(scan.entity_of(0x7FFFFFF8, ACTOR), ACTOR)
        self.assertEqual(scan.entity_of(0x00000012, ACTOR), ACTOR)
        self.assertEqual(scan.entity_of(0x7FFFFFF0, ACTOR), "player")
        self.assertEqual(scan.entity_of(0x7FFFFFF1, ACTOR), "special:0x7ffffff1")
        self.assertEqual(scan.entity_of(0x0103506F, ACTOR), 0x0103506F)


class ContainerTests(unittest.TestCase):
    def test_parse_event_dat_reads_entries_references_and_data(self):
        data = b"\x94\x01\xf8\xff\xff\x7f\x00"
        block = struct.pack("<II", ACTOR, 2) + struct.pack("<HH", 0, 6) + struct.pack("<HH", 290, 0xFFFF)
        block += struct.pack("<II", 1, 77) + struct.pack("<I", len(data)) + data + b"\x00"
        raw = struct.pack("<II", 1, len(block)) + block
        [(actor, events, refs, code)] = scan.parse_event_dat(raw)
        self.assertEqual(actor, ACTOR)
        self.assertEqual(events, [(0, 290, 0), (1, 0xFFFF, 6)])
        self.assertEqual(refs, [77])
        self.assertEqual(code, data)

    def test_event_dat_file_ids_switch_at_the_threshold(self):
        self.assertEqual(scan.event_dat_file_id(53), 53 + 5820)
        self.assertEqual(scan.event_dat_file_id(263), 263 + 84735)


class CrossEventTests(unittest.TestCase):
    def test_only_pairs_across_different_events_are_kept(self):
        def ev(event, value, entity):
            return {"zone": 53, "event": event, "block": 0, "index": 1,
                    "writes": [{"pc": 0, "flag": "0x94", "entity": entity, "value": value}]}
        events = [ev(18, 1, "0x1"), ev(13, 0, "0x1"), ev(5, 1, "0x2"), ev(5, 0, "0x2")]
        pairs = scan.cross_event_pairs(events)
        self.assertEqual([p["entity"] for p in pairs], ["0x1"])


if __name__ == "__main__":
    unittest.main()
