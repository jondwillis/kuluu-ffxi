import json, os, socket, sys, tempfile, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import capture_keydrive as ck


class Burst(unittest.TestCase):
    def test_request_uses_an_absolute_dir_and_frame_count(self):
        req = ck.burst_request("rel/out", 30, 10)["capture_burst"]
        self.assertTrue(os.path.isabs(req["dir"]))
        self.assertEqual((req["fps"], req["count"]), (30, 300))

    def test_run_burst_returns_the_client_document(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        with tempfile.TemporaryDirectory() as out:
            def client():
                c, _ = srv.accept()
                line = json.loads(c.makefile().readline())["capture_burst"]
                doc = {"complete": True, "requested_count": line["count"],
                       "summary": {"written": line["count"], "achieved_fps": 31.0, "max_gap_s": 0.04}}
                Path(line["dir"], "timestamps.json").write_text(json.dumps(doc))

            threading.Thread(target=client, daemon=True).start()
            doc = ck.run_burst("127.0.0.1", srv.getsockname()[1], out, 30, 1, wait=2)
            self.assertEqual(doc["requested_count"], 30)
            self.assertTrue(doc["complete"])


if __name__ == "__main__":
    unittest.main()
