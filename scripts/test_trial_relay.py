#!/usr/bin/env python3
"""Tests for the port set and the check mode of scripts/trial_relay.py."""
import importlib.util
import socket
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("trial_relay", Path(__file__).with_name("trial_relay.py"))
relay = importlib.util.module_from_spec(spec)
spec.loader.exec_module(relay)


class PortSetTest(unittest.TestCase):
    def test_each_server_has_four_distinct_ports(self):
        for ports in relay.SERVER_PORTS.values():
            self.assertEqual(len(set(ports)), 4)

    def test_lock_ports_are_relayed(self):
        self.assertEqual(relay.SERVER_PORTS["lock"], (59431, 59430, 59001, 59002))
        self.assertTrue(set(relay.SERVER_PORTS["lock"]) <= set(relay.PORTS))

    def test_ports_do_not_overlap(self):
        self.assertEqual(len(relay.PORTS), len(set(relay.PORTS)))


class CheckPortsTest(unittest.TestCase):
    def test_default_skips_the_lock_server(self):
        self.assertEqual(relay.check_ports(), relay.SERVER_PORTS["trial"])

    def test_lock_flag_adds_the_lock_ports(self):
        self.assertEqual(relay.check_ports(lock=True), relay.PORTS)

    def test_only_selects_one_server(self):
        self.assertEqual(relay.check_ports("lock"), relay.SERVER_PORTS["lock"])


class CheckTest(unittest.TestCase):
    def test_check_reports_open_and_closed_ports(self):
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        open_port = listener.getsockname()[1]
        closed = socket.socket()
        closed.bind(("127.0.0.1", 0))
        closed_port = closed.getsockname()[1]
        closed.close()
        try:
            self.assertFalse(relay.check("127.0.0.1", (open_port,)))
            self.assertTrue(relay.check("127.0.0.1", (open_port, closed_port)))
        finally:
            listener.close()


if __name__ == "__main__":
    unittest.main()
