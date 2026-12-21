import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive as pd
import slash_line
import world_state_guard as g


def shared(port):
    return "shared"


class GuardTest(unittest.TestCase):
    def tearDown(self):
        g.allow_shared_world_state(False)

    def test_line_match(self):
        for line in ("!addtime 1886", " !SetWeather 4", "!weather 1", "!exec player:SetTimeOffset(5)", "!exec x;setWeather(1)"):
            self.assertTrue(g.is_world_state_line(line), line)
        for line in ("!pos 1 2 3", "!exec player:addTreasure(1)", "/echo !addtime", "!addtimex 1", ""):
            self.assertFalse(g.is_world_state_line(line), line)

    def test_shared_refused_with_route(self):
        with self.assertRaises(g.WorldStateRefused) as err:
            g.check("!addtime 1886", 9000, server=shared)
        self.assertIn("lock acquire --why time", str(err.exception))
        self.assertIn("--allow-shared-world-state", str(err.exception))
        with self.assertRaises(g.WorldStateRefused) as err:
            g.check("!setweather 4", 9000, server=shared)
        self.assertIn("--why weather", str(err.exception))

    def test_unknown_refused_local_lock_allowed(self):
        with self.assertRaises(g.WorldStateRefused):
            g.check("!addtime 1", None)
        with self.assertRaises(g.WorldStateRefused):
            g.check("!addtime 1", 9000, server=lambda p: None)
        for where in ("lock", "local"):
            g.check("!addtime 1", 9000, server=lambda p, w=where: w)

    def test_other_lines_never_look_up(self):
        g.check("!pos 1 2 3", 9000, server=mock.Mock(side_effect=AssertionError))

    def test_override(self):
        g.allow_shared_world_state()
        g.check("!addtime 1", 9000, server=shared)

    def test_server_of_reads_process_args(self):
        listener = lambda port: 42
        for args, want in (("xi --authport 58431 --dataport 1", "shared"), ("kuluu --server 127.0.0.1 --auth-port 59431 play", "lock"),
                           ("kuluu --auth-port 57441 play", "local"), ("kuluu play", None)):
            self.assertEqual(g.server_of(9000, listener, lambda pid, a=args: a), want)
        self.assertIsNone(g.server_of(9000, lambda p: None, lambda pid: ""))

    def test_pair_drive_paths_refuse(self):
        with mock.patch.object(g, "server_of", shared):
            ref, kul = pd.Reference(9), pd.Kuluu(agent="/tmp/x", key_port=9)
            for call in (lambda: ref.chat("!addtime 5"), lambda: ref.call("chat_send", {"line": "!weather 1"}),
                         lambda: kul.chat("!exec player:SetTimeOffset(1)"), lambda: kul.agent_send({"cmd": "chat", "kind": 0, "text": "!setweather 2"})):
                with self.assertRaises(pd.DriveError) as err:
                    call()
                self.assertIn("lock acquire", str(err.exception))

    def test_slash_line_refuses(self):
        with mock.patch.object(g, "server_of", shared):
            with self.assertRaises(g.WorldStateRefused):
                slash_line.run_reference(9, "!addtime 1", 0)
            with self.assertRaises(g.WorldStateRefused):
                slash_line.run_kuluu(9, "!addtime 1", 0)
            with self.assertRaises(SystemExit):
                slash_line.main(["reference", "--port", "9", "!addtime 1"])


if __name__ == "__main__":
    unittest.main()
