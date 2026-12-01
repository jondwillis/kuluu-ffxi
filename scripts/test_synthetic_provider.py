"""Checks for the synthetic provider's packet encoding and registry coverage."""

import argparse
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('synthetic_provider', ROOT / 'scripts/synthetic_provider.py')
provider = importlib.util.module_from_spec(spec)
spec.loader.exec_module(provider)


class PacketEncoding(unittest.TestCase):
    def test_header_matches_observed_lsb_capture_shape(self):
        # docs/shop-transaction-observations.json records an LSB 0x009 as '0912...': opcode 9, 36 bytes.
        packet = provider.encode_packet({'opcode': '0x009', 'size': 36, 'fields': []})
        self.assertEqual(packet[:2], bytes.fromhex('0912'))
        self.assertEqual(len(packet), 36)

    def test_master_level_message_fields(self):
        registry = provider.load_registry()
        packet = provider.encode_packet(provider.fixture(registry, 'std-message-324-master-level-sync')['packet'])
        self.assertEqual(packet.hex()[:4], '090e')
        self.assertEqual(int.from_bytes(packet[10:12], 'little'), 324)
        self.assertEqual(packet[13:23], b'Para0 10 \0')

    def test_injection_file_covers_high_opcode_read(self):
        packet = provider.encode_packet({'opcode': '0x111', 'size': 8, 'fields': []})
        # injectPacket reads 2 * header byte 1 bytes; for 0x111 that is the size plus two.
        self.assertGreaterEqual(len(provider.injection_file(packet)), packet[1] * 2)

    def test_rejects_overflowing_field(self):
        with self.assertRaises(ValueError):
            provider.encode_packet({'opcode': '0x0DE', 'size': 8,
                                    'fields': [{'offset': 6, 'type': 'u32', 'name': 'x', 'value': 1}]})


class Registry(unittest.TestCase):
    def test_every_no_provider_gap_is_classified(self):
        registry = provider.load_registry()
        census = json.loads((ROOT / 'docs/feature-census-gaps.json').read_text())
        open_no_provider = {g['scenario'] for g in census['gaps']
                            if (g.get('triage') or {}).get('provider') == 'no-provider'}
        listed = {g['scenario'] for g in registry['gaps']}
        self.assertFalse(open_no_provider - listed, 'no-provider gaps missing from the registry')
        for gap in registry['gaps']:
            self.assertIn(gap['fixture_kind'], registry['kinds'])
            self.assertTrue(gap.get('route') or gap.get('reason'), gap['scenario'])

    def test_fixtures_name_sources_and_existing_files(self):
        registry = provider.load_registry()
        ids = {f['id'] for f in registry['fixtures']}
        for item in registry['fixtures']:
            self.assertTrue(item['layout_source'])
            for overlay in item.get('overlays', [item['overlay']] if 'overlay' in item else []):
                self.assertTrue((provider.PROVIDER / overlay['file']).is_file())
        for gap in registry['gaps']:
            if 'fixture' in gap:
                self.assertIn(gap['fixture'], ids)


class LockLifecycle(unittest.TestCase):
    """Drive lock acquire and release with every external step replaced by a recorder."""

    def setUp(self):
        self.calls = []
        self.restarts = iter([0, 0])
        self.available = 8.0
        self.present = True
        self.checksum = 'good'
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        stage = Path(self.tmp.name)
        (stage / 'overlays').mkdir()
        (stage / 'overlays.compose.yaml').write_text('x')
        baseline = stage / 'baseline'
        baseline.mkdir()
        (baseline / 'xidb.sql').write_text('dump')
        (baseline / 'baseline.sha256').write_text(provider.file_sha256(baseline / 'xidb.sql') + '  xidb.sql\n')
        (baseline / 'baseline.tables.json').write_text(json.dumps({'checksum': 'good'}))

        def rec(name, result=None):
            def fake(*a, **k):
                self.calls.append(name)
                return result
            return fake

        def next_restart(*a, **k):
            self.calls.append('restart_count')
            return next(self.restarts)

        patches = {
            'STAGE': stage, 'BASELINE_DIR': baseline,
            'lease_acquire': rec('lease_acquire'),
            'lease_release': rec('lease_release', True),
            'lease_cli': rec('lease_cli'),
            'restart_count': next_restart,
            'available_memory_gib': lambda: self.available,
            'start_stack': rec('start'),
            'login_probe': rec('login', True),
            'stop_stack': rec('stop'),
            'database_present': lambda: self.present,
            'compose': rec('compose'),
            'wait_healthy': rec('healthy'),
            'run_cmd': rec('run_cmd'),
            'table_checksum': lambda: self.checksum,
        }
        for name, value in patches.items():
            patcher = mock.patch.object(provider, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.args = argparse.Namespace(owner='me', ttl='2h', wait_timeout='1m', note='')

    def test_acquire_orders_lease_guard_start_login(self):
        provider.lock_acquire(self.args)
        self.assertEqual(self.calls, ['lease_acquire', 'restart_count', 'start', 'login',
                                      'restart_count'])

    def test_memory_guard_refusal_releases_lease_and_does_not_start(self):
        self.available = 1.0
        with self.assertRaises(SystemExit) as raised:
            provider.lock_acquire(self.args)
        self.assertIn('refusing to start', str(raised.exception))
        self.assertNotIn('start', self.calls)
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_restart_count_increase_stops_and_releases(self):
        self.restarts = iter([0, 1])
        with self.assertRaises(SystemExit) as raised:
            provider.lock_acquire(self.args)
        self.assertIn('RestartCount', str(raised.exception))
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_failed_lease_acquire_starts_nothing_and_releases_nothing(self):
        def refuse(*a):
            raise provider.LockError('busy')
        with mock.patch.object(provider, 'lease_acquire', refuse):
            with self.assertRaises(SystemExit):
                provider.lock_acquire(self.args)
        self.assertEqual(self.calls, [])

    def test_release_resets_then_stops_then_releases(self):
        provider.lock_release(self.args)
        stage = provider.STAGE
        self.assertFalse((stage / 'overlays').exists())
        self.assertFalse((stage / 'overlays.compose.yaml').exists())
        self.assertEqual([c for c in self.calls if c in ('stop', 'lease_release')],
                         ['stop', 'lease_release'])

    def test_release_with_nothing_started_still_releases(self):
        self.present = False
        provider.lock_release(self.args)
        self.assertNotIn('run_cmd', self.calls)
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_checksum_mismatch_fails_loudly_and_keeps_lease(self):
        self.checksum = 'bad'
        with self.assertRaises(SystemExit) as raised:
            provider.lock_release(self.args)
        self.assertNotEqual(raised.exception.code, 0)
        self.assertIn('stop', self.calls)
        self.assertNotIn('lease_release', self.calls)

    def test_missing_baseline_fails_without_releasing(self):
        (provider.BASELINE_DIR / 'baseline.sha256').unlink()
        with self.assertRaises(SystemExit):
            provider.lock_release(self.args)
        self.assertNotIn('lease_release', self.calls)

    def test_parse_size(self):
        self.assertEqual(provider.parse_size('1.5GiB'), 1.5 * 2**30)
        with self.assertRaises(ValueError):
            provider.parse_size('lots')


if __name__ == '__main__':
    unittest.main()
