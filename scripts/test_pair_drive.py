import argparse
import io
import json
import os
import random
import shutil
import socket
import struct
import sys
import tempfile
import threading
import unittest
from unittest import mock
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive as pd


_TIMING_SAVED = {}
_TIMING_TMP = None


def setUpModule():
    """Keep every test out of the real trial timing log."""
    global _TIMING_TMP
    _TIMING_TMP = tempfile.TemporaryDirectory()
    for name in ("KULUU_TRIAL_TIMING_DIR", "KULUU_TRIAL_TIMING"):
        _TIMING_SAVED[name] = os.environ.pop(name, None)
    os.environ["KULUU_TRIAL_TIMING_DIR"] = _TIMING_TMP.name


def tearDownModule():
    for name, value in _TIMING_SAVED.items():
        if value is None:
            os.environ.pop(name, None)
        else:
            os.environ[name] = value
    _TIMING_TMP.cleanup()


def make_png(width=16, height=16, pixel=lambda x, y: (40 + x * 10, 120, 40 + y * 5, 255), filter_kind=0):
    """Return a small RGBA PNG. filter_kind 1 stores each row with the Sub filter."""
    rows = b""
    for y in range(height):
        line = bytearray()
        for x in range(width):
            line += bytes(pixel(x, y))
        if filter_kind == 1:
            enc = bytearray(line)
            for i in range(len(line) - 1, 3, -1):
                enc[i] = (line[i] - line[i - 4]) & 255
            rows += b"\x01" + bytes(enc)
        else:
            rows += b"\x00" + bytes(line)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    return (pd.PNG_MAGIC + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


class PngRebuildTest(unittest.TestCase):
    def filtered(self, width, height, ch, seed=7):
        """An inflated IDAT stream of seeded bytes that uses every filter type."""
        rng = random.Random(seed)
        stride = width * ch
        raw = b"".join(bytes([y % 5]) + bytes(rng.randrange(256) for _ in range(stride)) for y in range(height))
        return raw, stride

    def test_the_numpy_rows_equal_the_per_byte_rows(self):
        for width, height, ch in ((13, 11, 3), (4, 17, 4), (1, 6, 3), (9, 1, 1)):
            raw, stride = self.filtered(width, height, ch)
            rows = pd._unfilter_numpy(raw, height, stride, ch)
            if rows is None:
                self.skipTest("no numpy")
            prev, plain = bytearray(stride), []
            for y in range(height):
                base = y * (stride + 1)
                prev = pd._unfilter(raw[base], raw[base + 1:base + 1 + stride], prev, ch)
                plain.append(bytes(prev))
            self.assertEqual([bytes(row) for row in rows], plain, (width, height, ch))

    def test_an_unknown_filter_is_an_error(self):
        with self.assertRaisesRegex(pd.DriveError, "bad PNG filter 9"):
            list(pd._unfiltered_rows(bytes([1, 0, 9, 0]), 2, 1, 1))


class ScreenshotWaitTest(unittest.TestCase):
    def shoot(self, writes):
        """Run Kuluu.screenshot with `writes`, the file content after each poll."""
        client = pd.Kuluu(key_port=1)
        clock = [0.0]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "shot.png"

            def sleep(seconds):
                clock[0] += seconds
                if writes:
                    path.write_bytes(writes.pop(0))

            with mock.patch.object(client, "drive"):
                client.screenshot(path, clock=lambda: clock[0], sleep=sleep)
            return path.read_bytes(), clock[0]

    def test_a_png_is_returned_only_with_its_end_chunk_however_long_it_stalls(self):
        png = make_png()
        got, _ = self.shoot([png[:30]] * 40 + [png])
        self.assertEqual(got, png)

    def test_a_complete_png_is_returned_on_the_next_poll(self):
        got, waited = self.shoot([make_png()])
        self.assertLessEqual(waited, pd.SCREENSHOT_POLL * 2)

    def test_another_file_is_returned_when_its_size_holds(self):
        got, waited = self.shoot([b"frame"])
        self.assertEqual(got, b"frame")
        self.assertGreaterEqual(waited, pd.SCREENSHOT_QUIET)


class FakeReference:
    """Control-port server: one request per connection, like the real adapter."""

    def __init__(self, state=None):
        self.seen = []
        self.state = state if state is not None else {"menu": "", "chat_input": ""}
        self.png = make_png()
        self.srv = socket.socket()
        self.srv.bind(("127.0.0.1", 0))
        self.srv.listen(8)
        self.port = self.srv.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                conn, _ = self.srv.accept()
            except OSError:
                return
            with conn:
                buf = b""
                while b"\n" not in buf:
                    data = conn.recv(4096)
                    if not data:
                        break
                    buf += data
                if not buf:
                    continue
                msg = json.loads(buf.split(b"\n")[0])
                self.seen.append(msg)
                conn.sendall((json.dumps({"id": msg["id"], "ok": True, "result": self.result(msg)}) + "\n").encode())

    def result(self, msg):
        if msg["cmd"] == "state":
            return self.state
        if msg["cmd"] == "lua":
            return {"ok": True, "pushed": 1}
        if msg["cmd"] == "capture":
            Path(msg["args"]["path"]).write_bytes(b"xif")
            return {"path": msg["args"]["path"]}
        return True

    def close(self):
        self.srv.close()


class FakeKuluu:
    """Key-drive TCP port plus an agent Unix socket; screenshots write `self.png`."""

    def __init__(self, tmp):
        self.drive_lines, self.agent_lines = [], []
        self.png = make_png()
        self.input_mode = "chat"
        self.connections = 0
        self.tcp = socket.socket()
        self.tcp.bind(("127.0.0.1", 0))
        self.tcp.listen(8)
        self.key_port = self.tcp.getsockname()[1]
        self.agent = os.path.join(tmp, "a.sock")
        self.unix = socket.socket(socket.AF_UNIX)
        self.unix.bind(self.agent)
        self.unix.listen(8)
        threading.Thread(target=self.serve_tcp, daemon=True).start()
        threading.Thread(target=self.serve_unix, daemon=True).start()

    def serve_tcp(self):
        while True:
            try:
                conn, _ = self.tcp.accept()
            except OSError:
                return
            self.connections += 1
            threading.Thread(target=self.handle_tcp, args=(conn,), daemon=True).start()

    def handle_tcp(self, conn):
        buf = b""
        with conn:
            while True:
                try:
                    data = conn.recv(4096)
                except ConnectionError:
                    return
                if not data:
                    return
                buf += data
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    msg = json.loads(line)
                    self.drive_lines.append(msg)
                    if "screenshot" in msg:
                        Path(msg["screenshot"]).write_bytes(self.png)
                    if msg.get("query") == "world_input":
                        reply = {"query": "world_input", "input_mode": self.input_mode}
                    elif "query" in msg:
                        continue
                    elif msg.get("target") == {"id": 404}:
                        reply = {"ack": False, "error": "unknown actor id 404"}
                    elif "target" in msg:
                        reply = {"query": "target", "status": "ok", "id": 17719297, "act_index": 1}
                    elif msg.get("key") == "nokey":
                        reply = {"ack": False, "error": "unknown key name: nokey"}
                    else:
                        reply = {"ack": True}
                    try:
                        conn.sendall((json.dumps(reply) + "\n").encode())
                    except OSError:
                        pass

    def serve_unix(self):
        while True:
            try:
                conn, _ = self.unix.accept()
            except OSError:
                return
            with conn:
                for line in conn.makefile("rb"):
                    self.agent_lines.append(json.loads(line))

    def close(self):
        self.tcp.close()
        self.unix.close()


class FakeClock:
    def __init__(self):
        self.now = 100.0
        self.slept = []

    def __call__(self):
        return self.now

    def sleep(self, s):
        self.slept.append(s)
        self.now += s


class QueryRetryTest(unittest.TestCase):
    def client(self, *statuses):
        client = pd.Kuluu(key_port=1)
        replies = iter(statuses)
        client.drive = lambda lines, read=0: [{"query": lines[0]["query"], "status": next(replies)}]
        return client

    def test_a_busy_queue_is_asked_again(self):
        self.assertEqual(self.client("queue_unavailable", "ok").query("chat_log")["status"], "ok")

    def test_a_queue_that_stays_busy_is_reported(self):
        self.assertEqual(self.client(*["queue_unavailable"] * 5).query("chat_log")["status"], "queue_unavailable")


class KeyNamesTest(unittest.TestCase):
    def test_aliases_resolve_to_each_sides_spelling(self):
        self.assertEqual(pd.ref_key("ArrowDown"), "down")
        self.assertEqual(pd.kuluu_key("ArrowDown"), ("down", []))
        self.assertEqual(pd.kuluu_key("subtract"), ("NumpadSubtract", []))
        self.assertEqual(pd.ref_key("NumpadSubtract"), "numpad-")
        self.assertEqual(pd.kuluu_key("minus"), ("-", []))
        self.assertEqual(pd.ref_key("NumpadAdd"), "add")
        self.assertEqual(pd.kuluu_key("numpad+"), ("NumpadAdd", []))
        self.assertEqual(pd.kuluu_key("Return"), ("enter", []))

    def test_chords_keep_modifiers(self):
        self.assertEqual(pd.ref_key("Ctrl+A"), "ctrl+a")
        self.assertEqual(pd.kuluu_key("ctrl+a"), ("a", ["ctrl"]))

    def test_unknown_keys_raise_instead_of_dropping(self):
        with self.assertRaises(pd.DriveError):
            pd.kuluu_key("Numpad.")
        with self.assertRaises(pd.DriveError):
            pd.ref_key("!")
        with self.assertRaises(pd.DriveError):
            pd.parse_key("hyper+a")

    def test_numpad_multiply_is_a_key_on_both_sides(self):
        for name in ("numpad*", "multiply", "numpadmultiply"):
            info = pd.normalise(name)
            self.assertEqual((info["kuluu"], info["ref"]), ("NumpadMultiply", "numpad*"), name)

    def test_norm_reports_both_sides(self):
        info = pd.normalise("numpad.")
        self.assertEqual(info["ref"], "numpad.")
        self.assertIsNone(info["kuluu"])


class PunctuationKeysTest(unittest.TestCase):
    def test_both_spellings_resolve_on_both_sides(self):
        for name, char in (("semicolon", ";"), ("backslash", "\\"), ("quote", "'"), ("backtick", "`"), ("equal", "=")):
            for spelling in (name, char):
                info = pd.normalise(spelling)
                self.assertEqual(info["ref"], char, spelling)
                self.assertEqual(info["kuluu"], char, spelling)
        self.assertEqual(pd.normalise("Insert")["kuluu"], "insert")


class PredicateTest(unittest.TestCase):
    state = {"menu": "handover", "player": {"zone": 230, "pos": [1.5, 2.5]}, "chat_input": "/p hi", "empty": ""}

    def met(self, expr):
        return pd.predicate(expr)(self.state)[0]

    def test_operators(self):
        self.assertTrue(self.met("menu==handover"))
        self.assertFalse(self.met("menu!=handover"))
        self.assertTrue(self.met("player.zone==230"))
        self.assertTrue(self.met("player.zone>=100"))
        self.assertFalse(self.met("player.zone<100"))
        self.assertTrue(self.met("player.pos[1]>2"))
        self.assertTrue(self.met("chat_input~=^/p"))
        self.assertTrue(self.met("menu"))
        self.assertTrue(self.met("!empty"))
        self.assertTrue(self.met("!missing"))
        self.assertFalse(self.met("missing==1"))
        self.assertTrue(self.met("missing!=1"))

    def test_bad_expression(self):
        with self.assertRaises(pd.DriveError):
            pd.predicate("==")

    def test_wait_until_succeeds_after_state_changes(self):
        clock = FakeClock()
        states = iter([{"menu": ""}, {"menu": ""}, {"menu": "handover"}])
        out = pd.wait_until(lambda: next(states), "menu==handover", 10, 1, clock=clock, sleep=clock.sleep)
        self.assertEqual(out["value"], "handover")
        self.assertEqual(out["elapsed_s"], 2)

    def test_wait_until_times_out_with_last_value(self):
        clock = FakeClock()
        with self.assertRaises(pd.WaitTimeout) as ctx:
            pd.wait_until(lambda: {"menu": "x"}, "menu==y", 3, 1, clock=clock, sleep=clock.sleep)
        self.assertIn("'x'", str(ctx.exception))

    def test_wait_until_reports_dead_producer(self):
        clock = FakeClock()
        with self.assertRaises(pd.ProducerDied):
            pd.wait_until(lambda: {}, "menu", 10, 1, pids=[2 ** 22 + 12345], clock=clock, sleep=clock.sleep)

    def test_wait_rejects_non_positive_timeout(self):
        with self.assertRaises(pd.DriveError):
            pd.wait_until(lambda: {}, "menu", 0)


class XiMcpDirTest(unittest.TestCase):
    def test_pinned_layout_then_upstream_debug_folder(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self.assertIsNone(pd.xi_mcp_dir(root))
            (root / "tools/debug").mkdir(parents=True)
            (root / "tools/debug/xi_mcp.py").write_text("")
            self.assertEqual(pd.xi_mcp_dir(root), root / "tools/debug")
            (root / "tools/xi_mcp.py").write_text("")
            self.assertEqual(pd.xi_mcp_dir(root), root / "tools")


class PngTest(unittest.TestCase):
    def test_solid_frame_stats(self):
        info = pd.png_stats(make_png(pixel=lambda x, y: (255, 255, 255, 255)))
        self.assertAlmostEqual(info["mean_luma"], 255, places=0)
        self.assertEqual(info["spread"], 0)

    def test_sub_filtered_rows_decode(self):
        pix = lambda x, y: (x * 10, 0, 0, 255)
        plain = pd.png_stats(make_png(pixel=pix), col_step=1, row_step=1)
        sub = pd.png_stats(make_png(pixel=pix, filter_kind=1), col_step=1, row_step=1)
        self.assertEqual(plain, sub)
        self.assertGreater(plain["spread"], 0)

    def test_truncated_png_is_an_error(self):
        with self.assertRaises(pd.DriveError):
            pd.png_stats(make_png()[:40])
        with self.assertRaises(pd.DriveError):
            pd.png_stats(b"nope")


class Base(unittest.TestCase):
    def settle(self, lines, count, timeout=2.0):
        """Wait until the fake server thread has recorded `count` lines."""
        for _ in range(int(timeout / 0.01)):
            if len(lines) >= count:
                return
            threading.Event().wait(0.01)

    def setUp(self):
        self.tmp = tempfile.mkdtemp(dir="/tmp")
        self.ref = FakeReference()
        self.kul = FakeKuluu(self.tmp)
        self.clock = FakeClock()
        self.pair = pd.Pair(pd.Reference(self.ref.port), pd.Kuluu(self.kul.agent, self.kul.key_port),
                            clock=self.clock, sleep=self.clock.sleep)
        pd.find_xi_mcp = lambda: type("M", (), {"frame_png": staticmethod(lambda path, width: (self.ref.png,))})
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.addCleanup(self.ref.close)
        self.addCleanup(self.kul.close)


class ClientTest(Base):
    def test_key_sends_each_side_its_own_names(self):
        self.pair.key(["ArrowDown", "subtract", "Enter"])
        self.settle(self.kul.drive_lines, 3)
        keys = [m for m in self.ref.seen if m["cmd"] == "keys"][0]["args"]
        self.assertEqual(keys["keys"], ["down", "numpad-", "enter"])
        self.assertEqual([m["key"] for m in self.kul.drive_lines if "key" in m], ["down", "NumpadSubtract", "enter"])

    def test_key_validates_before_sending_anywhere(self):
        with self.assertRaises(pd.DriveError):
            self.pair.key(["down", "numpad."])
        self.assertEqual(self.ref.seen, [])
        self.assertEqual(self.kul.drive_lines, [])

    def test_held_key_uses_one_connection_down_then_up(self):
        self.pair.key(["numpad8"], side="kuluu", hold=0.5)
        self.settle(self.kul.drive_lines, 2)
        self.assertEqual(self.kul.drive_lines, [{"key": "numpad8", "down": True}, {"key": "numpad8", "up": True}])
        self.assertIn(0.5, self.clock.slept)

    def test_gm_line_goes_to_reference_chat_send_and_kuluu_agent(self):
        routes = self.pair.chat("!pos 1 2 3 230")
        self.assertEqual(routes, {"ref": "send", "kuluu": "agent"})
        send = [m for m in self.ref.seen if m["cmd"] == "chat_send"][0]
        self.assertEqual(send["args"], {"line": "!pos 1 2 3 230"})
        self.settle(self.kul.agent_lines, 1)
        self.assertEqual(self.kul.agent_lines, [{"cmd": "chat", "kind": 0, "text": "!pos 1 2 3 230"}])

    def test_per_side_lines(self):
        self.pair.chat("!x", ref_line="!ref", kuluu_line="!kul")
        self.assertEqual([m["args"]["line"] for m in self.ref.seen if m["cmd"] == "chat_send"], ["!ref"])
        self.settle(self.kul.agent_lines, 1)
        self.assertEqual(self.kul.agent_lines[0]["text"], "!kul")

    def test_kuluu_slash_line_types_through_key_drive_then_enter(self):
        self.pair.chat('/item "Flarelet" <me>', side="kuluu")
        self.settle(self.kul.drive_lines, 4)
        self.assertEqual(self.kul.drive_lines[0], {"text": '/item "Flarelet" <me>'})
        self.assertEqual(self.kul.drive_lines[1], {"query": "world_input"})
        self.assertEqual(self.kul.drive_lines[-1], {"key": "Enter"})
        self.assertEqual(self.kul.agent_lines, [])

    def test_kuluu_slash_line_stops_when_chat_did_not_open(self):
        self.kul.input_mode = "menu"
        with self.assertRaises(pd.DriveError):
            self.pair.chat("/heal", side="kuluu")
        self.assertNotIn({"key": "Enter"}, self.kul.drive_lines)

    def test_null_input_mode_is_read_again_then_named(self):
        self.kul.input_mode = None
        with self.assertRaises(pd.DriveError) as caught:
            self.pair.chat("/heal", side="kuluu")
        self.assertIn("world_input query failed", str(caught.exception))
        self.assertEqual(sum(1 for m in self.kul.drive_lines if m.get("query") == "world_input"), 6)

    def test_face_line_turns_toward_the_target(self):
        self.assertEqual(pd.face_line(0, 0, 0, 10, 0), "!exec player:setPos(0,0,0,0)")
        self.assertEqual(pd.face_line(0, 0, 0, 0, -10), "!exec player:setPos(0,0,0,64)")
        self.assertEqual(pd.face_line(5, 1.5, 5, -5, 5), "!exec player:setPos(5,1.5,5,128)")
        with self.assertRaises(pd.DriveError):
            pd.face_line(1, 0, 1, 1, 1)
        self.pair.face(5, 1.5, 5, 5, 15, side="kuluu")
        self.assertEqual(self.kul.agent_lines[-1]["text"], "!exec player:setPos(5,1.5,5,192)")

    def test_hold_mob_pins_before_placing_and_sends_from_one_side(self):
        lines = pd.hold_mob_lines(17187262, -429.5, -50.4, 370)
        self.assertEqual(lines, ["!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true)",
                                 "!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_DESPAWN,1);m:setMobMod(xi.mobMod.ROAM_DISTANCE,0)",
                                 "!exec local m=GetMobByID(17187262);m:clearPath();m:setPos(-429.5,-50.4,370,0)"])
        for line in lines:
            pd.check_line(line)
        with self.assertRaises(pd.DriveError):
            self.pair.hold_mob(17187262, 0, 0, 0, side="both")
        self.pair.hold_mob(17187262, -429.5, -50.4, 370, side="kuluu")
        self.assertEqual([m["text"] for m in self.kul.agent_lines[-3:]], lines)

    def test_a_query_after_unread_acks_still_gets_its_reading(self):
        kuluu = self.pair.kuluu
        kuluu.hold(["ctrl"])
        kuluu.drive([{"key": "a"}, {"key": "b"}])
        self.assertEqual(kuluu.query("world_input")["input_mode"], "chat")
        kuluu.release(["ctrl"])
        lines = kuluu.drive([{"key": "a"}, {"query": "world_input"}], read=5.0)
        self.assertEqual([line.get("query") for line in lines], ["world_input"])

    def test_a_refused_request_raises_with_its_reason(self):
        with self.assertRaisesRegex(pd.DriveError, "unknown key name: nokey"):
            self.pair.kuluu.drive([{"key": "nokey"}, {"query": "world_input"}], read=5.0)

    def test_long_line_is_refused(self):
        with self.assertRaises(pd.DriveError):
            self.pair.chat("!" + "x" * 130)
        self.assertEqual(self.ref.seen, [])

    def test_trade_command_uses_key_events_on_reference(self):
        self.ref.state["chat_input"] = "/trade"
        self.assertEqual(self.pair.chat("/trade", side="ref"), {"ref": "type"})
        lua = [m["args"]["code"] for m in self.ref.seen if m["cmd"] == "lua"]
        self.assertEqual(len(lua), 2)
        self.assertIn("'text', true", lua[0])
        self.assertIn("'keys', false", lua[1])
        self.assertNotIn("chat_send", [m["cmd"] for m in self.ref.seen])

    def test_typed_line_that_did_not_open_is_an_error(self):
        self.ref.state["chat_input"] = ""
        with self.assertRaises(pd.DriveError):
            self.pair.chat("/trade", side="ref")
        self.assertEqual(len([m for m in self.ref.seen if m["cmd"] == "lua"]), 1)

    def test_state_and_wait_per_side(self):
        self.ref.state["menu"] = "handover"
        self.assertEqual(self.pair.state("ref")["ref"]["menu"], "handover")
        self.assertEqual(self.pair.state("kuluu")["kuluu"]["input_mode"], "chat")
        out = self.pair.wait("input_mode==chat", side="kuluu", timeout=5)
        self.assertIn("kuluu", out)

    def test_side_not_attached(self):
        with self.assertRaises(pd.DriveError):
            pd.Pair(pd.Reference(self.ref.port)).chat("!x", side="kuluu")

    def test_agent_only_kuluu_blocks_before_reference_moves(self):
        pair = pd.Pair(pd.Reference(self.ref.port), pd.Kuluu(self.kul.agent), sleep=lambda s: None)
        before = len(self.ref.seen)
        for call in (lambda: pair.key(["down"]), lambda: pair.text("a"), lambda: pair.reset(),
                     lambda: pair.chat("/sit", route="type")):
            with self.assertRaises(pd.DriveError):
                call()
        self.assertEqual(len(self.ref.seen), before)

    def test_non_ascii_reference_text_is_a_drive_error(self):
        with self.assertRaises(pd.DriveError):
            pd.Reference(1).text("\u00e9")

    def test_long_socket_path_is_refused(self):
        with self.assertRaises(pd.DriveError):
            pd.Kuluu("/tmp/" + "a" * 120 + ".sock")


class TargetTest(Base):
    """The `target` verb: Kuluu through the key-drive line, the reference through its control port."""

    def reference_lua(self, found, readback):
        def lua(code):
            self.codes.append(code)
            return readback if "set_target_index" in code else found
        self.codes = []
        self.pair.ref.lua = lua

    def test_id_selects_on_both_sides(self):
        self.reference_lua({"index": 1}, {"called": True, "id": 17719297, "name": "Moogle"})
        out = self.pair.target({"id": 17719297})
        self.assertEqual(self.kul.drive_lines, [{"target": {"id": 17719297}}])
        self.assertEqual(out["kuluu"]["act_index"], 1)
        self.assertEqual(out["ref"]["name"], "Moogle")
        self.assertIn("== 17719297", self.codes[0])
        self.assertIn("set_target_index(1)", self.codes[1])

    def test_index_needs_no_id_search(self):
        self.reference_lua({}, {"called": True, "id": 17719297})
        self.pair.target({"index": 7}, "ref")
        self.assertEqual(len(self.codes), 1)
        self.assertIn("set_target_index(7)", self.codes[0])

    def test_an_unknown_id_is_an_error_on_each_side(self):
        with self.assertRaisesRegex(pd.DriveError, "unknown actor id 404"):
            self.pair.target({"id": 404}, "kuluu")
        self.reference_lua({}, {})
        with self.assertRaisesRegex(pd.DriveError, "no loaded actor"):
            self.pair.target({"id": 404}, "ref")
        self.assertEqual(len(self.codes), 1)

    def test_a_reference_window_naming_another_actor_is_an_error(self):
        self.reference_lua({"index": 1}, {"called": True, "id": 5})
        with self.assertRaisesRegex(pd.DriveError, "did not take"):
            self.pair.target({"id": 17719297}, "ref")

    def test_script_step_takes_one_selector(self):
        self.assertEqual(pd.check_script(['{"do":"target","index":7}']), [])
        for step in ('{"do":"target"}', '{"do":"target","id":1,"index":2}'):
            self.assertEqual(len(pd.check_script([step])), 1, step)
        out = pd.run_step(self.pair, {"do": "target", "id": 17719297, "side": "kuluu"})
        self.assertEqual(out["target"]["kuluu"]["id"], 17719297)


class CaptureTest(Base):
    def capture(self, **kw):
        return self.pair.capture(os.path.join(self.tmp, "cap"), "a1", **kw)

    def test_reference_capture_path_is_absolute_scratch_not_output_dir(self):
        before = len(self.ref.seen)
        cwd = os.getcwd()
        os.chdir(self.tmp)
        try:
            self.assertTrue(self.pair.capture("rel_out", "r1")["ok"])
        finally:
            os.chdir(cwd)
        sent = [m["args"]["path"] for m in self.ref.seen[before:] if m["cmd"] == "capture"]
        self.assertEqual(len(sent), 1)
        self.assertTrue(os.path.isabs(sent[0]), sent[0])
        self.assertNotIn("rel_out", sent[0])
        self.assertFalse(os.path.exists(sent[0]), "scratch frame file is removed")

    def test_fresh_pair_is_ok(self):
        report = self.capture()
        self.assertTrue(report["ok"], report)
        self.assertEqual(sorted(report["sides"]), ["kuluu", "ref"])
        self.assertTrue(Path(report["sides"]["kuluu"]["path"]).is_file())

    def test_capture_keeps_where_its_seconds_went(self):
        self.pair.chat("!x")
        report = self.capture()
        spent = self.pair.capture_timing
        self.assertEqual(spent["attempts"], report["attempts"])
        self.assertGreater(spent["settle_s"], 0)
        self.assertEqual(spent["shot_ref_s"], report["sides"]["ref"]["latency"])
        self.assertEqual(spent["shot_kuluu_s"], report["sides"]["kuluu"]["latency"])
        self.assertIn("inspect_s", spent)

    def test_capture_waits_after_a_send(self):
        self.pair.chat("!x")
        before = len(self.clock.slept)
        self.capture()
        self.assertGreaterEqual(self.clock.slept[before], pd.SETTLE_AFTER_SEND - 0.01)

    def test_dark_kuluu_frame_fails_after_retries(self):
        self.kul.png = make_png(pixel=lambda x, y: (0, 0, 0, 255))
        report = self.capture(retries=1)
        self.assertFalse(report["ok"])
        self.assertEqual(report["attempts"], 2)
        self.assertIn("kuluu frame is dark", report["problems"][0])

    def test_identical_frame_is_stale_when_a_change_is_expected(self):
        self.assertTrue(self.capture(expect_change=True)["ok"])
        report = self.capture(expect_change=True, retries=0)
        self.assertFalse(report["ok"])
        self.assertTrue(any("stale" in p for p in report["problems"]))

    def test_skew_between_sides_is_reported(self):
        orig = self.pair.kuluu.screenshot

        def slow(path, **kw):
            self.clock.sleep(2.0)
            return orig(path, **kw)

        self.pair.kuluu.screenshot = slow
        report = self.capture(retries=0)
        self.assertFalse(report["ok"])
        self.assertTrue(any("stall" in p for p in report["problems"]))

    def slow_side(self, side, secs):
        target = self.pair.ref if side == "ref" else self.pair.kuluu
        orig = target.screenshot

        def slow(path, **kw):
            self.clock.sleep(secs)
            return orig(path, **kw)

        target.screenshot = slow

    def test_slow_reference_frame_alone_is_not_skew(self):
        self.slow_side("ref", 0.4)
        report = self.capture(retries=0)
        self.assertTrue(report["ok"], report)
        self.assertAlmostEqual(report["sides"]["ref"]["latency"], 0.4, places=1)
        self.assertGreater(report["skew"], 0.0)
        self.assertGreaterEqual(report["max_skew"], 0.5 - 1e-9)

    def test_slow_kuluu_frame_alone_is_not_skew(self):
        self.slow_side("kuluu", 0.55)
        report = self.capture(retries=0)
        self.assertTrue(report["ok"], report)
        self.assertGreaterEqual(report["max_skew"], 0.65 - 1e-9)

    def test_explicit_max_skew_overrides_the_derived_limit(self):
        self.slow_side("ref", 0.4)
        report = self.capture(retries=0, max_skew=0.05)
        self.assertFalse(report["ok"])
        self.assertEqual(report["max_skew"], 0.05)

    def test_midpoint_skew_is_recorded(self):
        report = self.capture()
        s = report["sides"]
        self.assertAlmostEqual(report["skew"], abs(s["ref"]["t_mid"] - s["kuluu"]["t_mid"]))


class ScriptTest(Base):
    def run_lines(self, lines):
        out = []
        code = pd.run_script(self.pair, lines, emit=out.append)
        return code, [json.loads(x) for x in out]

    def test_steps_run_in_order_and_print_results(self):
        code, out = self.run_lines([
            "# comment", "",
            '{"do":"key","keys":["Down"]}',
            '{"do":"state","side":"ref","path":"menu"}',
            '{"do":"sleep","s":0.5}',
        ])
        self.assertEqual(code, 0)
        self.assertEqual([o["do"] for o in out], ["key", "state", "sleep"])
        self.assertEqual(out[1]["state"], {"ref": ""})

    def test_key_step_reports_its_send_time_per_side(self):
        _, out = self.run_lines(['{"do":"key","keys":["down"]}'])
        self.assertEqual(out[0]["sent_mono"], {"ref": 100.0, "kuluu": 100.0})
        _, out = self.run_lines(['{"do":"key","keys":["down"],"side":"kuluu"}'])
        self.assertEqual(list(out[0]["sent_mono"]), ["kuluu"])
        self.assertGreater(out[0]["sent_mono"]["kuluu"], 100.0)

    def test_arrow_after_enter_warns_when_no_reference_menu_opens(self):
        steps = ['{"do":"key","keys":["enter"]}', '{"do":"sleep","s":1}', '{"do":"key","keys":["up"]}']
        code, out = self.run_lines(steps)
        self.assertEqual(code, 0)
        self.assertIn("no reference menu opened", out[2]["warning"])

        self.ref.state["menu"] = "query"
        self.assertNotIn("warning", self.run_lines(steps)[1][2])

    def test_no_menu_arrow_after_enter_goes_out_without_a_wait(self):
        _, out = self.run_lines(['{"do":"key","keys":["enter"]}', '{"do":"key","keys":["up"],"no_menu":true}'])
        self.assertNotIn("warning", out[1])

    def test_arrow_without_a_preceding_enter_does_not_wait(self):
        _, out = self.run_lines(['{"do":"key","keys":["down"]}', '{"do":"key","keys":["down"]}'])
        self.assertNotIn("warning", out[1])

    def test_failed_required_step_stops_with_its_code(self):
        code, out = self.run_lines(['{"do":"wait","expr":"menu==nope","timeout":1,"side":"ref"}', '{"do":"note"}'])
        self.assertEqual(code, pd.EXIT_TIMEOUT)
        self.assertEqual(len(out), 1)
        self.assertFalse(out[0]["ok"])

    def test_optional_step_failure_continues(self):
        code, out = self.run_lines(['{"do":"key","keys":["numpad."],"optional":true}', '{"do":"note"}'])
        self.assertEqual(code, 0)
        self.assertEqual([o["ok"] for o in out], [False, True])

    def test_bad_lines_are_usage_errors(self):
        self.assertEqual(self.run_lines(["not json"])[0], pd.EXIT_USAGE)
        self.assertEqual(self.run_lines(['{"do":"key"}'])[0], pd.EXIT_USAGE)
        self.assertEqual(self.run_lines(['{"do":"fly"}'])[0], pd.EXIT_ERROR)

    def test_capture_step_fails_with_stale_code(self):
        self.kul.png = make_png(pixel=lambda x, y: (0, 0, 0, 255))
        code, out = self.run_lines([json.dumps({"do": "capture", "name": "d", "out": os.path.join(self.tmp, "c")})])
        self.assertEqual(code, pd.EXIT_STALE)


class HoldTest(Base):
    def run_lines(self, lines):
        out = []
        code = pd.run_script(self.pair, lines, emit=out.append)
        return code, [json.loads(x) for x in out]

    def test_steps_between_hold_and_release_share_one_connection(self):
        shot = os.path.join(self.tmp, "c")
        code, _ = self.run_lines([
            '{"do":"hold","mods":["ctrl"],"side":"kuluu"}',
            '{"do":"state","side":"kuluu","path":"input_mode"}',
            '{"do":"key","keys":["down"],"side":"kuluu"}',
            json.dumps({"do": "capture", "name": "bar", "out": shot}),
            '{"do":"release"}',
        ])
        self.assertEqual(code, 0)
        self.assertEqual(self.kul.connections, 1)
        self.settle(self.kul.drive_lines, 5)
        sent = self.kul.drive_lines
        self.assertEqual(sent[0], {"key": "f12", "modifiers": ["ctrl"], "down": True})
        self.assertEqual(sent[-1], {"key": "f12", "modifiers": ["ctrl"], "up": True})
        self.assertIn({"key": "down"}, sent)
        self.assertTrue(os.path.exists(os.path.join(shot, "bar_kuluu.png")))
        self.assertFalse(self.pair.kuluu.holding)

    def test_reference_holds_and_releases_through_the_key_command(self):
        self.run_lines(['{"do":"hold","mods":"alt","side":"ref"}', '{"do":"release"}'])
        self.assertEqual([m["args"] for m in self.ref.seen if m["cmd"] == "key"],
                         [{"key": "lalt", "down": True}, {"key": "lalt", "down": False}])
        self.assertEqual(self.kul.drive_lines, [])

    def test_a_failed_step_still_releases(self):
        code, _ = self.run_lines(['{"do":"hold","mods":["ctrl"],"side":"kuluu"}', '{"do":"fly"}'])
        self.assertEqual(code, pd.EXIT_ERROR)
        self.settle(self.kul.drive_lines, 2)
        self.assertEqual(self.kul.drive_lines[-1], {"key": "f12", "modifiers": ["ctrl"], "up": True})
        self.assertFalse(self.pair.kuluu.holding)

    def test_walk_and_a_second_hold_are_refused_while_held(self):
        code, out = self.run_lines([
            '{"do":"hold","mods":["ctrl"],"side":"kuluu"}',
            '{"do":"hold","mods":["alt"],"side":"kuluu","optional":true}',
            '{"do":"walk","waypoints":[[0,0]],"side":"kuluu"}',
        ])
        self.assertNotEqual(code, 0)
        self.assertEqual([o["ok"] for o in out], [True, False, False])
        self.assertIn("release", out[2]["error"])

    def test_unknown_modifier_sends_nothing(self):
        code, _ = self.run_lines(['{"do":"hold","mods":["cmd"]}'])
        self.assertEqual(code, pd.EXIT_ERROR)
        self.assertEqual(self.kul.drive_lines, [])
        self.assertEqual(self.ref.seen, [])


class CheckScriptTest(unittest.TestCase):
    def test_good_steps_parse(self):
        self.assertEqual(pd.check_script([
            "# comment", '{"do":"hold","mods":["ctrl"]}', '{"do":"capture","name":"a","out":"x"}',
            '{"do":"release"}', '{"do":"wait","expr":"menu_stack.top.title==Magic","timeout":5}']), [])

    def test_bad_steps_are_reported_by_line(self):
        problems = pd.check_script([
            "not json", '{"do":"fly"}', '{"do":"key"}', '{"do":"key","keys":["numpad."],"side":"kuluu"}',
            '{"do":"hold","mods":["cmd"]}'])
        self.assertEqual([p.split(":")[0] for p in problems], [f"line {n}" for n in range(1, 6)])

    def test_script_check_verb_needs_no_client(self):
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write('{"do":"sleep","s":1}\n')
        self.addCleanup(os.unlink, f.name)
        self.assertEqual(pd.main(["script", "--check", f.name]), pd.EXIT_OK)


class CliTest(unittest.TestCase):
    def test_norm_needs_no_clients(self):
        self.assertEqual(pd.main(["norm", "ArrowUp"]), 0)

    def test_missing_attachment_is_an_error_not_a_default_port(self):
        env = {k: os.environ.pop(k) for k in ("XI_CONTROL_PORT", "FFXI_AGENT_LISTEN", "FFXI_KEY_DRIVE") if k in os.environ}
        try:
            self.assertEqual(pd.main(["state"]), pd.EXIT_ERROR)
        finally:
            os.environ.update(env)

    def test_a_single_verb_call_records_trial_time_even_when_it_fails(self):
        with mock.patch.object(pd.trial_timing, "record") as record, mock.patch.object(pd, "build_pair", side_effect=pd.DriveError("x")):
            self.assertEqual(pd.main(["state"]), pd.EXIT_ERROR)
        self.assertEqual(record.call_args.args[0], "call")
        self.assertEqual(record.call_args.kwargs["verb"], "state")

    def test_connection_flags_work_before_or_after_the_verb(self):
        parser = pd.build_parser()
        self.assertEqual(parser.parse_args(["--side", "ref", "state"]).side, "ref")
        self.assertEqual(parser.parse_args(["state", "--side", "kuluu"]).side, "kuluu")
        self.assertEqual(parser.parse_args(["state", "--ref-port", "5"]).ref_port, 5)

    def test_usage_error(self):
        self.assertEqual(pd.main(["wait", "menu"]), pd.EXIT_USAGE)

    def test_key_drive_variable_takes_every_form_kuluu_accepts(self):
        for spec in ("47621", ":47621", "127.0.0.1:47621"):
            self.assertEqual(pd.key_drive_port(spec), "47621")
        self.assertIsNone(pd.key_drive_port(None))


class StubSide:
    def __init__(self, state):
        self._state = state

    def state(self):
        return self._state


class CompareGoldenTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        os.environ["KULUU_TRIAL_TIMING"] = "off"
        self.addCleanup(shutil.rmtree, self.tmp)

    def pair(self, ref=None, kuluu=None):
        return pd.Pair(StubSide(ref) if ref is not None else None, StubSide(kuluu) if kuluu is not None else None)

    def test_a_yaw_path_compares_on_the_circle(self):
        self.assertEqual(pd.diff_values({"camera.chase_yaw": 1.571}, {"camera.chase_yaw": -4.712}, tol=0.05), [])
        self.assertTrue(pd.diff_values({"camera.chase_yaw": 1.571}, {"camera.chase_yaw": -1.571}, tol=0.05))
        self.assertTrue(pd.diff_values({"camera.distance": 1.571}, {"camera.distance": -4.712}, tol=0.05))

    def test_a_path_keeps_its_own_tolerance(self):
        specs = [{"path": "camera.a", "tol": 0.1}, "camera.b"]
        ref = {"camera.a": 1.0, "camera.b": 1.0}
        self.assertEqual(pd.diff_values(ref, {"camera.a": 1.09, "camera.b": 1.0}, specs=specs), [])
        self.assertEqual([d["path"] for d in pd.diff_values(ref, {"camera.a": 1.2, "camera.b": 1.09}, specs=specs)],
                         ["camera.a", "camera.b"])
        self.assertEqual(pd.diff_values(ref, {"camera.a": 1.2, "camera.b": 1.2}, tol=0.3, specs=specs), [])
        with self.assertRaises(pd.DriveError):
            pd.diff_values(ref, ref, specs=[{"path": "camera.a", "tol": -1}])

    def test_compare_reports_differences_and_missing(self):
        p = self.pair({"menu": "equip", "cur": 2, "only_ref": 1}, {"menu": "equip", "ui": {"cur": 3}})
        out = p.compare(["menu", "cur=ui.cur", "only_ref"])
        self.assertFalse(out["match"])
        self.assertEqual([d["path"] for d in out["diffs"]], ["cur", "only_ref"])
        self.assertEqual(out["diffs"][1]["missing"], ["kuluu"])

    def test_compare_loose_folds_case_and_space(self):
        p = self.pair({"t": "Equip  Set"}, {"t": "equip set"})
        self.assertFalse(p.compare(["t"])["match"])
        self.assertTrue(p.compare(["t"], loose=True)["match"])

    def test_compare_require_match_raises_mismatch_code(self):
        p = self.pair({"a": 1}, {"a": 2})
        with self.assertRaises(pd.StateMismatch) as ctx:
            p.compare(["a"], require_match=True)
        self.assertEqual(pd.error_code(ctx.exception), pd.EXIT_MISMATCH)

    def test_golden_records_then_checks_kuluu_alone(self):
        rec = self.pair({"menu": "equip", "rows": ["a", "b"]}, {"menu": "equip", "rows": ["a", "b"]})
        out = rec.golden("g1", ["menu", "rows"], directory=self.tmp)
        self.assertEqual((out["mode"], out["match"]), ("record", True))
        later = self.pair(kuluu={"menu": "equip", "rows": ["a", "c"]})
        out = later.golden("g1", directory=self.tmp)
        self.assertEqual(out["mode"], "check")
        self.assertEqual([d["path"] for d in out["diffs"]], ["rows"])

    def test_delete_prompt_goldens_replay_on_kuluu_alone(self):
        def launcher(state, step, countdown):
            return {"launcher": {"state": state, "roster": {"cursor": 0},
                                 "delete": {"step": step, "countdown": countdown}}}
        running = self.pair(kuluu=launcher("char_delete_confirm", "countdown", 27))
        self.assertTrue(running.golden("lobby-delete-countdown", require_match=True)["match"])
        cancelled = self.pair(kuluu=launcher("char_list", None, None))
        self.assertTrue(cancelled.golden("lobby-delete-cancelled", require_match=True)["match"])
        for state in (launcher("char_delete_confirm", "gate", None), {"launcher": None}):
            with self.assertRaises(pd.StateMismatch):
                self.pair(kuluu=state).golden("lobby-delete-countdown", require_match=True)

    def test_golden_check_never_writes_with_a_reference_attached(self):
        self.pair({"menu": "equip"}).golden("g1", ["menu"], directory=self.tmp)
        golden = Path(self.tmp) / "g1.json"
        before = golden.read_bytes()
        out = self.pair({"menu": "equip"}).golden("g1", directory=self.tmp, check=True, side="ref")
        self.assertEqual((out["mode"], out["sides"], out["match"]), ("check", ["ref"], True))
        with mock.patch.object(pd, "build_pair", return_value=self.pair({"menu": "items"}, {"menu": "equip"})), \
                mock.patch.object(pd.trial_timing, "record"), mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            code = pd.main(["golden", "g1", "--side", "ref", "--check", "--dir", str(self.tmp)])
        self.assertEqual(code, pd.EXIT_MISMATCH)
        self.assertIn('"live": "items"', err.getvalue())
        self.assertEqual(golden.read_bytes(), before)

    def test_golden_check_of_both_sides_names_the_side_that_differs(self):
        self.pair({"menu": "equip"}).golden("g1", ["menu"], directory=self.tmp)
        step = {"do": "golden", "name": "g1", "dir": str(self.tmp), "check": True}
        with self.assertRaises(pd.StateMismatch) as ctx:
            pd.run_step(self.pair({"menu": "equip"}, {"menu": "items"}), step)
        self.assertEqual([d["side"] for d in json.loads(str(ctx.exception))["diffs"]], ["kuluu"])

    def test_golden_check_without_record_is_an_error(self):
        with self.assertRaises(pd.DriveError):
            self.pair(kuluu={}).golden("absent", directory=self.tmp)

    def test_golden_rejects_unsafe_names(self):
        with self.assertRaises(pd.DriveError):
            self.pair({"a": 1}).golden("../x", ["a"], directory=self.tmp)

    def test_script_steps_carry_duration(self):
        lines = []
        p = self.pair({"a": 1}, {"a": 1})
        code = pd.run_script(p, ['{"do":"compare","paths":["a"]}'], emit=lines.append)
        self.assertEqual(code, 0)
        row = json.loads(lines[0])
        self.assertTrue(row["compare"]["match"])
        self.assertIn("dt", row)


class GoldenFromRecordTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        patcher = mock.patch.object(pd, "ROOT", self.tmp)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.reference = {"pin": "4cb2", "game": "30261102_0", "platform": "macOS", "launch": "not identity"}
        self.write_record({"date": "2026-12-21", "reference": self.reference})
        self.spec = {"record": "record.json", "keys": ["tab"], "note": "press 1",
                     "paths": [{"path": "target.id", "value": 7}]}

    def write_record(self, data):
        (self.tmp / "record.json").write_text(json.dumps(data))

    def pair(self, state):
        kuluu = mock.Mock()
        pair = pd.Pair(None, kuluu)
        pair.side_values = lambda side, specs: {"target.id": state}
        return pair

    def build(self, spec=None, **kwargs):
        return pd.Pair(None, None).golden("g1", directory=self.tmp, from_record=spec or self.spec, **kwargs)

    def test_converts_to_the_recorded_shape_and_checks_kuluu(self):
        spec_file = self.tmp / "spec.json"
        spec_file.write_text(json.dumps(self.spec))
        self.assertEqual(self.build(str(spec_file))["mode"], "from-record")
        self.assertEqual(json.loads((self.tmp / "g1.json").read_text()), {
            "name": "g1", "specs": ["target.id"], "loose": False, "tol": 0.0, "note": "press 1",
            "recorded_at": 1797811200, "ref": {"target.id": 7}, "ref_missing": [],
            "source": {"record": "record.json",
                       "reference": {"pin": "4cb2", "game": "30261102_0", "platform": "macOS"}},
            "keys": ["tab"]})
        self.assertTrue(self.pair(7).golden("g1", directory=self.tmp, require_match=True)["match"])
        with self.assertRaises(pd.StateMismatch):
            self.pair(8).golden("g1", directory=self.tmp, require_match=True)

    def test_keeps_a_two_sided_spec_and_its_tolerance(self):
        self.build(dict(self.spec, tol=0.5, paths=[{"name": "z", "ref": "a.z", "kuluu": "b.z", "value": 1.0}]))
        data = json.loads((self.tmp / "g1.json").read_text())
        self.assertEqual((data["specs"], data["ref"], data["tol"]),
                         ([{"name": "z", "ref": "a.z", "kuluu": "b.z"}], {"z": 1.0}, 0.5))

    def test_refuses_bad_specs(self):
        for change in ({"record": "absent.json"}, {"record": "../x.json"}, {"paths": []},
                       {"paths": [{"path": "target.id"}]}, {"paths": self.spec["paths"] * 2},
                       {"tol": -1}, {"keys": []}, {"pin": "other"}):
            with self.assertRaises(pd.DriveError, msg=change):
                self.build(dict(self.spec, **change))
        with self.assertRaises(pd.DriveError):
            self.build(tol=1.0)
        self.assertFalse((self.tmp / "g1.json").exists())

    def test_refuses_a_record_without_reference_identity_or_date(self):
        for data in ({"date": "2026-12-21", "reference": "no reference launch"},
                     {"date": "2026-12-21", "reference": {"pin": "4cb2"}}, {"reference": self.reference}):
            self.write_record(data)
            with self.assertRaises(pd.DriveError, msg=data):
                self.build()


class ReferenceCharacterCheck(unittest.TestCase):
    def build(self, state, **flags):
        fake = FakeReference(state)
        args = argparse.Namespace(ref_port=fake.port, agent=None, key_drive=None, side="ref", **flags)
        with mock.patch.dict(os.environ, {}, clear=True):
            return pd.build_pair(args)

    def test_another_characters_reference_is_refused(self):
        with self.assertRaisesRegex(pd.DriveError, "answers for Other, not Mine"):
            self.build({"player": {"name": "Other"}}, ref_character="Mine")
        with self.assertRaisesRegex(pd.DriveError, "no in-zone character"):
            self.build({"login_status": 0}, ref_character="Mine")

    def test_the_named_character_and_no_name_pass(self):
        self.assertIsNotNone(self.build({"player": {"name": "Mine"}}, ref_character="mine").ref)
        self.assertIsNotNone(self.build({"player": {"name": "Other"}}).ref)


class FakeCallReference(pd.Reference):
    """A Reference whose control port is a dict of canned replies; no socket."""

    def __init__(self, replies, state=None):
        super().__init__(1)
        self.replies, self.base, self.calls = replies, state or {"menu": ""}, []

    def call(self, cmd, args=None):
        self.calls.append((cmd, args))
        if cmd == "state":
            return self.base
        return self.replies[cmd]


class RefStatusServerTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        os.environ["KULUU_TRIAL_TIMING"] = "off"
        self.addCleanup(shutil.rmtree, self.tmp)

    def test_golden_compares_reference_server_status_with_kuluu_status(self):
        ref = FakeCallReference({"lua": 4}, state={"menu": "", "player": {"index": 1024, "status": 0}})
        out = pd.Pair(ref, None).golden("g1", ["player.status_server=player.status"], directory=self.tmp)
        self.assertEqual(out["mode"], "record")
        kuluu = StubSide({"player": {"status": 4}})
        self.assertTrue(pd.Pair(None, kuluu).golden("g1", directory=self.tmp)["match"])
        self.assertEqual(ref.state()["player"]["status"], 0)
        self.assertIn(("lua", {"code": "return xi.game.entity(1024, 'StatusServer')"}), ref.calls)

    def test_an_unreadable_server_status_leaves_the_path_missing(self):
        ref = FakeCallReference({"lua": None}, state={"player": {"index": 1024, "status": 0}})
        out = pd.Pair(ref, StubSide({"player": {"status": 4}})).compare(["player.status_server=player.status"])
        self.assertEqual(out["diffs"][0]["missing"], ["ref"])


class RefWindowsTests(unittest.TestCase):
    def setUp(self):
        import reference_menu as rm
        self.pin = next(iter(rm.PINS.values()))
        self.sig = [self.pin["signature"][1], self.pin["signature"][2]]
        self.patch = unittest.mock.patch.object(pd.pair_state, "_default_menu_pin", return_value=self.pin)
        self.patch.start()
        self.addCleanup(self.patch.stop)

    def test_state_record_lists_every_window_with_hud_flag(self):
        reply = {"sig": self.sig, "focus": 0, "windows": [
            {"name": "menuequip", "flags": 0}, {"name": "menu" + "hpbar", "flags": 1}, {"name": ""}]}
        ref = FakeCallReference({"lua": reply})
        state = pd.Pair._side_state(ref, ())
        self.assertEqual(state["windows"], [{"name": "equip", "hud": False}, {"name": "hpbar", "hud": True}])

    def test_unreadable_reply_leaves_the_record_without_windows(self):
        ref = FakeCallReference({"lua": {"sig": [0, 0], "windows": []}})
        self.assertNotIn("windows", pd.Pair._side_state(ref, ()))


class FakeQueryKuluu(pd.Kuluu):
    """A Kuluu whose key-drive queries are canned replies; no socket."""

    def __init__(self, replies, state=None):
        super().__init__(None, None)
        self.replies, self.base, self.queried = replies, state or {"menu": ""}, []

    def state(self):
        return self.base

    def query(self, name, **fields):
        self.queried.append((name, fields))
        return self.replies[name]


REF_REPLIES = {
    "entities": [{"index": 5, "id": 17, "name": "Funguar", "distance": 3.0, "position": {"x": 1.0, "y": 0.5, "z": 2.0}},
                 {"index": 9, "id": 18, "name": "Bat", "distance": 9.0, "position": {"x": 4.0, "y": 0.0, "z": 4.0}}],
    "lua": [{"index": 5, "race": 0, "look": [7, 0, 0, 0, 0, 0, 0, 0], "anim_set": [1]}, {"index": 9, "anim_set": [0]}],
    "chat_log": {"last": 3, "lines": [{"seq": 2, "mode": 20, "text": "Funguar hits you.", "sender": ""},
                                      {"seq": 3, "mode": 21, "text": "You hit Funguar.", "sender": ""}]},
}
KULUU_REPLIES = {
    "entities": {"status": "ok", "entities": [
        {"id": 17, "name": "Funguar", "model": {"race": 0, "look": [7, 0, 0, 0, 0, 0, 0, 0]},
         "pos": {"x": 1.0004, "y": 0.5, "z": 2.0}, "anim": 1}]},
    "model_draws": {"status": "ok", "actors": [{"id": 17, "pos": {"x": 1.0, "y": -2.0, "z": -0.5}}]},
    "chat_log": {"status": "ok", "last": 9, "lines": [{"seq": 8, "mode": 20, "text": "Funguar hits you."},
                                                      {"seq": 9, "mode": 21, "text": "You hit Funguar."}]},
    "config": {"status": "ok", "options": {"Language": "English"}},
}


class ScriptedChat:
    """A side whose chat_log grows `delay` polls after a send; `stale` lines exist before the send."""

    def __init__(self, name, stale=3, delay=2, reply=("a", "b"), menus=0):
        self.name, self.delay, self.reply, self.menus = name, delay, list(reply), menus
        self.pending, self.sent, self.escapes = None, [], 0
        self.lines = [{"seq": i + 1, "mode": 1, "text": f"old{i}"} for i in range(stale)]

    def menu_open(self):
        return self.menus > 0

    def keys(self, names, *args, **kw):
        self.escapes += 1
        self.menus -= 1

    def chat_mark(self):
        return len(self.lines)

    def chat(self, line, route="auto", sleep=None):
        self.sent.append(line)
        self.pending = self.delay
        return "send"

    def chat_after(self, mark, limit=100):
        if self.pending is not None:
            self.pending -= 1
            if self.pending < 0:
                self.lines += [{"seq": len(self.lines) + 1, "mode": 20, "text": t} for t in self.reply]
                self.pending = None
        return self.lines[mark:], len(self.lines)


class SlashTest(unittest.TestCase):
    def pair(self, ref, kuluu, clock):
        pair = pd.Pair(ref, kuluu, clock=clock, sleep=clock.sleep)
        pair._require = lambda *a, **k: None
        return pair

    def test_records_only_new_lines_on_both_sides(self):
        clock = FakeClock()
        ref, kul = ScriptedChat("ref", delay=5), ScriptedChat("kuluu", stale=0, delay=1, reply=("x",))
        out = self.pair(ref, kul, clock).slash("/help")
        self.assertEqual([l["text"] for l in out["ref"]["lines"]], ["a", "b"])
        self.assertEqual([l["text"] for l in out["kuluu"]["lines"]], ["x"])
        self.assertFalse(out["ref"]["timeout"] or out["kuluu"]["timeout"])

    def test_timeout_records_no_stale_lines(self):
        clock = FakeClock()
        ref = ScriptedChat("ref", delay=10 ** 6)
        out = self.pair(ref, None, clock).slash("/help", timeout=3.0)
        self.assertEqual(out["ref"], {"lines": [], "timeout": True, "route": "send"})
        self.assertGreaterEqual(clock.now - 100.0, 3.0)

    def test_guard_presses_escape_until_menu_closed(self):
        clock = FakeClock()
        kul = ScriptedChat("kuluu", menus=2, delay=0)
        out = self.pair(None, kul, clock).slash("/help")
        self.assertEqual(kul.escapes, 2)
        self.assertEqual(kul.sent, ["/help"])
        self.assertTrue(out["kuluu"]["lines"])

    def test_stuck_menu_raises_before_sending(self):
        clock = FakeClock()
        kul = ScriptedChat("kuluu", menus=99)
        with self.assertRaises(pd.DriveError):
            self.pair(None, kul, clock).close_menus("kuluu", tries=3)
        self.assertEqual(kul.sent, [])

    def test_reference_mark_and_after_use_chat_log_seq(self):
        ref = FakeCallReference({"chat_log": {"last": 7, "lines": [{"seq": 8, "mode": 1, "text": "t"}]}})
        self.assertEqual(ref.chat_mark(), 7)
        self.assertEqual(ref.chat_after(7), ([{"seq": 8, "mode": 1, "text": "t"}], 7))

    def test_kuluu_mark_is_first_unseen_seq(self):
        k = FakeQueryKuluu({"chat_log": {"status": "ok", "last": 4, "lines": [{"seq": 5, "mode": 20, "text": "t"}]}})
        self.assertEqual(k.chat_mark(), 5)
        self.assertEqual(k.chat_after(5)[1], 5)
        k = FakeQueryKuluu({"chat_log": {"status": "ok", "last": None, "lines": []}})
        self.assertEqual(k.chat_mark(), 0)

    def test_kuluu_after_skips_hidden_lines(self):
        k = FakeQueryKuluu({"chat_log": {"status": "ok", "last": 6, "lines": [
            {"seq": 5, "mode": 101, "text": "Surveythrn uses Full Circle.", "hidden": True},
            {"seq": 6, "mode": 101, "text": "Surveythrn uses Full Circle.", "hidden": False}]}})
        self.assertEqual(k.chat_after(5), ([{"seq": 6, "mode": 101, "text": "Surveythrn uses Full Circle."}], 7))


class MigratedMenuGoldenTest(unittest.TestCase):
    """The roe and fishing goldens check menu_stack.open, which Kuluu publishes without the reference."""

    GOLDENS = ("interaction-pairs-roe-menu-after-party-line-w371", "interaction-pairs-roe-menu-after-linkshell-line-w377",
               "interaction-pairs-fishing-menu-blocked-w372")

    def check(self, name, reply):
        k = FakeQueryKuluu({"menu_stack": reply}, {"player": {"status": 56}})
        return pd.Pair(None, k).golden(name, directory=pd.GOLDEN_DIR)

    def test_open_menu_matches_roe_goldens_and_closed_fails(self):
        open_reply = {"status": "ok", "levels": [{"title": "Quests", "cursor": 0, "label": "x", "length": 3}]}
        for name in self.GOLDENS[:2]:
            self.assertTrue(self.check(name, open_reply)["match"])
            self.assertFalse(self.check(name, {"status": "no_menu", "levels": []})["match"])

    def test_closed_menu_matches_fishing_blocked_and_open_fails(self):
        name = self.GOLDENS[2]
        self.assertTrue(self.check(name, {"status": "no_menu", "levels": []})["match"])
        out = self.check(name, {"status": "ok", "levels": [{"title": "t"}]})
        self.assertEqual([d["path"] for d in out["diffs"]], ["menu_stack.open"])


class MenuFakeKuluu(pd.Kuluu):
    """A Kuluu with one menu level; down moves the row (wrapping) and menu_cursor_reset homes it."""

    def __init__(self, labels, row=2, open_menu=True):
        super().__init__(None, 1)
        self.labels, self.row, self.open, self.sent = labels, row, open_menu, []

    def query(self, name, **fields):
        if not self.open:
            return {"query": name, "status": "no_menu", "levels": [], "top": None}
        level = {"depth": 0, "kind": "Main", "title": "Main", "cursor": self.row,
                 "label": self.labels[self.row], "length": len(self.labels)}
        return {"query": name, "status": "ok", "levels": [level], "top": level}

    def drive(self, msgs, pause=0.05, read=0.0, sleep=None):
        for m in msgs:
            if isinstance(m, dict):
                self.sent.append(m)
                if m.get("menu_cursor_reset"):
                    self.row = 0
                elif m.get("key") is not None and not m.get("up"):
                    self.row = (self.row + 1) % len(self.labels)
        return []


class MenuStackTest(unittest.TestCase):
    LABELS = ["Magic", "Items", "Equipment", "Status"]

    def setUp(self):
        os.environ["KULUU_TRIAL_TIMING"] = "off"
        # A reference root with no runtime stamp: the name-only menu fallback, no guest reads.
        patcher = mock.patch.dict(os.environ, {"XI_REFERENCE_ROOT": tempfile.mkdtemp()})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.ref = FakeCallReference({}, {"menu": "menuwind"})
        self.kuluu = MenuFakeKuluu(self.LABELS)
        self.pair = pd.Pair(self.ref, self.kuluu, sleep=lambda s: None)

    def test_both_sides_share_one_menu_stack_schema(self):
        state = self.pair.state(sections=("menu_stack", "cursor"))
        self.assertEqual(set(state["ref"]["menu_stack"]), set(state["kuluu"]["menu_stack"]))
        self.assertEqual(state["ref"]["menu_stack"]["levels"], [{"title": "menuwind", "row": None, "label": None, "length": None}])
        self.assertEqual(state["kuluu"]["cursor"], {"title": "Main", "row": 2, "label": "Equipment"})
        self.assertEqual(pd.lookup(state["kuluu"], "menu_stack.top.label"), "Equipment")
        self.assertIsNone(pd.lookup(state["ref"], "cursor.row"))

    def test_no_menu_is_an_empty_stack_on_both_sides(self):
        self.ref.base, self.kuluu.open = {"menu": ""}, False
        state = self.pair.state(sections=("menu_stack", "cursor"))
        for side in ("ref", "kuluu"):
            self.assertEqual(state[side]["menu_stack"], {"open": False, "depth": 0, "levels": [], "top": None})
            self.assertEqual(state[side]["cursor"], {"title": None, "row": None, "label": None})

    def test_unavailable_status_is_a_drive_error(self):
        self.kuluu.query = lambda name, **f: {"status": "unavailable"}
        with self.assertRaises(pd.DriveError):
            self.pair.state("kuluu", ("menu_stack",))

    def test_goto_homes_then_presses_down_and_verifies_by_readback(self):
        out = self.pair.menu_goto("Equipment")
        self.assertEqual(out["kuluu"], {"title": "Main", "row": 2, "label": "Equipment", "steps": 2, "verified": True})
        self.assertEqual(self.kuluu.sent[0], {"menu_cursor_reset": True})
        self.assertFalse(out["ref"]["verified"])
        self.assertEqual(out["ref"]["title"], "menuwind")

    def test_goto_without_reset_starts_on_the_current_row(self):
        out = self.pair.menu_goto("Status", reset=False)
        self.assertEqual(out["kuluu"]["steps"], 1)
        self.assertNotIn({"menu_cursor_reset": True}, self.kuluu.sent)

    def test_goto_current_row_presses_nothing(self):
        self.assertEqual(self.pair.menu_goto("Equipment", reset=False)["kuluu"]["steps"], 0)

    def test_goto_unknown_label_stops_after_one_lap(self):
        with self.assertRaises(pd.DriveError):
            self.pair.menu_goto("Nope")
        self.assertEqual(sum(1 for m in self.kuluu.sent if "key" in m), len(self.LABELS))

    def test_goto_without_a_menu_fails(self):
        self.kuluu.open = False
        with self.assertRaises(pd.DriveError):
            self.pair.menu_goto("Magic")

    def test_goto_mirror_ref_sends_the_same_presses(self):
        sent = []
        self.ref.keys = lambda names, *a: sent.append(list(names))
        out = self.pair.menu_goto("Equipment", mirror_ref=True)
        self.assertEqual(sent, [["down", "down"]])
        self.assertEqual(out["ref"]["steps"], 2)

    def test_goto_mirror_ref_seeks_the_label_from_an_unhomed_cursor(self):
        labels, state = ["Magic", "Items", "Equipment", "Status"], {"row": 3}

        def stack(call, pin=None):
            lv = {"title": "menuwind", "row": state["row"], "label": labels[state["row"]], "length": 4}
            return {"depth": 1, "levels": [lv], "top": lv}
        self.ref.keys = lambda names, *a: state.update(row=(state["row"] + len(names)) % 4)
        with mock.patch.object(pd.pair_state, "ref_menu_stack", stack):
            out = self.pair.menu_goto("Equipment", mirror_ref=True)
        self.assertTrue(out["ref"]["verified"])
        self.assertEqual(out["ref"]["steps"], 3)

    def test_goto_script_step(self):
        out = pd.run_step(self.pair, {"do": "menu_goto", "label": "Items"})
        self.assertEqual(out["menu_goto"]["kuluu"]["row"], 1)


class MenuSeekTest(unittest.TestCase):
    PAGES = [["A", "B", "C"], ["D", "E", "Shut Down"]]

    def pair(self, start=(0, 0), wrap_pages=True):
        st = {"page": start[0], "row": start[1], "keys": []}

        def top():
            rows = self.PAGES[st["page"]]
            return {"title": "Main", "row": st["row"], "label": rows[st["row"]], "length": len(rows)}

        def press(names):
            for n in names:
                st["keys"].append(n)
                if n == "down":
                    st["row"] = (st["row"] + 1) % len(self.PAGES[st["page"]])
                elif n == "left":
                    st["page"] = (st["page"] + 1) % 2
                    st["row"] = 0
        pair = pd.Pair.__new__(pd.Pair)
        pair.kuluu = mock.Mock()
        pair.kuluu.keys = lambda names, *a, **k: press(names)
        pair.ref = None
        pair.sleep = lambda s: None
        t = [0.0]

        def clock():
            t[0] += 0.01
            return t[0]
        pair.clock = clock
        pair.last_send = 0
        return pair, st, top

    def run_seek(self, label, **kw):
        pair, st, top = self.pair(**{k: kw.pop(k) for k in ("start",) if k in kw})
        with mock.patch.object(pd.pair_state, "kuluu_menu_stack", lambda q: {"top": top()}):
            return pair.menu_seek(label, **kw), st

    def test_seeks_on_the_current_page_without_paging(self):
        out, st = self.run_seek("C")
        self.assertEqual(out["kuluu"]["page_keys"], 0)
        self.assertNotIn("left", st["keys"])

    def test_pages_to_the_second_page_then_seeks(self):
        out, st = self.run_seek("E")
        self.assertEqual(out["kuluu"]["label"], "E")
        self.assertEqual(out["kuluu"]["page_keys"], 1)
        self.assertNotIn("enter", st["keys"])

    def test_missing_label_names_the_reached_label(self):
        with self.assertRaises(pd.DriveError) as cm:
            self.run_seek("Nope")
        self.assertIn("cursor on", str(cm.exception))
        self.assertIn("rows read: 'A'", str(cm.exception))

    def test_default_deadline_covers_a_slow_second_page(self):
        slow_press, rows_a_page = 1.1, 12
        worst = (rows_a_page + 1) + 1 + rows_a_page
        self.assertGreater(pd.Pair.SEEK_TIMEOUT, worst * slow_press)
        args = pd.build_parser().parse_args(["menu-seek", "Macros"])
        self.assertEqual(args.timeout, pd.Pair.SEEK_TIMEOUT)

    def test_guarded_label_is_refused_without_pressing(self):
        pair, st, top = self.pair()
        with self.assertRaises(pd.DriveError):
            pair.menu_seek("Shut Down")
        self.assertEqual(st["keys"], [])

    def test_alias_table_maps_known_renames_per_side(self):
        self.assertEqual(pd.Pair.menu_side_labels("Bazaar"), ("Bazaar", "Set Bazaar"))
        self.assertEqual(pd.Pair.menu_side_labels("Set Bazaar"), ("Bazaar", "Set Bazaar"))
        self.assertEqual(pd.Pair.menu_side_labels("Macros"), ("Macros", "MacroPalette"))
        self.assertEqual(pd.Pair.menu_side_labels("Magic List"), ("Magic", "Magic List"))
        self.assertEqual(pd.Pair.menu_side_labels("Quests"), ("Quests", "Quests"))

    def test_explicit_side_labels_override_label_and_alias(self):
        self.assertEqual(pd.Pair.menu_side_labels("Quests", "Q1", "Q2"), ("Q1", "Q2"))
        self.assertEqual(pd.Pair.menu_side_labels("Bazaar", reference_label="Other"), ("Bazaar", "Other"))

    def test_guard_applies_to_side_overrides(self):
        for kw in ({"kuluu_label": "Log Out"}, {"reference_label": "Shut Down"}):
            with self.assertRaises(pd.DriveError):
                pd.Pair.menu_side_labels("Quests", **kw)

    def test_each_side_seeks_its_own_label(self):
        pair, st, top = self.pair()
        with mock.patch.object(pd.pair_state, "kuluu_menu_stack", lambda q: {"top": top()}):
            out = pair.menu_seek("Quests", kuluu_label="E")
        self.assertEqual(out["kuluu"]["label"], "E")

    def test_step_passes_side_labels_through(self):
        pair, st, top = self.pair()
        with mock.patch.object(pd.pair_state, "kuluu_menu_stack", lambda q: {"top": top()}):
            out = pd.run_step(pair, {"do": "menu_seek", "label": "Quests", "kuluu_label": "E"})
        self.assertEqual(out["menu_seek"]["kuluu"]["label"], "E")


class EditorSim:
    """The Font Colors editor rules as observed: bars R G B, then OK and Cancel; Enter grabs a bar."""

    def __init__(self, focus="R", rgb=(10, 10, 10), stuck_right=False):
        self.focus, self.rgb, self.grabbed, self.stuck_right = focus, list(rgb), False, stuck_right
        self.opened = False

    def press(self, key):
        bars = ("R", "G", "B")
        if not self.opened:  # the first Enter opens the editor from the list
            self.opened = key == "enter"
            return
        if self.grabbed:
            i = bars.index(self.focus)
            if key == "right" and not self.stuck_right:
                self.rgb[i] = min(63, self.rgb[i] + 1)
            elif key == "left":
                self.rgb[i] = max(0, self.rgb[i] - 1)
            elif key in ("enter", "escape"):
                self.grabbed = False
        elif key == "enter" and self.focus in bars:
            self.grabbed = True
        elif self.focus in bars and key in ("down", "up"):
            self.focus = bars[(bars.index(self.focus) + (1 if key == "down" else 2)) % 3]
        elif self.focus in bars and key == "right":
            self.focus = "OK"
        elif self.focus == "OK" and key == "left":
            self.focus = "G"
        elif self.focus == "Cancel" and key == "right":
            self.focus = "G"

    def reading(self):
        return {"focus": self.focus, "rgb": list(self.rgb), "grabbed": self.grabbed}


class FontColorSetTest(unittest.TestCase):
    def setUp(self):
        os.environ["KULUU_TRIAL_TIMING"] = "off"
        self.kuluu, self.ref = EditorSim(), EditorSim()
        self.sent = []
        self.pair = pd.Pair(FakeCallReference({}), MenuFakeKuluu(["Chat"]), sleep=lambda s: None)
        def key(names, side="both", *a, **k):
            for n in names:
                self.sent.append(n)
                if side in ("both", "kuluu"):
                    self.kuluu.press(n)
                if side in ("both", "ref"):
                    self.ref.press(n)
        self.pair.key = key
        for mod, name, sim in ((pd.pair_state, "kuluu_color_editor", "kuluu"), (pd.pair_state, "ref_color_editor", "ref")):
            patcher = mock.patch.object(mod, name, lambda *a, sim=sim: getattr(self, sim).reading())
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_levels_scale_and_clamp(self):
        self.assertEqual([pd.level_of(v) for v in (0, 255, 128)], [0, 63, 32])
        with self.assertRaises(pd.DriveError):
            pd.level_of(256)

    def test_focus_keys_from_every_stop(self):
        self.assertEqual(pd.focus_keys("R", "R"), [])
        self.assertEqual(pd.focus_keys("R", "G"), ["down"])
        self.assertEqual(pd.focus_keys("R", "B"), ["up"])
        self.assertEqual(pd.focus_keys("OK", "G"), ["left"])
        self.assertEqual(pd.focus_keys("Cancel", "B"), ["right", "down"])

    def test_sets_all_three_sliders_and_both_editors_agree(self):
        out = self.pair.font_color_set("Tell", [255, 0, 0])
        self.assertEqual(out["levels"], [63, 0, 0])
        self.assertEqual(self.kuluu.rgb, [63, 0, 0])
        self.assertEqual(self.ref.rgb, self.kuluu.rgb)
        self.assertFalse(self.kuluu.grabbed)
        self.assertEqual(self.sent.count("right"), 106)  # 53 presses on each side

    def test_apply_presses_ok_from_the_last_bar(self):
        self.pair.font_color_set("Tell", [0, 0, 0], apply=True)
        self.assertEqual(self.sent[-2:], ["right", "enter"])
        self.assertEqual(self.kuluu.focus, "OK")

    def test_a_stuck_reference_bar_is_caught_on_its_own_press(self):
        self.ref.stuck_right = True
        with self.assertRaises(pd.StateMismatch):
            self.pair.font_color_set("Tell", [255, 255, 255])
        self.assertEqual(self.sent.count("right"), 2)

    def test_sides_that_start_at_different_levels_each_reach_the_goal(self):
        self.ref.rgb = [20, 5, 40]
        out = self.pair.font_color_set("Tell", [255, 0, 128])
        self.assertEqual(out["levels"], [63, 0, 32])
        self.assertEqual(self.kuluu.rgb, [63, 0, 32])
        self.assertEqual(self.ref.rgb, [63, 0, 32])

    def test_row_labels_and_numbers(self):
        self.assertEqual([pd.font_color_row(r) for r in ("Say", "tell", "1", "NPC")], [0, 1, 1, 10])
        with self.assertRaises(pd.DriveError):
            pd.font_color_row("Shout9")

    def test_a_key_that_does_nothing_is_caught(self):
        self.kuluu.stuck_right = self.ref.stuck_right = True
        with self.assertRaises(pd.StateMismatch):
            self.pair.font_color_set("Tell", [255, 0, 0])

    def test_unreadable_reference_stops_after_the_opening_enter(self):
        def refuse(*a):
            raise pd.pair_state.SceneUnavailable("layout unrecorded")
        with mock.patch.object(pd.pair_state, "ref_color_editor", refuse), self.assertRaises(pd.pair_state.SceneUnavailable):
            self.pair.font_color_set("Tell", [255, 0, 0])
        self.assertEqual(self.sent, ["down", "enter"])

    def test_script_step(self):
        out = pd.run_step(self.pair, {"do": "font_color_set", "row": "Tell", "rgb": [0, 255, 0]})
        self.assertEqual(out["font_color_set"]["levels"], [0, 63, 0])


class SceneStateTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        os.environ["KULUU_TRIAL_TIMING"] = "off"
        self.addCleanup(shutil.rmtree, self.tmp)
        # An empty reference tree has no pins, so no host tree decides which scene sections run.
        patcher = mock.patch.dict(os.environ, {"XI_REFERENCE_ROOT": self.tmp})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.ref = FakeCallReference(REF_REPLIES)
        self.kuluu = FakeQueryKuluu(KULUU_REPLIES)
        self.pair = pd.Pair(self.ref, self.kuluu)

    def test_sections_for_reads_the_head_of_each_path(self):
        self.assertEqual(pair_state_sections(["entities[name=Funguar].anim", "menu", "!chat[-1].text"]), ["entities", "chat"])

    def test_state_without_scene_paths_makes_no_scene_calls(self):
        self.pair.state()
        self.assertEqual([c[0] for c in self.ref.calls], ["state"])
        self.assertEqual(self.kuluu.queried, [])

    def test_degrade_reports_an_unreadable_section_as_unavailable(self):
        state = self.pair.state(sections=("entities", "effect_draws"), degrade=True)
        self.assertEqual(state["ref"]["entities"][0]["id"], 17)
        self.assertIn("effect_draws has no reference scene reader", state["ref"]["effect_draws"]["unavailable"])
        with self.assertRaises(pd.pair_state.SceneUnavailable):
            self.pair.state("ref", sections=("effect_draws",))

    def test_both_sides_normalise_to_one_schema(self):
        state = self.pair.state(sections=("entities", "chat"))
        self.assertEqual(state["ref"]["entities"][0],
                         {"id": 17, "name": "Funguar", "model": {"race": 0, "look": [7, 0, 0, 0, 0, 0, 0, 0]},
                          "costume": None, "pos": {"x": 1.0, "y": 0.5, "z": 2.0}, "anim": 1, "anim_set": [1]})
        self.assertEqual(state["ref"]["entities"][1]["model"], {"race": None, "look": None})
        self.assertEqual(state["ref"]["chat"], [{"mode": 20, "text": "Funguar hits you."},
                                                {"mode": 21, "text": "You hit Funguar."}])
        self.assertEqual(state["kuluu"]["chat"], state["ref"]["chat"])
        self.assertEqual(set(state["kuluu"]["entities"][0]), set(state["ref"]["entities"][0]))

    def test_selector_paths_read_by_name_and_mode(self):
        state = self.pair.state("ref", ("entities", "chat"))["ref"]
        self.assertEqual(pd.lookup(state, "entities[name=Bat].id"), 18)
        self.assertEqual(pd.lookup(state, "chat[mode=21].text"), "You hit Funguar.")
        self.assertEqual(pd.lookup(state, "chat[-1].mode"), 21)
        self.assertIs(pd.lookup(state, "chat[mode=99].text"), pd.MISSING)
        self.assertEqual(pd.parse_path_spec("entities[name=A].anim=entities[name=B].anim")[1:],
                         ("entities[name=A].anim", "entities[name=B].anim"))
        self.assertEqual(pd.parse_path_spec("chat[mode=20].text")[1:], ("chat[mode=20].text",) * 2)

    def test_compare_matches_name_label_and_chat_modes_with_tolerance(self):
        paths = ["entities[name=Funguar].anim", "entities[name=Funguar].model", "chat[mode=20].text", "chat[mode=21].text"]
        self.assertTrue(self.pair.compare(paths, require_match=True)["match"])
        pos = ["entities[name=Funguar].pos"]
        self.assertFalse(self.pair.compare(pos)["match"])
        self.assertTrue(self.pair.compare(pos, tol=0.01)["match"])

    def test_tagged_reference_look_words_and_drawn_height_compare_equal(self):
        self.ref.replies = {**REF_REPLIES,
                            "entities": [{"index": 5, "id": 17, "name": "Funguar", "distance": 3.0,
                                          "position": {"x": 1.0, "y": 0.5, "z": 2.5}},
                                         {"index": 9, "id": 18, "name": "Bat", "distance": 9.0,
                                          "position": {"x": 4.0, "y": 0.0, "z": 4.0}}],
                            "lua": [{"index": 5, "race": 1, "look": [4096, 8192, 12288, 16384, 20480, 24576, 28672, 32768],
                                     "anim_set": [1]}, {"index": 9, "anim_set": [0]}]}
        self.kuluu.replies = {**KULUU_REPLIES, "entities": {"status": "ok", "entities": [
            {"id": 17, "name": "Funguar", "model": {"race": 1, "look": [0, 0, 0, 0, 0, 0, 0, 0]},
             "pos": {"x": 1.0, "y": 0.5, "z": 0.0}, "anim": 1}]},
            "model_draws": {"status": "ok", "actors": [{"id": 17, "pos": {"x": 1.0, "y": -2.5, "z": -0.5}}]}}
        state = self.pair.state(sections=("entities",))
        self.assertEqual(state["ref"]["entities"][0]["model"], {"race": 1, "look": [0, 0, 0, 0, 0, 0, 0, 0]})
        self.assertEqual(state["kuluu"]["entities"][0]["pos"]["z"], 2.5)
        paths = ["entities[name=Funguar].model.look", "entities[name=Funguar].pos.z"]
        self.assertTrue(self.pair.compare(paths, require_match=True)["match"])

    def test_literal_chat_fragments_compare_and_replay(self):
        paths = [
            {"name": verb, "path": "chat", "contains": f"{verb} Ka-thwack"}
            for verb in ("readies", "uses")
        ]
        self.ref.replies = {**REF_REPLIES, "chat_log": {"lines": [
            {"mode": 20, "text": "Coffer readies Ka-thwack 1"},
            {"mode": 20, "text": "Coffer uses Ka-thwack 1"},
        ]}}
        self.kuluu.replies = {**KULUU_REPLIES, "chat_log": {"status": "ok", "lines": [
            {"mode": 21, "text": "Mimic uses Ka-thwack."},
            {"mode": 21, "text": "Mimic readies Ka-thwack."},
        ]}}
        compare = pd.run_step(self.pair, {"do": "compare", "paths": paths, "require_match": True})
        self.assertTrue(compare["compare"]["match"])
        step = {"do": "golden", "name": "fragments", "paths": paths, "dir": self.tmp}
        self.assertTrue(pd.run_step(self.pair, step)["golden"]["match"])
        recorded = json.loads((Path(self.tmp) / "fragments.json").read_text())
        self.assertEqual(recorded["ref"], {"readies": True, "uses": True})
        alone = pd.Pair(kuluu=self.kuluu)
        self.assertTrue(pd.run_step(alone, step)["golden"]["match"])
        self.kuluu.replies["chat_log"] = {"status": "ok", "lines": [{"text": "uses KA-THWACK"}]}
        out = alone.golden("fragments", directory=self.tmp, loose=True)
        self.assertEqual(out["diffs"], [
            {"path": "readies", "ref": True, "kuluu": False, "missing": []},
            {"path": "uses", "ref": True, "kuluu": False, "missing": []},
        ])

    def test_missing_and_malformed_text_arrays_stay_unavailable(self):
        path = {"name": "cue", "path": "log", "contains": "cue"}
        ref = StubSide({"log": []})
        for state in ({}, {"log": None}, {"log": [{"text": "cue"}, {"text": None}]}):
            with self.subTest(state=state):
                out = pd.Pair(ref, StubSide(state)).compare([path])
                self.assertEqual(out["diffs"], [
                    {"path": "cue", "ref": False, "kuluu": None, "missing": ["kuluu"]},
                ])

    def test_contains_requires_a_nonempty_string(self):
        pair = pd.Pair(StubSide({"log": []}), StubSide({"log": []}))
        for fragment in ("", None, 3):
            with self.subTest(fragment=fragment), self.assertRaises(pd.DriveError):
                pair.compare([{"path": "log", "contains": fragment}])

    def test_cli_path_values_take_json_specs(self):
        specs = pd.cli_path_specs(['chat.tail', '{"name":"cue","path":"log","contains":"cue"}', 'a=b'])
        self.assertEqual(specs, ['chat.tail', {"name": "cue", "path": "log", "contains": "cue"}, 'a=b'])
        out = pd.Pair(StubSide({"log": [{"text": "a cue"}]}), StubSide({"log": []})).compare(specs[1:2])
        self.assertEqual(out["diffs"], [{"path": "cue", "ref": True, "kuluu": False, "missing": []}])
        self.assertIsNone(pd.cli_path_specs(None))
        for bad in ('{"name": "x"}', '{oops'):
            with self.subTest(bad=bad), self.assertRaises(pd.DriveError):
                pd.cli_path_specs([bad])

    def test_chat_readers_distinguish_empty_and_malformed_replies(self):
        spec = {"name": "cue", "path": "chat", "contains": "cue"}
        for side, client in (("ref", self.ref), ("kuluu", self.kuluu)):
            for reply in (None, {}, {"status": "ok"}, {"lines": {}}, {"lines": [None]}):
                with self.subTest(side=side, reply=reply):
                    client.replies = {**client.replies, "chat_log": reply}
                    with self.assertRaisesRegex((pd.DriveError, pd.pair_state.SceneUnavailable),
                                                "no valid lines array"):
                        self.pair.side_values(side, [spec])
            client.replies["chat_log"] = {"status": "ok", "lines": []}
            self.assertEqual(self.pair.side_values(side, [spec]), {"cue": False})
            client.replies["chat_log"]["lines"] = [{"mode": None, "text": "cue"}]
            self.assertEqual(self.pair.side_values(side, [spec]), {"cue": True})

    def test_compare_reports_a_missing_config_value_on_the_reference(self):
        # A checkout with a reference stamp resolves a pin and the fake lua reply is no readback; pin the unstamped case.
        with mock.patch.object(pd.pair_state, "_default_pin", side_effect=OSError("no stamp")):
            out = self.pair.compare(["config.Language"])
        self.assertEqual(out["diffs"][0]["missing"], ["ref"])

    def test_golden_replays_on_kuluu_alone(self):
        paths = ["entities[id=17].name", "entities[name=Funguar].anim", "chat[mode=20].text", "chat[mode=21].text"]
        pd.Pair(self.ref).golden("scene", paths, directory=self.tmp)
        alone = pd.Pair(None, FakeQueryKuluu(KULUU_REPLIES))
        self.assertTrue(alone.golden("scene", directory=self.tmp, require_match=True)["match"])
        changed = {**KULUU_REPLIES, "chat_log": {"status": "ok", "lines": [{"mode": 20, "text": "other"}]}}
        with self.assertRaises(pd.StateMismatch):
            pd.Pair(None, FakeQueryKuluu(changed)).golden("scene", directory=self.tmp, require_match=True)

    def test_golden_keeps_the_recorded_tolerance(self):
        pd.Pair(self.ref).golden("pos", ["entities[name=Funguar].pos"], directory=self.tmp, tol=0.01)
        alone = pd.Pair(None, FakeQueryKuluu(KULUU_REPLIES))
        self.assertTrue(alone.golden("pos", directory=self.tmp)["match"])

    def test_wait_reads_scene_paths(self):
        out = self.pair.wait("chat[mode=21].text~=Funguar", "kuluu", timeout=1)
        self.assertEqual(out["kuluu"]["value"], "You hit Funguar.")

    def test_kuluu_without_the_query_is_a_drive_error(self):
        lacking = FakeQueryKuluu({"entities": {"status": "unsupported"}})
        with self.assertRaises(pd.DriveError):
            pd.Pair(None, lacking).state(sections=("entities",))

    def test_script_state_step_with_scene_path(self):
        lines = []
        pd.run_script(self.pair, ['{"do":"state","side":"kuluu","path":"entities[name=Funguar].anim"}'], emit=lines.append)
        self.assertEqual(json.loads(lines[0])["state"], {"kuluu": 1})


class ThreadClock:
    """A fake clock per thread, so each side's replay runs on its own timeline."""

    def __init__(self):
        self.local = threading.local()

    def clock(self):
        return getattr(self.local, "now", 0.0)

    def sleep(self, seconds):
        self.local.now = self.clock() + seconds


class FakeSender:
    """A client that records each send with the fake time, and can take `cost` seconds per key."""

    def __init__(self, time, cost=0.0):
        self.time, self.cost, self.sent = time, cost, []
        self.probed = []

    def require(self, *args):
        pass

    def chat(self, line, route="auto", sleep=None):
        self.sent.append((self.time.clock(), line))

    def guard_keys(self, names):
        self.probed.append((len(self.sent), names))

    def keys(self, names, hold=0.0, gap=0.12, sleep=None, guard=True):
        self.sent.append((self.time.clock(), names[0]))
        self.time.sleep(self.cost)


class MarkSender(FakeSender):
    """A fake client whose chat log shows the mark line `load` seconds after the start send."""

    def __init__(self, time, load):
        super().__init__(time)
        self.load, self.started = load, None

    def chat(self, line, route="auto", sleep=None):
        super().chat(line, route, sleep)
        self.started = self.time.clock()

    def chat_mark(self):
        return 0

    def chat_after(self, since, limit=100):
        shown = self.started is not None and self.time.clock() >= self.started + self.load
        return ([{"text": "??? : Are you playing detective?"}] if shown else []), since


class ReplayKeysTest(unittest.TestCase):
    SCHEDULE = {"event": {"zone": 261, "id": 36}, "start": "!cs 36", "setup": [{"do": "sleep", "s": 7}],
                "keys": [{"t": 2.5, "key": "enter"}, {"t": 4.0, "key": "enter"}, {"t": 30.0, "key": "escape"}]}

    def replay(self, side, ref_cost=0.0, kuluu_cost=0.0, **kwargs):
        time = ThreadClock()
        ref, kuluu = FakeSender(time, ref_cost), FakeSender(time, kuluu_cost)
        pair = pd.Pair(ref, kuluu, clock=time.clock, sleep=time.sleep)
        pd.replay_keys(pair, pd.parse_schedule(self.SCHEDULE), side, emit=lambda line: None, **kwargs)
        return ref.sent, kuluu.sent

    def test_keys_go_out_at_their_offsets_from_the_start_send(self):
        ref, kuluu = self.replay("kuluu", kuluu_cost=0.2)
        self.assertEqual(ref, [])
        self.assertEqual(kuluu, [(0.0, "!cs 36"), (2.5, "enter"), (4.0, "enter"), (30.0, "escape")])

    def test_the_reference_probes_its_keys_before_the_start_send(self):
        time = ThreadClock()
        ref = FakeSender(time)
        pair = pd.Pair(ref, FakeSender(time), clock=time.clock, sleep=time.sleep)
        pd.replay_keys(pair, pd.parse_schedule(self.SCHEDULE), "ref", setup=False, emit=lambda line: None)
        self.assertEqual(ref.probed, [(0, ["enter", "enter", "escape"])])

    def test_both_sides_keep_their_own_times(self):
        ref, kuluu = self.replay("both", ref_cost=1.0, setup=False)
        self.assertEqual(ref, kuluu)
        self.assertEqual([t for t, _ in ref], [0.0, 2.5, 4.0, 30.0])

    def test_anchored_keys_follow_each_sides_mark(self):
        time = ThreadClock()
        ref, kuluu = MarkSender(time, 8.0), MarkSender(time, 40.0)
        pair = pd.Pair(ref, kuluu, clock=time.clock, sleep=time.sleep)
        schedule = pd.parse_schedule({**self.SCHEDULE, "mark": {"chat": "detective", "t": 1.0}})
        pd.replay_keys(pair, schedule, setup=False, emit=lambda line: None, anchor="mark")
        for sender, load in ((ref, 8.0), (kuluu, 40.0)):
            sent = [t for t, _ in sender.sent[1:]]
            for got, key_time in zip(sent, (2.5, 4.0, 30.0)):
                self.assertAlmostEqual(got, load + key_time - 1.0, delta=pd.MARK_POLL)

    def test_a_missing_mark_fails_the_replay(self):
        time = ThreadClock()
        kuluu = MarkSender(time, 500.0)
        pair = pd.Pair(None, kuluu, clock=time.clock, sleep=time.sleep)
        schedule = pd.parse_schedule({**self.SCHEDULE, "mark": {"chat": "detective", "t": 1.0}})
        with self.assertRaisesRegex(pd.DriveError, "no chat line"):
            pd.replay_keys(pair, schedule, "kuluu", setup=False, emit=lambda line: None, anchor="mark", mark_timeout=5.0)

    def test_parse_refuses_a_mark_after_the_first_key(self):
        for bad in ({"chat": "x", "t": 2.5}, {"chat": "", "t": 1.0}, {"chat": "x"}):
            with self.subTest(bad=bad), self.assertRaises(pd.DriveError):
                pd.parse_schedule({**self.SCHEDULE, "mark": bad})

    def test_a_late_key_fails_the_replay(self):
        with self.assertRaisesRegex(pd.DriveError, "late"):
            self.replay("kuluu", kuluu_cost=3.0)

    def test_parse_refuses_bad_schedules(self):
        for bad in ({"keys": []}, {"keys": [{"t": 2, "key": "enter"}, {"t": 2, "key": "enter"}]},
                    {"keys": [{"t": 3, "key": "enter"}, {"t": 1, "key": "enter"}]}, {"keys": [{"t": -1, "key": "enter"}]},
                    {"keys": [{"key": "enter"}]}, {"start": ""}, {"event": {"zone": 261}},
                    {"setup": [{"do": "nope"}]}):
            with self.subTest(bad=bad), self.assertRaises(pd.DriveError):
                pd.parse_schedule({**self.SCHEDULE, **bad})

    def test_the_stored_event_36_schedule_parses(self):
        schedule = pd.load_schedule(pd.GOLDEN_DIR / "event-36-ceizak-keys.json")
        self.assertEqual((schedule["event"]["zone"], schedule["event"]["id"]), (261, 36))
        # The first message opens between 20.3 and 20.7 s, so an earlier key closes it only in some runs.
        self.assertGreater(schedule["keys"][0][0], 23.5)


def pair_state_sections(paths):
    import pair_state
    return pair_state.sections_for(paths)


if __name__ == "__main__":
    unittest.main()
