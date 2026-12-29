import json, socket, sys, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_text as rt


class FakePort:
    def __init__(self, state=None, chat_open=False, line=None):
        self.seen = []
        self.state, self.chat_open, self.line = state or {}, chat_open, line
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
            if req["cmd"] == "state":
                result = self.state
            elif req["args"]["code"] == rt.FIELD_STATE:
                result = {"open": self.chat_open}
                if self.line is not None:
                    result["state"] = self.line
            else:
                result = {"ok": True, "pushed": 1}
            conn.sendall((json.dumps({"id": req["id"], "ok": True, "result": result}) + "\n").encode())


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
        self.assertEqual([req["cmd"] for req in fake.seen], ["state", "lua"])

    def test_text_with_no_field_focused_is_refused_and_not_pushed(self):
        fake = FakePort(state={"player": {"name": "Shadecheck"}, "menu": ""})
        with self.assertRaisesRegex(rt.TextError, "no text field has focus"):
            rt.run(fake.port, "text", rt.text_items("hi"))
        self.assertEqual(len(fake.seen), 2)

    def test_a_field_out_of_edit_mode_is_refused_and_not_pushed(self):
        for line, chat_open in ((1, False), (2, True), (3, True)):
            fake = FakePort(state={"player": {"name": "Shadecheck"}, "menu": "lsname"}, chat_open=chat_open, line=line)
            with self.assertRaisesRegex(rt.TextError, "no text field is in edit mode"):
                rt.run(fake.port, "text", rt.text_items("hi"))
            self.assertEqual(len(fake.seen), 2)

    def test_edit_mode_an_unreadable_state_and_key_events_let_text_through(self):
        world = {"player": {"name": "Shadecheck"}, "menu": ""}
        menu = {**world, "menu": "lsname"}
        for fake, with_keys in (
                (FakePort(state=menu, chat_open=True, line=4), False),
                (FakePort(state=world, chat_open=True, line=5), False),
                # A state outside 1..5, or one that the host's open flag contradicts, is a wrong address.
                (FakePort(state=menu, chat_open=False, line=0), False),
                (FakePort(state=menu, chat_open=False, line=0x7F0010), False),
                (FakePort(state=menu, chat_open=True, line=1), False),
                (FakePort(state=menu, chat_open=False, line=3), False),
                (FakePort(state=menu), False),
                (FakePort(state=world, chat_open=True), False),
                (FakePort(state={"login_status": 0}), False),
                (FakePort(state=world, line=1), True)):
            self.assertEqual(rt.run(fake.port, "text", rt.text_items("hi"), with_keys)["pushed"], 1)


if __name__ == "__main__":
    unittest.main()
