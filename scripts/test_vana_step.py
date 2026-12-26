"""Stepped clock moves: every jump is bounded, none goes backward, and a silent client fails the run."""

import contextlib
import io
import unittest

import vana_step
import vana_time

START = 1_798_000_000.0


class Server:
    """A map server and one client: a clock offset, and the `!time` line each command prints."""

    def __init__(self, offset=0, latency=0.5):
        self.now, self.offset, self.latency = START, offset, latency
        self.lines, self.jumps, self.sent = [], [], []
        self.pending = []
        self.connected = True

    def clock(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds

    def send(self, line):
        self.sent.append(line)
        if not self.connected:
            return
        if line.startswith("!addtime "):
            new = int(line.split()[1])
            self.jumps.append(new - self.offset)
            self.offset = new
        seconds = int(self.now + self.offset - vana_time.VANADIEL_EPOCH)
        self.pending.append(f"It has been 1 Vana'diel days ({seconds} seconds) since the Vana'diel epoch.")

    def chat_mark(self):
        return len(self.lines)

    def chat_after(self, mark):
        if self.pending:
            self.now += self.latency
            self.lines += [{"text": text} for text in self.pending]
            self.pending = []
        return self.lines[mark:], len(self.lines)

    def link(self, name="kuluu"):
        return vana_step.Link(name, self, self.send, clock=self.clock, sleep=self.sleep)


def run(server, remaining, **kw):
    return vana_step.run_steps(server.link(), remaining, clock=server.clock, sleep=server.sleep,
                               emit=lambda _: None, **kw)


class Steps(unittest.TestCase):
    def test_a_vana_day_goes_in_bounded_forward_jumps(self):
        server = Server()
        self.assertEqual(run(server, vana_step.remaining_to_offset(3456)), 3456)
        self.assertEqual(server.offset, 3456)
        self.assertTrue(all(0 < jump <= vana_step.STEP_SECONDS for jump in server.jumps), server.jumps)

    def test_a_backward_move_is_refused_before_any_jump(self):
        server = Server(offset=600)
        with self.assertRaisesRegex(vana_step.StepError, "refused"):
            run(server, vana_step.remaining_to_offset(0))
        self.assertEqual(server.sent, ["!time"])

    def test_the_offset_in_force_needs_no_jump(self):
        server = Server(offset=600, latency=3)
        run(server, vana_step.remaining_to_offset(600))
        self.assertEqual(server.jumps, [])

    def test_a_slow_first_reading_never_lengthens_a_jump(self):
        server = Server(offset=500, latency=10)
        run(server, vana_step.remaining_to_offset(700))
        self.assertLessEqual(max(server.jumps), vana_step.STEP_SECONDS)
        self.assertEqual(server.offset, 700)

    def test_a_time_of_day_is_reached_while_the_clock_runs(self):
        server = Server()
        run(server, vana_step.remaining_to_time(17 * 60, 5))
        shown = vana_time.vana_time(server.now + server.offset)
        # Five Vana'diel minutes early, and at most one pause of running clock later.
        self.assertIn((shown.hour, shown.minute // 10), [(16, 5), (17, 0)])
        self.assertTrue(all(0 < jump <= vana_step.STEP_SECONDS for jump in server.jumps), server.jumps)

    def test_a_dropped_client_stops_the_run(self):
        server = Server()
        link = server.link()
        real_send = server.send

        def drop_after_two(line):
            server.connected = len(server.jumps) < 2
            real_send(line)

        link.send = drop_after_two
        with self.assertRaisesRegex(vana_step.StepError, "no clock reply"):
            vana_step.run_steps(link, vana_step.remaining_to_offset(3456), clock=server.clock, sleep=server.sleep,
                                emit=lambda _: None)
        self.assertEqual(len(server.jumps), 2)

    def test_a_server_that_reports_another_offset_stops_the_run(self):
        server = Server()
        link = server.link()
        link.send = lambda line: server.send("!time")
        with self.assertRaisesRegex(vana_step.StepError, "not 40 s"):
            vana_step.run_steps(link, vana_step.remaining_to_offset(100), clock=server.clock, sleep=server.sleep,
                                emit=lambda _: None)


class CommandLine(unittest.TestCase):
    def main(self, *argv, links=None):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = vana_step.main(list(argv), links=links)
        return code, out.getvalue(), err.getvalue()

    def test_status_reports_every_client(self):
        server = Server(offset=600)
        code, out, _ = self.main("--status", links=[server.link("kuluu"), server.link("reference")])
        self.assertEqual(code, 0)
        self.assertIn('"reference"', out)
        self.assertEqual(server.jumps, [])

    def test_a_refusal_exits_nonzero(self):
        code, _, err = self.main("--offset", "0", links=[Server(offset=600).link()])
        self.assertEqual(code, 1)
        self.assertIn("backward", err)

    def test_the_step_and_pause_limits_are_enforced(self):
        for argv in (["--status", "--step", "60"], ["--status", "--interval", "1"]):
            with self.assertRaises(SystemExit):
                self.main(*argv, links=[])


if __name__ == "__main__":
    unittest.main()
