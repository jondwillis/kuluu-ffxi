import asyncio
import hashlib
import io
import json
import os
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import lobby_provider as lp  # noqa: E402

FIXTURES = Path(__file__).resolve().parent / "lobby-provider"
SESSION = bytes(range(0x40, 0x50))
ACCOUNT = 1004


def upstream_entry(content_id, char_id, name, world="Upstream", tail=0x5A):
    """An upstream-looking 0x8c entry whose unknown chardata bytes are `tail`."""
    raw = bytearray([tail]) * lp.ENTRY_SIZE
    raw[0:0x2C] = bytes(0x2C)
    return lp.encode_entry({"content_id": content_id, "char_id": char_id, "status": 1, "flags": 0,
                            "name": name, "world_name": world, "race": 2, "face": 3, "zone": 0x1E6,
                            "equipment": [0x1000 + i for i in range(8)]}, bytes(raw))


def empty_entry(content_id):
    return lp.encode_entry({"content_id": content_id, "status": 1, "name": " "})


def c2s(command, size, fields=()):
    packet = lp.build(command, size)
    packet[lp.IDENT] = SESSION
    for offset, fmt, value in fields:
        if fmt == "s":
            lp.put_text(packet, offset, value)
        else:
            struct.pack_into(fmt, packet, offset, value)
    return bytes(packet)


def view():
    """A view connection that has sent one client packet, so it knows the session hash."""
    return {"hash": SESSION}


def fixture(**profile):
    profile.setdefault("roster", {})
    return lp.validate({"schema": lp.SCHEMA, "accounts": {"*": profile}})


class Envelope(unittest.TestCase):
    def test_seal_is_md5_over_packet_with_identifier_zeroed(self):
        packet = lp.build(0x20, 0x40)
        packet[0x30] = 7
        packet[lp.IDENT] = b"\xff" * 16
        out = lp.seal(packet)
        blank = bytearray(out)
        blank[0x0C:0x1C] = bytes(16)
        self.assertEqual(bytes(out[0x0C:0x1C]), hashlib.md5(bytes(blank)).digest())
        self.assertTrue(lp.sealed(out))
        out[0x30] ^= 1
        self.assertFalse(lp.sealed(out))

    def test_header(self):
        packet = lp.build(0x80000020, 0x20)
        self.assertEqual(lp.header(packet), (0x20, 0x20))
        self.assertIsNone(lp.header(b"\x03" + bytes(40)))

    def test_error_reply_layout(self):
        packet = lp.encode_error(0x139)
        self.assertEqual(struct.unpack_from("<IIII", packet, 0)[:3], (0x24, lp.IXFF, 0x04))
        self.assertEqual(len(packet), 0x24)
        self.assertEqual(struct.unpack_from("<I", packet, 0x20)[0], 0x139)
        self.assertTrue(lp.sealed(packet))

    def test_ok_reply_layout(self):
        packet = lp.encode_ok()
        self.assertEqual(struct.unpack_from("<III", packet, 0), (0x20, lp.IXFF, 0x03))
        self.assertTrue(lp.sealed(packet))


class RosterLayout(unittest.TestCase):
    def test_entry_field_offsets(self):
        template = bytes([0xEE]) * lp.ENTRY_SIZE
        raw = lp.encode_entry({"content_id": 0x11223344, "char_id": 0xABCDEF, "world_id": 2, "status": 1,
                               "flags": 0, "rename_required": True, "race_change": True, "name": "Renameme",
                               "world_name": "Kuluutwo", "race": 7, "face": 0x0105,
                               "equipment": [1, 2, 3, 4, 5, 6, 7, 8], "zone": 0x1F0}, template)
        self.assertEqual(len(raw), 0x8C)
        self.assertEqual(struct.unpack_from("<I", raw, 0x00)[0], 0x11223344)
        self.assertEqual(struct.unpack_from("<H", raw, 0x04)[0], 0xCDEF)
        self.assertEqual(raw[0x0B], 0xAB)
        self.assertEqual(struct.unpack_from("<H", raw, 0x06)[0], 2)
        self.assertEqual(struct.unpack_from("<H", raw, 0x08)[0], 1)
        self.assertEqual(raw[0x0A], 0x03)
        self.assertEqual(raw[0x0C:0x1C], b"Renameme" + bytes(8))
        self.assertEqual(raw[0x1C:0x2C], b"Kuluutwo" + bytes(8))
        self.assertEqual(struct.unpack_from("<H", raw, 0x2C)[0], 7)
        self.assertEqual(struct.unpack_from("<H", raw, 0x30)[0], 0x0105)
        self.assertEqual(list(struct.unpack_from("<8H", raw, 0x38)), [1, 2, 3, 4, 5, 6, 7, 8])
        self.assertEqual(raw[0x48], 0xF0)
        self.assertEqual(raw[0x4F], 0xEF)  # bit0 is zone bit 8; the other bits keep the template
        self.assertEqual(raw[0x49], 0xEE)  # unknown bytes keep the template
        self.assertEqual(raw[0x2E], 0xEE)

    def test_name_keeps_terminator(self):
        raw = lp.encode_entry({"name": "X" * 20})
        self.assertEqual(raw[0x0C:0x1C], b"X" * 15 + b"\0")

    def test_flag_bits_clear_independently(self):
        raw = lp.encode_entry({"flags": 0xF3, "rename_required": False})
        self.assertEqual(raw[0x0A], 0xF2)
        raw = lp.encode_entry({"race_change": False}, raw)
        self.assertEqual(raw[0x0A], 0xF0)

    def test_decode_round_trip(self):
        raw = upstream_entry(77, 0x010203, "Shadecheck")
        entry = lp.decode_entry(raw)
        self.assertEqual((entry["content_id"], entry["char_id"], entry["name"], entry["zone"]),
                         (77, 0x010203, "Shadecheck", 0x1E6))
        self.assertEqual(lp.encode_entry({}, raw), raw)

    def test_roster_packet(self):
        raws = [upstream_entry(1, 1, "A"), empty_entry(2)]
        packet = lp.encode_roster(raws)
        self.assertEqual(struct.unpack_from("<III", packet, 0), (0x20 + 2 * 0x8C, lp.IXFF, 0x20))
        self.assertEqual(struct.unpack_from("<I", packet, 0x1C)[0], 2)
        self.assertEqual(bytes(packet[0x20:0x20 + 0x8C]), raws[0])
        self.assertTrue(lp.sealed(packet))
        self.assertEqual([e["name"] for e in lp.decode_roster(packet)], ["A", " "])

    def test_roster_bound(self):
        lp.encode_roster([empty_entry(i) for i in range(16)])
        with self.assertRaises(ValueError):
            lp.encode_roster([empty_entry(i) for i in range(17)])

    def test_world_list_packet(self):
        packet = lp.encode_worlds([{"id": 1, "name": "Kuluuone"}, {"id": 2, "name": "Kuluutwo"}])
        self.assertEqual(struct.unpack_from("<IIII", packet, 0)[:3], (0x20 + 2 * 0x14, lp.IXFF, 0x23))
        self.assertEqual(struct.unpack_from("<I", packet, 0x1C)[0], 2)
        self.assertEqual(struct.unpack_from("<I", packet, 0x20 + 0x14)[0], 2)
        self.assertEqual(packet[0x20 + 0x14 + 4:0x20 + 0x28], b"Kuluutwo" + bytes(8))
        self.assertTrue(lp.sealed(packet))
        self.assertEqual(lp.decode_worlds(packet)[1], {"id": 2, "name": "Kuluutwo"})

    def test_login_good_rewrite_keeps_key(self):
        packet = lp.build(0x05, 0x28)
        struct.pack_into("<III", packet, 0x1C, 0xDEADBEEF, 0x0FFF, 0x000D)
        out = lp.rewrite_login_good(lp.seal(packet), expansions=0x2, features=None)
        self.assertEqual(struct.unpack_from("<III", out, 0x1C), (0xDEADBEEF, 0x2, 0x000D))
        self.assertTrue(lp.sealed(out))

    def test_data_list_layout(self):
        buf = lp.encode_data_list([{"content_id": 5, "char_id": 0x0A0B0C, "world_id": 2}])
        self.assertEqual(len(buf), 0x148)
        self.assertEqual(buf[0:2], b"\x03\x01")
        self.assertEqual(struct.unpack_from("<IHBB", buf, 16), (5, 0x0B0C, 2, 0x0A))
        self.assertEqual(lp.decode_data_list(buf), [{"content_id": 5, "char_id": 0x0A0B0C, "world_id": 2}])


class Profiles(unittest.TestCase):
    def upstream(self):
        return [lp.decode_entry(r) for r in (upstream_entry(10, 0x10, "Shadecheck"),
                                             upstream_entry(11, 0x11, "Second"), empty_entry(12))]

    def test_adds_go_after_live_and_before_empty(self):
        fx = fixture(roster={"add": [{"content_id": 900, "char_id": 0x900, "name": "Synth",
                                      "appearance_from": "@first", "rename_required": True}]})
        profile = lp.Profile(fx["accounts"]["*"], None)
        out = [lp.decode_entry(r) for r in profile.roster(self.upstream())]
        self.assertEqual([e["name"] for e in out], ["Shadecheck", "Second", "Synth", " "])
        synth = out[2]
        self.assertTrue(synth["rename_required"])
        self.assertEqual(synth["status"], 1)
        self.assertEqual(synth["raw"][lp.E_CHARDATA:], upstream_entry(10, 0x10, "x")[lp.E_CHARDATA:])

    def test_edits_world_and_removal(self):
        fx = lp.validate({"schema": lp.SCHEMA, "worlds": [{"id": 1, "name": "One"}, {"id": 2, "name": "Two"}],
                          "accounts": {"*": {"roster": {"edit": [{"match": "Second", "remove": True},
                                                                 {"match": "*", "world_id": 2}]}}}})
        profile = lp.Profile(fx["accounts"]["*"], fx["worlds"])
        out = [lp.decode_entry(r) for r in profile.roster(self.upstream())]
        self.assertEqual([(e["name"], e["world_name"]) for e in out], [("Shadecheck", "Two"), (" ", "")])

    def test_keep_upstream_false(self):
        fx = fixture(roster={"keep_upstream": False, "add": [{"content_id": 1, "char_id": 1, "name": "Only"}]})
        out = lp.Profile(fx["accounts"]["*"], None).roster(self.upstream())
        self.assertEqual([lp.decode_entry(r)["name"] for r in out], ["Only", " "])

    def test_roster_capped_at_sixteen(self):
        adds = [{"content_id": 1000 + i, "char_id": i + 1, "name": f"Synth{i}"} for i in range(20)]
        out = lp.Profile(fixture(roster={"add": adds})["accounts"]["*"], None).roster(self.upstream())
        self.assertEqual(len(out), 16)

    def test_data_list_mirrors_roster(self):
        fx = fixture(roster={"edit": [{"match": "Second", "remove": True}],
                             "add": [{"content_id": 900, "char_id": 0x900, "name": "Synth", "world_id": 1}]})
        profile = lp.Profile(fx["accounts"]["*"], None)
        profile.roster(self.upstream())
        upstream = [{"content_id": 10, "char_id": 0x10, "world_id": 0}, {"content_id": 11, "char_id": 0x11,
                    "world_id": 0}, {"content_id": 12, "char_id": 0, "world_id": 0}]
        self.assertEqual([e["content_id"] for e in profile.data_list(upstream)], [10, 900, 12])


class LocalAnswers(unittest.TestCase):
    def provider(self, **profile):
        provider = lp.Provider(fixture(**profile))
        provider.profile(None, view()).roster([lp.decode_entry(upstream_entry(10, 0x10, "Shadecheck"))])
        return provider

    def test_login_error(self):
        provider = self.provider(login={"error": 0x139})
        forward, reply = provider.answer_c2s(c2s(0x26, 0x98), {})
        self.assertIsNone(forward)
        self.assertEqual(struct.unpack_from("<I", reply, 0x20)[0], 0x139)

    def test_world_request_forwarded_and_reply_rewritten(self):
        provider = lp.Provider(lp.validate({"schema": lp.SCHEMA, "worlds": [{"id": 3, "name": "Three"}],
                                            "accounts": {"*": {}}}))
        packet = c2s(0x24, 0x2C)
        self.assertEqual(provider.answer_c2s(packet, {}), (packet, None))  # the server must count it
        upstream = lp.encode_worlds([{"id": 0x20, "name": "Trial"}])
        self.assertEqual(lp.decode_worlds(provider.rewrite_s2c(upstream, {})), [{"id": 3, "name": "Three"}])

    def test_name_check_and_register_create_a_roster_entry(self):
        provider = lp.Provider(lp.validate({
            "schema": lp.SCHEMA, "worlds": [{"id": 1, "name": "One"}, {"id": 2, "name": "Two"}],
            "accounts": {"*": {"replies": {"name_check": "ok", "register": "ok"},
                               "create": {"world_id": 1, "select_as": "Shadecheck"}}}}))
        profile = provider.profile(None, view())
        profile.roster([lp.decode_entry(upstream_entry(10, 0x10, "Shadecheck")), lp.decode_entry(empty_entry(12))])
        # Reference shapes: 0x22 is 0x60 bytes with the world name at +0x40; 0x21 is 0x90 with the info block.
        check = c2s(0x22, 0x60, [(0x1C, "<I", 12), (0x20, "s", "Newborn"), (0x40, "s", "Two")])
        forward, reply = provider.answer_c2s(check, {})
        self.assertIsNone(forward)
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        info = bytes(range(1, 0x61))
        register = bytearray(c2s(0x21, 0x90, [(0x1C, "<I", 12)]))
        register[0x30:0x90] = info
        forward, reply = provider.answer_c2s(bytes(register), {})
        self.assertIsNone(forward)
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        out = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster(
            [upstream_entry(10, 0x10, "Shadecheck"), empty_entry(12)]), view()))
        # The new row logs in as Shadecheck, so it carries Shadecheck's ids (Profile.wire_ids).
        self.assertEqual([(e["content_id"], e["char_id"], e["name"], e["world_id"], e["world_name"]) for e in out],
                         [(10, 0x10, "Shadecheck", 0, "Upstream"), (10, 0x10, "Newborn", 2, "Two")])
        self.assertEqual(out[1]["raw"][0x2C:0x8C], info)  # the info block goes back where the client read it
        self.assertEqual([e["content_id"] for e in profile.data_list(
            [{"content_id": 10, "char_id": 0x10, "world_id": 0}, {"content_id": 12, "char_id": 0, "world_id": 0}])],
            [10, 12])
        for sent in (12, 10):  # the fixture-side key, and the aliased id that the roster now carries
            select = c2s(0x07, 0x58, [(0x1C, "<I", sent), (0x24, "s", "Newborn")])
            forward, _ = provider.answer_c2s(select, {})
            self.assertEqual(struct.unpack_from("<I", forward, 0x1C)[0], 10)
            self.assertEqual(lp.text(forward[0x24:0x34]), "Shadecheck")

    def test_kuluu_shaped_create_uses_fixture_world(self):
        provider = lp.Provider(lp.validate({
            "schema": lp.SCHEMA, "worlds": [{"id": 1, "name": "One"}, {"id": 2, "name": "Two"}],
            "accounts": {"*": {"replies": {"name_check": "ok", "register": "ok"}, "create": {"world_id": 2}}}}))
        provider.profile(None, view()).roster([lp.decode_entry(upstream_entry(10, 0x10, "Shadecheck"))])
        provider.answer_c2s(c2s(0x22, 0x40, [(0x20, "s", "Kuluuborn")]), {})
        _, reply = provider.answer_c2s(c2s(0x21, 0x40, [(0x30, "B", 7), (0x3C, "B", 4)]), {})
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        out = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck")]), view()))
        created = out[1]
        self.assertEqual((created["content_id"], created["char_id"], created["name"], created["world_name"]),
                         (10, 0x10, "Kuluuborn", "Two"))  # select_as "@first": Shadecheck's ids
        self.assertEqual(created["race"], 7)
        self.assertEqual(created["raw"][0x38], 4)  # packet +0x3C lands at entry +0x38
        self.assertEqual(created["raw"][0x50], 0x5A)  # bytes past Kuluu's 0x10 info bytes keep the template

    def test_name_check_error_code(self):
        provider = lp.Provider(lp.validate({"schema": lp.SCHEMA, "accounts": {"*": {
            "replies": {"name_check": 313, "register": "ok"}}}}))
        _, reply = provider.answer_c2s(c2s(0x22, 0x60, [(0x20, "s", "Taken")]), {"hash": SESSION})
        self.assertEqual(struct.unpack_from("<I", reply, 0x20)[0], 313)
        self.assertEqual(provider.key_drift[SESSION], 2)  # 0x22 is one of the requests whose 0x04 steps

    def test_key_drift_per_local_answer(self):
        provider = self.provider(roster={"add": [{"content_id": 900, "char_id": 1, "name": "Synth"}]},
                                 replies={"rename": "ok", "select": 7, "delete": "ok"})
        conn = {}
        provider.answer_c2s(c2s(0x28, 0x44, [(0x1C, "<I", 900), (0x24, "s", "Other")]), conn)
        self.assertEqual(provider.key_drift[SESSION], 2)
        provider.answer_c2s(c2s(0x07, 0x58, [(0x1C, "<I", 900)]), conn)  # request steps, its 0x04 does not
        self.assertEqual(provider.key_drift[SESSION], 3)
        provider.rewrite_s2c(lp.seal(lp.build(0x05, 0x28)), conn)
        self.assertEqual(provider.key_drift[SESSION], 0)
        self.assertEqual(lp.key_steps(0x26, 0x05), 0)
        self.assertEqual(lp.key_steps(0x24, 0x04), 2)
        self.assertEqual(lp.key_steps(0x14, 0x04), 1)

    def test_select_alias_rewrites_ids_and_name(self):
        provider = self.provider(roster={"add": [{"content_id": 900, "char_id": 0x900, "name": "Synth",
                                                  "select_as": "Shadecheck"}]})
        packet = c2s(0x07, 0x58, [(0x1C, "<I", 900), (0x20, "<H", 0x900), (0x24, "s", "Synth"),
                                  (0x48, "<I", 0x55555555)])
        forward, reply = provider.answer_c2s(packet, {})
        self.assertIsNone(reply)
        self.assertEqual(struct.unpack_from("<I", forward, 0x1C)[0], 10)
        self.assertEqual(struct.unpack_from("<H", forward, 0x20)[0], 0x10)
        self.assertEqual(forward[0x24:0x34], b"Shadecheck" + bytes(6))
        self.assertEqual(forward[0x0C:0x1C], SESSION)  # LSB reads the session hash here
        self.assertEqual(forward[0x48:0x4C], b"\x55" * 4)

    def test_unowned_select_passes_through(self):
        provider = self.provider()
        packet = c2s(0x07, 0x58, [(0x1C, "<I", 10)])
        self.assertEqual(provider.answer_c2s(packet, {}), (packet, None))

    def test_select_error(self):
        provider = self.provider(roster={"add": [{"content_id": 900, "char_id": 1, "name": "Synth"}]},
                                 replies={"select": 7})
        forward, reply = provider.answer_c2s(c2s(0x07, 0x58, [(0x1C, "<I", 900)]), {})
        self.assertIsNone(forward)
        self.assertEqual(struct.unpack_from("<II", reply, 0x08)[0], 0x04)
        self.assertEqual(struct.unpack_from("<I", reply, 0x20)[0], 7)

    def test_rename_ok_updates_roster(self):
        provider = self.provider(roster={"add": [{"content_id": 900, "char_id": 1, "name": "Renameme",
                                                  "rename_required": True}]}, replies={"rename": "ok"})
        packet = c2s(0x28, 0x44, [(0x1C, "<I", 900), (0x20, "<H", 1), (0x24, "s", "Newname")])
        forward, reply = provider.answer_c2s(packet, {})
        self.assertIsNone(forward)
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        out = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck")]), view()))
        self.assertEqual([(e["name"], e["rename_required"]) for e in out],
                         [("Shadecheck", False), ("Newname", False)])

    def test_rename_reply_by_new_name_with_a_default(self):
        fx = lp.load_fixture(FIXTURES / "rename-required.json")
        provider = lp.Provider(fx, "127.0.0.1", (1, 1, 1, 1))
        conn = {}
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck")]), view())
        for name, code in (("Takenname", 313), ("Worlddown", 305)):
            forward, reply = provider.answer_c2s(c2s(0x28, 0x44, [(0x1C, "<I", 900201), (0x24, "s", name)]), conn)
            self.assertIsNone(forward)
            self.assertEqual((lp.header(reply), struct.unpack_from("<I", reply, 0x20)[0]), ((0x24, 0x04), code))
            self.assertTrue(lp.sealed(reply))
        _, reply = provider.answer_c2s(c2s(0x28, 0x44, [(0x1C, "<I", 900201), (0x24, "s", "Freshname")]), conn)
        self.assertEqual(lp.header(reply), (0x20, 0x03))

    def test_rename_reply_table_is_checked(self):
        for bad in ({"default": "ok"}, {"by_name": {"A": "maybe"}}, {"by_name": {"A": 313}, "other": 1}):
            with self.assertRaises(ValueError):
                lp.validate({"schema": lp.SCHEMA, "accounts": {"*": {"replies": {"rename": bad}}}})

    def test_world_pick_and_delete(self):
        provider = self.provider(roster={"add": [{"content_id": 900, "char_id": 1, "name": "Synth"}]},
                                 replies={"world_pick": "ok", "delete": "ok"})
        _, reply = provider.answer_c2s(c2s(0x2B, 0x44, [(0x1C, "<I", 900), (0x20, "<I", 2)]), {})
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        _, reply = provider.answer_c2s(c2s(0x14, 0x34, [(0x1C, "<I", 900)]), {})
        self.assertEqual(lp.header(reply), (0x20, 0x03))
        out = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck")]), view()))
        self.assertEqual([e["name"] for e in out], ["Shadecheck"])

    def test_account_profile_chosen_by_session(self):
        fx = lp.validate({"schema": lp.SCHEMA, "accounts": {
            str(ACCOUNT): {"login": {"error": 5}}, "*": {}}})
        provider = lp.Provider(fx)
        request = bytearray(28)
        request[0] = 0xA1
        struct.pack_into("<I", request, 1, ACCOUNT)
        request[12:28] = SESSION
        provider.note_data_c2s(bytes(request), {})
        forward, reply = provider.answer_c2s(c2s(0x26, 0x98), {})
        self.assertIsNone(forward)
        self.assertEqual(struct.unpack_from("<I", reply, 0x20)[0], 5)
        other = c2s(0x26, 0x98)
        other = other[:0x0C] + bytes(16) + other[0x1C:]
        self.assertEqual(provider.answer_c2s(other, {})[1], None)

    def test_star_fixture_gives_each_account_its_own_profile(self):
        provider = lp.Provider(fixture())
        first, second = provider.profile(1014), provider.profile(1015)
        self.assertIsNot(first, second)
        self.assertIs(first, provider.profile(1014))
        first.roster([lp.decode_entry(upstream_entry(10, 0x10, "Alpha"))])
        second.roster([lp.decode_entry(upstream_entry(20, 0x10, "Bravo"))])
        self.assertEqual([e["name"] for e in first.upstream.values()], ["Alpha"])
        self.assertEqual([e["name"] for e in second.upstream.values()], ["Bravo"])


def data_a1(account, ident):
    request = bytearray(28)
    request[0] = 0xA1
    struct.pack_into("<I", request, 1, account)
    request[12:28] = ident
    return bytes(request)


def with_hash(packet, ident):
    packet = bytearray(packet)
    packet[lp.IDENT] = ident
    return bytes(packet)


OTHERWORLD = 900101  # roster-states.json: added on world 2, select_as "@first"


class LsbOrder(unittest.TestCase):
    """LSB asks for the data 0xA1 only after the view 0x1F, so the account is unknown until the 0x20."""

    def select_otherworld(self, provider, conn, ident):
        packet = with_hash(c2s(0x07, 0x58, [(0x1C, "<I", OTHERWORLD), (0x24, "s", "Otherworld")]), ident)
        forward, reply = provider.answer_c2s(packet, conn)
        self.assertIsNone(reply)
        return struct.unpack_from("<I", forward, 0x1C)[0], lp.text(forward[0x24:0x34])

    def login_and_ask(self, provider, conn, ident):
        """0x26, its 0x05, then the 0x1F: all before any data 0xA1 names the account."""
        provider.answer_c2s(with_hash(c2s(0x26, 0x98), ident), conn)
        provider.rewrite_s2c(lp.seal(lp.build(0x05, 0x28)), conn)
        provider.answer_c2s(with_hash(c2s(0x1F, 0x2C), ident), conn)

    def test_view_1f_before_hash_is_known(self):
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        conn = {}
        self.login_and_ask(provider, conn, SESSION)
        self.assertIsNone(conn.get("account"))
        provider.note_data_c2s(data_a1(1010, SESSION), {})
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(14, 0x0E, "Surveythrr"), empty_entry(15)]), conn)
        self.assertEqual(conn.get("account"), 1010)  # resolved when the 0x20 passed, not at the 0x07
        self.assertEqual(self.select_otherworld(provider, conn, SESSION), (14, "Surveythrr"))

    def test_two_accounts_interleaved(self):
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        ref_hash, kul_hash = bytes(range(0x40, 0x50)), bytes(range(0x60, 0x70))
        ref, kul = {}, {}
        self.login_and_ask(provider, ref, ref_hash)
        self.login_and_ask(provider, kul, kul_hash)
        provider.note_data_c2s(data_a1(1010, ref_hash), {})
        provider.note_data_c2s(data_a1(1011, kul_hash), {})
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(14, 0x0E, "Surveythrr")]), ref)
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(24, 0x18, "Surveythrn")]), kul)
        self.assertEqual(self.select_otherworld(provider, kul, kul_hash), (24, "Surveythrn"))
        self.assertEqual(self.select_otherworld(provider, ref, ref_hash), (14, "Surveythrr"))

    def test_roster_seen_before_account_is_adopted(self):
        # A hash the data port names only after the 0x20: the roster moves to the account slot.
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        conn = {}
        self.login_and_ask(provider, conn, SESSION)
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(14, 0x0E, "Surveythrr")]), conn)
        provider.note_data_c2s(data_a1(1010, SESSION), {})
        self.assertEqual(self.select_otherworld(provider, conn, SESSION), (14, "Surveythrr"))
        self.assertNotIn(f"hash:{SESSION.hex()}", provider.profiles)

    def test_unresolved_sessions_do_not_share_a_roster(self):
        # Hashes that never match a data 0xA1 keep one Profile per session, never one shared "*".
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        one, two = bytes(range(0x40, 0x50)), bytes(range(0x60, 0x70))
        first, second = {}, {}
        self.login_and_ask(provider, first, one)
        self.login_and_ask(provider, second, two)
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(14, 0x0E, "Surveythrr")]), first)
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(24, 0x18, "Surveythrn")]), second)
        self.assertEqual(self.select_otherworld(provider, first, one), (14, "Surveythrr"))

    def test_profile_calls_log_account_and_slot(self):
        log = io.StringIO()
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"), log=log)
        conn = {}
        self.login_and_ask(provider, conn, SESSION)
        provider.note_data_c2s(data_a1(1010, SESSION), {})
        provider.rewrite_s2c(lp.encode_roster([upstream_entry(14, 0x0E, "Surveythrr")]), conn)
        self.select_otherworld(provider, conn, SESSION)
        records = [json.loads(line) for line in log.getvalue().splitlines()]
        slots = {r["via"]: (r["account"], r["slot"]) for r in records if r["ev"] == "profile"}
        self.assertEqual(slots["c2s 0x1f"], (None, f"hash:{SESSION.hex()}"))
        self.assertEqual(slots["s2c 0x20"], (1010, "1010"))
        self.assertEqual(slots["c2s 0x07"], (1010, "1010"))
        self.assertIn({"ev": "account", "via": "s2c 0x20", "account": 1010},
                      [{k: r[k] for k in ("ev", "via", "account")} for r in records if r["ev"] == "account"])
        self.assertTrue(any(r["ev"] == "rewrite" and r["cmd"] == "0x07" for r in records))


class Fixtures(unittest.TestCase):
    def test_shipped_fixtures_validate(self):
        paths = sorted(FIXTURES.glob("*.json"))
        self.assertTrue(paths)
        for path in paths:
            with self.subTest(path=path.name):
                fx = lp.load_fixture(path)
                self.assertTrue(fx.get("serves"))

    def test_fixture_replies_round_trip(self):
        upstream = lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck"), empty_entry(12)])
        for path in sorted(FIXTURES.glob("*.json")):
            with self.subTest(path=path.name):
                fx = lp.load_fixture(path)
                provider = lp.Provider(fx)
                roster = provider.rewrite_s2c(bytes(upstream), {})
                self.assertTrue(lp.sealed(roster))
                names = [e["name"] for e in lp.decode_roster(roster)]
                for add in fx["accounts"]["*"].get("roster", {}).get("add", []):
                    self.assertIn(add["name"], names)
                if fx.get("worlds"):
                    worlds = provider.rewrite_s2c(lp.encode_worlds([{"id": 0x20, "name": "Trial"}]), {})
                    self.assertTrue(lp.sealed(worlds))
                    self.assertEqual(lp.decode_worlds(worlds), fx["worlds"])

    def test_roster_states_fixture(self):
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        out = lp.decode_roster(provider.rewrite_s2c(
            lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck"), empty_entry(12)]), {}))
        self.assertEqual([(e["name"], e["world_name"], e["rename_required"], e["race_change"]) for e in out],
                         [("Shadecheck", "Kuluuone", False, False), ("Otherworld", "Kuluutwo", False, False),
                          ("Renameme", "Kuluuone", True, False), ("Racechange", "Kuluuone", False, True),
                          (" ", "", False, False)])  # the upstream empty slot stays for Create Character
        self.assertEqual(out[0]["equipment"], out[1]["equipment"])  # appearance_from "@first"

    def test_invalid_fixtures(self):
        bad = [
            {"schema": "x", "accounts": {"*": {}}},
            {"schema": lp.SCHEMA, "accounts": {}},
            {"schema": lp.SCHEMA, "accounts": {"bob": {}}},
            {"schema": lp.SCHEMA, "accounts": {"*": {"roster": {"add": [{"name": "X"}]}}}},
            {"schema": lp.SCHEMA, "accounts": {"*": {"roster": {"edit": [{"world_id": 1}]}}}},
            {"schema": lp.SCHEMA, "accounts": {"*": {"replies": {"rename": "maybe"}}}},
            {"schema": lp.SCHEMA, "worlds": [{"id": 1, "name": "A"}],
             "accounts": {"*": {"roster": {"add": [{"content_id": 1, "char_id": 1, "name": "X", "world_id": 2}]}}}},
            {"schema": lp.SCHEMA, "accounts": {"*": {"replies": {"name_check": "ok"}}}},
            {"schema": lp.SCHEMA, "worlds": [{"id": 1, "name": "A"}], "accounts": {"*": {"create": {"world_id": 2}}}},
            {"schema": lp.SCHEMA, "accounts": {"*": {"create": {"colour": 1}}}},
        ]
        for case in bad:
            with self.subTest(case=json.dumps(case)):
                with self.assertRaises((ValueError, KeyError)):
                    lp.validate(case)


class FakeUpstream:
    """A stand-in trial lobby: auth echo, a data 0x03 list, and view replies."""

    def __init__(self):
        self.view_seen = []
        self.servers = []
        self.key = 0  # LSB's lobby key counter, counted as view_session.cpp does

    async def start(self):
        for handler in (self.auth, self.data, self.view, self.auth):
            self.servers.append(await asyncio.start_server(handler, "127.0.0.1", 0))
        return tuple(s.sockets[0].getsockname()[1] for s in self.servers)

    async def close(self):
        for server in self.servers:
            server.close()
            await server.wait_closed()

    async def auth(self, reader, writer):
        while data := await reader.read(4096):
            writer.write(data[::-1])
            await writer.drain()
        writer.close()

    async def data(self, reader, writer):
        while data := await reader.read(4096):
            if data[0] == 0xA1:
                buf = bytearray(lp.encode_data_list([{"content_id": 10, "char_id": 0x10, "world_id": 0}]))
                buf[2:6] = b"\x01\x02\x03\x04"
                # Split the list over two writes to test reassembly.
                writer.write(bytes(buf[:100]))
                await writer.drain()
                await asyncio.sleep(0.01)
                writer.write(bytes(buf[100:]) + b"\x02tail")
                await writer.drain()
        writer.close()

    async def view(self, reader, writer):
        try:
            while True:
                head = await reader.readexactly(4)
                size = struct.unpack("<I", head)[0]
                packet = head + await reader.readexactly(size - 4)
                command = struct.unpack_from("<I", packet, 8)[0]
                self.view_seen.append(packet)
                self.key += lp.key_steps(command)
                if command == 0x26:
                    reply = lp.build(0x05, 0x28)
                    struct.pack_into("<III", reply, 0x1C, 0x12345678, 0x0FFF, 0x1)
                    self.key = 0x12345678 + 1  # view_session.cpp:569 seeds the counter from 0x05 +0x1C plus one
                elif command == 0x1F:
                    reply = bytes(lp.encode_roster([upstream_entry(10, 0x10, "Shadecheck"), empty_entry(12)]))
                elif command == 0x24:
                    reply = lp.encode_worlds([{"id": 0x20, "name": "Trial"}])
                elif command == 0x07:
                    reply = lp.build(0x0B, 0x48)
                    struct.pack_into("<I", reply, 0x1C, struct.unpack_from("<I", packet, 0x1C)[0])
                    reply[0x24:0x34] = packet[0x24:0x34]
                    struct.pack_into("<IIII", reply, 0x38, 0x0100007F, 54230, 0x0100007F, 54002)
                    # Not a real field: the counter after this 0x0B steps it, which seeds the map key.
                    struct.pack_into("<I", reply, 0x20, (self.key + 1) & 0xFFFFFFFF)
                else:
                    continue
                self.key += lp.key_steps(0, struct.unpack_from("<I", reply, 8)[0])
                writer.write(bytes(lp.seal(reply)))
                await writer.drain()
        except (asyncio.IncompleteReadError, ConnectionError):
            writer.close()


async def read_ixff(reader):
    head = await reader.readexactly(4)
    return head + await reader.readexactly(struct.unpack("<I", head)[0] - 4)


class ClientKey:
    """The client side of the key counter: every request sent and every reply received."""

    def __init__(self):
        self.value = 0
        self.request = None

    def sent(self, packet):
        self.request = lp.header(packet)[1]
        self.value += lp.key_steps(self.request)

    def got(self, packet):
        command = lp.header(packet)[1]
        if command == 0x05:
            self.value = struct.unpack_from("<I", packet, 0x1C)[0] + 1
        else:
            self.value += lp.key_steps(self.request, command) - lp.key_steps(self.request)


class Loopback(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.upstream = FakeUpstream()
        ports = await self.upstream.start()
        fx = lp.load_fixture(FIXTURES / "rename-required.json")
        fx["worlds"] = [{"id": 1, "name": "One"}]
        fx["accounts"]["*"]["replies"].update(name_check="ok", register="ok")
        self.provider = lp.Provider(fx, "127.0.0.1", ports)
        await self.provider.start((0, 0, 0, 0))
        self.ports = dict(zip(lp.PORT_NAMES, self.provider.ports()))
        self.writers = []

    async def asyncTearDown(self):
        for writer in self.writers:
            writer.close()
        await self.provider.close()
        await self.upstream.close()

    async def connect(self, kind):
        reader, writer = await asyncio.open_connection("127.0.0.1", self.ports[kind])
        self.writers.append(writer)
        if kind == "view":
            self.view_reader = reader
        return reader, writer

    async def test_auth_and_search_pass_bytes_through(self):
        for kind in ("auth", "search"):
            reader, writer = await self.connect(kind)
            payload = b"\x16\x03\x01\x02\x00" + bytes(range(64))  # a TLS-record-like prefix
            writer.write(payload)
            await writer.drain()
            self.assertEqual(await asyncio.wait_for(reader.readexactly(len(payload)), 5), payload[::-1])

    async def test_session_roster_select_rename(self):
        data_reader, data_writer = await self.connect("data")
        view_reader, view_writer = await self.connect("view")

        view_writer.write(c2s(0x26, 0x98))
        await view_writer.drain()
        key = await asyncio.wait_for(read_ixff(view_reader), 5)
        self.assertEqual(lp.header(key), (0x28, 0x05))
        self.assertEqual(struct.unpack_from("<I", key, 0x1C)[0], 0x12345678)
        self.assertTrue(lp.sealed(key))

        request = bytearray(28)
        request[0] = 0xA1
        struct.pack_into("<I", request, 1, ACCOUNT)
        request[12:28] = SESSION
        data_writer.write(bytes(request))
        await data_writer.drain()
        listing = await asyncio.wait_for(data_reader.readexactly(0x148 + 5), 5)
        self.assertEqual([e["content_id"] for e in lp.decode_data_list(listing[:0x148])], [10, 900201])
        self.assertEqual(listing[2:6], b"\x01\x02\x03\x04")  # upstream bytes outside the entries survive
        self.assertEqual(listing[0x148:], b"\x02tail")

        view_writer.write(c2s(0x1F, 0x2C))
        await view_writer.drain()
        roster = await asyncio.wait_for(read_ixff(view_reader), 5)
        self.assertTrue(lp.sealed(roster))
        entries = lp.decode_roster(roster)
        self.assertEqual([(e["name"], e["rename_required"]) for e in entries],
                         [("Shadecheck", False), ("Renameme", True), (" ", False)])

        view_writer.write(c2s(0x28, 0x44, [(0x1C, "<I", 900201), (0x24, "s", "Freshname")]))
        await view_writer.drain()
        self.assertEqual(lp.header(await asyncio.wait_for(read_ixff(view_reader), 5)), (0x20, 0x03))

        view_writer.write(c2s(0x07, 0x58, [(0x1C, "<I", 900201), (0x24, "s", "Freshname")]))
        await view_writer.drain()
        handoff = await asyncio.wait_for(read_ixff(view_reader), 5)
        self.assertEqual(lp.header(handoff), (0x48, 0x0B))
        self.assertEqual(struct.unpack_from("<I", handoff, 0x1C)[0], 10)
        self.assertEqual(struct.unpack_from("<IIII", handoff, 0x38), (0x0100007F, 54230, 0x0100007F, 54002))
        self.assertTrue(lp.sealed(handoff))

        commands = [struct.unpack_from("<I", p, 8)[0] for p in self.upstream.view_seen]
        # The 0x28 rename never reached the server; one padding 0x24 replaced its two key steps.
        self.assertEqual(commands, [0x26, 0x1F, 0x24, 0x07])
        self.assertEqual(self.upstream.view_seen[-1][0x24:0x34], b"Shadecheck" + bytes(6))

    async def exchange(self, key, reader, writer, packet):
        key.sent(packet)
        writer.write(packet)
        await writer.drain()
        reply = await asyncio.wait_for(read_ixff(reader), 5)
        key.got(reply)
        return reply

    async def test_key_counter_matches_after_rename_and_create(self):
        _, view_writer = await self.connect("view")
        view_reader = self.view_reader
        key = ClientKey()
        await self.exchange(key, view_reader, view_writer, c2s(0x26, 0x98))
        worlds = await self.exchange(key, view_reader, view_writer, c2s(0x24, 0x2C))
        self.assertEqual(lp.decode_worlds(worlds), [{"id": 1, "name": "One"}])
        await self.exchange(key, view_reader, view_writer, c2s(0x1F, 0x2C))
        await self.exchange(key, view_reader, view_writer,
                            c2s(0x28, 0x44, [(0x1C, "<I", 900201), (0x24, "s", "Freshname")]))
        await self.exchange(key, view_reader, view_writer,
                            c2s(0x22, 0x60, [(0x1C, "<I", 12), (0x20, "s", "Newborn"), (0x40, "s", "One")]))
        await self.exchange(key, view_reader, view_writer, c2s(0x21, 0x90, [(0x1C, "<I", 12), (0x30, "<H", 3)]))
        roster = await self.exchange(key, view_reader, view_writer, c2s(0x1F, 0x2C))
        self.assertEqual([(e["name"], e["content_id"]) for e in lp.decode_roster(roster)],
                         [("Shadecheck", 10), ("Freshname", 10), ("Newborn", 10)])
        handoff = await self.exchange(key, view_reader, view_writer,
                                      c2s(0x07, 0x58, [(0x1C, "<I", 10), (0x24, "s", "Newborn")]))
        self.assertEqual(lp.header(handoff), (0x48, 0x0B))
        self.assertEqual(struct.unpack_from("<I", handoff, 0x20)[0], key.value)
        commands = [struct.unpack_from("<I", p, 8)[0] for p in self.upstream.view_seen]
        self.assertEqual(commands, [0x26, 0x24, 0x1F, 0x24, 0x24, 0x24, 0x1F, 0x07])
        self.assertTrue(all(p[0x0C:0x1C] == SESSION for p in self.upstream.view_seen))


class LsbOrderUpstream(FakeUpstream):
    """Data and view in LSB order: a data 0xFE names the hash; the view 0x1F makes the data port send 0x01.

    The client answers 0x01 with 0xA1. Only then does the server send the data 0x03 list and the view 0x20.
    """

    def __init__(self, rosters):
        super().__init__()
        self.rosters = rosters  # account -> upstream roster entries; LSB sets content id == char id
        self.pending = {}  # account -> charid of the map session that the 0x0B prepared
        self.data_writers = {}  # session hash -> data writer
        self.accounts = {}  # session hash -> future account from the 0xA1

    def account_for(self, ident):
        return self.accounts.setdefault(ident, asyncio.get_running_loop().create_future())

    async def data(self, reader, writer):
        while data := await reader.read(4096):
            ident = bytes(data[12:28])
            if data[0] == 0xFE:
                self.data_writers[ident] = writer
            elif data[0] == 0xA1:
                self.account_for(ident).set_result(struct.unpack_from("<I", data, 1)[0])
        writer.close()

    async def view(self, reader, writer):
        try:
            while True:
                packet = await read_ixff(reader)
                command = struct.unpack_from("<I", packet, 8)[0]
                ident = bytes(packet[lp.IDENT])
                self.view_seen.append(packet)
                if command == 0x26:
                    reply = lp.build(0x05, 0x28)
                elif command == 0x1F:
                    data_writer = self.data_writers[ident]
                    data_writer.write(b"\x01" + bytes(4))
                    await data_writer.drain()
                    account = await asyncio.wait_for(self.account_for(ident), 5)
                    entries = self.rosters[account]
                    data_writer.write(lp.encode_data_list(
                        [{"content_id": lp.decode_entry(e)["content_id"], "char_id": lp.decode_entry(e)["char_id"]}
                         for e in entries]))
                    await data_writer.drain()
                    reply = bytes(lp.encode_roster(entries))
                elif command == 0x24:
                    reply = lp.encode_worlds([{"id": 0x20, "name": "Trial"}])
                elif command == 0x07:
                    reply = self.select(packet, self.account_for(ident).result())
                    if reply is None:
                        writer.close()  # view_session.cpp closes the socket on a mismatched name
                        return
                else:
                    continue
                writer.write(bytes(lp.seal(reply)))
                await writer.drain()
        except (asyncio.IncompleteReadError, ConnectionError):
            writer.close()

    def select(self, packet, account):
        """LSB 73e01519: 0x07 +0x1C is the charid, +0x24 the name; the 0x0B names the charid and its DB name.

        data_session.cpp 0xA2 also inserts the accounts_sessions row that the map 0x00A must match by charid.
        """
        charid = struct.unpack_from("<I", packet, 0x1C)[0]
        name = lp.text(packet[0x24:0x24 + 15])
        owned = {lp.decode_entry(e)["char_id"]: lp.decode_entry(e)["name"] for e in self.rosters[account]}
        if owned.get(charid) != name:
            return None
        self.pending[account] = charid
        reply = lp.build(0x0B, 0x48)
        struct.pack_into("<II", reply, 0x1C, charid, charid & 0xFFFF)
        lp.put_text(reply, 0x24, name)
        return reply


class LsbOrderLoopback(unittest.IsolatedAsyncioTestCase):
    """Two clients at once through the proxy, each selecting Otherworld after the LSB-ordered roster."""

    async def asyncSetUp(self):
        self.upstream = LsbOrderUpstream({1010: [upstream_entry(14, 0x0E, "Surveythrr"), empty_entry(16)],
                                          1011: [upstream_entry(24, 0x18, "Surveythrn"), empty_entry(26)]})
        ports = await self.upstream.start()
        self.log = io.StringIO()
        self.provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"), "127.0.0.1", ports, self.log)
        await self.provider.start((0, 0, 0, 0))
        self.ports = dict(zip(lp.PORT_NAMES, self.provider.ports()))
        self.writers = []

    async def asyncTearDown(self):
        for writer in self.writers:
            writer.close()
        await self.provider.close()
        await self.upstream.close()

    async def connect(self, kind):
        reader, writer = await asyncio.open_connection("127.0.0.1", self.ports[kind])
        self.writers.append(writer)
        return reader, writer

    async def client(self, account, ident):
        data_reader, data_writer = await self.connect("data")
        view_reader, view_writer = await self.connect("view")
        data_writer.write(b"\xfe" + bytes(11) + ident)  # as host/lsb_login.c opens the data connection
        await data_writer.drain()
        return {"account": account, "ident": ident, "data": (data_reader, data_writer),
                "view": (view_reader, view_writer)}

    async def send_view(self, client, packet):
        reader, writer = client["view"]
        writer.write(with_hash(packet, client["ident"]))
        await writer.drain()
        return reader

    async def answer_01(self, client):
        reader, writer = client["data"]
        self.assertEqual((await asyncio.wait_for(reader.readexactly(5), 5))[0], 0x01)
        writer.write(data_a1(client["account"], client["ident"]))
        await writer.drain()
        await asyncio.wait_for(reader.readexactly(lp.DATA_LIST_SIZE), 5)

    async def test_two_clients_select_otherworld_in_lsb_order(self):
        ref = await self.client(1010, bytes(range(0x40, 0x50)))
        kul = await self.client(1011, bytes(range(0x60, 0x70)))
        for client in (ref, kul):
            reader = await self.send_view(client, c2s(0x26, 0x98))
            self.assertEqual(lp.header(await asyncio.wait_for(read_ixff(reader), 5))[1], 0x05)
        for client in (ref, kul):
            await self.send_view(client, c2s(0x1F, 0x2C))
        for client in (ref, kul):
            await self.answer_01(client)
        for client in (ref, kul):
            roster = lp.decode_roster(await asyncio.wait_for(read_ixff(client["view"][0]), 5))
            self.assertIn("Otherworld", [e["name"] for e in roster])
        selected = {}
        for client in (kul, ref):
            reader = await self.send_view(client, c2s(0x07, 0x58, [(0x1C, "<I", OTHERWORLD),
                                                                   (0x24, "s", "Otherworld")]))
            handoff = await asyncio.wait_for(read_ixff(reader), 5)
            self.assertEqual(lp.header(handoff)[1], 0x0B)
            selected[client["account"]] = (struct.unpack_from("<I", handoff, 0x1C)[0],
                                           lp.text(handoff[0x24:0x34]))
        self.assertEqual(selected, {1010: (14, "Surveythrr"), 1011: (24, "Surveythrn")})
        rewrites = [json.loads(line) for line in self.log.getvalue().splitlines()]
        self.assertEqual(sorted(r["select_as"] for r in rewrites if r["ev"] == "rewrite" and r["cmd"] == "0x07"),
                         ["Surveythrn", "Surveythrr"])


class ReferenceShape:
    """The reference: 0x07 from the roster entry; the map 0x00A UniqueNo is the entry char id.

    Live evidence (survey-2xn8-w38): the map logged 0x00A for 15728897 (0xF00101), Otherworld's entry char id,
    while the 0x0B named charid 7.
    """

    @staticmethod
    def select(entry, name):
        return c2s(0x07, 0x58, [(0x1C, "<I", entry["content_id"]), (0x20, "<H", entry["char_id"] & 0xFFFF),
                                (0x24, "s", name)])

    @staticmethod
    def map_id(entry, handoff):
        return entry["char_id"]


class KuluuShape:
    """Kuluu: the slot char_id is entry +0x00 (kuluu-session parse_view_chr_info2).

    read_lpkt_next_login rejects a 0x0B whose +0x1C differs, and the map 0x00A sends the same id (map_client.rs).
    """

    @staticmethod
    def select(entry, name):
        ident = entry["content_id"]
        return c2s(0x07, 0x58, [(0x1C, "<I", ident), (0x20, "<I", ident & 0xFFFF), (0x24, "s", name)])

    @staticmethod
    def map_id(entry, handoff):
        got = struct.unpack_from("<I", handoff, 0x1C)[0]
        if got != entry["content_id"]:
            raise AssertionError(f"lpkt_next_login char_id {got:#x} != requested {entry['content_id']:#x}")
        return entry["content_id"]


class MapLoginLoopback(LsbOrderLoopback):
    """Each client shape selects an added row; its map login id must be the charid LSB prepared.

    The map 0x00A is UDP and does not pass the provider, so only the roster ids can make it match.
    """

    async def roster(self, *clients):
        for client in clients:
            reader = await self.send_view(client, c2s(0x26, 0x98))
            self.assertEqual(lp.header(await asyncio.wait_for(read_ixff(reader), 5))[1], 0x05)
        for client in clients:
            await self.send_view(client, c2s(0x1F, 0x2C))
        for client in clients:
            await self.answer_01(client)
        for client in clients:
            client["roster"] = {e["name"]: e for e in lp.decode_roster(
                await asyncio.wait_for(read_ixff(client["view"][0]), 5))}

    async def enter(self, client, shape, row, name=None):
        entry = client["roster"][row]
        reader = await self.send_view(client, shape.select(entry, name or row))
        handoff = await asyncio.wait_for(read_ixff(reader), 5)
        self.assertEqual(lp.header(handoff)[1], 0x0B)
        return shape.map_id(entry, handoff), self.upstream.pending[client["account"]]

    async def test_reference_then_kuluu_enter_otherworld(self):
        ref = await self.client(1010, bytes(range(0x40, 0x50)))
        kul = await self.client(1011, bytes(range(0x60, 0x70)))
        await self.roster(ref, kul)
        self.assertEqual(await self.enter(ref, ReferenceShape, "Otherworld"), (14, 14))
        self.assertEqual(await self.enter(kul, KuluuShape, "Otherworld"), (24, 24))

    async def test_kuluu_then_reference_enter_otherworld(self):
        ref = await self.client(1010, bytes(range(0x40, 0x50)))
        kul = await self.client(1011, bytes(range(0x60, 0x70)))
        await self.roster(kul, ref)
        self.assertEqual(await self.enter(kul, KuluuShape, "Otherworld"), (24, 24))
        self.assertEqual(await self.enter(ref, ReferenceShape, "Otherworld"), (14, 14))
        records = [json.loads(line) for line in self.log.getvalue().splitlines()]
        self.assertEqual(sorted(r["char_id"] for r in records if r["ev"] == "handoff"), [14, 24])

    async def test_renamed_row_enters_after_local_rename(self):
        # L1.4: rename Renameme locally, then select it under the new name.
        for shape, account, ident, real in ((ReferenceShape, 1010, bytes(range(0x40, 0x50)), 14),
                                            (KuluuShape, 1011, bytes(range(0x60, 0x70)), 24)):
            with self.subTest(shape=shape.__name__):
                client = await self.client(account, ident)
                await self.roster(client)
                entry = client["roster"]["Renameme"]
                rename = c2s(0x28, 0x44, [(0x1C, "<I", entry["content_id"]), (0x24, "s", "Freshname")])
                reply = await asyncio.wait_for(read_ixff(await self.send_view(client, rename)), 5)
                self.assertEqual(lp.header(reply)[1], 0x03)
                self.assertEqual(await self.enter(client, shape, "Renameme", "Freshname"), (real, real))

    async def test_real_row_select_is_forwarded_unchanged(self):
        kul = await self.client(1011, bytes(range(0x60, 0x70)))
        await self.roster(kul)
        self.assertEqual(await self.enter(kul, KuluuShape, "Surveythrn"), (24, 24))
        self.assertEqual(lp.text(self.upstream.view_seen[-1][0x24:0x34]), "Surveythrn")
        self.assertFalse(any(json.loads(line)["ev"] == "rewrite" and json.loads(line).get("cmd") == "0x07"
                             for line in self.log.getvalue().splitlines()))


class AliasedIds(unittest.TestCase):
    def provider(self, log=None, **edits):
        fx = lp.load_fixture(FIXTURES / "roster-states.json")
        fx["accounts"]["*"]["replies"].update(edits.pop("replies", {}))
        for add in fx["accounts"]["*"]["roster"]["add"]:
            add.update(edits)
        provider = lp.Provider(fx, log=log)
        roster = lp.decode_roster(provider.rewrite_s2c(
            lp.encode_roster([upstream_entry(7, 7, "Shadecheck"), empty_entry(12)]), view()))
        return provider, {e["name"]: e for e in roster}

    def test_select_as_rows_carry_the_real_ids(self):
        _, rows = self.provider()
        self.assertEqual({name: (e["content_id"], e["char_id"]) for name, e in rows.items() if name != " "},
                         {"Shadecheck": (7, 7), "Otherworld": (7, 7), "Renameme": (7, 7), "Racechange": (7, 7)})
        self.assertEqual(rows[" "]["content_id"], 12)

    def test_alias_off_or_local_select_keeps_fixture_ids(self):
        for edits in ({"alias_ids": False}, {"replies": {"select": 7}}):
            with self.subTest(edits=edits):
                _, rows = self.provider(**edits)
                self.assertEqual((rows["Otherworld"]["content_id"], rows["Otherworld"]["char_id"]),
                                 (900101, 0xF00101))

    def test_unresolved_source_keeps_fixture_ids(self):
        provider = lp.Provider(lp.load_fixture(FIXTURES / "roster-states.json"))
        rows = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster([empty_entry(12)]), view()))
        self.assertEqual([e["content_id"] for e in rows if e["name"] == "Otherworld"], [900101])

    def test_select_on_shared_id_picks_the_row_by_name(self):
        provider, _ = self.provider()
        forward, _ = provider.answer_c2s(c2s(0x07, 0x58, [(0x1C, "<I", 7), (0x24, "s", "Racechange")]), view())
        self.assertEqual(lp.text(forward[0x24:0x34]), "Shadecheck")
        real = c2s(0x07, 0x58, [(0x1C, "<I", 7), (0x24, "s", "Shadecheck")])
        self.assertEqual(provider.answer_c2s(real, view()), (real, None))

    def test_rename_on_shared_id_renames_the_flagged_row(self):
        provider, _ = self.provider()
        _, reply = provider.answer_c2s(c2s(0x28, 0x44, [(0x1C, "<I", 7), (0x24, "s", "Freshname")]), view())
        self.assertEqual(lp.header(reply)[1], 0x03)
        rows = lp.decode_roster(provider.rewrite_s2c(lp.encode_roster([upstream_entry(7, 7, "Shadecheck")]), view()))
        self.assertEqual([(e["name"], e["rename_required"]) for e in rows],
                         [("Shadecheck", False), ("Otherworld", False), ("Freshname", False), ("Racechange", False)])

    def test_delete_on_shared_id_is_logged_as_ambiguous(self):
        log = io.StringIO()
        provider, _ = self.provider(log=log)
        _, reply = provider.answer_c2s(c2s(0x14, 0x34, [(0x1C, "<I", 7)]), view())
        self.assertEqual(lp.header(reply)[1], 0x03)
        records = [json.loads(line) for line in log.getvalue().splitlines() if '"alias_ambiguous"' in line]
        self.assertEqual(records[0]["candidates"], ["Shadecheck", "Otherworld", "Renameme", "Racechange"])
        self.assertEqual(records[0]["chose"], 7)


if __name__ == "__main__":
    unittest.main()
