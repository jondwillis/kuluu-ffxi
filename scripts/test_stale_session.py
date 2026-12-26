#!/usr/bin/env python3
"""Tests for the pre-login stale session check."""

import io
import unittest

import stale_session as s

ACTOR = {"KULUU_TRIAL_TIMING": "off"}


class FakeServer:
    def __init__(self, rows, drop_after=None):
        self.rows, self.drop_after, self.reads, self.statements = list(rows), drop_after, 0, []

    def __call__(self, _server, statement):
        self.statements.append(statement)
        self.reads += 1
        if self.drop_after is not None and self.reads > self.drop_after:
            self.rows = []
        return [list(row) for row in self.rows]


class Clock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


def prepare(server, *, attached=(), environment=ACTOR, wait=150):
    clock = Clock()
    stream = io.StringIO()
    result = s.prepare_login(58431, "jwnat1102", environment, sql=server, attached=lambda *_: list(attached),
                             sleep=clock.sleep, clock=clock, stream=stream, wait=wait)
    return result, clock.now, stream.getvalue()


class PrepareLoginTest(unittest.TestCase):
    def test_no_session_logs_in_at_once(self):
        self.assertEqual(prepare(FakeServer([]))[0], "clear")

    def test_a_running_client_on_the_account_stops_the_launch(self):
        server = FakeServer([("8", "Shadenative")])
        with self.assertRaises(SystemExit) as stop:
            prepare(server, attached=[4242])
        self.assertEqual(stop.exception.code, s.EXIT_ATTACHED)

    def test_a_stale_row_waits_for_the_server_timeout_and_never_deletes(self):
        server = FakeServer([("8", "Shadenative")], drop_after=3)
        result, waited, text = prepare(server)
        self.assertEqual(result, "clear")
        self.assertEqual(waited, 15)
        self.assertTrue(all(statement.startswith("SELECT") for statement in server.statements))
        self.assertIn("waiting up to 150 s", text)

    def test_a_row_that_stays_queues_with_exit_75(self):
        with self.assertRaises(SystemExit) as stop:
            prepare(FakeServer([("8", "Shadenative")]), wait=20)
        self.assertEqual(stop.exception.code, s.EXIT_QUEUE)

    def test_unreadable_server_launches_unchecked(self):
        def broken(_server, _statement):
            raise RuntimeError("no docker context")
        self.assertEqual(prepare(broken)[0], "unchecked")

    def test_unknown_server_or_odd_account_is_skipped(self):
        self.assertEqual(s.prepare_login(12345, "jwnat1102", ACTOR), "skipped")
        self.assertEqual(s.prepare_login(58431, "x'; DROP", ACTOR), "skipped")
        self.assertEqual(s.prepare_login(58431, "jwnat1102", {"KULUU_SESSION_CHECK": "off"}), "skipped")


class UnloadedZoneTest(unittest.TestCase):
    def local(self, outside):
        def server(_server, statement):
            return [list(row) for row in outside] if "zone_settings" in statement else []
        return s.prepare_login(57441, "jwnat1102", ACTOR, character="Shadenative", sql=server,
                               attached=lambda *_: [], stream=io.StringIO())

    def test_a_character_saved_outside_the_zone_list_stops_the_launch(self):
        with self.assertRaises(SystemExit) as stop:
            self.local([("Shadenative", "234")])
        self.assertEqual(stop.exception.code, s.EXIT_UNLOADED_ZONE)

    def test_a_character_in_a_loaded_zone_logs_in(self):
        self.assertEqual(self.local([]), "clear")

    def test_the_shared_server_is_not_asked_for_zones(self):
        server = FakeServer([])
        prepare(server)
        self.assertFalse(any("zone_settings" in statement for statement in server.statements))


class MissingAccountTest(unittest.TestCase):
    def local(self, count, stream=None):
        def server(_server, statement):
            return [[count]] if "COUNT(*) FROM accounts" in statement else []
        return s.prepare_login(57441, "xstp13", ACTOR, sql=server, attached=lambda *_: [],
                               stream=stream or io.StringIO())

    def test_an_account_the_slot_lacks_stops_the_launch_and_is_named(self):
        stream = io.StringIO()
        with self.assertRaises(SystemExit) as stop:
            self.local("0", stream)
        self.assertEqual(stop.exception.code, s.EXIT_NO_ACCOUNT)
        self.assertIn("local slot 1 has no account xstp13", stream.getvalue())

    def test_a_known_account_logs_in(self):
        self.assertEqual(self.local("1"), "clear")

    def test_the_shared_server_is_not_asked_for_the_account(self):
        server = FakeServer([])
        prepare(server)
        self.assertFalse(any("COUNT(*)" in statement for statement in server.statements))


class ServerTest(unittest.TestCase):
    def test_local_slots_map_to_their_container(self):
        self.assertIn("xi-local-database-1", s.server_for(57431)["sql"])
        self.assertIn("xi-local-3-database-1", s.server_for(57461)["sql"])
        self.assertIsNone(s.server_for(57435))
        self.assertIsNone(s.server_for(59431))
        self.assertEqual(s.server_for(58431)["name"], "xi-trial")


class AttachedTest(unittest.TestCase):
    def run_with(self, clients, texts, tmp_user="jwnat1102"):
        return s.attached_clients(tmp_user, ["Shadenative"], clients=lambda: clients,
                                  text=lambda pid, environment=False: texts[pid])

    def test_reference_matches_on_its_user_argument(self):
        texts = {1: "/x/Final Fantasy XI --user jwnat1102 --dataport 1", 2: "/x/Final Fantasy XI --user other"}
        self.assertEqual(self.run_with({1: "reference", 2: "reference"}, texts), [1])

    def test_kuluu_matches_on_character_when_credentials_are_unreadable(self):
        texts = {1: "/t/kuluu --server 127.0.0.1 play --character Shadenative",
                 2: "/t/kuluu --server 127.0.0.1 play --character Shadecheck",
                 3: "/t/kuluu --server 127.0.0.1 play"}
        self.assertEqual(self.run_with({1: "kuluu", 2: "kuluu", 3: "kuluu"}, texts), [1, 3])


if __name__ == "__main__":
    unittest.main()
