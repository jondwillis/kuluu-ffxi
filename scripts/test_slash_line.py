import json, socket, sys, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import slash_line as sl


class Fake:
    """One-connection JSON-line server; `reply` maps a request to a reply line or None."""

    def __init__(self, reply):
        self.seen, self.reply = [], reply
        self.srv = socket.socket()
        self.srv.bind(("127.0.0.1", 0))
        self.srv.listen(1)
        self.port = self.srv.getsockname()[1]
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        conn, _ = self.srv.accept()
        buf = b""
        while data := conn.recv(4096):
            buf += data
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                msg = json.loads(line)
                self.seen.append(msg)
                out = self.reply(msg)
                if out is not None:
                    conn.sendall((json.dumps(out) + "\n").encode())


class SlashLineTest(unittest.TestCase):
    def test_kuluu_steps_reject_gm_and_never_start_with_enter(self):
        with self.assertRaises(ValueError):
            sl.kuluu_steps("!additem 6457 1")
        first, pause, last = sl.kuluu_steps('/item "Flarelet" <me>')
        self.assertEqual(first, [{"text": '/item "Flarelet" <me>'}])
        self.assertEqual(last, [{"key": "Enter"}])
        self.assertGreaterEqual(pause, 0.5)

    def test_reference_returns_only_new_lines(self):
        def reply(msg):
            args = msg["args"]
            if msg["cmd"] == "chat_log":
                lines = [{"seq": 5, "text": "old"}, {"seq": 6, "text": "X uses a flarelet."}]
                return {"id": msg["id"], "ok": True, "result": {"last": 5 if args["limit"] == 1 else 6,
                        "lines": [x for x in lines if x["seq"] > args["since"]]}}
            return {"id": msg["id"], "ok": True, "result": True}

        fake = Fake(reply)
        self.assertEqual(sl.run_reference(fake.port, "/item x", 0), [(6, "X uses a flarelet.")])
        self.assertEqual(fake.seen[1]["args"], {"line": "/item x"})

    def test_kuluu_requires_chat_mode_before_enter(self):
        modes = iter(["menu"])
        fake = Fake(lambda m: {"query": "world_input", "input_mode": next(modes)} if "query" in m else None)
        with self.assertRaises(RuntimeError):
            sl.run_kuluu(fake.port, "/ja x", 0)
        self.assertNotIn({"key": "Enter"}, fake.seen)

    def test_kuluu_submits_enter_when_chat_open(self):
        modes = iter(["chat", "world"])
        fake = Fake(lambda m: {"query": "world_input", "input_mode": next(modes)} if "query" in m else None)
        self.assertEqual(sl.run_kuluu(fake.port, "/ja x", 0), "world")
        self.assertIn({"key": "Enter"}, fake.seen)


if __name__ == "__main__":
    unittest.main()
