import json, socket, sys, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_packet_tap as tap


def serve(replies):
    srv = socket.socket()
    srv.bind(("127.0.0.1", 0))
    srv.listen(1)
    seen = []

    def run():
        c, _ = srv.accept()
        buf = b""
        while True:
            d = c.recv(65536)
            if not d:
                return
            buf += d
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                req = json.loads(line)
                seen.append(req["args"]["code"])
                c.sendall((json.dumps({"id": req["id"], "ok": True, "result": replies(req["args"]["code"])}) + "\n").encode())

    threading.Thread(target=run, daemon=True).start()
    return srv.getsockname()[1], seen


class TapTest(unittest.TestCase):
    def test_lua_ids(self):
        self.assertEqual(tap.lua_ids([]), "nil")
        self.assertEqual(tap.lua_ids([40, 42]), "{[40]=true,[42]=true}")

    def test_install_code_has_no_unresolved_tokens_and_filters(self):
        code = tap.install_code([40])
        self.assertNotIn("@", code)
        self.assertIn("ids = {[40]=true}", code)
        self.assertIn("'packet_in'", code)

    def test_c2s_install_listens_to_packet_out_and_payload_needs_ids(self):
        code = tap.install_code([0xDD], True, "c2s")
        self.assertNotIn("@", code)
        self.assertIn("'packet_out'", code)
        self.assertIn("dir = 'c2s'", code)
        with self.assertRaises(ValueError):
            tap.install_code([], True, "c2s")
        with self.assertRaises(ValueError):
            tap.install_code([1], False, "x")

    def test_offset_and_conversion(self):
        port, _ = serve(lambda code: "1000.500000")
        off, err = tap.clock_offset(tap.Control(port))
        self.assertLess(off, 1000.5)
        self.assertGreaterEqual(err, 0)
        doc = tap.to_monotonic({"clock": "1010.5", "frame": "7", "records": [{"t": "1005.25", "frame": "3"}]}, 1000.0)
        self.assertAlmostEqual(doc["records"][0]["t_mono"], 5.25)
        self.assertEqual(doc["records"][0]["frame"], 3)
        self.assertEqual(doc["frame"], 7)


if __name__ == "__main__":
    unittest.main()
