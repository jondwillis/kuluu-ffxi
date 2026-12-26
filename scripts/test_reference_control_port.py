"""Control port selection and leasing for run-reference.py, tested without launching anything."""
import contextlib
import io
import os
from pathlib import Path
import runpy
import socket
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lease  # noqa: E402

REFERENCE = runpy.run_path(str(Path(__file__).with_name('run-reference.py')))
claim = REFERENCE['claim_control_port']


def anything_free(port):
    return True


class ControlPortClaim(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        env = mock.patch.dict(os.environ, {'KULUU_LEASE_DIR': directory.name}, clear=False)
        env.start()
        self.addCleanup(env.stop)

    def leases(self):
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            return state

    def manual(self, port, owner):
        with contextlib.redirect_stdout(io.StringIO()), mock.patch.object(lease, 'port_free', return_value=True):
            self.assertEqual(lease.main(['acquire', f'reference-port:{port}', '--owner', owner]), 0)

    def test_two_launches_before_either_listens_get_distinct_leased_ports(self):
        first = claim({'BEADS_ACTOR': 'a'}, os.getpid(), anything_free)
        second = claim({'BEADS_ACTOR': 'b'}, os.getppid(), anything_free)
        self.assertEqual((first, second), ((54300, None), (54301, None)))
        self.assertEqual(self.leases()['reference-port:54301']['owner'], 'b')

    def test_two_launches_of_one_actor_also_get_distinct_ports(self):
        self.assertEqual(claim({'BEADS_ACTOR': 'a'}, os.getppid(), anything_free), (54300, None))
        self.assertEqual(claim({'BEADS_ACTOR': 'a'}, os.getpid(), anything_free), (54301, None))

    def test_a_listening_port_is_refused_and_names_the_holder(self):
        with socket.socket() as server, mock.patch.object(lease, 'listeners', return_value=[(77, '/x/kuluu')]):
            server.bind(('127.0.0.1', 0))
            server.listen()
            port = server.getsockname()[1]
            got, error = claim({'XI_CONTROL_PORT': str(port)}, os.getpid())
        self.assertIsNone(got)
        self.assertIn(f'control port {port} is in use: PID 77 (kuluu) is listening', error)
        self.assertEqual(self.leases(), {})

    def test_the_launcher_exits_non_zero_on_a_listening_port(self):
        # choose_control_port is what main() reports and returns 2 on.
        port, error = REFERENCE['choose_control_port']({'XI_CONTROL_PORT': '54311'}, os.getpid(), lambda p: False)
        self.assertIsNone(port)
        self.assertIn('in use', error)

    def test_another_owners_lease_is_skipped_or_refused_by_name(self):
        self.manual(54300, 'b')
        self.assertEqual(claim({'BEADS_ACTOR': 'a'}, os.getpid(), anything_free), (54301, None))
        port, error = claim({'BEADS_ACTOR': 'a', 'XI_CONTROL_PORT': '54300'}, os.getpid(), anything_free)
        self.assertIsNone(port)
        self.assertIn('b leases it', error)

    def test_the_actors_own_leased_port_comes_first_and_stays_a_manual_lease(self):
        self.manual(54311, 'a')
        self.assertEqual(claim({'BEADS_ACTOR': 'a'}, os.getpid(), anything_free), (54311, None))
        self.assertFalse(self.leases()['reference-port:54311']['launch_lease'])

    def test_a_dead_launchers_own_lease_is_free_for_the_next_owner(self):
        with mock.patch.object(lease, 'process_start', return_value=None):
            self.assertEqual(claim({}, 4242, anything_free), (54300, None))
            self.assertEqual(claim({'BEADS_ACTOR': 'b', 'XI_CONTROL_PORT': '54300'}, os.getpid(), anything_free),
                             (54300, None))
        self.assertEqual(self.leases()['reference-port:54300']['owner'], 'b')

    def test_a_bad_value_is_refused(self):
        port, error = claim({'XI_CONTROL_PORT': 'abc'}, os.getpid())
        self.assertIsNone(port)
        self.assertIn('not a port', error)

    def test_a_failed_lease_store_still_gives_a_free_port(self):
        with mock.patch.object(lease, 'locked_state', side_effect=OSError('no store')), \
                mock.patch.object(REFERENCE['time'], 'sleep'), contextlib.redirect_stderr(io.StringIO()) as err:
            got = REFERENCE['choose_control_port']({}, os.getpid(), lambda p: p != 54300)
        self.assertEqual(got, (54301, None))
        self.assertIn('no store', err.getvalue())


if __name__ == '__main__':
    unittest.main()
