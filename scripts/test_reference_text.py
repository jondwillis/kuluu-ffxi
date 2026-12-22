import json, socket, sys, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_text as rt


class FakePort:
    def __init__(self):
        self.seen = []
        self.srv = socket.socket()
        self.srv.bind(("127.0.0.1", 0))
        self.srv.listen(1)
        self.port = self.srv.getsockname()[1]
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        conn, _ = self.srv.accept()
        for line in conn.makefile():
            req = json.loads(line)
            self.seen.append(req)
            conn.sendall((json.dumps({"id": req["id"], "ok": True, "result": {"ok": True, "pushed": 1}}) + "\n").encode())


class ReferenceTextTest(unittest.TestCase):
    def test_text_template(self):
        code = rt.build_code("text", rt.text_items("Ab"))
        self.assertIn("{ 65, 98 }", code)
        self.assertIn("'text'", code)
        self.assertNotIn("@", code)

    def test_non_ascii_goes_as_one_utf8_string(self):
        code = rt.build_code("text", rt.text_items("é"))
        self.assertIn("{ '\\195\\169' }", code)

    def test_keys_with_scancodes(self):
        code = rt.build_code("keys", rt.key_items(["backspace", "tab"]))
        self.assertIn("{ 42, 43 }", code)

    def test_text_with_keys_scancodes(self):
        code = rt.build_code("text", rt.text_items("/p "), True)
        self.assertIn("{ 56, 19, 44 }", code)

    def test_refusals(self):
        for bad in ("", "x" * 65, "a\nb"):
            with self.assertRaises(rt.TextError):
                rt.build_code("text", rt.text_items(bad))
        with self.assertRaises(rt.TextError):
            rt.key_items(["f13"])
        with self.assertRaises(rt.TextError):
            rt.build_code("text", rt.text_items("A"), True)

    def test_run_sends_one_lua_action(self):
        fake = FakePort()
        self.assertEqual(rt.run(fake.port, "text", rt.text_items("hi")), {"ok": True, "pushed": 1})
        self.assertEqual(fake.seen[0]["cmd"], "lua")


if __name__ == "__main__":
    unittest.main()
