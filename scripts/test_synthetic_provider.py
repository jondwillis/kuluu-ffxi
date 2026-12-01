"""Checks for the synthetic provider's packet encoding and registry coverage."""

import importlib.util
import json
from pathlib import Path
import unittest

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


if __name__ == '__main__':
    unittest.main()
