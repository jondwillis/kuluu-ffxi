"""Checks for the synthetic provider's packet encoding and registry coverage."""

import argparse
import contextlib
import importlib.util
import io
import json
import struct
import math
import os
import re
import shutil
import socket
import ssl
import subprocess
import sys
from pathlib import Path
import tempfile
import threading
import unittest
from unittest import mock
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
from checkout_root import resolve  # noqa: E402
# The pinned LSB checkout that build-image uses; vendor/server has no git history.
LSB_SOURCE = Path(os.environ.get('XI_LSB_SOURCE') or resolve('build/lsb-server', ROOT))
spec = importlib.util.spec_from_file_location('synthetic_provider', ROOT / 'scripts/synthetic_provider.py')
provider = importlib.util.module_from_spec(spec)
spec.loader.exec_module(provider)


LSB_IMAGE = os.environ.get(
    'KULUU_LSB_IMAGE',
    'ghcr.io/landsandboat/server@sha256:3177d4f6aeffc68968a8c2405a8ccfc57068940444840f16a1d91aeb8c5d31db')
_LUA = []


def lua_command():
    """Return argv for a LuaJIT (Lua 5.1 dialect, as the LSB server uses), or None.

    Prefers a throwaway container of the local LSB server image with the provider
    directory mounted read-only at the same path. Falls back to a local luajit or lua5.1.
    """
    if _LUA:
        return _LUA[0]
    cmd = None
    docker = shutil.which('docker')
    if docker:
        try:
            have = subprocess.run([docker, 'image', 'inspect', LSB_IMAGE], capture_output=True, timeout=30)
        except (OSError, subprocess.TimeoutExpired):
            have = None
        if have is not None and have.returncode == 0:
            cmd = [docker, 'run', '--rm', '--network', 'none', '--platform', 'linux/amd64',
                   '-v', f'{provider.PROVIDER}:{provider.PROVIDER}:ro', '--entrypoint', 'luajit', LSB_IMAGE]
    if cmd is None:
        for name in ('luajit', 'lua5.1', 'lua'):
            if shutil.which(name):
                cmd = [shutil.which(name)]
                break
    _LUA.append(cmd)
    return cmd


def require_lua(case):
    cmd = lua_command()
    if not cmd:
        case.skipTest('no Lua interpreter: need docker with the LSB server image, or a local luajit/lua5.1')
    return cmd


class FakeAuth:
    """A TLS auth server that answers every login with one result code, and a plain data port."""

    def __init__(self, directory, result):
        cert, key = directory / 'cert.pem', directory / 'key.pem'
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                        '-subj', '/CN=localhost', '-keyout', str(key), '-out', str(cert)],
                       check=True, capture_output=True)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        self.requests = []
        self.result = result
        self.data = socket.create_server(('127.0.0.1', 0))
        self.auth = socket.create_server(('127.0.0.1', 0))
        self.context = context
        self.thread = threading.Thread(target=self.serve, daemon=True)
        self.thread.start()

    def serve(self):
        while True:
            try:
                raw, _ = self.auth.accept()
                with self.context.wrap_socket(raw, server_side=True) as tls:
                    self.requests.append(json.loads(tls.recv(4096)))
                    tls.sendall(json.dumps({'result': self.result}).encode())
            except (OSError, ValueError):
                return

    def close(self):
        self.auth.close()
        self.data.close()


@unittest.skipUnless(shutil.which('openssl'), 'openssl makes the fake server certificate')
class LoginProbe(unittest.TestCase):
    def probe(self, result, credentials=True):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            if credentials:
                (directory / provider.PROBE_CREDENTIALS[0]).write_text(
                    json.dumps({'user': 'probeuser', 'password': 'synthetic-secret'}))
            server = FakeAuth(directory, result)
            out = io.StringIO()
            try:
                with mock.patch.object(provider, 'CREDENTIALS_ROOT', directory), \
                        mock.patch.object(provider, 'resolve', lambda *_: directory / 'none'), \
                        mock.patch.object(provider, 'survey_host', lambda: '127.0.0.1'), \
                        mock.patch.object(provider, 'AUTH_PORT', server.auth.getsockname()[1]), \
                        mock.patch.object(provider, 'DATA_PORT', server.data.getsockname()[1]), \
                        redirect_stdout(out), redirect_stderr(out):
                    passed = provider.login_probe(timeout=10)
            finally:
                server.close()
            return passed, server.requests, out.getvalue()

    def test_a_successful_login_passes_and_uses_the_private_account(self):
        passed, requests, output = self.probe(provider.AUTH_LOGIN_SUCCESS)
        self.assertTrue(passed)
        self.assertEqual(requests[0]['command'], provider.AUTH_LOGIN_ATTEMPT)
        self.assertEqual(requests[0]['username'], provider.ACCOUNT_PREFIX + 'probeuser')
        self.assertEqual(requests[0]['version'], provider.XILOADER_VERSION)
        self.assertNotIn('synthetic-secret', output)
        self.assertNotIn('probeuser', output)

    def test_a_rejected_login_fails_without_a_retry(self):
        passed, requests, output = self.probe(2)
        self.assertFalse(passed)
        self.assertEqual(len(requests), 1)
        self.assertNotIn('synthetic-secret', output)

    def test_no_credential_file_fails(self):
        passed, requests, _ = self.probe(provider.AUTH_LOGIN_SUCCESS, credentials=False)
        self.assertFalse(passed)
        self.assertEqual(requests, [])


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

    def test_map_markers_0x072_type1_decodes_as_the_reference_callback_does(self):
        registry = provider.load_registry()
        data = provider.encode_packet(provider.fixture(registry, 'map-markers-0x072-type1-ten')['packet'])
        # Router 0x100999a0 reads the type at 4; callback 0x101fbdd0 reads ten gauge bytes at 8 and ten u32 at 20.
        self.assertEqual((len(data), data[0] | (data[1] & 1) << 8, data[1] >> 1, data[4]), (60, 0x072, 15, 1))
        self.assertEqual(list(data[8:18]), list(range(10, 101, 10)))
        entries = []
        for i in range(10):
            word = int.from_bytes(data[20 + 4 * i:24 + 4 * i], 'little')
            x = (word >> 2) & 0x7FFF
            z = word >> 17
            entries.append((word & 3, x - 0x8000 if x & 0x4000 else x, z - 0x8000 if z & 0x4000 else z))
        self.assertEqual(entries[0], (1, -120, 100))
        self.assertEqual(entries[8], (0, 120, -60))
        self.assertEqual(sorted({e[0] for e in entries}), [0, 1, 2, 3])

    def test_map_registration_0x063_type6_places_the_marker_bitsets(self):
        registry = provider.load_registry()
        alt = provider.encode_packet(provider.fixture(registry, 'map-registration-0x063-type6-alternating')['packet'])
        none = provider.encode_packet(provider.fixture(registry, 'map-registration-0x063-type6-none')['packet'])
        # Header 0x063 with size 18 words; type 6 and length 0x44 at +4 and +6; block starts at +8.
        self.assertEqual(alt[:2].hex(), '6324')
        self.assertEqual((len(alt), int.from_bytes(alt[4:6], 'little'), int.from_bytes(alt[6:8], 'little')), (72, 6, 0x44))
        self.assertEqual(alt[8:0x38], bytes(0x30))
        self.assertEqual(alt[0x38:0x44], bytes.fromhex('55') * 12)
        self.assertEqual(alt[0x44:], bytes(4))
        self.assertEqual(none[8:], bytes(64))
        # render patches Telepoint (block +0x30) and Atmos(S) (block +0x34) independently.
        recipe = provider.fixture(registry, 'map-registration-0x063-type6-none')['packet']
        patched = provider.render_packet(recipe, [(0x38, 'u32', 0xFFFFFFFF)])
        self.assertEqual(patched[0x38:0x3C], b'\xff' * 4)
        self.assertEqual(patched[0x3C:], bytes(12))

    def test_map_markers_0x072_type0_has_three_payload_words(self):
        registry = provider.load_registry()
        data = provider.encode_packet(provider.fixture(registry, 'map-markers-0x072-type0-two-points')['packet'])
        self.assertEqual((len(data), data[4]), (20, 0))
        record_a = int.from_bytes(data[12:16], 'little')
        self.assertEqual((record_a & 0x7F, record_a >> 7 & 0x3FF, record_a >> 17 & 0x3FFF, record_a >> 31),
                         (5, 300, 1200, 1))

    def test_campaign_0x071_areas_split_over_two_packets(self):
        registry = provider.load_registry()
        first = provider.encode_packet(provider.fixture(registry, 'camp-0x071-z00')['packet'])
        second = provider.encode_packet(provider.fixture(registry, 'camp-0x071-z13')['packet'])
        header_only = provider.encode_packet(provider.fixture(registry, 'camp-0x071-hdr')['packet'])
        # Handler 0x100998d0: 204 bytes, Mode 2 at 4, ZoneOffset at 9, AlliedNotes at 0x0C, areas from 0x30.
        self.assertEqual(first[:2], bytes.fromhex('7166'))
        self.assertEqual((len(first), first[4], first[9]), (204, 2, 0))
        self.assertEqual(second[9], 13)
        self.assertEqual(int.from_bytes(first[12:16], 'little'), 12345)
        self.assertEqual(first[12:48], second[12:48])
        # Area 0: battle bit, owner 0, fortifications 100, resources 50; Max 400 and 500.
        self.assertEqual(int.from_bytes(first[48:52], 'little'), 1 | 100 << 4 | 50 << 14)
        self.assertEqual(first[52:56], bytes([40, 30, 20, 10]))
        self.assertEqual(int.from_bytes(first[56:60], 'little'), 400 | 500 << 10)
        # Area 13 is the first area of the second packet: battle bit and owner 13 % 5 = 3.
        self.assertEqual(int.from_bytes(second[48:52], 'little') & 0xF, 1 | 3 << 1)
        # ZoneOffset 26 copies no areas; only the header changes.
        self.assertEqual(header_only[9], 26)
        self.assertEqual(int.from_bytes(header_only[12:16], 'little'), 54321)
        self.assertEqual(header_only[48:], bytes(156))

    def test_brenner_0x0e6_flamme_variants(self):
        registry = provider.load_registry()
        team0, team1, suppressed = (provider.encode_packet(provider.fixture(registry, f)['packet']) for f in (
            'brenner-0x0e6-flammes-team0', 'brenner-0x0e6-flammes-team1', 'brenner-0x0e6-suppressed'))
        self.assertEqual(team0.hex(), 'e614000081000000020000004b0000003c000000000000000000000003020001'
                                      '2d01250101000000')
        self.assertEqual(int.from_bytes(team1[24:26], 'little'), 1)
        # Scoreboard[1] & 7 != 0 makes draw 0x10220a90 skip allegiance 5/6.
        self.assertEqual(int.from_bytes(suppressed[26:28], 'little') & 7, 1)
        self.assertEqual(team0[32:36], suppressed[32:36])

    def test_music_0x05f_slot_variants(self):
        registry = provider.load_registry()
        encoded = {f: provider.encode_packet(provider.fixture(registry, f)['packet']).hex() for f in (
            'music-0x05f-day-142', 'music-0x05f-night-142', 'music-0x05f-slot8-ignored')}
        # Handler 0x100999f0: Slot u16 at 4 (ignored unless < 8), MusicNum u16 at 6; 8 bytes.
        self.assertEqual(encoded, {'music-0x05f-day-142': '5f04000000008e00',
                                   'music-0x05f-night-142': '5f04000001008e00',
                                   'music-0x05f-slot8-ignored': '5f04000008008e00'})

    def test_objective_0x075_rows_match_reference_wire_shape(self):
        registry = provider.load_registry()
        packet = provider.encode_packet(provider.fixture(registry, 'objective-rows-ffff')['packet'])
        # Handler 0x10098e90: 172 bytes, Mode u32 at 4, Flags u8 at 36 (2 = rows), six {i32, name[16]} rows from 40.
        self.assertEqual(packet[:2], bytes.fromhex('7556'))
        self.assertEqual((len(packet), int.from_bytes(packet[4:8], 'little'), packet[36]), (172, 0xFFFF, 2))
        self.assertEqual(int.from_bytes(packet[40:44], 'little'), 75)
        self.assertEqual(packet[44:54], b'Motivation')
        self.assertEqual(packet[144:160], b'Row Six Sixteen!')

    def test_domain_invasion_fence_and_clear(self):
        registry = provider.load_registry()
        fence = provider.encode_packet(provider.fixture(registry, 'di-fence-blue-naga')['packet'])
        self.assertEqual(int.from_bytes(fence[24:28], 'little', signed=True), -238000)
        self.assertEqual(int.from_bytes(fence[28:32], 'little'), 25000)
        self.assertEqual(fence[36:39], bytes([8, 1, 13]))
        clear = provider.encode_packet(provider.fixture(registry, 'di-fence-clear')['packet'])
        self.assertEqual(int.from_bytes(clear[28:32], 'little'), 0)

    def test_master_level_0x061_variants(self):
        registry = provider.load_registry()
        unlocked, locked, highlight = (provider.encode_packet(provider.fixture(registry, f)['packet']) for f in (
            'master-level-unlocked-0x061', 'master-level-locked-0x061', 'master-level-highlight-0x061'))
        # Handler 0x100994a0: 112 bytes; mjob_lv at 13, master level at 101, flags at 102, EP u32 at 104 and 108.
        self.assertEqual((unlocked[:2], len(unlocked), unlocked[13]), (bytes.fromhex('6138'), 112, 99))
        self.assertEqual((unlocked[101], unlocked[102]), (10, 1))
        self.assertEqual(int.from_bytes(unlocked[104:108], 'little'), 1234)
        self.assertEqual(int.from_bytes(unlocked[108:112], 'little'), 5000)
        self.assertEqual(locked[102], 0)
        self.assertEqual(highlight[102], 3)

    def test_reive_and_domain_invasion_text_indices(self):
        registry = provider.load_registry()
        for fixture_id in ('reive-wildskeeper-ineligible-7177', 'reive-wildskeeper-started-7492', 'di-points-7789',
                           'unity-tabulation-begin-7041'):
            packet = provider.encode_packet(provider.fixture(registry, fixture_id)['packet'])
            index = int(fixture_id.rsplit('-', 1)[1])
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + index, fixture_id)

    def test_trust_ascension_0x08e_reads_ids_8_to_18(self):
        registry = provider.load_registry()
        packet = provider.encode_packet(provider.fixture(registry, 'trust-ascension-points-0x08e')['packet'])
        # Handler 0x100e51b0: 104 bytes; Points u16 at 4, level u8 at 8 + id, cost u16 at 0x28 + 2 * id.
        self.assertEqual((packet[:2], len(packet)), (bytes.fromhex('8e34'), 104))
        self.assertEqual(int.from_bytes(packet[4:6], 'little'), 50)
        self.assertEqual((packet[8 + 8], packet[8 + 9], packet[8 + 17]), (3, 60, 5))
        self.assertEqual(int.from_bytes(packet[0x28 + 16:0x28 + 18], 'little'), 4)
        empty = provider.encode_packet(provider.fixture(registry, 'trust-ascension-points-0x08e-empty')['packet'])
        self.assertEqual(int.from_bytes(empty[4:6], 'little'), 0)

    def test_trust_ascension_celestite_0x08f_layout(self):
        registry = provider.load_registry()
        packet = provider.encode_packet(provider.fixture(registry, 'trust-ascension-celestite-0x08f')['packet'])
        # Handler 0x100e5290: 176 bytes; Owned bitmask from 4; type k at 0x24 + 20k: Kind[10], Equipped[10].
        self.assertEqual((packet[:2], len(packet)), (bytes.fromhex('8f58'), 176))
        self.assertEqual(packet[4], 0x7E)
        self.assertEqual(packet[0x38:0x3A], bytes([1, 1]))
        self.assertEqual(packet[0x42:0x44], bytes([1, 4]))
        empty = provider.encode_packet(provider.fixture(registry, 'trust-ascension-equipment-0x08f-zero')['packet'])
        self.assertEqual(empty[4:], bytes(len(empty) - 4))

    def test_roe_0x110_and_0x111_variants(self):
        registry = provider.load_registry()
        plaudits = provider.encode_packet(provider.fixture(registry, 'roe-plaudits-0x110')['packet'])
        # 0x110 handler 0x10099070: Sparks low 24 bits of u32 at 4, Deeds u16 at 8, Plaudits u16 at 0x0A.
        self.assertEqual(plaudits.hex(), '100b0000d2040000380015030000000000000000')
        slot42 = provider.encode_packet(provider.fixture(registry, 'roe-activelog-0x111-development-slot42')['packet'])
        # 0x111 handler 0x100990e0: 64 u32 records from 4 (Id low 12 bits).
        self.assertEqual(len(slot42), 260)
        self.assertEqual(int.from_bytes(slot42[4 + 4 * 42:8 + 4 * 42], 'little') & 0xFFF, 0x42B)
        empty = provider.encode_packet(provider.fixture(registry, 'roe-activelog-0x111-empty')['packet'])
        self.assertEqual(empty[4:], bytes(256))

    def test_currency_balances(self):
        registry = provider.load_registry()
        fellow = provider.encode_packet(provider.fixture(registry, 'currency-fellow-points-0x113')['packet'])
        segments = provider.encode_packet(provider.fixture(registry, 'currency-mog-segments-0x118')['packet'])
        self.assertEqual((len(fellow), int.from_bytes(fellow[0x54:0x58], 'little')), (244, 4321))
        self.assertEqual((len(segments), int.from_bytes(segments[0x8C:0x90], 'little')), (160, 6789))


class ZoneSelection(unittest.TestCase):
    def test_zones_give_the_map_an_address_and_park_the_rest(self):
        with mock.patch.dict(os.environ, {'XI_SURVEY_ZONES': '231, 230,230'}), \
                mock.patch.object(provider, 'STAGE', Path(tempfile.mkdtemp())):
            self.assertEqual(provider.selected_zones(), [230, 231])
            self.assertIn('"--port", "%d"' % provider.DATA_PORT, provider.zone_command_lines()[0])
            sql = provider.zone_address_sql()
            self.assertIn('WHERE zoneid NOT IN (230,231)', sql)
            self.assertIn(f'zoneport={provider.UNUSED_ZONE_PORT}', sql)

    def test_no_zones_keeps_all_zones_on_the_map(self):
        with mock.patch.dict(os.environ, {}, clear=False), \
                mock.patch.object(provider, 'STAGE', Path(tempfile.mkdtemp())):
            os.environ.pop('XI_SURVEY_ZONES', None)
            self.assertIsNone(provider.selected_zones())
            self.assertEqual(provider.zone_command_lines(), [])
            self.assertNotIn('NOT IN', provider.zone_address_sql())

    def test_lazy_starts_the_map_lazily_and_excludes_zones(self):
        with mock.patch.dict(os.environ, {'XI_SURVEY_LAZY': '1'}), \
                mock.patch.object(provider, 'STAGE', Path(tempfile.mkdtemp())):
            os.environ.pop('XI_SURVEY_ZONES', None)
            self.assertEqual(provider.zone_command_lines(), ['    command: ["/server/xi_map", "--lazy"]'])
            self.assertNotIn('NOT IN', provider.zone_address_sql())
            os.environ['XI_SURVEY_ZONES'] = '230'
            with self.assertRaises(ValueError):
                provider.zone_command_lines()

    def test_an_empty_zone_choice_ignores_a_stale_stage_zone_file(self):
        stage = Path(tempfile.mkdtemp())
        (stage / 'zones').write_text('100,231')
        with mock.patch.dict(os.environ, {'XI_SURVEY_ZONES': '', 'XI_SURVEY_LAZY': '1'}), \
                mock.patch.object(provider, 'STAGE', stage):
            self.assertIsNone(provider.selected_zones())
            self.assertTrue(provider.lazy_zones())

    def test_bad_zone_list_is_refused(self):
        for text in ('abc', '1,-2', '70000'):
            with mock.patch.dict(os.environ, {'XI_SURVEY_ZONES': text}):
                with self.assertRaises(ValueError):
                    provider.selected_zones()


class StaticTraceFixtures(unittest.TestCase):
    """Fixtures from the static traces of survey-e1c4-wi (docs/synthetic-provider.md)."""

    def test_besieged_announcements_use_the_al_zahbi_table_indices(self):
        registry = provider.load_registry()
        for index in (7773, 7774, 7777, 7799, 7816):
            item = provider.fixture(registry, f'zone-msg-besieged-48-{index}')
            packet = provider.encode_packet(item['packet'])
            self.assertEqual(packet[:2], bytes.fromhex('2a20'))
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + index)
            self.assertEqual(packet[8:24], bytes(16))
            self.assertEqual((item['staging']['zone'], item['lock_bundle']), (48, 'kuluu-next-4y3c'))

    def test_moogle_segment_battle_message_goes_through_message_basic(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'battle-msg-824-moogle-segments')
        self.assertEqual(item['kind'], 'gm-command')
        self.assertNotIn('packet', item)
        self.assertEqual(item['commands'], ['!exec player:messageBasic(824, 0, 50)'])
        self.assertLessEqual(len(item['commands'][0].encode()), provider.GM_LINE_LIMIT)
        self.assertTrue(item.get('probe_variant'))


class StaticTriageFixtures(unittest.TestCase):
    """Chat spam-rule fixtures from the static triage of survey-e1c4-wl (docs/synthetic-provider.md)."""

    def test_spam_rule_lines_match_the_0x017_reads(self):
        registry = provider.load_registry()
        for fixture_id, kind in (('chat-shout-spam-rule-match', 1), ('chat-tell-spam-rule-match', 3)):
            item = provider.fixture(registry, fixture_id)
            packet = provider.encode_packet(item['packet'])
            self.assertEqual(len(packet), 64)
            self.assertEqual(packet[:2], bytes.fromhex('1720'))
            self.assertEqual((packet[4], packet[5]), (kind, 0), fixture_id)
            self.assertEqual(packet[8:18], b'Spamsender')
            self.assertTrue(packet[0x17:].startswith(b'kuluuspamprobe '), fixture_id)
            self.assertEqual(item['lock_bundle'], 'kuluu-next-ak76')

    def test_spam_gap_lists_the_rule_fixtures(self):
        registry = provider.load_registry()
        gap = next(g for g in registry['gaps']
                   if g['scenario'].startswith('Config > Chat Filters: Shout/Yell and Tell spam'))
        self.assertIn('chat-shout-spam-rule-match', gap['also_fixtures'])
        self.assertIn('chat-tell-spam-rule-match', gap['also_fixtures'])


class InvitationTimeoutFixtures(unittest.TestCase):
    """Invitation-timeout fixtures of kuluu-next-f6s0.27.2 (survey-485f-h9)."""

    GAP = 'Invitation timeout lines for both sides'
    IDS = ('party-invite-timeout-sysmes11-0x009', 'party-invite-timeout-sysmes11-0x053',
           'party-invite-timeout-sysmes33-0x009', 'party-invite-pending-0x0dc')

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_fixtures_are_labelled_bundled_and_listed_on_the_gap(self):
        registry = provider.load_registry()
        gap = next(g for g in registry['gaps'] if g['scenario'] == self.GAP)
        for fixture_id in self.IDS:
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['kind'], 'packet-injection')
            self.assertEqual(item['census_gaps'], [self.GAP])
            self.assertEqual(item['lock_bundle'], 'kuluu-next-ak76')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertTrue(item['probe_variant'] and item['trial_commands'] and item['layout_source'])
            self.assertIn(fixture_id, gap['also_fixtures'])
            [line] = provider.inject_command(registry, [fixture_id])
            self.assertEqual(line, f'!inject synthetic/{fixture_id}.bin')

    def test_sysmes_carriers(self):
        for fixture_id, number in (('party-invite-timeout-sysmes11-0x009', 11), ('party-invite-timeout-sysmes33-0x009', 33)):
            packet = self.packet(fixture_id)
            self.assertEqual((packet[0], packet[1], len(packet)), (0x09, 0x0E, 28))
            self.assertEqual(int.from_bytes(packet[10:12], 'little'), number)
        packet = self.packet('party-invite-timeout-sysmes11-0x053')
        self.assertEqual((packet[0], packet[1], len(packet)), (0x53, 0x08, 16))
        self.assertEqual(int.from_bytes(packet[12:14], 'little'), 11)

    def test_pending_invite_layout_matches_the_client_reads(self):
        # Pinned handlers read ActIndex u16 at 8, UniqueNo u32 at 4, flags at 10, Kind at 11, name at 12, race at 0x1C.
        packet = self.packet('party-invite-pending-0x0dc')
        self.assertEqual((packet[0], packet[1] & 1, packet[1] >> 1, len(packet)), (0xDC, 0, 8, 32))
        self.assertEqual(int.from_bytes(packet[4:8], 'little'), 0x01000001)
        self.assertEqual(int.from_bytes(packet[8:10], 'little'), 1)
        self.assertEqual((packet[10], packet[11]), (0, 0))
        self.assertEqual(packet[12:28].rstrip(b'\0'), b'Surveyinviter')
        self.assertEqual(int.from_bytes(packet[28:30], 'little'), 1)


class DangrufKanTriggerFixtures(unittest.TestCase):
    """B16 fallback of kuluu-next-sgqb: s2c 0x038 kan1..kan3 from Dangruf Wadi NPCs."""

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_kan1_bytes_match_the_research_layout(self):
        expected = bytes.fromhex('380A0000' '69F10B01' '69F10B01' '6B616E31' '69016901')
        self.assertEqual(self.packet('dangruf-kan1-0x038'), expected)

    def test_kan2_and_kan3_swap_fourcc_and_ids(self):
        for n, npc in ((2, 17559914), (3, 17559915)):
            data = self.packet(f'dangruf-kan{n}-0x038')
            self.assertEqual(len(data), 20)
            self.assertEqual(struct.unpack_from('<HHII', data, 0), (0x0A38, 0, npc, npc))
            self.assertEqual(data[12:16], f'kan{n}'.encode())
            self.assertEqual(struct.unpack_from('<HH', data, 16), (0x168 + n, 0x168 + n))

    def test_inject_lines_are_short(self):
        ids = [f'dangruf-kan{n}-0x038' for n in (1, 2, 3)]
        lines = provider.inject_command(provider.load_registry(), ids)
        self.assertEqual(len(lines), 3)
        self.assertTrue(all(len(line) < 130 for line in lines))


class BallistaBrennerTrialFixtures(unittest.TestCase):
    """Fixtures for scenarios S5 and S7-S10 of kuluu-next-f6s0.27.2.16 (survey-e1c4-zz30)."""

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_gate_breach_self_0x00d(self):
        for state, flag in (('on', 1), ('off', 0)):
            for team in (3, 5):
                packet = self.packet(f'ballista-0x00d-self-gatebreach-{state}-team{team}')
                self.assertEqual((packet[0], packet[1] & 1, packet[1] >> 1, len(packet)), (0x0D, 0, 31, 124))
                self.assertEqual(int.from_bytes(packet[4:8], 'little'), 14)
                self.assertEqual(int.from_bytes(packet[8:10], 'little'), 1025)
                self.assertEqual(packet[10], 0x04)
                self.assertEqual(packet[0x27], flag)
                self.assertEqual(int.from_bytes(packet[0x28:0x2C], 'little') >> 8 & 0xFF, team)

    def test_ballista_zone_text(self):
        expected = {7389: (), 7396: (2, 3, 5), 7404: (3,), 7405: (30,), 7410: (2, 5),
                    7384: (75, 60), 7385: (75, 60), 7386: (75, 60), 7387: (75, 60)}
        ids = (7389, 7390, 7392, 7396, 7403, 7404, 7405, 7410, 7416) + tuple(range(7379, 7389))
        for mid in ids:
            packet = self.packet(f'zone-msg-ballista-104-{mid}')
            self.assertEqual((packet[0], packet[1] & 1, packet[1] >> 1, len(packet)), (0x2A, 0, 16, 64), mid)
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + mid)
            nums = tuple(int.from_bytes(packet[8 + 4 * i:12 + 4 * i], 'little', signed=True) for i in range(4))
            self.assertEqual(nums, tuple(expected.get(mid, ())) + (0,) * (4 - len(expected.get(mid, ()))), mid)

    def test_brenner_zone_text(self):
        for mid in (7586, 7587, 7602, 7488, 7489, 7490):
            packet = self.packet(f'zone-msg-brenner-44-{mid}')
            self.assertEqual((packet[0], len(packet)), (0x2A, 64))
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + mid)
        packet = self.packet('zone-msg-brenner-44-7602')
        self.assertEqual((int.from_bytes(packet[8:12], 'little'), int.from_bytes(packet[12:16], 'little')), (2, 300))

    def test_hot_and_cold_zone_text(self):
        registry = provider.load_registry()
        gap = next(g for g in registry['gaps'] if g['scenario'].startswith('Chocobo Hot and Cold: field marker'))
        for mid in range(8646, 8658):
            fixture_id = f'zone-msg-hotcold-104-{mid}'
            packet = self.packet(fixture_id)
            self.assertEqual((packet[0], len(packet)), (0x2A, 64))
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + mid)
            self.assertIn(fixture_id, gap['also_fixtures'])
            self.assertEqual(provider.fixture(registry, fixture_id)['lock_bundle'], 'kuluu-next-9mxi')

    def test_battle_messages_0x029(self):
        for mid in (124, 133, 399, 65):
            for kind, tar in (('self', 14), ('other', 13)):
                packet = self.packet(f'battle-msg-{mid}-ballista-{kind}')
                self.assertEqual((packet[0], packet[1] & 1, packet[1] >> 1, len(packet)), (0x29, 0, 7, 28))
                self.assertEqual(int.from_bytes(packet[4:8], 'little'), 14)
                self.assertEqual(int.from_bytes(packet[8:12], 'little'), tar)
                self.assertEqual(int.from_bytes(packet[20:22], 'little'), 1025)
                self.assertEqual(int.from_bytes(packet[22:24], 'little'), 1025 if kind == 'self' else 1024)
                self.assertEqual(int.from_bytes(packet[24:26], 'little'), mid)

    def test_system_messages_0x053(self):
        for mid in (209, 210, 211, 212, 213, 214, 215, 219, 227, 229):
            packet = self.packet(f'ballista-sysmes-{mid}-0x053')
            self.assertEqual((packet[0], packet[1], len(packet)), (0x53, 0x08, 16))
            self.assertEqual(int.from_bytes(packet[12:14], 'little'), mid)
        self.assertEqual(int.from_bytes(self.packet('ballista-sysmes-213-0x053')[4:8], 'little'), 10)

    def test_gaps_route_to_the_fixtures(self):
        registry = provider.load_registry()
        gaps = {g['scenario']: g for g in registry['gaps']}
        match = gaps['Ballista/Conflict match: Petra, Gate Breach, chevrons and results']
        repair = gaps['Brenner: switch repair by Petra and observe burner repair eligibility']
        for fixture_id in ('ballista-0x00d-self-gatebreach-on-team3', 'zone-msg-ballista-104-7403',
                           'battle-msg-124-ballista-self', 'ballista-sysmes-209-0x053'):
            self.assertIn(fixture_id, match['also_fixtures'])
        for fixture_id in ('zone-msg-brenner-44-7586', 'zone-msg-brenner-44-7602', 'ballista-0x00d-self-gatebreach-on-team5'):
            self.assertIn(fixture_id, repair['also_fixtures'])
        self.assertIn('!setallegiance 3', match['route'])
        self.assertIn('!setallegiance 5', repair['route'])
        for item in registry['fixtures']:
            if item.get('owner_bead') == 'kuluu-next-f6s0.27.2.16':
                self.assertEqual(item['lock_bundle'], 'kuluu-next-ak76')
                self.assertIn('trial values', item['values_note'])
                self.assertIn('4cb22de1', item['layout_source'])
                self.assertIn('30261102_0', item['layout_source'])


class InjectCommand(unittest.TestCase):
    def test_plain_lines_one_per_fixture(self):
        registry = provider.load_registry()
        self.assertEqual(provider.inject_command(registry, ['camp-0x071-z00', 'camp-0x071-z13']),
                         ['!inject synthetic/camp-0x071-z00.bin', '!inject synthetic/camp-0x071-z13.bin'])

    def test_delay_builds_one_timer_line_within_gm_limit(self):
        registry = provider.load_registry()
        [line] = provider.inject_command(registry, ['camp-0x071-z00', 'camp-0x071-z13'], delay=10)
        self.assertEqual(line, "!exec player:timer(10000,function(p)p:injectPacket('synthetic/camp-0x071-z00.bin')"
                               "p:injectPacket('synthetic/camp-0x071-z13.bin')end)")
        self.assertLessEqual(len(line.encode()), provider.GM_LINE_LIMIT)

    def test_delay_refuses_overlong_line(self):
        registry = provider.load_registry()
        with self.assertRaises(SystemExit):
            provider.inject_command(registry, ['brenner-0x0e6-flammes-team0', 'brenner-0x0e6-flammes-team1'], delay=5)

    def test_rejects_non_packet_fixture(self):
        registry = provider.load_registry()
        overlay = next(f['id'] for f in registry['fixtures'] if 'packet' not in f)
        with self.assertRaises(SystemExit):
            provider.inject_command(registry, [overlay])


class Registry(unittest.TestCase):
    def test_every_no_provider_gap_is_classified(self):
        registry = provider.load_registry()
        census = census_gaps_store.load(root=ROOT)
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


class ContentFixtures(unittest.TestCase):
    """Bundle fixtures of kuluu-next-4y3c, -ak76 and -9mxi (survey-485f-h1)."""

    def packet(self, fixture_id):
        registry = provider.load_registry()
        return provider.encode_packet(provider.fixture(registry, fixture_id)['packet'])

    def test_every_packet_fixture_encodes_and_labels(self):
        for item in provider.load_registry()['fixtures']:
            if 'packet' in item:
                packet = provider.encode_packet(item['packet'])
                self.assertEqual(len(packet), item['packet']['size'], item['id'])
            if item.get('lock_bundle'):
                self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)', item['id'])

    def test_ids_and_mounts_are_unique(self):
        registry = provider.load_registry()
        ids = [f['id'] for f in registry['fixtures']]
        self.assertEqual(len(ids), len(set(ids)))
        mounts = [o['mount'] for f in registry['fixtures']
                  for o in f.get('overlays', [f['overlay']] if 'overlay' in f else [])]
        self.assertEqual(len(mounts), len(set(mounts)), 'two overlays mount the same script path')
        for mount in mounts:
            self.assertTrue(mount.startswith(('/server/scripts/zones/', '/server/scripts/commands/', '/server/scripts/battlefields/',
                                           '/server/scripts/globals/', '/server/scripts/actions/mobskills/'))
                            and mount.endswith('.lua'), mount)

    def test_overlays_parse_as_lua(self):
        lua = require_lua(self)
        files = [provider.PROVIDER / o['file'] for item in provider.load_registry()['fixtures']
                 for o in item.get('overlays', [item['overlay']] if 'overlay' in item else [])]
        self.assertTrue(files)
        names = ','.join(json.dumps(str(f)) for f in files)
        check = (f"local bad=0 for _,f in ipairs({{{names}}}) do local g,e=loadfile(f) "
                 "if not g then bad=bad+1 print(e) end end os.exit(bad==0 and 0 or 1)")
        done = subprocess.run([*lua, '-e', check], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_bundle_fixtures_are_all_present(self):
        ids = {f['id'] for f in provider.load_registry()['fixtures']}
        expected = {
            'maze-0x0ad-vouchers-runes', 'maze-picker-chatnachoq-20030', 'campaign-0x071-mode2-part0',
            'campaign-0x071-mode2-part1', 'besieged-cutscenes-alzahbi', 'coalition-task-delegator-2007',
            'delve-forri-porri-7600', 'skirmish-ornery-dhole-7599', 'reive-momentum-score-7194',
            'voidwatch-planar-rift-6000', 'voidwatch-riftworn-pyxis-6003', 'proto-waypoint-selbina-10012',
            'limbus-furnace-temenos-1033-1039', 'limbus-coffer-temenos-1027', 'limbus-entry-temenos-1000-1031',
            'limbus-timelimit-0x075', 'trust-ascension-equipment-0x08f-zero',
            'trust-ascension-equipment-0x08f-probe', 'brenner-0x0e6-mode2-flammes', 'brenner-0x0e6-mode2-flammes-none',
            'vanabout-plaudits-0x110', 'temenos-qqq-0x00e', 'mog-tablet-0x00e-spawn-17187553',
            'alangriche-talk-420-429-450', 'title-npc-talk-674-675', 'venture-roll-game-table-talk-10073-10075',
            'grimslight-talk-900', 'keturah-talk-546-550', 'shabi-talk-5300', 'erudite-moogle-talk-3637-3638',
            'mog-cowboy-talk-71-78', 'ancestry-moogle-talk-479-480', 'greyson-talk-20082-20085'}
        self.assertFalse(expected - ids)

    def test_maze_voucher_and_rune_bits(self):
        packet = self.packet('maze-0x0ad-vouchers-runes')
        self.assertEqual(packet[:2], bytes.fromhex('ad42'))
        self.assertEqual((packet[4], packet[12], packet[13]), (3, 7, 1))

    def test_campaign_mode2_parts(self):
        for fixture_id, offset in (('campaign-0x071-mode2-part0', 0), ('campaign-0x071-mode2-part1', 13)):
            packet = self.packet(fixture_id)
            self.assertEqual(len(packet), 204)
            self.assertEqual((packet[4], packet[9]), (2, offset))
            self.assertEqual(int.from_bytes(packet[12:16], 'little'), 1234)

    def test_reive_text_ids(self):
        for index in (7194, 7176, 7207, 7209):
            fixture_id = 'reive-momentum-score-7194' if index == 7194 else f'reive-momentum-text-{index}'
            self.assertEqual(int.from_bytes(self.packet(fixture_id)[26:28], 'little'), 0x8000 + index)

    def test_trust_ascension_probe_body(self):
        zero = self.packet('trust-ascension-equipment-0x08f-zero')
        probe = self.packet('trust-ascension-equipment-0x08f-probe')
        self.assertEqual((len(zero), len(probe)), (176, 176))
        self.assertEqual(zero[0] | (zero[1] & 1) << 8, 0x08F)
        self.assertEqual(zero[4:], bytes(172))
        self.assertEqual([int.from_bytes(probe[4 + 2 * i:6 + 2 * i], 'little') for i in range(86)], list(range(1, 87)))

    def test_brenner_flammes_and_zone_lines(self):
        have = self.packet('brenner-0x0e6-mode2-flammes')
        none = self.packet('brenner-0x0e6-mode2-flammes-none')
        self.assertEqual(int.from_bytes(have[4:6], 'little'), 129)
        self.assertEqual(int.from_bytes(have[32:36], 'little'), 0x00080025)
        self.assertEqual(int.from_bytes(none[32:36], 'little'), 0x24)
        for index in [7440, *range(7468, 7485), 7522, 7523]:
            self.assertEqual(int.from_bytes(self.packet(f'zone-msg-brenner-44-{index}')[26:28], 'little'), 0x8000 + index)

    def test_vanabout_plaudits_at_offset_10(self):
        packet = self.packet('vanabout-plaudits-0x110')
        self.assertEqual(len(packet), 20)
        self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x110)
        self.assertEqual(int.from_bytes(packet[10:12], 'little'), 1234)

    def test_npc_update_actor_indices_match_actor_ids(self):
        # ActIndex is the actor id minus (0x1000000 + zone * 0x1000).
        for fixture_id, actor, zone in (('temenos-qqq-0x00e', 16929269, 37), ('mog-tablet-0x00e-spawn-17187553', 17187553, 100)):
            packet = self.packet(fixture_id)
            self.assertEqual(int.from_bytes(packet[4:8], 'little'), actor)
            self.assertEqual(int.from_bytes(packet[8:10], 'little'), actor - 0x1000000 - zone * 0x1000)
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x00E)

    def test_mog_tablet_model_sits_in_the_look_block(self):
        # The look kind is the word at 0x30 (0 = standard) and its model id the word at 0x32.
        packet = self.packet('mog-tablet-0x00e-spawn-17187553')
        self.assertEqual(int.from_bytes(packet[0x30:0x32], 'little'), 0)
        self.assertEqual(int.from_bytes(packet[0x32:0x34], 'little'), 50)

    def test_probe_variants_are_declared(self):
        registry = provider.load_registry()
        for fixture_id in ('temenos-qqq-0x00e', 'trust-ascension-equipment-0x08f-probe', 'title-npc-talk-674-675',
                           'shabi-talk-5300', 'mog-tablet-0x00e-spawn-17187553'):
            self.assertTrue(provider.fixture(registry, fixture_id).get('probe_variant'), fixture_id)

    def test_title_announcement_0x027_fields(self):
        # kuluu-next-ce2h: zone 230 lines 8990/8994 from Moozo-Koozo 17719498 (ActIndex 202).
        shown = self.packet('title-announce-0x027-8994')
        hidden = self.packet('title-announce-0x027-8994-hidden')
        plain = self.packet('title-announce-0x027-8990')
        for packet in (shown, hidden, plain):
            self.assertEqual(len(packet), 112)
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x027)
            self.assertEqual(int.from_bytes(packet[4:8], 'little'), 17719498)
            self.assertEqual(int.from_bytes(packet[8:10], 'little'), 17719498 - 0x1000000 - 230 * 0x1000)
        self.assertEqual((int.from_bytes(shown[10:12], 'little'), shown[14]), (8994, 1))
        self.assertEqual((int.from_bytes(hidden[10:12], 'little'), hidden[14]), (0x8000 | 8994, 0))
        self.assertEqual((int.from_bytes(plain[10:12], 'little'), plain[16:]), (8990, bytes(96)))
        for packet in (shown, hidden):
            self.assertEqual(int.from_bytes(packet[16:20], 'little'), 45)
            self.assertEqual(packet[32:42], b'Bardprobe\0')
        gap, = (g for g in provider.load_registry()['gaps'] if g['scenario'].startswith('NPC title selection: nearby'))
        self.assertEqual(gap['fixtures'][1:], ['title-announce-0x027-8990', 'title-announce-0x027-8994',
                                               'title-announce-0x027-8994-hidden'])

    def test_michaela_overlay_has_trade_handler(self):
        text = (provider.PROVIDER / 'fixtures/michaela-talk-404-405/Michaela.lua').read_text()
        self.assertIn('entity.onTrade', text)

    def michaela_settlement_run(self, held, steps):
        lua = require_lua(self)
        script = provider.PROVIDER / 'fixtures/michaela-talk-404-405/Michaela.lua'
        mock_lua = (
            "local out={} local V={} local H={} for _,i in ipairs({" + held + "}) do H[i]=true end "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "getCharVar=function(_,k) return V[k] or 0 end,setCharVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]='ev:'..table.concat({...},',') end,"
            "printToPlayer=function(_,m) out[#out+1]=m end,confirmTrade=function() out[#out+1]='close' end,"
            "hasItem=function(_,i) return H[i]==true end,"
            "delItem=function(_,i,n) H[i]=nil out[#out+1]='del:'..i return true end} "
            "local function trade(...) local ids={...} return {getSlotCount=function() return #ids end,"
            "getItemId=function(_,i) return ids[i+1] end,getItemQty=function() return 1 end,getItemCount=function() return #ids end} end "
            f"local e=dofile('{script}') {steps} "
            "print(table.concat(out,'|')) print(V.syntheticDisplay_gold or 0, V.syntheticTrophy or 0)")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        lines = done.stdout.splitlines()
        return lines[0].split('|') if lines[0] else [], lines[1]

    def test_michaela_settlement_same_type_confirm_removes_pair(self):
        out, state = self.michaela_settlement_run('303,375', (
            "e.onTrade(player,{},trade(303,375)) e.onEventFinish(player,405,0,{})"))
        tag = '[synthetic provider] '
        self.assertEqual(out, ['close', 'ev:405,303,375,0,0,0,0,0,0', 'del:303', 'del:375',
                               tag + 'Delta: -303 -375; gold display count 1.'])
        self.assertEqual(state, '1\t0')

    def test_michaela_settlement_cancel_keeps_items(self):
        out, state = self.michaela_settlement_run('303,375', (
            "e.onTrade(player,{},trade(375,303)) e.onEventFinish(player,405,1,{})"))
        self.assertEqual(out, ['close', 'ev:405,303,375,0,0,0,0,0,0',
                               '[synthetic provider] Engraving cancelled. Nothing changed.'])
        self.assertEqual(state, '0\t0')

    def test_michaela_settlement_mixed_type_is_refused_without_event(self):
        out, state = self.michaela_settlement_run('303,376', (
            "e.onTrade(player,{},trade(303,376)) e.onEventFinish(player,405,0,{})"))
        self.assertEqual(out[0], 'close')
        self.assertIn('Refused: trophy 303 (gold) does not match stand 376 (mythril)', out[1])
        self.assertEqual(len(out), 2)
        self.assertEqual(state, '0\t0')

    def test_michaela_settlement_ignores_other_trades_and_lost_items(self):
        # Two trophies, or a stand alone, are not a trophy-plus-stand Trade: the probe route runs, nothing settles.
        out, _ = self.michaela_settlement_run('303,304', "e.onTrade(player,{},trade(303,304)) e.onTrade(player,{},trade(375))")
        self.assertEqual(out, ['ev:404,303,2,1,0,0,0,0,0', 'close', 'ev:405,375,1,0,0,0,0,0,0', 'close'])
        out, state = self.michaela_settlement_run('303', (
            "e.onTrade(player,{},trade(303,375)) e.onEventFinish(player,405,0,{})"))
        self.assertEqual(out[-1], '[synthetic provider] Refused: the offered items are no longer held. Nothing changed.')
        self.assertNotIn('del:303', out)
        self.assertEqual(state, '0\t0')

    def curator_trade_run(self, traded, free_slots):
        lua = require_lua(self)
        script = provider.PROVIDER / 'fixtures/curator-moogle-talk-1061/Curator_Moogle.lua'
        mock_lua = (
            "unpack=unpack or table.unpack local out={} "
            "npcUtil={tradeHasExactly=function(trade,items) local need,have={},{} "
            "for _,v in pairs(items) do need[v[1]]=(need[v[1]] or 0)+v[2] end "
            "for _,i in ipairs(trade) do have[i]=(have[i] or 0)+1 end "
            "for i,n in pairs(need) do if have[i]~=n then return false end end "
            "for i,n in pairs(have) do if need[i]~=n then return false end end return true end, "
            f"giveItem=function(_,item,p) if {free_slots}<1 then out[#out+1]='full:'..item..':'..tostring(p.fromTrade) return false end "
            "out[#out+1]='give:'..item return true end} "
            "local player={tradeComplete=function() out[#out+1]='take' end,"
            "showText=function(_,_,id) out[#out+1]='text:'..id end,"
            "startEvent=function(_,e) out[#out+1]='ev:'..e end} "
            f"local e=dofile('{script}') e.onTrade(player,{{}},{{{traded}}}) print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_curator_offer_takes_the_items_after_the_grant(self):
        self.assertEqual(self.curator_trade_run('897,1449', 5), ['give:5900', 'take', 'text:11537'])
        self.assertEqual(self.curator_trade_run('20665,188,4706,4707,4298', 5), ['give:20655', 'take', 'text:11537'])

    def test_curator_refuses_a_full_bag_and_an_unlisted_trade(self):
        self.assertEqual(self.curator_trade_run('1449,897', 0), ['full:5900:true'])
        for traded in ('1449', '1449,930,897', '1449,897,897', '4096'):
            self.assertEqual(self.curator_trade_run(traded, 5), ['ev:1061'], traded)

    def test_faulpie_escutcheon_order_fixture(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'faulpie-escutcheon-order-3581')
        self.assertEqual(item['kind'], 'event-overlay')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        self.assertEqual((item['zone']['id'], item['actor']['id']), (230, 17719379))
        self.assertEqual(item['overlay']['mount'], '/server/scripts/zones/Southern_San_dOria/npcs/Faulpie.lua')
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        self.assertIn('SYNTHETIC PROVIDER OVERLAY', text)
        for needle in ('local EVENT = 3581', 'local DIADONOUR = 17187500', 'local DIADONOUR_ZONE = 100',
                       'xi.crafting.guildMasterOnTrigger', 'xi.crafting.guildMasterOnTrade',
                       'xi.crafting.guildMasterOnEventFinish', 'xi.roe.onRecordTrigger', 'idx >= 10',
                       'params.itemid or params.itemID', 'hasEminenceRecord(57)'):
            self.assertIn(needle, text)
        # Lua cannot add a record; place stages record 57 in chars.eminence while the character is offline.
        self.assertNotIn('player:setEminenceProgress', text)
        self.assertEqual(item['staging']['roe_active'], [57])
        gaps = {g['scenario']: g for g in registry['gaps']}
        for scenario in item['census_gaps']:
            self.assertEqual(gaps[scenario]['fixture'], item['id'])
            self.assertEqual(gaps[scenario]['fixture_kind'], 'event-overlay')

    def faulpie_mock_run(self, active, steps):
        lua = require_lua(self)
        script = provider.PROVIDER / 'fixtures/faulpie-escutcheon-order-3581/Faulpie.lua'
        mock_lua = (
            "xi={msg={channel={SYSTEM_3=1}},roe={onRecordTrigger=function() end},crafting={}} "
            "GetNPCByID=function() return {} end "
            "local V={synEscIdx=1} local out={} local D=10 "
            "local player={getCharVar=function(_,k) return V[k] or 0 end,setCharVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]=table.concat({...},',') end,"
            "printToPlayer=function(_,m) out[#out+1]=m end,getZoneID=function() return 100 end,"
            f"checkDistance=function() return D end,hasEminenceRecord=function(_,id) return {active} and id==57 end}} "
            f"local e=dofile('{script}') {steps} "
            "print(table.concat(out,'|')) print(V.synEscState,V.synEscIdx)")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.splitlines()

    def test_faulpie_overlay_runs_in_a_mock_player(self):
        # Record 57 active: the order starts silently, a synthesis of 851 at the customer gives state 2,
        # a second one 80 yalms away gives state 3, and Talk prints the delivery line and clears the order.
        lines, state = self.faulpie_mock_run('true', (
            "e.onTrigger(player,{}) xi.roe.onRecordTrigger(player,57,{itemid=851}) out[#out+1]=V.synEscState "
            "V.synEscState=1 D=80 xi.roe.onRecordTrigger(player,57,{itemid=851,skillType=6}) "
            "out[#out+1]=V.synEscState e.onTrigger(player,{})"))
        tag = '[synthetic provider] '
        self.assertEqual(lines.split('|'), [
            '3581,851,1,1,0,0,0,0,1',
            tag + 'Synthesis record seen for item 851.',
            tag + 'Order done. Synthesis at the customer or exempt from proximity.', '2',
            tag + 'Synthesis record seen for item 851.',
            tag + 'Order done. Reminder: craft this request near the customer in West Ronfaure.', '3',
            tag + 'Delivery: order accepted away from the customer.'])
        self.assertEqual(state, '0\t0')

    def test_faulpie_overlay_warns_when_record_57_is_not_active(self):
        lines, state = self.faulpie_mock_run('false', "e.onTrigger(player,{})")
        self.assertEqual(lines.split('|'), [
            '[synthetic provider] Record 57 is not active, so a synthesis cannot complete the order. '
            'Log out and run place.', '3581,851,1,1,0,0,0,0,1'])
        self.assertEqual(state, '1\t1')

    def test_place_stages_records_of_eminence_offline(self):
        blob = bytearray(provider.EMINENCE_SIZE)
        blob[0:2] = (4018).to_bytes(2, 'little')
        blob[64:68] = (7).to_bytes(4, 'little')
        blob[60:62] = (4018).to_bytes(2, 'little')
        out = provider.eminence_with_records(bytes(blob), [57])
        self.assertEqual(len(out), 700)
        self.assertEqual(int.from_bytes(out[2:4], 'little'), 57, 'first free player slot')
        self.assertEqual(out[68:72], bytes(4), 'progress 0')
        self.assertEqual((out[:2], out[60:62], out[64:68]), (blob[:2], blob[60:62], blob[64:68]))
        self.assertEqual(provider.eminence_with_records(out, [57]), out, 'an active record keeps its slot')
        empty = provider.eminence_with_records(b'', [57])
        self.assertEqual((len(empty), empty[:2], empty[2:]), (700, b'\x39\x00', bytes(698)))
        full = b''.join((n + 1).to_bytes(2, 'little') for n in range(30)) + bytes(640)
        with self.assertRaises(SystemExit):
            provider.eminence_with_records(full, [57])
        calls = []

        def sql(statement, capture=False):
            calls.append(statement)
            if 'accounts_sessions' in statement:
                return subprocess.CompletedProcess([], 0, 'COUNT(*)\n0\n', '')
            if 'HEX(eminence)' in statement:
                return subprocess.CompletedProcess([], 0, 'HEX(eminence)\nNULL\n', '')
            return subprocess.CompletedProcess([], 0, '', '')

        with mock.patch.object(provider, 'private_sql', sql), redirect_stdout(io.StringIO()):
            provider.cmd_place(argparse.Namespace(character='Surveytwor', fixture='faulpie-escutcheon-order-3581'))
        self.assertIn(f"eminence=UNHEX('{empty.hex().upper()}'), pos_zone=230", calls[-1])
        self.assertIn("WHERE charname='Surveytwor'", calls[-1])

        def online(statement, capture=False):
            return subprocess.CompletedProcess([], 0, 'COUNT(*)\n1\n', '')

        with mock.patch.object(provider, 'private_sql', online), self.assertRaises(SystemExit):
            provider.cmd_place(argparse.Namespace(character='Surveytwor', fixture='faulpie-escutcheon-order-3581'))


class SeasonalEventFixtures(unittest.TestCase):
    """Seasonal-event-provider fixtures of kuluu-next-57fz (survey-485f-h4)."""

    BUNDLE = 'kuluu-next-57fz'
    IDS = ('bonanza-moogle-talk-467', 'coordinator-moogle-talk-404', 'elite-training-bastok-markets-694-695',
           'zone-msg-elite-trap-15261', 'zone-msg-elite-trap-15264', 'zone-msg-elite-trap-15271',
           'harvest-festival-2005-settings', 'festive-moogle-pell-redeem', 'festive-moogle-owned-rare-ex-mask',
           'smithy-moogle-talk-1057')

    def test_bundle_fixtures_are_labelled_and_probe_variants_declared(self):
        registry = provider.load_registry()
        for fixture_id in self.IDS:
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['lock_bundle'], self.BUNDLE, fixture_id)
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)', fixture_id)
            self.assertTrue(item.get('probe_variant'), fixture_id)

    def test_every_open_seasonal_gap_has_a_route_or_reason(self):
        registry = provider.load_registry()
        census = census_gaps_store.load(root=ROOT)
        open_gaps = {g['scenario'] for g in census['gaps']
                     if (g.get('triage') or {}).get('fixture_group') == 'seasonal-event-provider'
                     and not g['state'].startswith(('scored', 'alias', 'excluded'))}
        listed = {g['scenario']: g for g in registry['gaps']}
        self.assertFalse(open_gaps - set(listed), 'open seasonal gaps missing from the registry')
        ids = {f['id'] for f in registry['fixtures']}
        for scenario in open_gaps:
            gap = listed[scenario]
            self.assertTrue(gap.get('fixture') in ids or gap['fixture_kind'] == 'not-yet-producible', scenario)

    def test_elite_trap_messages_use_the_zone_235_table_indices(self):
        for index in (15261, 15264, 15271):
            packet = provider.encode_packet(provider.fixture(provider.load_registry(), f'zone-msg-elite-trap-{index}')['packet'])
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x02A)
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + index)
        packet = provider.encode_packet(provider.fixture(provider.load_registry(), 'zone-msg-elite-trap-15264')['packet'])
        self.assertEqual([int.from_bytes(packet[o:o + 4], 'little') for o in (8, 12, 16)], [3, 10, 30])

    def test_harvest_costume_packets_send_a_standard_look_alone(self):
        registry = provider.load_registry()
        items = [f for f in registry['fixtures'] if f['id'].startswith('harvest-costume-0x00e-')]
        self.assertEqual(len(items), 5)
        for item, (unique_no, model) in zip(items, ((17719303, 47), (17719304, 50), (17719305, 48),
                                                    (17719306, 46), (17719493, 49))):
            data = provider.encode_packet(item['packet'])
            self.assertEqual((len(data), data[0] | (data[1] & 1) << 8), (72, 0x00E))
            self.assertEqual(int.from_bytes(data[4:8], 'little'), unique_no)
            self.assertEqual(int.from_bytes(data[8:10], 'little'), unique_no & 0xFFF)
            self.assertEqual(data[10], 0x10)
            self.assertEqual(data[48:52], (0).to_bytes(2, 'little') + model.to_bytes(2, 'little'))
            self.assertEqual(data[11:48] + data[52:], bytes(57))

    def test_overlays_start_only_events_of_the_pinned_actor_blocks(self):
        expected = {
            'fixtures/bonanza-moogle-talk-467/Bonanza_Moogle.lua': {467},
            'fixtures/coordinator-moogle-talk-404/Coordinator_Moogle.lua': {404},
            'fixtures/elite-training-bastok-markets-694-695/blank.lua': {694, 695},
            'fixtures/elite-training-bastok-markets-694-695/NPC_ad.lua': {545, 547},
            'fixtures/smithy-moogle-talk-1057/Smithy_Moogle.lua': {1057, 1058, 1059},
        }
        for path, events in expected.items():
            text = (provider.PROVIDER / path).read_text()
            started = {int(m) for m in re.findall(r'\{ (\d{3,4}), \{', text)} | {int(m) for m in re.findall(r'startEvent\((\d+)\)', text)}
            self.assertEqual(started, events, path)

    def test_bonanza_overlay_answers_only_the_number_update(self):
        text = (provider.PROVIDER / 'fixtures/bonanza-moogle-talk-467/Bonanza_Moogle.lua').read_text()
        self.assertIn('bit.band(option, 0xFF) == 2', text)
        self.assertIn('player:updateEvent(0, 0, 0, 0, 0, 0, 0,', text)

    def test_blazing_buffalo_probes_extend_the_original_cycle(self):
        text = (provider.PROVIDER / 'fixtures/mog-cowboy-talk-71-78/Moogle.lua').read_text()
        first = re.findall(r'\{ (\d+), \{ ([\d, ]+) \} \}', text)
        self.assertEqual([int(e) for e, _ in first[:6]], [71, 72, 75, 76, 77, 78])
        self.assertTrue(all(set(p.replace(',', ' ').split()) == {'0'} for _, p in first[:6]))
        self.assertEqual(len(first), 11)

    def test_settings_fixture_stages_only_when_selected(self):
        registry = provider.load_registry()
        saved = os.environ.pop('XI_SURVEY_SETTINGS', None)
        try:
            self.assertEqual(provider.settings_lines(registry), [])
            os.environ['XI_SURVEY_SETTINGS'] = 'harvest-festival-2005-settings'
            lines = provider.settings_lines(registry)
            self.assertEqual(lines[0], '    environment:')
            self.assertIn('      XI_MAIN_HALLOWEEN_2005: "1"', lines)
            self.assertIn('      XI_MAIN_HALLOWEEN_YEAR_ROUND: "1"', lines)
            os.environ['XI_SURVEY_SETTINGS'] = 'no-such-fixture'
            with self.assertRaises(ValueError):
                provider.settings_lines(registry)
        finally:
            os.environ.pop('XI_SURVEY_SETTINGS', None)
            if saved is not None:
                os.environ['XI_SURVEY_SETTINGS'] = saved

    def test_settings_kind_is_declared_and_every_setting_is_an_xi_variable(self):
        registry = provider.load_registry()
        self.assertIn('settings-overlay', registry['kinds'])
        for item in registry['fixtures']:
            if item['kind'] == 'settings-overlay':
                self.assertTrue(item['settings'])
                for key in item['settings']:
                    self.assertRegex(key, r'^XI_[A-Z]+_[A-Z0-9_]+$')


class LoginServerMessageFixtures(unittest.TestCase):
    """Login-time s2c 0x04D server message fixtures (kuluu-next-f6s0.32.3.3)."""

    IDS = ('login-servmes-0x04d-one-fragment', 'login-servmes-0x04d-two-fragments')

    @staticmethod
    def fragments(message):
        """Split a message as LSB 0x04d_fragments_servmes.cpp does: 236 data bytes for each fragment."""
        total = len(message.encode()) + 1
        count, offset = 0, 0
        while offset < total:
            offset += min(236, total - offset)
            count += 1
        return count

    def test_fixtures_are_settings_overlays_in_the_lobby_bundle(self):
        registry = provider.load_registry()
        for fixture_id in self.IDS:
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['kind'], 'settings-overlay')
            self.assertEqual(item['lock_bundle'], 'kuluu-next-2xn8')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertEqual(list(item['settings']), ['XI_MAIN_SERVER_MESSAGE'])
            self.assertIn('0x04B', item['layout_source'])
            self.assertIn('kuluu-session/src/server_message.rs', item['layout_source'])

    def test_messages_fit_compose_and_the_settings_loader(self):
        registry = provider.load_registry()
        for fixture_id in self.IDS:
            message = provider.fixture(registry, fixture_id)['settings']['XI_MAIN_SERVER_MESSAGE']
            self.assertTrue(message.isascii())
            self.assertFalse(set(message) & set('"$\\\n\r'), fixture_id)
            with self.assertRaises(ValueError):
                float(message)

    def test_fragment_counts_match_the_recorded_values(self):
        registry = provider.load_registry()
        expected = {self.IDS[0]: 1, self.IDS[1]: 2}
        for fixture_id, count in expected.items():
            item = provider.fixture(registry, fixture_id)
            message = item['settings']['XI_MAIN_SERVER_MESSAGE']
            self.assertEqual(self.fragments(message), count, fixture_id)
            self.assertEqual(item['events']['fragments'], count)
            self.assertEqual(item['events']['bytes_with_terminator'], len(message.encode()) + 1)

    def test_settings_stage_only_when_selected_and_the_gap_lists_them(self):
        registry = provider.load_registry()
        saved = os.environ.pop('XI_SURVEY_SETTINGS', None)
        try:
            self.assertEqual(provider.settings_lines(registry), [])
            os.environ['XI_SURVEY_SETTINGS'] = self.IDS[1]
            lines = provider.settings_lines(registry)
            self.assertEqual(len(lines), 2)
            self.assertTrue(lines[1].startswith('      XI_MAIN_SERVER_MESSAGE: "Synthetic notice'))
        finally:
            os.environ.pop('XI_SURVEY_SETTINGS', None)
            if saved is not None:
                os.environ['XI_SURVEY_SETTINGS'] = saved
        gap = next(g for g in registry['gaps'] if g['owner_bead'] == 'kuluu-next-f6s0.32.3.2')
        for fixture_id in self.IDS:
            self.assertIn(fixture_id, gap['also_fixtures'])


class FellowAndGardenFixtures(unittest.TestCase):
    """Fellow and Mog Garden provider fixtures (survey-485f-h3)."""

    IDS = ('rendezvous-point-talk-779-781', 'rendezvous-point-talk-347-351', 'rendezvous-point-talk-903-915',
           'rendezvous-point-talk-10069-10072', 'rendezvous-point-talk-964-966', 'ajahkeem-fellow-points-10104-10106',
           'archanne-memory-recall-10007', 'mog-garden-furrow-1012-1014',
           'mog-garden-grove-1017-1032', 'mog-garden-vein-1041-1056', 'mog-garden-pond-dredger-1003',
           'mog-garden-coastal-net-1005', 'mog-garden-flotsam-1065', 'mog-garden-chacharoon-1075')
    DATS = {280: 'ROM/303/28.DAT', 243: 'ROM/21/52.DAT', 231: 'ROM/21/40.DAT', 236: 'ROM/21/45.DAT',
            238: 'ROM/21/47.DAT', 50: 'ROM4/0/55.DAT'}

    @staticmethod
    def rows(text, name):
        """Parse the `local <name> = { ... }` preset table: a list of (event or None, params)."""
        match = re.search(r'^local %s = \{\n(.*?)^\}' % name, text, re.S | re.M)
        if not match:
            return []
        return [(int(e) if e else None, [int(x) for x in p.split(',')])
                for e, p in re.findall(r'\{ (?:e = (\d+), )?p = \{ ([^}]*) \} \}', match.group(1))]

    @staticmethod
    def overlays(item):
        return item.get('overlays', [item['overlay']] if 'overlay' in item else [])

    def fixtures(self):
        registry = provider.load_registry()
        return [provider.fixture(registry, i) for i in self.IDS]

    def test_fixtures_are_registered_and_bundled(self):
        for item in self.fixtures():
            self.assertEqual(item['kind'], 'event-overlay')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)', item['id'])
            self.assertTrue(item['lock_bundle'].startswith('kuluu-next-'), item['id'])
            self.assertTrue(item['probe_variant'] and item['trial_commands'], item['id'])
            self.assertEqual(item['staging']['zone'], item['zone']['id'])
            self.assertEqual(len(item['staging']['pos']), 4)

    def test_registry_presets_match_the_lua_tables(self):
        for item in self.fixtures():
            for overlay in self.overlays(item):
                script = Path(overlay['mount']).stem
                text = (provider.PROVIDER / overlay['file']).read_text()
                for key, table in (('talk', 'talk'), ('trade', 'tradeList'), ('update', 'upd')):
                    lua = self.rows(text, table)
                    registry = item['presets'].get(key, [])
                    self.assertEqual(len(lua), len(registry), f'{overlay["file"]} {key}')
                    for (event, params), preset in zip(lua, registry):
                        self.assertEqual(params, preset['p'], f'{overlay["file"]} {key} {preset["n"]}')
                        self.assertEqual(len(params), 8)
                        if key != 'update':
                            self.assertEqual(event, preset['e'][script], f'{overlay["file"]} {key} {preset["n"]}')

    def test_preset_events_exist_in_the_pinned_event_file(self):
        spec = importlib.util.spec_from_file_location('event_dat_blocks', ROOT / 'scripts/event_dat_blocks.py')
        dat_blocks = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(dat_blocks)
        checked = 0
        for item in self.fixtures():
            path = ROOT / 'build/game-installs/30261102_0' / self.DATS[item['zone']['id']]
            if not path.is_file():
                self.skipTest('pinned game install not present')
            by_actor = {actor: ids for _, actor, ids in dat_blocks.blocks(path.read_bytes())}
            actors = item.get('actors') or [item['actor']]
            for overlay in self.overlays(item):
                script = Path(overlay['mount']).stem
                text = (provider.PROVIDER / overlay['file']).read_text()
                first = int(re.search(r'^local first = (\d+)', text, re.M).group(1))
                special = {int(k): int(v) for k, v in re.findall(r'\[(\d+)\] = (\d+)', text)}
                for actor in [a for a in actors if a['script'] == script]:
                    ids = by_actor[actor['id']]
                    for table in ('talk', 'tradeList'):
                        for event, _ in self.rows(text, table):
                            if table == 'talk' and actor['id'] in special:
                                event = special[actor['id']] - actor['id'] + first
                            self.assertIn(event + actor['id'] - first, ids, f'{item["id"]} {actor["id"]} {table}')
                            checked += 1
        self.assertGreater(checked, 40)

    def test_gap_routes_point_at_fixtures(self):
        registry = provider.load_registry()
        ids = {f['id'] for f in registry['fixtures']}
        gaps = {g['scenario']: g for g in registry['gaps']}
        census = census_gaps_store.load(root=ROOT)
        groups = {g['scenario'] for g in census['gaps']
                  if (g.get('triage') or {}).get('fixture_group') in ('fellow-provider', 'mog-garden-provider')}
        for scenario in groups:
            gap = gaps.get(scenario)
            if gap is None:
                continue
            for fixture_id in gap.get('fixtures', [gap['fixture']] if 'fixture' in gap else []):
                self.assertIn(fixture_id, ids)
                self.assertIn(scenario, provider.fixture(registry, fixture_id)['census_gaps'])
        self.assertEqual(gaps['Adventuring Fellow: summon in eligible past areas and refuse while under Allied Tag']['fixture_kind'],
                         'packet-injection')
        amp = gaps['Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray']
        self.assertEqual(amp['fixture_kind'], 'event-overlay')
        for fixture_id in [amp['fixture']] + amp['also_fixtures']:
            self.assertIn(amp['scenario'], provider.fixture(registry, fixture_id)['census_gaps'])
        for scenario in ('Ballista: Scout location with and without a Petra',
                         'Ballista: Sprint location with and without a Petra'):
            self.assertIn(scenario, provider.fixture(registry, 'ballista-0x0e6-mode3-rook')['census_gaps'])
            self.assertEqual(gaps[scenario]['fixture'], 'ballista-0x0e6-mode3-rook')

    def test_open_provider_group_gaps_wait_for_a_lock_bundle(self):
        census = census_gaps_store.load(root=ROOT)
        groups = ('unsupported-content-provider', 'mog-garden-provider', 'fellow-provider')
        checked = 0
        for gap in census['gaps']:
            if (gap.get('triage') or {}).get('fixture_group') in groups and gap.get('needs', '').startswith('kuluu-next-') \
                    and gap['needs'] in ('kuluu-next-43ya', 'kuluu-next-4y3c', 'kuluu-next-ak76', 'kuluu-next-jo28', 'kuluu-next-9mxi'):
                checked += 1
        # Closed gaps leave the provider groups, so the count only needs to stay non-zero.
        self.assertGreater(checked, 0)

    def test_remaining_provider_group_gaps_wait_for_a_lock_bundle_and_route_to_the_registry(self):
        registry = provider.load_registry()
        census = census_gaps_store.load(root=ROOT)
        bundles = ('kuluu-next-43ya', 'kuluu-next-4y3c', 'kuluu-next-ak76', 'kuluu-next-jo28',
                   'kuluu-next-9mxi', 'kuluu-next-2xn8')
        groups = ('vendor-exchange-synthetic', 'escha-provider', 'npc-minigames', 'quest-progression',
                  'brenner-provider', 'update-specific-zones', 'chocobo-racing-synthetic',
                  'chocobo-raising-synthetic', 'event-dialogue', 'retail-only-content',
                  'seasonal-event-provider', 'session-account-service', 'network-private-proxy',
                  'craft-synthesis')
        routed = {g['scenario']: g for g in registry['gaps']}
        ids = {f['id'] for f in registry['fixtures']}
        kinds = registry['kinds']
        open_states = ('partial', 'open')
        for gap in census['gaps']:
            if (gap.get('triage') or {}).get('fixture_group') not in groups or not gap['state'].startswith(open_states):
                continue
            # `needs` is a real blocker Bead. A gap without one is reachable and names its trial in `reachability`.
            needs = gap.get('needs')
            self.assertTrue(needs is None or needs.startswith('kuluu-next-'), gap['scenario'])
            self.assertTrue(needs or gap.get('bundle') or gap.get('blocker_note') or gap.get('reachability'),
                            gap['scenario'])
            entry = routed.get(gap['scenario'])
            if entry:
                self.assertIn(entry['fixture_kind'], kinds, gap['scenario'])
                if entry.get('fixture'):
                    self.assertIn(entry['fixture'], ids, gap['scenario'])
        for scenario in ('Master Level Sync with master-level state set (0x061)',
                         'Network indicator: percentage under controlled packet loss and added delay',
                         'Server maintenance or shutdown warning messages'):
            self.assertIn(scenario, routed)

    def test_rendezvous_overlay_keeps_the_cycling_default_and_replies_to_menu_7(self):
        text = (provider.PROVIDER / 'fixtures/rendezvous-point-talk-779-781/Rendezvous_Point.lua').read_text()
        self.assertIn('local ids = { 779, 780, 781 }', text)
        self.assertIn('(option % 256) ~= 7', text)
        for level, style in ((30, 2), (75, 0), (99, 6)):
            self.assertIn(level | style << 8, [params[6] for _, params in self.rows(text, 'upd')])

    def test_overlays_run_in_a_mock_player(self):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/mog-garden-grove-1017-1032/Arboreal_Grove_2.lua'
        mock_lua = (
            "local V={synS=2,synT=0} local player={getLocalVar=function(_,k) return V[k] or 0 end,"
            "startEvent=function(_,...) print(table.concat({...},',')) end}"
            "local npc={getID=function() return 17924134 end}"
            f"local e=dofile('{script}') e.onTrigger(player,npc)")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.stdout.strip(), '1020,2,0,3,0,0,0,0,1', done.stderr)

    def run_mock(self, rel, vars_, currency, steps, npc_id=0, items=None):
        """Run an overlay against a small mock player; return its printed trace."""
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures' / rel
        mock_lua = (
            f"local V={vars_} local C={currency} local I={items or '{}'} local out={{}} "
            "npcUtil={giveItem=function(_,i) out[#out+1]='give '..(type(i)=='table' and i[1] or i) end} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "getCharVar=function(_,k) return V[k] or 0 end,setCharVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]='start '..table.concat({...},',') end,"
            "updateEvent=function(_,...) out[#out+1]='update '..table.concat({...},',') end,"
            "printToPlayer=function(_,m) out[#out+1]=m end,injectPacket=function(_,f) out[#out+1]='inject '..f end,"
            "messageSpecial=function(_,...) out[#out+1]='msg '..table.concat({...},',') end,"
            "getCurrency=function(_,k) return C[k] or 0 end,delCurrency=function(_,k,n) C[k]=(C[k] or 0)-n end,"
            "hasItem=function(_,i) return (I[i] or 0)>0 end,delItem=function(_,i,q) I[i]=I[i]-(q or 1) return true end,getItemCount=function(_,i) return I[i] or 0 end,"
            "setPos=function(_,x,y,z,r,zone) out[#out+1]='pos '..zone end} "
            f"local npc={{getID=function() return {npc_id} end}} local e=dofile('{script}') {steps} "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_proto_waypoint_warp_charges_once_and_default_cycles(self):
        rel = 'proto-waypoint-selbina-10012/Proto-Waypoint.lua'
        cycle = self.run_mock(rel, '{}', '{}', 'e.onTrigger(player,npc) e.onTrigger(player,npc)')
        self.assertEqual(cycle, ['start 10012,0,0,0,0,0,0,0,0', 'start 10013,0,0,0,0,0,0,0,0'])
        warp = self.run_mock(rel, '{synWarp=1}', '{kinetic_unit=500}', (
            "e.onTrigger(player,npc) e.onEventUpdate(player,10012,4,npc) e.onEventFinish(player,10012,0,npc)"))
        self.assertEqual(warp[0], 'start 10012,67108863,0,248,500,0,0,0,0')
        self.assertEqual(warp[2], 'update ')
        self.assertIn('Charged 30 (500 to 470)', warp[-2])
        self.assertEqual(warp[-1], 'pos 249')
        poor = self.run_mock(rel, '{synWarp=1}', '{kinetic_unit=10}', (
            "e.onTrigger(player,npc) e.onEventUpdate(player,10012,4,npc) e.onEventFinish(player,10012,0,npc)"))
        self.assertIn('update 1', poor)
        self.assertNotIn('pos 249', poor)

    def test_furnace_settlement_is_opt_in_and_consumes_once(self):
        rel = 'limbus-furnace-temenos-1033-1039/Temenos_Furnace.lua'
        done = self.run_mock(rel, '{synSettle=1}', '{temenos_units=100}',
                             'e.onTrigger(player,npc) e.onEventFinish(player,1033,1,npc)', items='{[16138]=1}')
        self.assertEqual(done[0], 'start 1033,16138,42,16139,0,0,0,0,0')
        self.assertIn('give 16139', done)
        self.assertIn('100 to 58', done[-1])
        short = self.run_mock(rel, '{synSettle=1}', '{temenos_units=10}',
                              'e.onEventFinish(player,1033,1,npc)', items='{[16138]=1}')
        self.assertIn('msg 7286', short)
        self.assertNotIn('give 16139', short)

    def test_furnace_probe_route_replies_success_and_failure(self):
        rel = 'limbus-furnace-temenos-1033-1039/Temenos_Furnace.lua'
        ok = self.run_mock(rel, '{synProbe=1033}', '{temenos_units=100}',
                           'e.onTrigger(player,npc) e.onEventUpdate(player,1033,1,npc) e.onEventFinish(player,1033,1,npc)',
                           items='{[26624]=1}')
        self.assertEqual(ok[0], 'start 1033,26624,50,26625,0,0,0,0,0')
        self.assertIn('give 26625', ok)
        self.assertIn('update 1,0,0,0,0,0,0,0', ok)
        poor = self.run_mock(rel, '{synProbe=1033}', '{temenos_units=10}',
                             'e.onEventUpdate(player,1033,1,npc)', items='{[26624]=1}')
        self.assertIn('msg 7286', poor)
        self.assertIn('update 0,0,0,0,0,0,0,0', poor)
        forced = self.run_mock(rel, '{synProbe=1035,synFail=1}', '{temenos_units=100}',
                               'e.onEventUpdate(player,1035,1,npc)', items='{[9999]=5,[23063]=1}')
        self.assertIn('msg 7286', forced)
        self.assertIn('update 0,0,0,0,0,0,0,0', forced)
        shards = self.run_mock(rel, '{synProbe=1039}', '{}', 'e.onEventUpdate(player,1039,196610,npc)',
                               items='{[10006]=10}')
        self.assertIn('give 10007', shards)
        self.assertIn('update 1,0,0,0,0,0,0,0', shards)

    def test_limbus_entry_overlays_act_only_on_their_actors(self):
        rel = 'limbus-entry-temenos-1000-1031/Temenos_Operator.lua'
        self.assertEqual(self.run_mock(rel, '{}', '{}', 'e.onTrigger(player,npc)', npc_id=1), [''])
        plain = self.run_mock(rel, '{}', '{}', 'e.onTrigger(player,npc) e.onTrigger(player,npc)', npc_id=16929279)
        self.assertEqual(plain, ['start 1031,0,0,0,0,0,0,0,0', 'start 1032,0,0,0,0,0,0,0,0'])
        entry = self.run_mock(rel, '{synLimbus=1,synOpen=1}', '{}', 'e.onTrigger(player,npc)', npc_id=16929279)
        self.assertEqual(entry[:3], ['inject synthetic/limbus-timelimit.bin', 'msg 7328,5', 'msg 7304'])
        module = self.run_mock('limbus-entry-temenos-1000-1031/Matter_Diffusion_Module.lua', '{}', '{}',
                               'e.onTrigger(player,npc)', npc_id=16929278)
        self.assertEqual(module, ['start 1000,0,0,0,0,0,0,0,0'])

    def test_recipe_gm_lines_stay_within_the_chat_limit(self):
        for item in provider.load_registry()['fixtures']:
            if item['id'] not in ('proto-waypoint-selbina-10012', 'limbus-furnace-temenos-1033-1039',
                                  'limbus-entry-temenos-1000-1031'):
                continue
            for step in item['recipe']:
                for part in step.split('!')[1:]:
                    gm = '!' + part.split(', then')[0].split('. ')[0].split(' (')[0].strip()
                    self.assertLessEqual(len(gm.encode()), 130, gm)


class VendorAndMinigameFixtures(FellowAndGardenFixtures):
    """Vendor, exchange and NPC minigame provider fixtures (survey-485f-h5)."""

    IDS = ('shabi-talk-5300', 'erudite-moogle-talk-3637-3638', 'ancestry-moogle-talk-479-480',
           'venture-roll-game-table-talk-10073-10075', 'gobbie-habitox-presets-797-816',
           'gobbie-bountibox-presets-6000-6014', 'gobbie-mystrix-presets-4000-4014', 'stinknix-shop-20070-20071',
           'rabao-segment-exchange-2001')
    STAGING = ('gobbie-box-staging-406-408', 'gobbie-box-daily-rollover-408', 'lucky-roll-mileon-staging')
    DATS = {256: 'ROM9/5/53.DAT', 230: 'ROM/21/39.DAT', 236: 'ROM/21/45.DAT', 245: 'ROM/21/54.DAT',
            232: 'ROM/21/41.DAT', 234: 'ROM/21/43.DAT', 247: 'ROM2/13/46.DAT'}
    test_gap_routes_point_at_fixtures = None
    test_rendezvous_overlay_keeps_the_cycling_default_and_replies_to_menu_7 = None
    test_overlays_run_in_a_mock_player = None
    test_proto_waypoint_warp_charges_once_and_default_cycles = None
    test_furnace_settlement_is_opt_in_and_consumes_once = None
    test_limbus_entry_overlays_act_only_on_their_actors = None
    test_recipe_gm_lines_stay_within_the_chat_limit = None

    def test_staging_fixtures_are_gm_commands_in_the_bundle(self):
        registry = provider.load_registry()
        for fixture_id in self.STAGING:
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['kind'], 'gm-command')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertEqual(item['lock_bundle'], 'kuluu-next-9mxi')
            self.assertTrue(item['commands'] and item['probe_variant'] and item['layout_source'])
            self.assertEqual(len(item['staging']['pos']), 4)

    def test_gaps_route_to_registered_fixtures(self):
        registry = provider.load_registry()
        ids = {f['id'] for f in registry['fixtures']}
        gaps = {g['scenario']: g for g in registry['gaps']}
        census = census_gaps_store.load(root=ROOT)
        groups = [g for g in census['gaps']
                  if (g.get('triage') or {}).get('fixture_group') in ('vendor-exchange-synthetic', 'npc-minigames')]
        self.assertGreater(len(groups), 10)
        for entry in groups:
            gap = gaps.get(entry['scenario'])
            if gap is None or gap['fixture_kind'] == 'not-yet-producible':
                continue
            for fixture_id in gap['fixtures'] if 'fixtures' in gap else [gap['fixture']]:
                self.assertIn(fixture_id, ids)
                self.assertIn(entry['scenario'], provider.fixture(registry, fixture_id)['census_gaps'])
        for scenario in ('Orvail Box Key: purchase and one-per-hour refusal', 'Stinknix: Celestite stock, purchase and refusal',
                         'Erudite Moogle: exchange Elite Adventurer points for rewards',
                         'Ancestry Moogle: inspect equipment affected by a gender change'):
            self.assertIn(scenario, gaps)
        for scenario in [g for g in gaps if g.startswith('Gobbie Mystery Box')]:
            self.assertEqual(gaps[scenario]['owner_bead'], 'kuluu-next-f6s0.27.14')

    def test_gobbie_overlays_keep_the_image_handlers_as_the_default(self):
        for fixture_id in self.IDS[4:7]:
            overlay = self.overlays(provider.fixture(provider.load_registry(), fixture_id))[0]
            text = (provider.PROVIDER / overlay['file']).read_text()
            for call in ('onTrade', 'onTrigger', 'onEventUpdate', 'onEventFinish'):
                self.assertIn(f'xi.gobbieMysteryBox.{call}(', text)
            self.assertIn('local events =', text)

    def test_stinknix_overlay_keeps_the_seven_item_shop_and_a_probe_row(self):
        text = (provider.PROVIDER / 'fixtures/stinknix-shop-20070-20071/Stinknix.lua').read_text()
        self.assertEqual(text.count('xi.item.'), 7)
        self.assertIn("player:getLocalVar('synC')", text)
        self.assertIn('xi.shop.general(player, stock)', text)

    def test_simple_overlays_keep_the_cycling_default(self):
        for fixture_id in self.IDS[:4]:
            overlay = self.overlays(provider.fixture(provider.load_registry(), fixture_id))[0]
            text = (provider.PROVIDER / overlay['file']).read_text()
            self.assertIn("local key = 'syntheticEvent' .. npc:getID()", text)
            self.assertTrue(self.rows(text, 'cycle') == [] or 'local cycle = {' in text)

    def test_venture_roll_lists_all_three_tables(self):
        item = provider.fixture(provider.load_registry(), 'venture-roll-game-table-talk-10073-10075')
        self.assertEqual([a['id'] for a in item['actors']], [17780925, 17780926, 17780927])

    ERUDITE = 'fixtures/erudite-moogle-talk-3637-3638/'

    def test_erudite_presets_follow_the_decoded_start_layout(self):
        item = provider.fixture(provider.load_registry(), 'erudite-moogle-talk-3637-3638')
        talk = item['presets']['talk']
        starts = [p['p'] for p in talk if p['e']['blank'] == 3638]
        self.assertEqual(sorted({p[0] % 4 for p in starts}), [0, 2, 3])
        for p in starts:
            self.assertLess(p[0] >> 4, 1 << 14)
            self.assertEqual(p[2] & ~31, 0)
        self.assertIn([1603, 1, 31, 0, 0, 0, 0, 0], starts)
        self.assertIn(262131 >> 4, [p[0] >> 4 for p in starts])
        self.assertEqual({p['e']['blank'] for p in talk}, {3637, 3638})
        self.assertIn('num[7]', item['events']['update'])

    def test_erudite_overlays_share_the_reward_table(self):
        texts = [(provider.PROVIDER / self.ERUDITE / n).read_text() for n in ('Erudite_Moogle.lua', 'blank.lua')]
        for text in texts:
            self.assertIn('local cost = { 50, 5, 10, 10, 10, 30, 30, 30, 50, 50, 50 }', text)
            self.assertIn('local star = { 1, 16, 0, 0, 0, 0, 0, 0, 2, 4, 8 }', text)
            self.assertIn("player:getLocalVar('synUOff') == 0", text)
        body = [t[t.index('---@type TNpcEntity'):].replace('17719722', 'X').replace('17719720', 'X') for t in texts]
        guard = '    if npc:getID() ~= first then\n        return\n    end\n'
        self.assertEqual(body[0], body[1].replace(guard, ''))

    def test_erudite_scripted_reply_deducts_points_and_sets_owned_flags(self):
        lua = require_lua(self)
        script = provider.PROVIDER / self.ERUDITE / 'blank.lua'
        mock_lua = (
            "local V={synS=7} local player={getLocalVar=function(_,k) return V[k] or 0 end,"
            "setLocalVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) print(table.concat({...},',')) end,"
            "updateEvent=function(_,...) print(table.concat({...},',')) end}"
            "local npc={getID=function() return 17719720 end}"
            f"local e=dofile('{script}') e.onTrigger(player,npc)"
            " e.onEventUpdate(player,3638,11,npc) e.onEventUpdate(player,3638,3,npc)"
            " e.onEventUpdate(player,3638,67,npc) e.onEventUpdate(player,3638,2,npc)")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.stdout.split(), ['3638,1603,1,0,0,0,0,0,0', '1523,1,16,0,0,0,0,0',
                                               '723,1,17,0,0,0,0,0', '723,1,17,0,0,0,0,0'], done.stderr)

    def test_dremi_teleport_reply_passes_the_9701_checks_and_leaves_the_position_report_unanswered(self):
        # Event 9701 moves only with reply p0 bit 31 set and p7 <= 0 (kuluu-next-f6s0.27.16.2).
        rel = 'dremi-talk-9700-9704/Dremi.lua'
        steps = 'e.onEventUpdate(player,9701,11,npc) e.onEventUpdate(player,9701,12,npc)'
        self.assertEqual(self.run_mock(rel, '{vsScen=3}', '{}', steps), ['update 2147483648,0,0,0,0,0,0,0'])
        abort = self.run_mock(rel, '{vsScen=3,vsTpP7=1}', '{}', steps)
        self.assertEqual(abort, ['update 2147483648,0,0,0,0,0,0,1'])

    def run_dremi_zone_in(self, vars_, steps):
        """Load Dremi.lua with a mock Escha_RuAun Zone table and a timer that fires at once; return the trace."""
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/dremi-talk-9700-9704/Dremi.lua'
        mock_lua = (
            f"local V={vars_} local S={{}} local out={{}} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "getCharVar=function(_,k) return V[k] or 0 end,setCharVar=function(_,k,v) V[k]=v end,"
            "hasStatusEffect=function(_,id) return S[id] end,startEvent=function() end,"
            "addStatusEffect=function(_,id,t) S[id]=true out[#out+1]='add '..id..' '..t.duration end,"
            "delStatusEffect=function(_,id) S[id]=nil out[#out+1]='del '..id end,"
            "messageSpecial=function(_,m) out[#out+1]='msg '..m end,"
            "timer=function(self,ms,f) out[#out+1]='timer '..ms f(self) end} "
            "xi={zones={Escha_RuAun={Zone={onZoneIn=function(p,prev) return 7 end}}}} "
            f"local e=dofile('{script}') local z=xi.zones.Escha_RuAun.Zone {steps} "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_dremi_zone_entry_applies_the_vorseal_status_for_buyers_and_reactivates_free(self):
        enter = 'local r=z.onZoneIn(player,0) out[#out+1]="ret "..r'
        bought = self.run_dremi_zone_in('{vsBought=1}', enter)
        self.assertEqual(bought, ['timer 5000', 'add 602 3600', 'msg 7835', 'ret 7'])
        # After expiry the status is gone again: re-entry reactivates, with no silt change and no second wrap
        again = self.run_dremi_zone_in(
            '{vsReact=1,vsSilt=500}',
            enter + ' S[602]=nil ' + enter.replace('local r','r') + ' dofile(\'' + str(ROOT / 'scripts/synthetic-provider/fixtures/dremi-talk-9700-9704/Dremi.lua')
            + '\') ' + enter + ' out[#out+1]="silt "..V.vsSilt')
        self.assertEqual(again.count('add 602 3600'), 2, again)
        self.assertEqual(again[-1], 'silt 500')

    def test_dremi_zone_wrap_is_applied_lazily_from_spawn_or_first_talk(self):
        # The zone table can appear after the NPC script loads (kuluu-next-f6s0.27.17.7).
        lazy = ('xi=nil local e=dofile("%s") xi={zones={Escha_RuAun={Zone={onZoneIn=function() return 7 end}}}} '
                'local z=xi.zones.Escha_RuAun.Zone out[#out+1]="pre "..tostring(z.vorsealWrapped) ')
        script = str(ROOT / 'scripts/synthetic-provider/fixtures/dremi-talk-9700-9704/Dremi.lua')
        for step in ('e.onSpawn({})', 'e.onTrigger(player,{})'):
            steps = (lazy % script) + step + ' e.onSpawn({}) out[#out+1]="post "..tostring(z.vorsealWrapped) z.onZoneIn(player,0)'
            trace = self.run_dremi_zone_in('{}', steps.replace('local e=dofile', 'e=dofile', 0))
            self.assertEqual(trace[0], 'pre nil', trace)
            self.assertIn('post true', trace)
            self.assertEqual(trace.count('timer 5000'), 1, trace)

    def test_dremi_zone_overlay_is_mounted_and_runs_the_hook_from_the_loaded_zone_file(self):
        # The engine binds zone callbacks at load, so the hook ships as a Zone.lua mount (kuluu-next-f6s0.27.17.7).
        lua = require_lua(self)
        item = next(f for f in provider.load_registry()['fixtures'] if f['id'] == 'dremi-talk-9700-9704')
        mounts = {o['mount']: o['file'] for o in item['overlays']}
        self.assertEqual(mounts['/server/scripts/zones/Escha_RuAun/Zone.lua'], 'fixtures/dremi-talk-9700-9704/Zone.lua')
        self.assertIn('/server/scripts/zones/Escha_RuAun/npcs/Dremi.lua', mounts)
        script = provider.PROVIDER / mounts['/server/scripts/zones/Escha_RuAun/Zone.lua']

        def run(vars_, steps):
            mock_lua = (
                f"local V={vars_} local S={{}} local out={{}} "
                "local player={getCharVar=function(_,k) return V[k] or 0 end,hasStatusEffect=function(_,id) return S[id] end,"
                "getXPos=function() return 1 end,getYPos=function() return 1 end,getZPos=function() return 1 end,"
                "addStatusEffect=function(_,id,t) S[id]=true out[#out+1]='add '..id..' '..t.duration end,"
                "messageSpecial=function(_,m) out[#out+1]='msg '..m end,"
                "timer=function(self,ms,f) out[#out+1]='timer '..ms f(self) end} "
                f"local z=dofile('{script}') out[#out+1]='wrapped '..tostring(z.vorsealWrapped) {steps} "
                "print(table.concat(out,'|'))")
            done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)
            return done.stdout.strip().split('|')

        enter = 'local r=z.onZoneIn(player,288) out[#out+1]="cs "..r'
        self.assertEqual(run('{vsReact=1}', enter), ['wrapped true', 'timer 5000', 'add 602 3600', 'msg 7835', 'cs -1'])
        self.assertEqual(run('{vsBought=1}', enter)[1:4], ['timer 5000', 'add 602 3600', 'msg 7835'])
        self.assertEqual(run('{vsReact=2,vsBought=1}', enter), ['wrapped true', 'timer 5000', 'cs -1'])
        self.assertEqual(run('{}', enter), ['wrapped true', 'timer 5000', 'cs -1'])
        self.assertEqual(run('{vsReact=1}', 'S[602]=true ' + enter), ['wrapped true', 'timer 5000', 'cs -1'])

    def test_dremi_zone_entry_skips_active_status_non_buyers_and_disabled_react(self):
        enter = 'z.onZoneIn(player,0)'
        self.assertEqual(self.run_dremi_zone_in('{}', enter), ['timer 5000'])
        self.assertEqual(self.run_dremi_zone_in('{vsBought=1,vsReact=2}', enter), ['timer 5000'])
        self.assertEqual(self.run_dremi_zone_in('{vsReact=1}', 'S[602]=true ' + enter), ['timer 5000'])

    def test_dremi_purchase_sets_bought_and_status_removal_prints_wane_before_the_removal(self):
        rel = 'dremi-talk-9700-9704/Dremi.lua'
        buy = self.run_mock(rel, '{vsScen=7,vsInit=7,vsSilt=200000}', '{}',
                            'e.onEventUpdate(player,9701,5+0*256+2*65536,npc) out[#out+1]="bought "..V.vsBought')
        self.assertEqual(buy[-1], 'bought 1')
        self.assertIn('update 0,197600,0,0,2,0,0,0', buy[0])


class EventOverlayGapFixtures(unittest.TestCase):
    """Ancestry inspection reply and Valentione spawn command for lock bundle 9mxi (survey-4ce9-w18)."""

    run_mock = FellowAndGardenFixtures.run_mock

    ANCESTRY = 'ancestry-moogle-talk-479-480/Ancestry_Moogle.lua'
    INSPECT_GAP = 'Ancestry Moogle: inspect equipment affected by a gender change'
    VALENTINE_GAP = "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them"

    def test_ancestry_inspection_reply_lists_items_then_the_count(self):
        rel = self.ANCESTRY
        one = self.run_mock(rel, '{synI=1}', '{}', 'e.onEventUpdate(player,480,3,npc)')
        self.assertEqual(one, ['msg 14212', 'msg 14213,16138', 'update 1,0,0,0,0,0,0,0'])
        four = self.run_mock(rel, '{synI=2}', '{}', 'e.onEventUpdate(player,480,3,npc)')
        self.assertEqual(four[0], 'msg 14212')
        self.assertEqual(four[1:5], ['msg 14213,16138', 'msg 14213,14578', 'msg 14213,15002', 'msg 14213,15659'])
        self.assertEqual(four[-1], 'update 4,0,0,0,0,0,0,0')
        none = self.run_mock(rel, '{synI=3}', '{}', 'e.onEventUpdate(player,480,3,npc)')
        self.assertEqual(none, ['update 0,0,0,0,0,0,0,0'])
        custom = self.run_mock(rel, '{synI=99,synI0=16138,synI2=27681}', '{}', 'e.onEventUpdate(player,480,3,npc)')
        self.assertEqual(custom, ['msg 14212', 'msg 14213,16138', 'msg 14213,27681', 'update 2,0,0,0,0,0,0,0'])

    def test_ancestry_inspection_leaves_other_updates_and_default_untouched(self):
        rel = self.ANCESTRY
        look = self.run_mock(rel, '{synI=2}', '{}', 'e.onEventUpdate(player,480,2,npc)')
        self.assertEqual(look, [''])
        off = self.run_mock(rel, '{synU=2}', '{}', 'e.onEventUpdate(player,480,3,npc)')
        self.assertEqual(off, ['update 1,0,0,0,0,0,0,0'])
        cycle = self.run_mock(rel, '{}', '{}', 'e.onTrigger(player,npc) e.onTrigger(player,npc)', npc_id=17744239)
        self.assertEqual(cycle, ['start 479,0,0,0,0,0,0,0,0', 'start 480,0,0,0,0,0,0,0,0'])

    def test_ancestry_inspection_ids_match_the_registry_and_sources(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'ancestry-moogle-talk-479-480')
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        for number in ('14212', '14213'):
            self.assertIn(number, text)
            self.assertIn(number, item['events']['inspect'])
        lists = [p['items'] for p in item['presets']['inspect']]
        self.assertEqual(lists, [[16138], [16138, 14578, 15002, 15659], []])
        item_lua = self.lsb('scripts/enum/item.lua')
        for name, number in (('DANCERS_TIARA_M', 16138), ('DANCERS_CASAQUE_M', 14578), ('DANCERS_BANGLES_M', 15002),
                             ('DANCERS_TIGHTS_M', 15659)):
            self.assertRegex(item_lua, rf'\b{name}\s*=\s*{number},')
        gap = {g['scenario']: g for g in registry['gaps']}[self.INSPECT_GAP]
        self.assertIn('synI', gap['route'])
        self.assertIn('synI', ' '.join(item['trial_commands']))

    def test_ancestry_real_gear_scan_matches_the_registry(self):
        item = provider.fixture(provider.load_registry(), 'ancestry-moogle-talk-479-480')
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        self.assertIn('hasItem', text)
        scan = item['presets']['inspect_inventory'][0]['synG']
        for column, ids in scan.items():
            for number in ids:
                self.assertIn(str(number), text)
        self.assertEqual(len(scan['0']), len(scan['1']))

    @staticmethod
    def lsb(rel):
        path = resolve('build/lsb-server', ROOT) / rel
        return path.read_text() if path.is_file() else ''

    def test_valentione_command_is_registered_and_mounted_as_a_command(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'valentione-spawn-230')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertIn('command-overlay', registry['kinds'])
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synvalentione.lua')
        self.assertEqual(item['lock_bundle'], 'kuluu-next-9mxi')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        gap = {g['scenario']: g for g in registry['gaps']}[self.VALENTINE_GAP]
        self.assertEqual((gap['fixture_kind'], gap['fixture']), ('command-overlay', 'valentione-spawn-230'))
        self.assertIn(self.VALENTINE_GAP, item['census_gaps'])
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('   #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 130, gm)

    def test_valentione_actor_ids_match_the_published_data(self):
        text = (ROOT / 'scripts/synthetic-provider/fixtures/valentione-spawn-230/synvalentione.lua').read_text()
        ids = [17719826, 17719827, 17719656, 17719657, 17719658, 17719659]
        self.assertIn('local published = { ' + ', '.join(map(str, ids)) + ' }', text)
        yaml = self.lsb('data/zones/southern_san_doria/npcs.yaml')
        if yaml:
            for number in ids[:2]:
                self.assertRegex(yaml, rf'{number}:\n\s+script: blank\n(?:.*\n){{2,4}}?\s+look:\n\s+type:\s+standard\n\s+model: 1293')
            for number in ids[2:]:
                self.assertRegex(yaml, rf'{number}:\n\s+script:\s+Valentione_Single')

    def run_command(self, mode, zone=230, insert_nil=False):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/valentione-spawn-230/synvalentione.lua'
        npc = ('local function mk(id) return {getID=function() return id end,'
               "setStatus=function(_,s) out[#out+1]='status '..id..' '..s end} end ")
        insert = 'nil' if insert_nil else 'mk(900001)'
        mock_lua = (
            "local out={} xi={status={NORMAL=0,DISAPPEAR=2},objType={NPC=2}} " + npc +
            "function GetNPCByID(id) if id==17719827 then return nil end return mk(id) end "
            "local zone={insertDynamicEntity=function(_,t) "
            "out[#out+1]='insert '..t.look..' '..t.entityFlags..' '..t.namevis return " + insert + " end} "
            "local player={getZoneID=function() return " + str(zone) + " end,getZone=function() return zone end,"
            "getRotPos=function() return 9 end,getXPos=function() return 10 end,getYPos=function() return -2 end,"
            "getZPos=function() return 60 end,printToPlayer=function(_,m) out[#out+1]=m end} "
            f"local c=dofile('{script}') c.onTrigger(player,{json.dumps(mode) if mode else 'nil'}) "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_valentione_command_shows_hides_and_nil_checks_the_dynamic_insert(self):
        shown = self.run_command(None)
        self.assertIn('Actor 17719827 not found.', shown)
        self.assertIn('status 17719826 0', shown)
        self.assertEqual(shown[-1], 'Showed 5 published actors and 0 dynamic.')
        dyn = self.run_command('dyn')
        self.assertIn('insert 1293 2075 104', dyn)
        self.assertIn('status 900001 0', dyn)
        self.assertEqual(dyn[-1], 'Showed 5 published actors and 1 dynamic.')
        nil = self.run_command('dyn', insert_nil=True)
        self.assertIn('insertDynamicEntity returned nil: no dynamic decoration.', nil)
        self.assertEqual(nil[-1], 'Showed 5 published actors and 0 dynamic.')
        off = self.run_command('off')
        self.assertIn('status 17719656 2', off)
        self.assertEqual(off[-1], 'Hid 5 published actors and 0 dynamic.')
        self.assertEqual(self.run_command('on', zone=231), ["Go to Southern San d'Oria (230) first."])
        self.assertEqual('|'.join(self.run_command('bogus')), '!synvalentione [on|dyn|off]')

    def test_synaggro_command_is_registered_lock_only_and_within_gm_line_limit(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'synaggro-mob-231')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertTrue(item['lock_server_only'])
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synaggro.lua')
        self.assertTrue((provider.PROVIDER / item['overlay']['file']).is_file())
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        self.assertIn('9231', item['sql'])
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('   #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 130, gm)

    def run_synaggro(self, mode, zone=231, insert_nil=False):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/synaggro-mob-231/synaggro.lua'
        mock_lua = (
            "local out={} xi={objType={MOB=0}} "
            "local function mk() local m={} "
            "for _,n in ipairs({'setSpawn','setDropID','spawn'}) do m[n]=function() out[#out+1]=n end end "
            "m.setAggressive=function(_,v) out[#out+1]='aggro '..tostring(v) end "
            "m.addEnmity=function(_,p,a,b) out[#out+1]='enmity '..a..' '..b end "
            "m.getID=function() return 900002 end return m end "
            "function DespawnMob(id) out[#out+1]='despawn '..id end "
            "local zone={insertDynamicEntity=function(_,t) "
            "out[#out+1]='insert '..t.groupId..' '..t.groupZoneId..' '..t.name return "
            + ("nil" if insert_nil else "mk()") + " end} "
            "local player={getZoneID=function() return " + str(zone) + " end,getZone=function() return zone end,"
            "getRotPos=function() return 0 end,getXPos=function() return 1 end,getYPos=function() return 2 end,"
            "getZPos=function() return 3 end,printToPlayer=function(_,m) out[#out+1]=m end} "
            f"local c=dofile('{script}') "
            "for _,m in ipairs({" + ','.join(json.dumps(m) for m in mode) + "}) do c.onTrigger(player,m) end "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_synaggro_command_holds_releases_and_despawns(self):
        out = self.run_synaggro(['hold', 'release', 'off'])
        self.assertIn('insert 9231 231 Goblin_Digger', out)
        self.assertIn('aggro false', out)
        self.assertIn('aggro true', out)
        self.assertIn('enmity 1 1', out)
        self.assertIn('despawn 900002', out)
        self.assertEqual(out[-1], 'Despawned 1 mobs.')
        self.assertIn('Go to Southern or Northern San d\'Oria (230, 231) first.', self.run_synaggro(['hold'], zone=234)[0])
        self.assertTrue(any('returned nil' in line for line in self.run_synaggro(['hold'], insert_nil=True)))
        self.assertEqual('|'.join(self.run_synaggro(['bogus'])), '!synaggro [hold|release|off]')

    def test_synnpcfight_command_is_registered_lock_only_and_within_gm_line_limit(self):
        item = provider.fixture(provider.load_registry(), 'npc-battle-lines-synnpcfight')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertTrue(item['lock_server_only'])
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synnpcfight.lua')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        self.assertNotIn('sql', item)
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('   #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 120, gm)

    def test_syncampaign_command_is_registered_lock_only_and_within_gm_line_limit(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'campaign-chat-lines-syncampaign')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertTrue(item['lock_server_only'])
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/syncampaign.lua')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        self.assertTrue((ROOT / 'scripts/synthetic-provider' / item['overlay']['file']).is_file())
        census = census_gaps_store.load(root=ROOT)
        known = {f"{g['family']}: {g['scenario']}" for g in census['gaps']}
        for scenario in item['census_gaps']:
            self.assertIn(scenario, known)
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('    #')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 120, gm)

    def run_syncampaign(self, steps, zone=82):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/campaign-chat-lines-syncampaign/syncampaign.lua'
        mock_lua = (
            "local out={} "
            "local player={getZoneID=function() return " + str(zone) + " end,"
            "printToPlayer=function(_,m) out[#out+1]=m end,"
            "messageSpecial=function(_,id,a,b,c) out[#out+1]=table.concat({id,tostring(a),tostring(b),tostring(c)},' ') end} "
            f"local c=dofile('{script}') "
            "for _,a in ipairs({" + ','.join('{' + ','.join(json.dumps(x) for x in step) + '}' for step in steps)
            + "}) do c.onTrigger(player,a[1]) end "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_syncampaign_sends_the_zone_82_campaign_lines(self):
        self.assertEqual(self.run_syncampaign([['all']]), [
            '7302 nil nil nil', '7304 nil nil nil', '7305 nil nil nil',
            '7293 0 12 0', '7294 1 7 1', '7303 nil nil nil'])
        self.assertEqual(self.run_syncampaign([['4']]), ['7293 0 12 0'])
        self.assertEqual(self.run_syncampaign([['9']]), ['!syncampaign [1-6 or all]'])
        self.assertEqual(self.run_syncampaign([['all']], zone=100), ['Go to Jugner Forest [S] (zone 82) first.'])

    def run_synnpcfight(self, steps, insert_nil=False):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/npc-battle-lines-synnpcfight/synnpcfight.lua'
        mock_lua = (
            "local out={} local n=0 xi={objType={MOB=0},allegiance={MOB=0,PLAYER=1},roamFlag={SCRIPTED=256},"
            "mobMod={NO_DROPS=1,NO_DESPAWN=2,NO_MOVE=3,DETECTION=4}} "
            "local function mk(t) n=n+1 local m={id=900000+n,name=t.name} "
            "for _,k in ipairs({'setSpawn','spawn','setRoamFlags','setMagicCastingEnabled','setAggressive'}) do "
            "m[k]=function() end end "
            "m.setMobMod=function(s,k,v) out[#out+1]='mod '..s.name..' '..k..' '..v end "
            "m.setAllegiance=function(s,a) out[#out+1]='side '..s.name..' '..a end "
            "m.setUnkillable=function(s,v) out[#out+1]='unkillable '..s.name..' '..tostring(v) end "
            "m.addEnmity=function(s,o) out[#out+1]='enmity '..s.name..' '..o.name end "
            "m.updateEnmity=function(s,o) out[#out+1]='engage '..s.name..' '..o.name end "
            "m.useMobAbility=function(s,id,o) out[#out+1]='ability '..s.name..' '..id..' '..o.name end "
            "m.getID=function(s) return s.id end return m end "
            "function DespawnMob(id) out[#out+1]='despawn '..id end "
            "local zone={insertDynamicEntity=function(_,t) "
            "out[#out+1]='insert '..t.name..' '..t.groupId..' '..t.groupZoneId..' '..t.allegiance..' '..tostring(t.look)"
            "..' '..tostring(t.skillList)..' '..t.x return "
            + ("nil" if insert_nil else "mk(t)") + " end} "
            "local player={getZone=function() return zone end,getXPos=function() return 100 end,"
            "getYPos=function() return -50 end,getZPos=function() return 116 end,"
            "printToPlayer=function(_,m) out[#out+1]=m end} "
            f"local c=dofile('{script}') "
            "for _,a in ipairs({" + ','.join('{' + ','.join(json.dumps(x) if isinstance(x, str) else str(x) for x in step) + '}'
                                             for step in steps) + "}) do c.onTrigger(player,a[1],a[2],a[3]) end "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_synnpcfight_holds_two_masterless_sides_fights_and_despawns(self):
        out = self.run_synnpcfight([['hold'], ['fight'], ['skill'], ['skill', 309, 'ally'], ['off']])
        self.assertIn('insert Synth_Soldier 1 210 1 0x01000C030010262000303A403A5008611B700000 nil 108', out)
        self.assertIn('insert Synth_Funguar 1 210 0 376 116 109.5', out)
        self.assertIn('side Synth_Soldier 1', out)
        self.assertIn('side Synth_Funguar 0', out)
        self.assertIn('mod Synth_Funguar 3 1', out)
        self.assertIn('unkillable Synth_Soldier true', out)
        for line in ('enmity Synth_Soldier Synth_Funguar', 'enmity Synth_Funguar Synth_Soldier',
                     'engage Synth_Soldier Synth_Funguar', 'engage Synth_Funguar Synth_Soldier',
                     'ability Synth_Funguar 308 Synth_Soldier', 'ability Synth_Soldier 309 Synth_Funguar',
                     'despawn 900001', 'despawn 900002'):
            self.assertIn(line, out)
        self.assertEqual(out[-1], 'Despawned 2 mobs.')
        nil = self.run_synnpcfight([['hold'], ['fight']], insert_nil=True)
        self.assertTrue(any('returned nil for Synth_Soldier' in line for line in nil))
        self.assertEqual(nil[-1], 'No pair is held: run !synnpcfight hold first.')
        twice = self.run_synnpcfight([['hold'], ['hold']])
        self.assertEqual(twice[-1], 'A pair is already held: run !synnpcfight off first.')
        self.assertEqual('|'.join(self.run_synnpcfight([['bogus']])), '!synnpcfight [hold|fight|skill|off] [skill id] [ally|foe]')


class LockBundleStagingRoutes(unittest.TestCase):
    """Staging routes for the four gaps the mixed run sheet called not producible (survey-f8a8-w83)."""

    FX = 'scripts/synthetic-provider/fixtures/'

    def text(self, path):
        return (ROOT / self.FX / path).read_text()

    def test_petra_count_fixtures_set_only_the_0x0e6_petra_field(self):
        registry = provider.load_registry()
        for count in (3, 0):
            item = provider.fixture(registry, f'ballista-0x0e6-mode2-petra{count}')
            fields = {f['name']: f for f in item['packet']['fields']}
            self.assertEqual(fields['PetraCount']['offset'], 8)
            self.assertEqual(fields['PetraCount']['value'], count)
            self.assertEqual(len(item['packet']['fields']), 2)
            self.assertEqual(item['lock_bundle'], 'kuluu-next-ak76')
            self.assertEqual(len(provider.encode_packet(item['packet'])), 40)
        gaps = {g['scenario']: g for g in registry['gaps']}
        for scenario in ('Ballista: Scout location with and without a Petra', 'Ballista: Sprint location with and without a Petra'):
            self.assertIn('ballista-0x0e6-mode2-petra3', gaps[scenario]['also_fixtures'])
            self.assertIn('ballista-0x0e6-mode2-petra0', gaps[scenario]['also_fixtures'])

    def test_settlement_routes_are_off_by_default_and_tagged(self):
        smithy = self.text('smithy-moogle-talk-1057/Smithy_Moogle.lua')
        cowboy = self.text('mog-cowboy-talk-71-78/Moogle.lua')
        for text, var in ((smithy, 'synSettle'), (cowboy, 'synAward')):
            self.assertIn(f"player:getLocalVar('{var}')", text)
            self.assertIn('[synthetic provider] ', text)
            self.assertIn('npcUtil.giveItem', text)
        for needle in ('local IRIS = 9949', 'player:tradeComplete()', 'player:delItem(IRIS, 1)', "'synYes'"):
            self.assertIn(needle, smithy)
        for needle in ('local CARD = 2677', 'player:delItem(CARD, cost)', 'option < 100', 'player:startEvent(72,'):
            self.assertIn(needle, cowboy)

    def test_geas_fete_payout_uses_the_currency_path_in_every_zone(self):
        for name in ('Zi_qm.lua', 'Ru_qm_tribulens.lua', 'Reis_qm.lua'):
            text = self.text('geas-fete-qm-affi-register-9200-9708/' + name)
            for needle in ("player:addCurrency('escha_silt', silt)", "player:addCurrency('escha_beads', beads)",
                           "player:getCurrency('escha_silt')", 'elseif reward == 2 then'):
                self.assertIn(needle, text, name)

    def test_geas_fete_outcome_selectors_are_in_every_zone(self):
        for name in ('Zi_qm.lua', 'Ru_qm_tribulens.lua', 'Reis_qm.lua'):
            text = self.text('geas-fete-qm-affi-register-9200-9708/' + name)
            for needle in ("lv(player, 'gfOutcome')", "lv(player, 'gfAfter')", "mob:addListener('DEATH', 'GF_OUTCOME_WIN_' .. player:getID()",
                           'p:messageSpecial(7705 + OFF)', 'p:messageSpecial(7706 + OFF)', 'DespawnMob(mobId)',
                           "mob:removeListener('GF_OUTCOME_WIN_' .. p:getID())"):
                self.assertIn(needle, text, name)
        item = provider.fixture(provider.load_registry(), 'geas-fete-qm-affi-register-9200-9708')
        self.assertIn('gfOutcome', item['selectors'])
        self.assertIn('gfAfter', item['selectors'])
        self.assertIn('gfOutcome', ' '.join(item['trial_commands']))

    def test_geas_fete_outcome_runs_in_a_mock_player(self):
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/geas-fete-qm-affi-register-9200-9708/Zi_qm.lua'
        mock = (
            "local V={gfOutcome=OUT,gfAfter=1,gfPending=2895} local C={} local out={} local timers={} "
            "local mob={isSpawned=function() return true end,spawn=function() end,"
            "setHP=function() end,addListener=function(_,e,n,f) out[#out+1]='listen '..e end} "
            "function GetMobByID() return mob end function DespawnMob() out[#out+1]='despawn' end "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,getID=function() return 7 end,"
            "messageSpecial=function(_,...) out[#out+1]='msg '..table.concat({...},',') end,hasKeyItem=function() return false end,"
            "addCurrency=function(_,k,n) C[k]=(C[k] or 0)+n end,getCurrency=function(_,k) return C[k] or 0 end,"
            "timer=function(_,ms,f) timers[#timers+1]=f out[#out+1]='timer '..ms end} "
            "local npc={showText=function() end,getID=function() return 17957437 end} "
            f"local e=dofile('{script}') e.onEventFinish(player,9200,0,npc) "
            "for _,f in ipairs(timers) do f(player) end print(table.concat(out,'|'))")
        loss = subprocess.run([*lua, '-e', mock.replace('OUT', '2')], capture_output=True, text=True)
        self.assertEqual(loss.returncode, 0, loss.stderr)
        self.assertTrue(loss.stdout.strip().endswith('timer 1000|msg 7705|msg 7706|despawn'), loss.stdout)
        win = subprocess.run([*lua, '-e', mock.replace('OUT', '1')], capture_output=True, text=True)
        self.assertEqual(win.returncode, 0, win.stderr)
        self.assertTrue(win.stdout.strip().endswith('timer 1000|msg 7713,100,100|msg 7715,5,5'), win.stdout)

    def test_geas_fete_clear_runs_in_a_mock_player(self):
        lua = require_lua(self)
        for name, first in (('Zi_qm.lua', 17957437), ('Ru_qm_tribulens.lua', 17961699), ('Reis_qm.lua', 17969965)):
            script = ROOT / 'scripts/synthetic-provider/fixtures/geas-fete-qm-affi-register-9200-9708' / name
            mock = (
                "xi={status={DISAPPEAR=18}} local out={} local timers={} local near={[FIRST-5]=30,[FIRST-9]=80,[FIRST-20]=10} "
                "local function mobFor(id) return {isSpawned=function() return near[id]~=nil end,"
                "checkDistance=function() return near[id] end,setRespawnTime=function(_,t) out[#out+1]='norespawn'..(FIRST-id) end,"
                "setStatus=function(_,s) out[#out+1]='hide'..(FIRST-id) end,"
                "} end function DespawnMob(id) out[#out+1]='despawn'..(FIRST-id) near[id]=nil end "
                "function GetMobByID(id) return mobFor(id) end "
                "local V={gfClear=1,gfMob=FIRST-20} "
                "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
                "startEvent=function() out[#out+1]='event' end,timer=function(_,ms,f) timers[#timers+1]=f end} "
                "local npc={getID=function() return FIRST end} "
                f"local e=dofile('{script}') e.onTrigger(player,npc) "
                "print(table.concat(out,'|')..'|timers '..#timers)").replace('FIRST', str(first))
            result = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout.strip(), 'norespawn5|hide5|despawn5|event|timers 1', name)
            text = self.text('geas-fete-qm-affi-register-9200-9708/' + name)
            self.assertIn("lv(player, 'gfClear') == 1", text, name)
        item = provider.fixture(provider.load_registry(), 'geas-fete-qm-affi-register-9200-9708')
        self.assertIn('gfClear', item['selectors'])

    def test_geas_fete_arrival_is_staged_away_from_the_dragons_with_a_clear_command(self):
        item = provider.fixture(provider.load_registry(), 'geas-fete-qm-affi-register-9200-9708')
        mounts = {o['mount']: o['file'] for o in item['overlays']}
        self.assertEqual(mounts['/server/scripts/commands/gfclear.lua'], 'fixtures/geas-fete-qm-affi-register-9200-9708/gfclear.lua')
        x, _, z, _ = item['staging']['pos']
        self.assertGreater(((x + 238.0) ** 2 + (z - 612.0) ** 2) ** 0.5, 200)
        self.assertTrue(any('!gfclear go' in c for c in item['trial_commands']))
        lua = require_lua(self)
        script = ROOT / 'scripts/synthetic-provider/fixtures/geas-fete-qm-affi-register-9200-9708/gfclear.lua'
        mock = (
            "xi={status={DISAPPEAR=18}} local out={} local timers={} local live={[17956864]=true,[17957298]=true,[17957436]=true} "
            "function GetMobByID(id) return {isSpawned=function() return live[id]==true end,"
            "setRespawnTime=function() end,setStatus=function() end} end "
            "function DespawnMob(id) live[id]=nil out[#out+1]=id end "
            "local V={} local player={getZoneID=function() return 288 end,getLocalVar=function(_,k) return V[k] or 0 end,"
            "setLocalVar=function(_,k,v) V[k]=v end,printToPlayer=function(_,m) out[#out+1]=m end,"
            "setPos=function(_,x,y,z) out[#out+1]='pos'..x..','..z end,timer=function(_,ms,f) timers[#timers+1]=f end} "
            f"local c=dofile('{script}') c.onTrigger(player,'go') "
            "print(table.concat(out,'|')..'|clear '..V.gfClear..'|timers '..#timers)")
        result = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), '17956864|17957436|gfclear: 2 mobs cleared, holding 150 s.|pos-238,609.5|clear 1|timers 1')

    def test_domain_invasion_sequence_command_is_registered_and_plays_the_recorded_lines(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'domain-invasion-sequence-289')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/syndomain.lua')
        self.assertEqual(item['lock_bundle'], 'kuluu-next-jo28')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('    #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 130, gm)
        ids = {f['id'] for f in registry['fixtures']}
        text = (ROOT / 'scripts/synthetic-provider/fixtures/domain-invasion-sequence-289/syndomain.lua').read_text()
        for packet in ('di-fence-blue-naga', 'objective-phase-help-rows', 'di-fence-clear', 'objective-help-close',
                       'objective-clear-empty'):
            self.assertIn(packet, ids)
            self.assertIn(f"'{packet}'", text)
        for line in ('7041', '7042', '7607', '7772', '7786', '7767', '7789'):
            self.assertIn(f'messageSpecial({line}', text)
        gaps = {g['scenario']: g for g in registry['gaps']}
        for scenario in ('Domain Invasion elvorseal admission, Unity notices, battle phases and Domain Points',
                         'Odyssey, Sortie and Domain Invasion gauges'):
            gap = gaps[scenario]
            self.assertIn('domain-invasion-sequence-289', gap.get('fixtures', []) + gap.get('also_fixtures', []))
        self.assertIn('domain-invasion-sequence-289', item['census_gaps'][0] and [item['id']])

    def test_domain_invasion_fight_is_kill_driven_and_checks_spawns(self):
        registry = provider.load_registry()
        ids = {f['id'] for f in registry['fixtures']}
        for packet in ('di-phase-2-gauge-35', 'di-phase-3-gauge-100'):
            self.assertIn(packet, ids)
        item = provider.fixture(registry, 'domain-invasion-sequence-289')
        self.assertIn('9289', item['sql'])
        self.assertIn('9290', item['sql'])
        script = ROOT / 'scripts/synthetic-provider/fixtures/domain-invasion-sequence-289/syndomain.lua'
        text = script.read_text()
        for needle in ("'di-phase-2-gauge-35'", "'di-phase-3-gauge-100'", 'if not mob then', 'onMobDeath'):
            self.assertIn(needle, text)
        for line in text.splitlines():
            if 'printToPlayer(' in line and "'" in line:
                self.assertLess(len(line.split("'")[1].encode()), 130, line)
        lua = shutil.which('lua') or shutil.which('lua5.4') or shutil.which('luajit')
        if lua is None:
            self.skipTest('no lua interpreter')
        mock = (
            "xi={objType={MOB=1}} local out={} local timers={} local deaths={} local n=0 "
            "DespawnMob=function() end "
            "local zone={insertDynamicEntity=function(_,t) n=n+1 deaths[#deaths+1]=t.onMobDeath out[#out+1]='mob '..t.name "
            "return {setSpawn=function() end,setDropID=function() end,setAggressive=function() end,spawn=function() end,"
            "addEnmity=function() end,getID=function() return n end} end} "
            "local vars={syFight=1} local player={getZoneID=function() return 289 end,getZone=function() return zone end,"
            "getLocalVar=function(_,k) return vars[k] or 0 end,setLocalVar=function() end,"
            "injectPacket=function(_,f) out[#out+1]='inject '..f end,messageSpecial=function(_,id) out[#out+1]='msg '..id end,"
            "addStatusEffect=function() end,delStatusEffect=function() end,setPos=function() end,"
            "addCurrency=function(_,k,a) out[#out+1]='currency '..k..' '..a end,getCurrency=function() return 10 end,"
            "printToPlayer=function(_,s) out[#out+1]='print '..s end,"
            "timer=function(_,ms,f) timers[#timers+1]=f end} "
            f"local c=dofile('{script}') c.onTrigger(player,'run') "
            "while #timers>0 do local f=table.remove(timers,1) f(player) if #deaths==3 and not _w1 then _w1=true "
            "for i=1,3 do deaths[i](nil,player) end end if #deaths==4 and not _w2 then _w2=true deaths[4](nil,player) end end "
            "print(table.concat(out,'|'))")
        done = subprocess.run([lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        order = [x for x in done.stdout.strip().split('|')]
        wanted = ['inject synthetic/objective-phase-help-rows.bin', 'mob Goblin_Digger', 'inject synthetic/di-phase-2-gauge-35.bin',
                  'mob Naga_Raja', 'inject synthetic/di-phase-3-gauge-100.bin', 'msg 7767', 'currency domain_points 10', 'msg 7789']
        positions = [order.index(w) for w in wanted]
        self.assertEqual(positions, sorted(positions), done.stdout)
        self.assertNotIn('msg 7786', order)

    def test_four_gaps_name_their_bundle(self):
        census = census_gaps_store.load(root=ROOT)
        # Open gaps still name their lock bundle, in `bundle` or the older `needs`.
        wanted = {
            'Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards': 'kuluu-next-9mxi',
            'Smithy Moogle: ordinary Talk, eligibility, valid and invalid trade and Moogle Iris settlement': 'kuluu-next-9mxi',
        }
        # Scored gaps have no open bundle; scoring rewrites drop `needs`.
        scored = {
            'Mog Cowboy: exchange bovine brands for rewards',
            'Ballista: Scout location with and without a Petra',
        }
        for gap in census['gaps']:
            if gap['scenario'] in wanted:
                self.assertEqual(gap.get('bundle') or gap.get('needs'), wanted.pop(gap['scenario']))
                self.assertIn('route_w83', gap['triage'])
            elif gap['scenario'] in scored:
                self.assertIsNone(gap.get('needs'))
                self.assertTrue(gap['state'].startswith('scored'))
                self.assertIn('route_w83', gap['triage'])
                scored.discard(gap['scenario'])
        self.assertFalse(wanted)
        self.assertFalse(scored)


class TransportAndEinherjarFixtures(unittest.TestCase):
    """Transport clock and Einherjar gm-command fixtures (survey-485f-h8)."""

    IDS = ('einherjar-runtime-enable', 'airship-berth-clock-jeuno', 'transport-timekeeper-clock')
    LSB = LSB_SOURCE

    def lsb(self, path):
        done = subprocess.run(['git', '-C', str(self.LSB), 'show', f'HEAD:{path}'], capture_output=True, text=True)
        if done.returncode:
            self.skipTest('LSB checkout not present (build/lsb-server or XI_LSB_SOURCE)')
        return done.stdout

    def test_fixtures_are_labelled_gm_commands_in_a_bundle(self):
        registry = provider.load_registry()
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        for item in (provider.fixture(registry, i) for i in self.IDS):
            self.assertEqual(item['kind'], 'gm-command')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertTrue(item['lock_bundle'].startswith('kuluu-next-'))
            self.assertTrue(item['commands'] and item['probe_variant'] and item['layout_source'])
            for scenario in item['census_gaps']:
                self.assertIn(scenario, census)

    def test_gap_routes_point_at_fixtures(self):
        registry = provider.load_registry()
        gaps = {g['scenario']: g for g in registry['gaps']}
        for fixture_id in self.IDS:
            item = provider.fixture(registry, fixture_id)
            for scenario in item['census_gaps']:
                self.assertEqual(gaps[scenario]['fixture'], fixture_id)

    def test_trove_gaps_route_to_the_content_overlays(self):
        registry = provider.load_registry()
        trove = [g for g in registry['gaps'] if g['scenario'].startswith('A.M.A.N. Trove')]
        self.assertEqual(len(trove), 2)
        for gap in trove:
            self.assertEqual(gap['fixture_kind'], 'content-overlay')
            self.assertEqual(gap['fixture'], 'aman-trove-horlais-139')
            self.assertNotIn('reason', gap)
            for fixture_id in gap['also_fixtures']:
                provider.fixture(registry, fixture_id)

    def test_attendant_events_and_ids_match_the_lsb_scripts(self):
        registry = provider.load_registry()
        text = ' '.join(provider.fixture(registry, 'transport-timekeeper-clock')['commands'])
        npcs = {'Port_Bastok/npcs/Bodaway': 45, 'Port_Bastok/npcs/Bruno': 364, 'Kazham/npcs/Majjih_Bakrhamab': 261,
                'Kazham/npcs/Shey_Wayatih': 303, 'Port_Windurst/npcs/Kameel': 193, 'Port_Windurst/npcs/Martin': 628,
                'Port_San_dOria/npcs/Louis': 763, 'Port_San_dOria/npcs/Nazar': 703}
        for path, event in npcs.items():
            script = self.lsb(f'scripts/zones/{path}.lua')
            self.assertIn(f'player:startEvent({event},', script)
            self.assertIn(f'{path.rsplit("/", 1)[1].replace("_", " ")} {event} ', text)
        dock = self.lsb('scripts/globals/transport.lua')
        for name, event in (('Baya_Hiramayuh', 232), ('Kuhn_Tsahnpri', 236), ('Yohj_Dukonlhy', 231), ('Dieh_Yamilsiah', 231), ('Humilitie', 231)):
            self.assertRegex(dock, r"\['%s'\s*\]\s*=\s*\{ %d," % (name, event))

    def test_einherjar_prerequisites_match_the_lsb_scripts(self):
        gate = self.lsb('scripts/zones/Hazhalm_Testing_Grounds/npcs/_260.lua')
        self.assertIn('player:startEvent(2,', gate)
        self.assertIn('player:startEvent(3,', gate)
        settings = self.lsb('scripts/globals/einherjar/settings.lua')
        self.assertIn('xi.settings.main.EINHERJAR_ENABLED or false', settings)
        self.assertNotIn('EINHERJAR_ENABLED', self.lsb('settings/default/main.lua'))
        item = provider.fixture(provider.load_registry(), 'einherjar-runtime-enable')
        self.assertIn('xi.einherjar.settings.EINHERJAR_ENABLED = true', item['commands'][0])
        self.assertEqual(item['staging']['zone'], 78)


class EinherjarEntryGateOverlay(unittest.TestCase):
    """Entry Gate event 3 reply overlay (kuluu-next-f6s0.27.69.5)."""

    SCRIPT = ROOT / 'scripts/synthetic-provider/fixtures/einherjar-entry-hazhalm/_260.lua'

    def test_registry_entry_mounts_the_overlay_over_the_gate_script(self):
        item = provider.fixture(provider.load_registry(), 'einherjar-entry-hazhalm')
        self.assertEqual(item['actor']['id'], 17097343)
        self.assertEqual(item['overlay']['mount'], '/server/scripts/zones/Hazhalm_Testing_Grounds/npcs/_260.lua')
        self.assertTrue((provider.PROVIDER / item['overlay']['file']).is_file())
        self.assertTrue(any('synEin3' in step for step in item['recipe']))
        for line in item['recipe']:
            if line.startswith('!'):
                self.assertLess(len(line.encode()), 120)

    def test_overlay_keeps_the_stock_script_apart_from_its_two_branches(self):
        stock = LSB_SOURCE / 'scripts/zones/Hazhalm_Testing_Grounds/npcs/_260.lua'
        if not stock.is_file():
            self.skipTest('pinned LSB checkout not present')
        keep = lambda text: [l for l in text.splitlines() if not l.startswith('--')]
        added = [l for l in keep(self.SCRIPT.read_text()) if l not in keep(stock.read_text())]
        self.assertTrue(any('updateEvent(p0' in l for l in added))
        self.assertTrue(any('instanceEntry(npc, result)' in l for l in added))
        self.assertLess(len(added), 45)

    def reply(self, var, csid):
        lua = require_lua(self)
        mock = (
            f"local V={{synEin3={var}}} local out={{}} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,"
            "updateEvent=function(_,...) out[#out+1]=table.concat({...},',') end} "
            "xi={zone={HAZHALM_TESTING_GROUNDS=78},einherjar={settings={}}} zones={[78]={}} bit={} "
            f"local e=dofile('{self.SCRIPT}') e.onEventUpdate(player,{csid},1,nil) "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_event_3_reply_follows_the_switch(self):
        self.assertEqual(self.reply(1, 3), '39,0,0,0,0,0,0,1')
        self.assertEqual(self.reply(2, 3), '0,0,0,0,0,0,0,2')
        self.assertEqual(self.reply(3, 3), '0,0,0,0,0,0,0,3')
        self.assertEqual(self.reply(0, 3), '')

    def test_event_2_registration_answers_chambers_past_the_stock_range(self):
        lua = require_lua(self)
        mock = (
            "local V={synMask=4096,synReg=4} local out={} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,"
            "updateEvent=function(_,...) out[#out+1]=table.concat({...},',') end,"
            "instanceEntry=function(_,_,r) out[#out+1]='entry '..r end} "
            "xi={zone={HAZHALM_TESTING_GROUNDS=78},item={SMOLDERING_LAMP=5413,GLOWING_LAMP=5414},"
            "einherjar={settings={EINHERJAR_KO_EXPEL_TIME=3,EINHERJAR_REENTRY_TIME=20}}} zones={[78]={}} "
            f"local e=dofile('{self.SCRIPT}') e.onEventUpdate(player,2,11,nil) print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.strip(), '0,10,3,20,0,4096,5413,5414|entry 4')


class GrimslightOverlay(unittest.TestCase):
    """Grimslight event 900 and Escha chest events (kuluu-next-f6s0.27.18.3)."""

    SCRIPT = ROOT / 'scripts/synthetic-provider/fixtures/grimslight-talk-900/Grimslight.lua'

    def run_overlay(self, variables, steps):
        lua = require_lua(self)
        mock = (
            f"local V={variables} local out={{}} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]=table.concat({...},',') end,"
            "updateEvent=function(_,...) out[#out+1]=table.concat({...},',') end,"
            "messageSpecial=function(_,...) out[#out+1]='msg '..table.concat({...},',') end} "
            f"local e=dofile('{self.SCRIPT}') {steps} print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_talk_defaults_to_event_900_with_zero_parameters(self):
        self.assertEqual(self.run_overlay('{}', 'e.onTrigger(player,nil)'), ['900,0,0,0,0,0,0,0,0'])

    def test_a_taken_chest_item_clears_only_its_half(self):
        high = 4112 + 4116 * 65536
        got = self.run_overlay(f'{{synP1={high}}}', 'e.onEventUpdate(player,9251,1+65536,nil)')
        self.assertEqual(got, ['0,4112,0,0,0,0,0,0'])

    def test_a_failed_dial_twist_costs_a_try_and_unlock_opens(self):
        failed = self.run_overlay('{synP5=1,synP6=3,synP7=40}', 'e.onEventUpdate(player,9252,2+65536,nil)')
        self.assertEqual(failed, ['msg 7627,50,1', '0,0,0,0,0,1,2,50'])
        opened = self.run_overlay('{synP5=1,synP6=3,synP7=40,synUnlock=1}',
                                  'e.onEventUpdate(player,9252,2+65536,nil)')
        self.assertEqual(opened, ['msg 7627,50,0', '0,0,0,0,0,0,3,40'])


class LimbusCofferAndTroveFixtures(unittest.TestCase):
    """Tally coffer route (kuluu-next-f6s0.27.41.1) and A.M.A.N. Trove content overlay (kuluu-next-f6s0.27.22.2)."""

    FIXTURES = ROOT / 'scripts/synthetic-provider/fixtures'

    def coffer(self, rel, vars_, steps, npc_id):
        lua = require_lua(self)
        script = self.FIXTURES / rel
        mock = (
            f"local V={vars_} local out={{}} xi={{msg={{channel={{SYSTEM_3=1}}}}}} "
            "npcUtil={giveItem=function(_,i) out[#out+1]='give '..i[1][1]..'x'..i[1][2] end} "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]='start '..table.concat({...},',') end,"
            "printToPlayer=function(_,m) out[#out+1]=m end,"
            "messageSpecial=function(_,...) out[#out+1]='msg '..table.concat({...},',') end} "
            f"local npc={{getID=function() return {npc_id} end}} local e=dofile('{script}') {steps} "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_coffer_default_still_cycles_the_original_event(self):
        rel = 'limbus-coffer-temenos-1029/Temenos_Coffer_#3.lua'
        self.assertEqual(self.coffer(rel, '{}', 'e.onTrigger(player,npc) e.onEventFinish(player,1029,0,npc)', 16929364),
                         ['start 1029,0,0,0,0,0,0,0,0'])

    def test_coffer_tally_states_open_pay_and_refuse(self):
        rel = 'limbus-coffer-temenos-1029/Temenos_Coffer_#3.lua'
        talk = 'e.onTrigger(player,npc) e.onEventFinish(player,1029,0,npc) e.onTrigger(player,npc)'
        base = self.coffer(rel, '{synTally=1}', talk, 16929364)
        self.assertEqual(base[:2], ['start 1029,0,0,0,0,0,0,0,0', 'give 9999x1'])
        self.assertIn('already opened', base[2])
        better = self.coffer(rel, '{synTally=2}', 'e.onTrigger(player,npc) e.onEventFinish(player,1029,0,npc)', 16929364)
        self.assertEqual(better[1:], ['give 9999x5', 'msg 7296,28,0'])
        none = self.coffer(rel, '{synTally=3}', 'e.onTrigger(player,npc) e.onEventFinish(player,1029,0,npc)', 16929364)
        self.assertEqual(none, ['msg 7325'])
        again = self.coffer(rel, '{synTally=1}', talk + ' player:setLocalVar("synReset",1) e.onTrigger(player,npc)', 16929364)
        self.assertEqual(again.count('start 1029,0,0,0,0,0,0,0,0'), 2)

    def test_apollyon_coffer_uses_murky_matter_and_its_own_text(self):
        rel = 'limbus-coffer-apollyon-124-127/Apollyon_Coffer_#1.lua'
        got = self.coffer(rel, '{synTally=2,synQty=3}', 'e.onTrigger(player,npc) e.onEventFinish(player,124,0,npc)', 16933563)
        self.assertEqual(got, ['start 124,0,0,0,0,0,0,0,0', 'give 10000x3', 'msg 7304,28,0'])
        self.assertEqual(self.coffer(rel, '{synTally=3}', 'e.onTrigger(player,npc)', 16933563), ['msg 7333'])

    def test_coffer_registry_fixtures_carry_the_tally_route(self):
        registry = provider.load_registry()
        for fixture_id in ('limbus-coffer-temenos-1027', 'limbus-coffer-temenos-1028', 'limbus-coffer-temenos-1029',
                           'limbus-coffer-temenos-1030', 'limbus-coffer-apollyon-124-127'):
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['tally_route']['bead'], 'kuluu-next-f6s0.27.41.1')
            self.assertIn('Limbus matter coffer open path and reward feedback under different tally states', item['census_gaps'])

    def test_trove_fixtures_cover_all_six_arenas_with_matching_files(self):
        registry = provider.load_registry()
        ids = {'aman-trove-horlais-139': (24, 25, 139), 'aman-trove-waughroon-144': (89, 90, 144),
               'aman-trove-balga-146': (120, 121, 146)}
        indices = {24: 24, 25: 25, 89: 25, 90: 26, 120: 24, 121: 25}
        for fixture_id, (mars, venus, zone) in ids.items():
            item = provider.fixture(registry, fixture_id)
            self.assertEqual((item['kind'], item['zone']['id'], item['lock_bundle']), ('content-overlay', zone, 'kuluu-next-4y3c'))
            text = '\n'.join((provider.PROVIDER / o['file']).read_text() for o in item['overlays'])
            for bid in (mars, venus):
                self.assertIn(f'xi.amanTrove.newContent(xi.zone.', text)
                self.assertRegex(text, rf', {bid}, {indices[bid]}, xi\.item\.(MARS|VENUS)_ORB,')
            for o in item['overlays']:
                self.assertTrue((provider.PROVIDER / o['file']).is_file(), o['file'])
        module = (self.FIXTURES / 'aman-trove-horlais-139/aman_trove.lua').read_text()
        for bid in ('[24]', '[25]', '[89]', '[90]', '[120]', '[121]'):
            self.assertIn(bid, module)
        for cid in ('17347045', '17347100', '17367708', '17367763', '17375747', '17375802'):
            self.assertIn(cid, module)

    def test_trove_module_drives_chest_open_mimic_and_coffer(self):
        lua = require_lua(self)
        module = self.FIXTURES / 'aman-trove-horlais-139/aman_trove.lua'
        harness = f"""
local out = {{}}
local function log(...) local t = {{}} for i = 1, select('#', ...) do t[i] = tostring((select(i, ...))) end out[#out+1] = table.concat(t, ' ') end
package.preload['scripts/globals/battlefield'] = function() return true end
xi = {{ msg={{channel={{SYSTEM_3=1}}}}, entityUpdate={{ENTITY_UPDATE=2}}, updateType={{UPDATE_ALL_MOB=15}},
  animationString={{OPEN_CRATE_GLOW='open',STATUS_DISAPPEAR='kesu'}}, status={{NORMAL=0,UPDATE=1,DISAPPEAR=2}},
  allegiance={{PLAYER=1,MOB=0}}, behavior={{NO_ASSIST=1}}, mobMod={{NO_MOVE=1,NO_LINK=2}}, title={{MIMIC_MASHER=1031}},
  battlefield={{status={{WON=2}}, contents={{[24]={{delayToExit=4}}}}}} }}
bit = {{ bor=function(a,b) return a+b end }}
utils = {{ minutes=function(n) return n*60000 end }}
math.randomInt = function(a,b) return a end
Battlefield = {{ new=function(_, d) log('new', d.battlefieldId, d.index, d.timeLimit, d.requiredItems[1]) return d end }}
function DespawnMob(id) log('despawn', id) end
local coffer = {{ getTargID=function() return 77 end, setStatus=function(_,s) log('coffer status', s) end,
  setUntargetable=function() end, resetLocalVars=function() end, entityAnimationPacket=function(_,a) log('coffer', a) end,
  timer=function() end, _v={{}} }}
coffer.getLocalVar=function(_,k) return coffer._v[k] or 0 end coffer.setLocalVar=function(_,k,v) coffer._v[k]=v end
function GetNPCByID(id) log('coffer id', id) return coffer end
npcUtil = {{ showCrate=function(c) log('show') end, openCrate=function(c, cb) if c:getLocalVar('opened') == 0 then c:setLocalVar('opened',1) cb() c:entityAnimationPacket('open') end end }}
local function entity(id, name, vars)
  local e = {{ _v = vars or {{}} }}
  e.getID=function() return id end e.getName=function() return name end e.isSpawned=function() return true end
  e.getLocalVar=function(_,k) return e._v[k] or 0 end e.setLocalVar=function(_,k,v) e._v[k]=v end
  e.getBattlefield=function() return e.bf end
  for _, m in ipairs({{'setModelId','setMobFlags','setAnimationSub','setAggressive','setStatus','setAllegiance','setUnkillable','hideHP','setMobMod','updateClaim','updateEnmity','useMobAbility','lookAt','entityAnimationPacket','timer'}}) do
    e[m]=function(_, ...) log(name, m, ...) end end
  e.getBehavior=function() return 0 end e.setBehavior=function() end e.getPos=function() return {{x=0}} end
  e.lvl = 0 e.hpp = 100
  e.getMainLvl=function() return e.lvl end e.setMobLevel=function(_, l) e.lvl = l log(name, 'setMobLevel', l) end
  e.getHPP=function() return e.hpp end
  return e
end
local chestA, chestB = entity(17347035, 'Chest_OPlenty'), entity(17347036, 'Chest_OPlenty')
local bfv = {{}}
local players = {{}}
local bf = {{ getID=function() return 24 end, getArea=function() return 1 end,
  getMobs=function() return {{chestA, chestB}} end, getPlayers=function() return players end,
  getLocalVar=function(_,k) return bfv[k] or 0 end, setLocalVar=function(_,k,v) bfv[k]=v end,
  insertEntity=function() log('insert') end, setStatus=function(_,s) log('bf status', s) end }}
chestA.bf, chestB.bf, coffer.getBattlefield = bf, bf, function() return bf end
local pv = {{}}
local player = {{ getBattlefield=function() return bf end, getLocalVar=function(_,k) return pv[k] or 0 end,
  setLocalVar=function(_,k,v) pv[k]=v end, messageSpecial=function(_,...) log('msg', ...) end,
  printToPlayer=function(_,m) log(m) end, addTreasure=function(_,i) log('treasure', i) end,
  addGil=function(_,g) log('gil', g) end, getPos=function() return {{}} end,
  sendEntityUpdateToPlayer=function(_, m) log('update', m:getName()) end }}
players[1] = player
dofile('{module}')
local content = xi.amanTrove.newContent(139, 24, 24, 9275, 7547, 7548)
local ids = content.groups[1].mobIds
log('groups', #ids, ids[1][1], ids[1][10], ids[2][1], ids[2][10], ids[3][1], ids[3][10], tostring(content.groups[1].mobs))
local venus = xi.amanTrove.newContent(139, 25, 25, 9276, 7547, 7548).groups[1].mobIds
log('venus groups', venus[1][1], venus[2][1], venus[2][10], venus[3][10])
xi.amanTrove.onChestSpawn(chestA)
-- kuluu-next-f6s0.27.22.7: Venus coffers spawn at level 0 in mobs.yaml; the spawn hook raises them to 99.
local venusChest = entity(17347077, 'Coffer_OPlenty')
xi.amanTrove.onChestSpawn(venusChest)
log('venus level', venusChest.lvl)
-- kuluu-next-f6s0.27.22.8: Ka-thwack fires once at 75, 50 and 25 percent HP once the mimic is revealed.
local fighter = entity(17347044, 'Chest_OPlenty', {{opened = 1}})
for _, hpp in ipairs({{100, 80, 70, 70, 45, 45, 20, 20}}) do
  fighter.hpp = hpp
  xi.amanTrove.onMimicFight(fighter, player)
end
xi.amanTrove.onMimicDisengage(fighter)
fighter.hpp = 70
xi.amanTrove.onMimicFight(fighter, player)
xi.amanTrove.setupBattlefield(bf)
log('mimic', bfv.MimicId)
pv.synTier = 3
xi.amanTrove.onChestTrigger(player, chestB)
xi.amanTrove.onChestTrigger(player, chestA)
pv.synTier = 4 pv.synGil = 1
xi.amanTrove.onCofferTrigger(player, coffer)
print(table.concat(out, '|'))
"""
        done = subprocess.run([*lua, '-e', harness], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        got = done.stdout.strip().split('|')
        self.assertTrue(any(item.endswith('new 24 24 1800000 9275') for item in got), got)
        self.assertTrue(any('area 1: 2 chests, ids 17347035-17347036' in item for item in got), got)
        # kuluu-next-f6s0.27.22.4: ten chest ids per area, skipping each Terminal Coffer id.
        self.assertIn('groups 3 17347035 17347044 17347046 17347055 17347057 17347066 nil', got)
        self.assertIn('venus groups 17347068 17347079 17347088 17347099', got)
        # A Talk-able chest keeps allegiance MOB with status NORMAL; PLAYER made Enter open Commands.
        self.assertIn('venus level 99', got)
        self.assertEqual(len([i for i in got if i.startswith('Chest_OPlenty useMobAbility 4167')]), 5, got)  # four steps and the reveal
        self.assertIn('Chest_OPlenty setMobFlags 4227', got)
        self.assertIn('Chest_OPlenty setStatus 0', got)
        self.assertIn('Chest_OPlenty setAllegiance 0', got)
        self.assertNotIn('Chest_OPlenty setAllegiance 1', got)
        self.assertIn('Chest_OPlenty setMobMod 2 1', got)
        self.assertIn('mimic 17347035', got)
        self.assertIn('msg 7990', got)
        self.assertIn('msg 7989', got)
        self.assertIn('Chest_OPlenty setModelId 258', got)
        self.assertTrue(any(line.startswith('Chest_OPlenty useMobAbility 4167') for line in got))
        self.assertIn('gil 5000000', got)
        self.assertIn('msg 7993 5000000', got)
        self.assertLess(got.index('treasure 4120'), got.index('treasure 4116'), 'best tier first')
        self.assertIn('bf status 2', got)


class MobOverlayFixtures(unittest.TestCase):
    """Mob-script overlays of kuluu-next-f6s0.27.61.1 (survey-485f-h16)."""

    GAPS = {
        'campaign-physician-jugner-s-17113422': 'Campaign battle: physician NPCs heal and enhance nearby allied troops',
        'campaign-general-east-ronfaure-s-17109444': 'Campaign battle: Allied Forces generals use their unique abilities',
        'besieged-level12-mamool-ja-savant-17043472': 'Besieged: encounter Level 12 beastmen and their visible battle feedback',
        'limbus-nm-temenos-agoge-16929222': 'Limbus: encounter notorious monsters and receive battle feedback',
    }

    def items(self):
        registry = provider.load_registry()
        return registry, {f['id']: f for f in registry['fixtures'] if f['kind'] == 'mob-overlay'}

    def test_kind_is_declared_and_fixtures_are_labelled(self):
        registry, items = self.items()
        self.assertIn('mob-overlay', registry['kinds'])
        self.assertEqual(set(items), set(self.GAPS))
        for fixture_id, item in items.items():
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertEqual(item['lock_bundle'], 'kuluu-next-4y3c')
            self.assertEqual(item['census_gaps'], [self.GAPS[fixture_id]])
            self.assertTrue(item['limits'] and item['layout_source'] and item['recipe'])

    def test_gaps_route_to_the_fixtures_with_exact_census_strings(self):
        registry, items = self.items()
        census = census_gaps_store.load(root=ROOT)
        scenarios = {g['scenario'] for g in census['gaps']}
        by_scenario = {g['scenario']: g for g in registry['gaps']}
        for fixture_id, scenario in self.GAPS.items():
            self.assertIn(scenario, scenarios)
            self.assertEqual(by_scenario[scenario]['fixture_kind'], 'mob-overlay')
            self.assertEqual(by_scenario[scenario]['fixture'], fixture_id)
            self.assertNotIn('reason', by_scenario[scenario])

    def test_mounts_are_mob_scripts_of_the_fixture_zone_and_actor(self):
        _, items = self.items()
        for item in items.values():
            mount = item['overlay']['mount']
            zone = item['zone']['name']
            self.assertEqual(mount, f"/server/scripts/zones/{zone}/mobs/{item['actor']['script']}.lua")
            self.assertEqual(item['staging']['zone'], item['zone']['id'])
            # Mob ids carry the zone id in bits 12 and up: 0x1000000 | zone << 12 | index.
            self.assertEqual((item['actor']['id'] >> 12) & 0x3FF, item['zone']['id'], item['id'])
            self.assertTrue(any(f"!mobhere {item['actor']['id']}" in step for step in item['recipe']))

    def test_overlay_steps_match_the_registry_actions(self):
        _, items = self.items()
        for item in items.values():
            text = (provider.PROVIDER / item['overlay']['file']).read_text()
            self.assertIn('Not LSB-produced behaviour', text)
            self.assertIn(str(item['actor']['id']), text)
            steps = re.findall(r"\{ '(spell|skill)', (\d+) \}", text)
            self.assertEqual([f'{kind} {number}' for kind, number in steps],
                             [' '.join(a.split()[:2]) for a in item['actions']], item['id'])
            for hook in ('onMobSpawn', 'castSpell', 'useMobAbility', 'NO_AGGRO'):
                self.assertIn(hook, text)

    def test_stage_mounts_mob_overlays_read_only(self):
        registry = provider.load_registry()
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(provider, 'STAGE', Path(tmp)), \
                mock.patch.object(provider, 'read_env', return_value={'XI_SURVEY_HOST': '127.0.0.1'}), \
                mock.patch.object(provider, 'shim_image_lines', return_value=([], [])):
            provider.stage(registry)
            compose = (Path(tmp) / 'overlays.compose.yaml').read_text()
            for item in self.items()[1].values():
                self.assertIn(f"{item['overlay']['mount']}:ro", compose)
                self.assertTrue((Path(tmp) / 'overlays' / item['id'] / f"{item['actor']['script']}.lua").is_file())


class ShimFixtures(unittest.TestCase):
    """Region Info and lobby shims (kuluu-next-f6s0.27.65 and kuluu-next-f6s0.32.3.1, survey-485f-h2)."""

    @staticmethod
    def bits(value, widths):
        out, pos = [], 0
        for width in widths:
            out.append((value >> pos) & ((1 << width) - 1))
            pos += width
        return out

    def packet(self, fixture_id):
        registry = provider.load_registry()
        return provider.encode_packet(provider.fixture(registry, fixture_id)['packet'])

    def u32(self, packet, offset):
        return int.from_bytes(packet[offset:offset + 4], 'little')

    def test_besieged_packet_layout_and_bitfields(self):
        item = provider.fixture(provider.load_registry(), 'besieged-0x05e-region-info')
        packet = self.packet(item['id'])
        self.assertEqual((len(packet), packet[0] | (packet[1] & 1) << 8, packet[1] >> 1), (180, 0x05E, 45))
        self.assertEqual(packet[4:156], bytes(152), 'Conquest block stays zero')
        self.assertEqual(packet[156], 1)
        want = item['decoded']
        names = ['astral_candescence', 'al_zahbi_orders', 'mamook_level', 'halvung_level', 'arrapago_level',
                 'mamook_orders', 'halvung_orders', 'arrapago_orders']
        got = self.bits(self.u32(packet, 160), [2, 2, 4, 4, 4, 3, 3, 3])
        self.assertEqual(dict(zip(names, got)), want['overview'])
        keys = ['orders', 'forces', 'level', 'mirror_destroyed', 'mirrors', 'prisoners']
        for index, name in enumerate(('mamook', 'halvung', 'arrapago')):
            fields = self.bits(self.u32(packet, 164 + 4 * index), [3, 8, 4, 1, 4, 4])
            self.assertEqual(dict(zip(keys, fields)), want['strongholds'][name])
        self.assertEqual(self.u32(packet, 176), want['imperial_standing'])
        self.assertEqual(want['strongholds']['arrapago']['level'], 12)

    def test_colonization_packet_layout_and_bitfields(self):
        item = provider.fixture(provider.load_registry(), 'colonization-0x071-mode3')
        packet = self.packet(item['id'])
        self.assertEqual((len(packet), packet[0] | (packet[1] & 1) << 8), (204, 0x071))
        self.assertEqual((packet[4], int.from_bytes(packet[6:8], 'little')), (3, 0x34))
        want = item['decoded']
        ranks = self.bits(self.u32(packet, 16), [4] * 6)
        self.assertEqual(ranks, list(want['ranks'].values()))
        self.assertEqual(self.u32(packet, 20), 0, 'unused zone record stays zero')
        for index, zone in enumerate(want['zones']):
            rate, current, maximum = self.bits(self.u32(packet, 24 + 4 * index), [7, 3, 3])
            self.assertEqual({'rate': rate, 'current': current, 'max': maximum},
                             {k: zone[k] for k in ('rate', 'current', 'max')})
        self.assertEqual(int.from_bytes(packet[56:60], 'little', signed=True), want['bayld'])
        self.assertEqual(packet[60:], bytes(144))

    def test_shim_fixtures_are_consistent(self):
        registry = provider.load_registry()
        ids = {f['id'] for f in registry['fixtures']}
        # The retired not-yet-producible stubs must not reappear as gap or fixture kinds.
        self.assertFalse([f for f in registry['fixtures'] if f['id'].startswith(('besieged-0x05e', 'colonization-0x071'))
                          and f['kind'] == 'not-yet-producible'])
        for item in registry['fixtures']:
            if 'shim' not in item:
                continue
            self.assertIn(item['kind'], registry['kinds'])
            self.assertIn(item['shim'], provider.SHIM_CONFIGS)
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertTrue(item['probe_variant'] and item['layout_source'] and item['serve']['config'])
            self.assertEqual(item['serve']['config'], provider.SHIM_CONFIGS[item['shim']])
            if item['shim'] == 'region-info':
                self.assertIn(item['serve']['replaces'], ('0x05E', '0x071-mode3'))
                self.assertIn('packet', item)
            elif item['shim'] == 'fish-fight':
                self.assertEqual((item['serve']['replaces'], item['packet']['opcode']), ('0x115', '0x115'))
            elif item['shim'] == 'zone-map':
                self.assertNotIn('packet', item)
                self.assertEqual(item['rewrite']['opcode'], '0x00A')
            else:
                self.assertNotIn('packet', item)
        gaps = {g['scenario']: g for g in registry['gaps']}
        self.assertEqual(gaps['Expansion entitlement and update notices in the lobby']['fixture'], 'lobby-error-select')
        self.assertIn('colonization-0x071-mode3', ids)

    def test_sources_match_the_registry(self):
        module = (provider.PROVIDER / 'lsb/synthetic_region_info.cpp').read_text()
        for needle in ('0x05A', '0x05E', '0x071', 'region-info.cfg', 'REGISTER_CPP_MODULE'):
            self.assertIn(needle, module)
        patch = (provider.PROVIDER / 'lsb/data_session_lobby_error.patch').read_text()
        self.assertIn('synthetic/lobby-error.cfg', patch)
        module = (provider.PROVIDER / 'lsb/synthetic_fish_fight.cpp').read_text()
        for needle in ('0x115', 'synthetic/fish-fight.cfg', 'OnPushPacket', 'hookedFish', 'fish->special',
                       'REGISTER_CPP_MODULE'):
            self.assertIn(needle, module)
        module = (provider.PROVIDER / 'lsb/synthetic_zone_map.cpp').read_text()
        for needle in ('synthetic/zone-map.cfg', 'OnPushPacket', 'REGISTER_CPP_MODULE'):
            self.assertIn(needle, module)
        module = (provider.PROVIDER / 'lsb/synthetic_fish_result.cpp').read_text()
        for needle in ('0x115', 'synthetic/fish-result.cfg', 'OnPushPacket', 'rbreak.chance',
                       'FISHINGFAILTYPE_RODBREAK', 'REGISTER_CPP_MODULE'):
            self.assertIn(needle, module)
        self.assertEqual(set(provider.SHIM_CONFIGS.values()),
                         {'region-info.cfg', 'lobby-error.cfg', 'fish-fight.cfg', 'zone-map.cfg', 'fish-result.cfg'})
        for path in provider.LSB_PATCHES + provider.LSB_MODULES:
            self.assertTrue((provider.PROVIDER / path).is_file(), path)

    def test_lobby_frame_matches_the_kuluu_decoder_constants(self):
        # generateErrorMessage writes a 0x24-byte frame with the code at 0x20; the Kuluu decoder reads the same.
        source = (ROOT / 'kuluu-session/src/lobby_client.rs').read_text()
        self.assertIn('const VIEW_ERROR_CODE_OFFSET: usize = 0x20;', source)
        self.assertIn('const VIEW_REPLY_ERROR_SIZE: usize = 0x24;', source)
        item = provider.fixture(provider.load_registry(), 'lobby-error-select')['lobby_reply']
        self.assertEqual((item['size'], item['result'], item['code_offset']), (0x24, 4, 0x20))

    def test_lobby_patch_applies_to_the_pinned_source(self):
        shown = subprocess.run(['git', '-C', str(LSB_SOURCE), 'show',
                                f'{provider.LSB_REVISION}:src/login/data_session.cpp'], capture_output=True)
        if shown.returncode != 0:
            self.skipTest('pinned LSB source is not available')
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'src/login'
            target.mkdir(parents=True)
            (target / 'data_session.cpp').write_bytes(shown.stdout)
            done = subprocess.run(['git', 'apply', '--check', str(provider.PROVIDER / provider.LSB_PATCHES[0])],
                                  cwd=tmp, capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)

    def test_shim_enable_disable_and_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / 'packets').mkdir()
            (stage / 'manifest.json').write_text(json.dumps({'shim_image': 'xi-survey-shim:test'}))
            args = argparse.Namespace(owner='me', code=None, fixture='besieged-0x05e-region-info')
            with mock.patch.object(provider, 'STAGE', stage), \
                    mock.patch.object(provider, 'require_holder', return_value=True):
                provider.shim_enable(args)
                args.fixture = 'colonization-0x071-mode3'
                provider.shim_enable(args)
                provider.shim_enable(args)
                self.assertEqual(provider.shim_lines('region-info'),
                                 ['besieged-0x05e-region-info.bin', 'colonization-0x071-mode3.bin'])
                with self.assertRaises(SystemExit):
                    provider.shim_enable(argparse.Namespace(owner='me', code=0, fixture='lobby-error-select'))
                provider.shim_enable(argparse.Namespace(owner='me', code=331, fixture='lobby-error-select'))
                self.assertEqual((stage / 'packets/lobby-error.cfg').read_text(), '331\n')
                provider.clear_overlays()
                self.assertEqual([p.name for p in (stage / 'packets').iterdir()], [])
                provider.shim_enable(args)
                provider.shim_disable(args)
                self.assertEqual([p.name for p in (stage / 'packets').iterdir()], [])

    def test_shim_enable_needs_the_shim_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / 'manifest.json').write_text(json.dumps({'shim_image': None}))
            with mock.patch.object(provider, 'STAGE', stage), \
                    mock.patch.object(provider, 'require_holder', return_value=True):
                with self.assertRaises(SystemExit):
                    provider.shim_enable(argparse.Namespace(owner='me', code=1, fixture='lobby-error-select'))

    def test_shim_image_override_is_opt_in(self):
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop('XI_SURVEY_SHIM_IMAGE', None)
            self.assertEqual(provider.shim_image_lines(), ([], []))
            os.environ['XI_SURVEY_SHIM_IMAGE'] = 'xi-survey-shim:test'
            map_lines, connect_lines = provider.shim_image_lines()
            self.assertIn('    image: xi-survey-shim:test', map_lines)
            self.assertIn('  connect:', connect_lines)


class ZoneMapShim(unittest.TestCase):
    """The s2c 0x00A zone-map shim: ZoneNo stays 286, MapNumber names an installed zone (kuluu-next-f6s0.27.2.34)."""

    FIXTURE = 'ballista-zone286-0x00a-map104'
    GAP = 'Ballista: scoreboard allegiance 8 and 9 element in zone 286'
    MODULE = provider.PROVIDER / 'lsb/synthetic_zone_map.cpp'
    # Module constant for each rewrite field name prefix in the registry.
    CONSTANTS = {'ZoneNo': 'ZONE_NO', 'EventNo': 'EVENT_NO', 'MapNumber': 'MAP_NUMBER', 'EventNum': 'EVENT_NUM',
                 'ZoneSubNo': 'ZONE_SUB_NO', 'MyroomMapNumber': 'MYROOM_MAP_NUMBER'}

    def item(self):
        return provider.fixture(provider.load_registry(), self.FIXTURE)

    def module_constants(self):
        text = self.MODULE.read_text()
        return {name: int(value, 16) for name, value in
                re.findall(r'constexpr std::size_t (\w+)\s*=\s*(0x[0-9A-Fa-f]+);', text)}

    def test_fixture_targets_zone_286_with_installed_map_104(self):
        item = self.item()
        self.assertEqual((item['kind'], item['shim'], item['owner_bead']),
                         ('packet-rewrite', 'zone-map', 'kuluu-next-f6s0.27.2.34'))
        self.assertEqual(provider.zone_map_pair(item), (286, 104))
        # The client keys the zone dialog and NPC name files on ZoneSubNo 1000..1299 instead of ZoneNo.
        self.assertEqual(provider.zone_map_sub(item), 1000)
        self.assertLess(item['rewrite']['map_number'], 0x100, 'the client adds 0x1BC to MapNumber 0x100 and above')
        self.assertEqual(item['census_gaps'], [self.GAP])
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        self.assertIn(self.GAP, census)
        gap = {g['scenario']: g for g in provider.load_registry()['gaps']}[self.GAP]
        self.assertEqual((gap['fixture'], gap['fixture_kind']), (self.FIXTURE, 'packet-rewrite'))

    def test_registry_offsets_match_the_module(self):
        constants = self.module_constants()
        fields = self.item()['rewrite']['fields']
        self.assertEqual({f['name'].split()[0] for f in fields}, set(self.CONSTANTS))
        for field in fields:
            self.assertEqual(field['offset'], constants[self.CONSTANTS[field['name'].split()[0]]], field['name'])
        self.assertEqual(constants['LOGIN_STATE'], 0x80)
        zone_no = next(f for f in fields if f['name'].startswith('ZoneNo'))
        self.assertEqual((zone_no['offset'], zone_no['type'], zone_no['value']), (0x30, 'u32', 286))

    @staticmethod
    def lsb_offsets(header):
        """Byte offsets of GP_SERV_COMMAND_LOGIN::PacketData members, after the 4-byte packet header."""
        sizes = {'uint8_t': 1, 'int8_t': 1, 'char': 1, 'uint16_t': 2, 'int16_t': 2, 'uint32_t': 4, 'int32_t': 4,
                 'float': 4, 'SAVE_LOGIN_STATE': 4}

        def members(struct_name):
            body = re.search(r'struct ' + struct_name + r'\s*\{(.*?)\n\s*\};', header, re.S).group(1)
            return re.findall(r'^\s*(\w+)\s+(\w+)(?:\[(\d+)\])?;', body, re.M)

        sizes['GP_SERV_POS_HEAD'] = sum(sizes[t] * int(n or 1) for t, _, n in members('GP_SERV_POS_HEAD'))
        offsets, offset = {}, 4
        for kind, name, count in members('PacketData'):
            if kind not in sizes:
                break  # the rewrite fields all come before the Dancer block
            size = sizes[kind]
            assert offset % min(size, 4) == 0, f'{name} is not naturally aligned'
            offsets[name] = offset
            offset += size * int(count or 1)
        return offsets

    def test_offsets_match_the_pinned_lsb_struct(self):
        shown = subprocess.run(['git', '-C', str(LSB_SOURCE), 'show',
                                f'{provider.LSB_REVISION}:src/map/packets/s2c/0x00a_login.h'],
                               capture_output=True, text=True)
        if shown.returncode != 0:
            self.skipTest('pinned LSB source is not available')
        offsets = self.lsb_offsets(shown.stdout)
        constants = self.module_constants()
        for field, constant in {**self.CONSTANTS, 'LoginState': 'LOGIN_STATE'}.items():
            self.assertEqual(offsets[field], constants[constant], field)

    def build_module(self, tmp):
        compiler = shutil.which('c++') or shutil.which('clang++') or shutil.which('g++')
        if not compiler:
            self.skipTest('no C++ compiler')
        stubs = Path(tmp) / 'stubs'
        for name, text in {
            'map/packets/basic.h': """#pragma once
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
using uint8 = std::uint8_t;
using uint16 = std::uint16_t;
using uint32 = std::uint32_t;
#define ShowInfo(...) (std::fprintf(stderr, __VA_ARGS__), std::fprintf(stderr, "\\n"))
class CBasicPacket
{
public:
    std::array<uint8, 0x1FF> buffer_{};
    auto getType() -> uint16 { return buffer_[0] | (buffer_[1] & 1) << 8; }
    template <typename T> auto ref(std::size_t index) -> T& { return *reinterpret_cast<T*>(buffer_.data() + index); }
};
""",
            'map/entities/char_entity.h': """#pragma once
#include <string>
class CCharEntity
{
public:
    std::string name = "Probe";
    auto getName() const -> const std::string& { return name; }
};
""",
            'map/utils/moduleutils.h': """#pragma once
#include <memory>
class CPPModule;
inline CPPModule* registered = nullptr;
class CPPModule
{
public:
    CPPModule() { registered = this; }
    virtual ~CPPModule() = default;
    virtual void OnInit() = 0;
    virtual void OnPushPacket(CCharEntity*, const std::unique_ptr<CBasicPacket>&) {}
    template <typename T> static T* Register() { return new T(); }
};
#define REGISTER_CPP_MODULE(className) static CPPModule* classNamePtr = className::Register<className>();
""",
        }.items():
            (stubs / name).parent.mkdir(parents=True, exist_ok=True)
            (stubs / name).write_text(text)
        harness = Path(tmp) / 'harness.cpp'
        harness.write_text(f'''#include "{self.MODULE}"
#include <iostream>
int main(int argc, char** argv)
{{
    auto packet = std::make_unique<CBasicPacket>();
    std::string hex = argv[1];
    for (std::size_t i = 0; i < hex.size() / 2; ++i)
        packet->buffer_[i] = static_cast<uint8>(std::stoi(hex.substr(2 * i, 2), nullptr, 16));
    CCharEntity character;
    registered->OnPushPacket(&character, packet);
    for (std::size_t i = 0; i < hex.size() / 2; ++i)
        std::printf("%02x", packet->buffer_[i]);
    return 0;
}}
''')
        binary = Path(tmp) / 'harness'
        done = subprocess.run([compiler, '-std=c++20', '-I', str(stubs), '-o', str(binary), str(harness)],
                              capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return binary

    @staticmethod
    def login(opcode=0x00A, zone=286, map_number=None, event_no=0, event_num=0, state=2, myroom=0x01FF, sub=0):
        packet = bytearray(0xB0)
        packet[0], packet[1] = opcode & 0xFF, opcode >> 8
        struct.pack_into('<I', packet, 0x30, zone)
        struct.pack_into('<HH', packet, 0x40, event_no, zone if map_number is None else map_number)
        struct.pack_into('<H', packet, 0x62, event_num)
        struct.pack_into('<I', packet, 0x80, state)
        struct.pack_into('<H', packet, 0x9E, sub)
        struct.pack_into('<H', packet, 0xAA, myroom)
        return bytes(packet)

    def test_module_rewrites_only_a_listed_zone_login(self):
        with tempfile.TemporaryDirectory() as tmp:
            binary = self.build_module(tmp)
            work = Path(tmp) / 'server'
            (work / 'synthetic').mkdir(parents=True)

            def run(packet):
                done = subprocess.run([str(binary), packet.hex()], cwd=work, capture_output=True, text=True)
                self.assertEqual(done.returncode, 0, done.stderr)
                return bytes.fromhex(done.stdout)

            stock = self.login()
            self.assertEqual(run(stock), stock, 'no zone-map.cfg: stock packet')
            item = self.item()
            with mock.patch.object(provider, 'STAGE', work.parent / 'stage'):
                (work.parent / 'stage/packets').mkdir(parents=True)
                provider.zone_map_enable(item)
                (work / 'synthetic/zone-map.cfg').write_text(provider.shim_config_path('zone-map').read_text())
            self.assertEqual(run(stock), self.login(map_number=104, sub=1000),
                             'MapNumber and ZoneSubNo change; ZoneNo stays 286')
            self.assertEqual(run(self.login(event_no=286, event_num=286)),
                             self.login(map_number=104, event_no=104, event_num=104, sub=1000), 'event ids follow the map')
            self.assertEqual(run(self.login(event_no=300, event_num=286)),
                             self.login(map_number=104, event_no=300, event_num=104, sub=1000), 'a text table id stays')
            self.assertEqual(run(self.login(state=1, myroom=0x0100)),
                             self.login(map_number=104, state=1, myroom=104, sub=1000),
                             'Mog House login uses MyroomMapNumber')
            self.assertEqual(run(self.login(sub=1003)), self.login(map_number=104, sub=1003), 'an instance id stays')
            for untouched in (self.login(zone=104), self.login(zone=230), self.login(opcode=0x115)):
                self.assertEqual(run(untouched), untouched)
            for line, sub in (('286 104\n', 0), ('286 104 999\n', 0), ('286 104 1300\n', 0), ('286 104 1299\n', 1299)):
                (work / 'synthetic/zone-map.cfg').write_text(line)
                self.assertEqual(run(stock), self.login(map_number=104, sub=sub), line)

    def test_enable_disable_and_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / 'packets').mkdir()
            (stage / 'manifest.json').write_text(json.dumps({'shim_image': 'xi-survey-shim:test'}))
            config = stage / 'packets/zone-map.cfg'
            with mock.patch.object(provider, 'STAGE', stage), \
                    mock.patch.object(provider, 'require_holder', return_value=True), \
                    redirect_stdout(io.StringIO()):
                provider.shim_enable(argparse.Namespace(owner='me', code=None, fixture='fishing-0x115-fight-serve-known'))
                fish = (stage / 'packets/fish-fight.cfg').read_text()
                config.write_text('230 104\n286 105\n')
                args = argparse.Namespace(owner='me', code=None, fixture=self.FIXTURE)
                provider.shim_enable(args)
                provider.shim_enable(args)
                self.assertEqual(config.read_text(), '230 104\n286 104 1000\n', 'one line per zone, others kept')
                self.assertEqual((stage / 'packets/fish-fight.cfg').read_text(), fish, 'other shims unchanged')
                provider.clear_overlays()
                self.assertFalse(config.exists(), 'lock release removes the shim')
                provider.shim_enable(args)
                provider.shim_disable(args)
                self.assertFalse(config.exists())

    def test_pair_rejects_bad_ids(self):
        for zone, map_number in ((286, 286), (0, 104), (286, 0x10000)):
            with self.assertRaises(SystemExit):
                provider.zone_map_pair({'id': 'x', 'rewrite': {'zone': zone, 'map_number': map_number}})
        for sub in (0, 999, 1300):
            with self.assertRaises(SystemExit):
                provider.zone_map_sub({'id': 'x', 'rewrite': {'zone': 286, 'map_number': 104, 'zone_sub_no': sub}})
        self.assertIsNone(provider.zone_map_sub({'id': 'x', 'rewrite': {'zone': 286, 'map_number': 104}}))


class RenderFixtures(unittest.TestCase):
    def test_self_patches_fill_ids_and_position(self):
        registry = provider.load_registry()
        recipe = provider.fixture(registry, 'ballista-0x00d-self-full-gatebreach-on-team3')['packet']
        patches = provider.self_patches(0x1000e, 1025, (1.5, 2.5, 3.5), 64)
        data = provider.render_packet(recipe, patches)
        self.assertEqual(int.from_bytes(data[4:8], 'little'), 0x1000e)
        self.assertEqual(int.from_bytes(data[8:10], 'little'), 1025)
        self.assertEqual(data[10], 5)
        self.assertEqual(data[11], 64)
        import struct
        self.assertEqual(struct.unpack_from('<fff', data, 12), (1.5, 3.5, 2.5))
        self.assertEqual(data[39] & 1, 1)
        self.assertEqual(int.from_bytes(data[40:44], 'little') >> 8 & 0xFF, 3)

    def test_gate_breach_off_clears_the_bit_and_team5_sets_team(self):
        registry = provider.load_registry()
        off = provider.encode_packet(provider.fixture(registry, 'ballista-0x00d-self-full-gatebreach-off-team3')['packet'])
        on5 = provider.encode_packet(provider.fixture(registry, 'ballista-0x00d-self-full-gatebreach-on-team5')['packet'])
        self.assertEqual(off[39] & 1, 0)
        self.assertEqual(int.from_bytes(on5[40:44], 'little') >> 8 & 0xFF, 5)

    def test_flammeflg_0x067_layout(self):
        registry = provider.load_registry()
        recipe = provider.fixture(registry, 'ballista-0x067-flammeflg-remote-set')['packet']
        data = provider.render_packet(recipe, [provider.parse_patch('6:u16=1030'), provider.parse_patch('8:u32=0x10010')])
        self.assertEqual(int.from_bytes(data[0:2], 'little') & 0x1FF, 0x067)
        word = int.from_bytes(data[4:6], 'little')
        self.assertEqual(word & 0x3F, 2)
        self.assertGreaterEqual(word & 0xFFC0, 0x900)
        self.assertEqual(int.from_bytes(data[6:8], 'little'), 1030)
        self.assertEqual(int.from_bytes(data[8:12], 'little'), 0x10010)
        self.assertEqual(int.from_bytes(data[20:24], 'little'), 1)
        clear = provider.encode_packet(provider.fixture(registry, 'ballista-0x067-flammeflg-remote-clear')['packet'])
        self.assertEqual(int.from_bytes(clear[20:24], 'little'), 0)

    def test_0x037_gate_breach_fallback_layout(self):
        registry = provider.load_registry()
        recipe = provider.fixture(registry, 'ballista-0x037-self-gatebreach-on-team3')['packet']
        data = provider.render_packet(recipe, [provider.parse_patch('0x24:u32=0x1000e')])
        self.assertEqual(int.from_bytes(data[0:2], 'little'), 0x037 | (96 // 4) << 9)
        self.assertEqual(data[4:36], b'\xff' * 32)
        self.assertEqual(int.from_bytes(data[0x24:0x28], 'little'), 0x1000e)
        self.assertEqual(data[0x2E] & 1, 1)
        self.assertEqual(int.from_bytes(data[0x34:0x38], 'little') >> 21 & 0xFF, 3)
        off = provider.encode_packet(provider.fixture(registry, 'ballista-0x037-self-gatebreach-off-team3')['packet'])
        on5 = provider.encode_packet(provider.fixture(registry, 'ballista-0x037-self-gatebreach-on-team5')['packet'])
        self.assertEqual(off[0x2E] & 1, 0)
        self.assertEqual(int.from_bytes(on5[0x34:0x38], 'little') >> 21 & 0xFF, 5)

    def test_base_capture_keeps_other_bits_and_applies_probe_fields(self):
        recipe = provider.fixture(provider.load_registry(), 'ballista-0x037-self-gatebreach-on-team5')['packet']
        capture = bytearray(96)
        capture[0:2] = (0x037 | 24 << 9).to_bytes(2, 'little')
        capture[0x2E] = 0xA6
        capture[0x34:0x38] = (0x80000000 | 1 << 21 | 0x1234).to_bytes(4, 'little')
        capture[0x24:0x28] = (7).to_bytes(4, 'little')
        base = provider.parse_base(capture.hex() + '0000', recipe)
        self.assertEqual(len(base), 96)
        data = provider.render_packet(recipe, [provider.parse_patch('0x24:u32=9')], base)
        self.assertEqual(data[0x2E], 0xA7)
        self.assertEqual(int.from_bytes(data[0x34:0x38], 'little'), 0x80000000 | 5 << 21 | 0x1234)
        self.assertEqual(int.from_bytes(data[0x24:0x28], 'little'), 9)
        self.assertEqual(data[4:8], bytes(4), 'recipe fields without probe must not overwrite the capture')
        with self.assertRaises(SystemExit):
            provider.parse_base('0d00' + '00' * 94, recipe)

    def test_bit_patch_sets_and_clears_one_bit(self):
        recipe = {'opcode': '0x037', 'size': 8, 'fields': [{'offset': 5, 'type': 'u8', 'name': 'x', 'value': 0xF0}]}
        data = provider.render_packet(recipe, [], bits=[provider.parse_bit('5:0=1'), provider.parse_bit('5:7=0')])
        self.assertEqual(data[5], 0x71)
        for bad in ('5:8=1', '5:0=2', '5=1'):
            with self.assertRaises(SystemExit):
                provider.parse_bit(bad)

    def test_patch_rejects_bad_spec_and_overflow(self):
        with self.assertRaises(SystemExit):
            provider.parse_patch('4=1')
        with self.assertRaises(SystemExit):
            provider.render_packet({'opcode': '0x009', 'size': 8, 'fields': []}, [(6, 'u32', 1)])

    def test_cstr_patch_writes_the_0x02a_string_argument(self):
        # The 0x02A handler passes String (offset 30) to the line as its 0x7F 0x93 argument.
        recipe = provider.fixture(provider.load_registry(), 'zone-msg-dialog-7f93-string-101-11011')['packet']
        patch = provider.parse_patch('30:cstr=A=Cd')
        self.assertEqual(patch, (30, 'cstr', 'A=Cd'))
        data = provider.render_packet(recipe, [patch])
        self.assertEqual(data[30:37], b'A=Cd\0y\0', 'the zero byte ends the new text; later bytes stay')
        self.assertEqual(int.from_bytes(data[26:28], 'little'), 0x8000 + 11011)
        with self.assertRaises(SystemExit):
            provider.parse_patch('30:cstr=Café')
        with self.assertRaises(SystemExit):
            provider.render_packet(recipe, [provider.parse_patch('60:cstr=Long')])


class StageInPlace(unittest.TestCase):
    def test_restage_keeps_the_mounted_packet_directory(self):
        # The map server bind-mounts packets/; a new directory would hide every file from it.
        registry = provider.load_registry()
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(provider, 'STAGE', Path(tmp)), \
                mock.patch.object(provider, 'read_env', return_value={'XI_SURVEY_HOST': '127.0.0.1'}), \
                mock.patch.object(provider, 'shim_image_lines', return_value=([], [])):
            packets = Path(tmp) / 'packets'
            provider.stage(registry)
            inode = packets.stat().st_ino
            (packets / 'old-rendered.bin').write_bytes(b'x')
            (packets / 'leftover').mkdir()
            provider.stage(registry)
            self.assertEqual(packets.stat().st_ino, inode)
            names = {p.name for p in packets.iterdir()}
            self.assertNotIn('old-rendered.bin', names)
            self.assertNotIn('leftover', names)
            self.assertIn('zone-msg-dialog-7f93-string-101-11011.bin', names)


class LockLifecycle(unittest.TestCase):
    """Drive lock acquire and release with every external step replaced by a recorder."""

    def setUp(self):
        self.calls = []
        self.restarts = iter([0, 0])
        self.available = 8.0
        self.present = True
        self.checksum = 'good'
        self.holder = 'me'
        self.running = False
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
            'lock_holder': lambda: self.holder,
            'stack_running': lambda: self.running,
            'log_server': lambda event, **fields: None,
            'write_baseline': rec('write_baseline'),
        }
        for name, value in patches.items():
            patcher = mock.patch.object(provider, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.args = argparse.Namespace(owner='me', ttl='2h', wait_timeout='1m', note='', force=False)

    def acquire(self):
        # Nobody holds the lock before an acquire; release tests keep holder 'me'.
        self.holder = None
        provider.lock_acquire(self.args)

    def test_holder_reacquire_refuses_without_touching_stack(self):
        with self.assertRaises(SystemExit) as raised:
            provider.lock_acquire(self.args)
        self.assertIn('renew', str(raised.exception))
        self.assertEqual(self.calls, [])

    def test_acquire_orders_lease_guard_start_login(self):
        self.acquire()
        self.assertEqual(self.calls, ['lease_acquire', 'restart_count', 'start', 'login',
                                      'restart_count'])

    def test_memory_guard_refusal_releases_lease_and_does_not_start(self):
        self.available = 1.0
        with self.assertRaises(SystemExit) as raised:
            self.acquire()
        self.assertIn('refusing to start', str(raised.exception))
        self.assertNotIn('start', self.calls)
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_restart_count_increase_stops_and_releases(self):
        self.restarts = iter([0, 1])
        with self.assertRaises(SystemExit) as raised:
            self.acquire()
        self.assertIn('RestartCount', str(raised.exception))
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_failed_lease_acquire_starts_nothing_and_releases_nothing(self):
        def refuse(*a):
            raise provider.LockError('busy')
        with mock.patch.object(provider, 'lease_acquire', refuse):
            with self.assertRaises(SystemExit):
                self.acquire()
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

    def test_acquire_marks_dirty_on_success(self):
        self.acquire()
        self.assertTrue((provider.STAGE / 'lock.dirty').exists())

    def test_acquire_resets_dirty_state_before_memory_guard(self):
        (provider.STAGE / 'lock.dirty').write_text('held\n')
        self.acquire()
        self.assertIn('stop', self.calls)
        self.assertIn('healthy', self.calls)
        self.assertLess(self.calls.index('stop'), self.calls.index('restart_count'))
        self.assertTrue((provider.STAGE / 'lock.dirty').exists())

    def test_acquire_resets_running_stack(self):
        self.running = True
        self.acquire()
        self.assertIn('healthy', self.calls)

    def test_acquire_dirty_reset_failure_releases_lease(self):
        (provider.STAGE / 'lock.dirty').write_text('held\n')
        self.checksum = 'bad'
        with self.assertRaises(SystemExit):
            self.acquire()
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])
        self.assertNotIn('start', self.calls)

    def test_acquire_existing_volume_without_baseline_fails(self):
        (provider.BASELINE_DIR / 'baseline.sha256').unlink()
        with self.assertRaises(SystemExit) as raised:
            self.acquire()
        self.assertIn('lock baseline --force', str(raised.exception))
        self.assertNotIn('start', self.calls)
        self.assertEqual(self.calls[-1], 'lease_release')

    def test_acquire_first_time_records_baseline_after_seed(self):
        (provider.BASELINE_DIR / 'baseline.sha256').unlink()
        self.present = False
        with mock.patch.object(provider, 'start_stack', lambda first: self.calls.append(f'start:{first}')):
            self.acquire()
        self.assertIn('start:True', self.calls)

    def test_unreadable_restart_count_refuses(self):
        self.restarts = iter([None, None])
        with self.assertRaises(SystemExit) as raised:
            self.acquire()
        self.assertIn('RestartCount', str(raised.exception))
        self.assertNotIn('start', self.calls)
        self.assertEqual(self.calls[-2:], ['stop', 'lease_release'])

    def test_memory_floor_is_4_5_gib(self):
        self.assertEqual(provider.MEMORY_FLOOR_GIB, 4.5)
        self.available = 4.4
        with self.assertRaises(SystemExit):
            provider.memory_guard()
        self.available = 4.6
        provider.memory_guard()

    def test_stop_raising_still_releases_lease(self):
        self.available = 1.0

        def boom():
            raise RuntimeError('stop failed')
        with mock.patch.object(provider, 'stop_stack', boom):
            with self.assertRaises(RuntimeError):
                self.acquire()
        self.assertEqual(self.calls[-1], 'lease_release')

    def test_release_refuses_when_not_holder(self):
        self.holder = 'someone'
        with self.assertRaises(SystemExit) as raised:
            provider.lock_release(self.args)
        self.assertIn('held by someone', str(raised.exception))
        self.assertNotIn('stop', self.calls)
        self.assertNotIn('run_cmd', self.calls)
        self.assertNotIn('lease_release', self.calls)

    def test_release_refuses_when_nobody_holds_without_force(self):
        self.holder = None
        with self.assertRaises(SystemExit):
            provider.lock_release(self.args)
        self.assertNotIn('stop', self.calls)

    def test_release_force_cleans_orphan_without_releasing_lease(self):
        self.holder = None
        self.args.force = True
        (provider.STAGE / 'lock.dirty').write_text('held\n')
        provider.lock_release(self.args)
        self.assertIn('stop', self.calls)
        self.assertNotIn('lease_release', self.calls)
        self.assertFalse((provider.STAGE / 'lock.dirty').exists())

    def test_release_force_refused_when_someone_else_holds(self):
        self.holder = 'someone'
        self.args.force = True
        with self.assertRaises(SystemExit):
            provider.lock_release(self.args)
        self.assertNotIn('stop', self.calls)

    def test_release_clears_dirty_marker(self):
        (provider.STAGE / 'lock.dirty').write_text('held\n')
        provider.lock_release(self.args)
        self.assertFalse((provider.STAGE / 'lock.dirty').exists())

    def test_baseline_requires_holder(self):
        self.holder = 'someone'
        self.args.force = True
        with self.assertRaises(SystemExit):
            provider.lock_baseline(self.args)
        self.assertNotIn('write_baseline', self.calls)

    def test_baseline_force_when_unheld_writes(self):
        self.holder = None
        self.args.force = True
        provider.lock_baseline(self.args)
        self.assertIn('write_baseline', self.calls)

    def test_parse_size(self):
        self.assertEqual(provider.parse_size('1.5GiB'), 1.5 * 2**30)
        with self.assertRaises(ValueError):
            provider.parse_size('lots')


class BaselineWrite(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name) / 'baseline'
        self.calls = []
        self.present = True
        self.dump_fails = False

        def run_cmd(command, **kwargs):
            self.calls.append('dump')
            if self.dump_fails:
                raise RuntimeError('dump failed')
            kwargs['stdout'].write('-- dump\n')

        def checksum():
            self.calls.append('checksum')
            return 'abc'

        patches = {
            'BASELINE_DIR': self.dir, 'STAGE': Path(self.tmp.name),
            'database_present': lambda: self.present,
            'compose': lambda *a, **k: self.calls.append('compose ' + a[0]),
            'wait_healthy': lambda *a: None, 'run_cmd': run_cmd, 'table_checksum': checksum,
            'private_sql': lambda statement, **k: self.calls.append('zoneip'),
        }
        for name, value in patches.items():
            patcher = mock.patch.object(provider, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_stops_services_checksums_then_renames_temp_file(self):
        provider.write_baseline()
        self.assertEqual(self.calls, ['compose stop', 'compose up', 'zoneip', 'checksum', 'dump'])
        self.assertEqual(sorted(p.name for p in self.dir.iterdir()),
                         ['baseline.sha256', 'baseline.tables.json', 'xidb.sql'])
        self.assertEqual(json.loads((self.dir / 'baseline.tables.json').read_text())['checksum'], 'abc')

    def test_failed_dump_keeps_old_baseline_and_removes_temp(self):
        self.dir.mkdir()
        (self.dir / 'xidb.sql').write_text('old')
        self.dump_fails = True
        with self.assertRaises(RuntimeError):
            provider.write_baseline()
        self.assertEqual((self.dir / 'xidb.sql').read_text(), 'old')
        self.assertEqual([p.name for p in self.dir.iterdir()], ['xidb.sql'])

    def test_missing_volume_refused(self):
        self.present = False
        with self.assertRaises(SystemExit):
            provider.write_baseline()
        self.assertEqual(self.calls, [])


class HostResolution(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        patcher = mock.patch.object(provider, 'STAGE', Path(self.tmp.name))
        patcher.start()
        self.addCleanup(patcher.stop)
        env = mock.patch.dict('os.environ', clear=False)
        env.start()
        self.addCleanup(env.stop)
        os.environ.pop('XI_SURVEY_HOST', None)

    def test_default_is_tailnet_host(self):
        self.assertEqual(provider.TAILNET_HOST, json.loads((ROOT / 'docs/trial-characters.json').read_text())['host'])
        self.assertEqual(provider.survey_host(), provider.TAILNET_HOST)

    def test_reads_env_file_lazily_and_environ_wins(self):
        (provider.STAGE / '.env').write_text('XI_SURVEY_HOST=10.1.2.3\n')
        self.assertEqual(provider.survey_host(), '10.1.2.3')
        os.environ['XI_SURVEY_HOST'] = '10.9.9.9'
        self.assertEqual(provider.survey_host(), '10.9.9.9')

    def test_stage_appends_host_to_existing_env(self):
        (provider.STAGE / '.env').write_text('MARIADB_PASSWORD=x')
        provider.stage({'label': 'l', 'fixtures': []})
        self.assertEqual(provider.read_env()['XI_SURVEY_HOST'], provider.TAILNET_HOST)
        self.assertEqual(provider.read_env()['MARIADB_PASSWORD'], 'x')

    def test_compose_always_passes_host(self):
        seen = {}
        with mock.patch.object(provider.subprocess, 'run', lambda cmd, **k: seen.update(k)):
            provider.compose('ps')
        self.assertEqual(seen['env']['XI_SURVEY_HOST'], provider.TAILNET_HOST)


class Forwarding(unittest.TestCase):
    def setUp(self):
        env = mock.patch.dict('os.environ', clear=False)
        env.start()
        self.addCleanup(env.stop)
        for name in ('KULUU_LOCK_SSH', 'KULUU_LOCK_CLONE', 'KULUU_LOCK_NO_FORWARD', 'BEADS_ACTOR'):
            os.environ.pop(name, None)

    def local_docker(self, returncode):
        return mock.patch.object(provider, 'run_cmd', lambda *a, **k: argparse.Namespace(returncode=returncode))

    def test_command_quotes_argv_and_uses_defaults(self):
        command = provider.forward_command(['sql', 'SELECT 1; DROP x'])
        self.assertEqual(command[:3], ['ssh', '-tt', '100.83.177.9'])
        self.assertEqual(command[3], "cd /Volumes/Kuluu/src/kuluu && KULUU_LOCK_NO_FORWARD=1 python3 "
                                     "scripts/synthetic_provider.py sql 'SELECT 1; DROP x'")

    def test_env_overrides_target_and_clone(self):
        os.environ['KULUU_LOCK_SSH'] = 'mini'
        os.environ['KULUU_LOCK_CLONE'] = '/a b/kuluu'
        command = provider.forward_command(['lock', 'status'])
        self.assertEqual(command[2], 'mini')
        self.assertIn("cd '/a b/kuluu'", command[3])

    def test_forwards_only_when_docker_inspect_fails(self):
        with self.local_docker(1):
            self.assertTrue(provider.should_forward(['lock', 'status']))
            self.assertFalse(provider.should_forward(['encode', 'x']))
        with self.local_docker(0):
            self.assertFalse(provider.should_forward(['lock', 'status']))

    def test_no_forward_env_respected(self):
        os.environ['KULUU_LOCK_NO_FORWARD'] = '1'
        with self.local_docker(1):
            self.assertFalse(provider.should_forward(['lock', 'status']))


def load_local_provider(slot=0):
    """Load the module again as a local instance; its names are bound at import."""
    with mock.patch.dict('os.environ', {'XI_SURVEY_LOCAL': '1', 'XI_LOCAL_SLOT': str(slot)}):
        os.environ.pop('XI_LOCAL_ROOT', None)
        local_spec = importlib.util.spec_from_file_location('synthetic_provider_local', ROOT / 'scripts/synthetic_provider.py')
        module = importlib.util.module_from_spec(local_spec)
        local_spec.loader.exec_module(module)
    return module


class LocalServer(unittest.TestCase):
    """Drive the local lifecycle with every external step replaced by a recorder."""

    def setUp(self):
        self.local = load_local_provider()
        self.calls = []
        self.present = False
        self.logged = []
        self.holder = None
        self.docker = True
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.stage = Path(self.tmp.name) / 'stage'

        def rec(name, result=None):
            def fake(*a, **k):
                self.calls.append(name if name != 'compose' else 'compose ' + a[0])
                return result
            return fake

        def fetch(shared=False):
            self.calls.append('fetch')
            self.stage.mkdir(parents=True)

        patches = {
            'STAGE': self.stage,
            'lock_holder': lambda: self.holder,
            'lease_acquire': rec('lease_acquire'),
            'lease_release': rec('lease_release', True),
            'docker_up': lambda: self.docker,
            'ensure_docker': rec('ensure_docker', False),
            'on_shared_host': rec('shared_host', False),
            'cpu_guard': rec('cpu'),
            'seed_from_trial': rec('seed_trial'),
            'other_containers_running': lambda: False,
            'disk_guard': rec('disk'),
            'fetch_private': fetch,
            'ensure_meshes': rec('meshes'),
            'memory_guard': rec('memory'),
            'stage': rec('stage'),
            'load_registry': lambda: {},
            'restore_baseline': rec('restore'),
            'ensure_zone_address': rec('zone'),
            'compose': rec('compose'),
            'wait_map': rec('wait_map', True),
            'login_probe': rec('login', True),
            'run_cmd': rec('run_cmd'),
            'stack_present': lambda: self.present,
            'log_server': lambda event, **fields: self.logged.append((event, fields)),
            'idle_seconds': lambda now=None: self.idle,
        }
        self.idle = 0
        for name, value in patches.items():
            patcher = mock.patch.object(self.local, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.args = argparse.Namespace(owner='me', ttl='2h', wait_timeout='1m', note='', force=False)

    def test_local_names_do_not_touch_the_lock_server(self):
        local = self.local
        self.assertEqual((local.PROJECT, local.LOCK_RESOURCE, local.DEFAULT_HOST), ('xi-local', 'local-server', '127.0.0.1'))
        self.assertEqual((provider.PROJECT, provider.LOCK_RESOURCE, provider.AUTH_PORT), ('xi-survey', 'server:lock', 59431))
        self.assertFalse(set(local.PORTS.values()) & set(provider.PORTS.values()))
        self.assertNotEqual(load_local_provider().STAGE, provider.STAGE)
        self.assertFalse(local.should_forward(['lock', 'status']))
        self.assertEqual(local.survey_host(), '127.0.0.1')
        self.assertEqual(local.local_compose_env()['XI_SURVEY_RESTART'], 'no')

    def test_acquire_copies_the_baseline_then_starts_and_probes(self):
        self.local.local_acquire(self.args)
        self.assertEqual(self.calls, ['lease_acquire', 'ensure_docker', 'shared_host', 'disk', 'fetch', 'meshes',
                                      'memory', 'cpu', 'stage', 'restore', 'zone', 'compose up', 'wait_map', 'login'])
        self.assertFalse(self.local.docker_marker().exists())

    def test_the_start_record_carries_the_reason_and_the_stop_record_the_idle_time(self):
        self.args.why = 'weather'
        self.local.local_acquire(self.args)
        self.holder, self.present, self.idle = 'me', True, 300
        self.local.local_release(self.args)
        self.assertEqual([(event, fields.get('why'), fields.get('zones'), fields.get('idle_s'))
                          for event, fields in self.logged],
                         [('start', 'weather', 'full', None), ('stop', None, None, 300)])

    def test_an_idle_stack_is_released_whoever_holds_it_and_a_used_one_is_kept(self):
        self.local.local_acquire(self.args)
        self.holder, self.present = 'someone-else', True
        self.calls.clear()
        for self.idle in (None, 0, 19 * 60):
            self.local.local_idle_reap(argparse.Namespace(minutes=20))
        self.assertEqual(self.calls, [])
        self.idle = 21 * 60
        self.local.local_idle_reap(argparse.Namespace(minutes=20))
        self.assertIn('compose down', self.calls)
        self.assertEqual(self.calls[-1], 'lease_release')
        self.assertEqual(self.logged[-1], ('stop', {'owner': 'someone-else', 'idle_s': 1260, 'reaped': 'idle'}))

    def test_a_second_acquire_by_the_holder_restarts_the_idle_time(self):
        self.local.local_acquire(self.args)
        self.holder, self.present = 'me', True
        self.local.started_marker().write_text('400\n')
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.local.local_acquire(self.args)
        self.assertGreater(float(self.local.started_marker().read_text()), 400)

    def test_idle_time_is_zero_with_a_session_and_capped_by_the_stack_age(self):
        local = load_local_provider()
        with tempfile.TemporaryDirectory() as temp, mock.patch.object(local, 'STAGE', Path(temp)):
            self.assertIsNone(local.idle_seconds(now=1000))
            local.started_marker().write_text('400\n')
            for stdout, expected in (('a\tb\n2\t5000\n', 0), ('a\tb\n0\t5000\n', 600), ('a\tb\n0\t90\n', 90)):
                with mock.patch.object(local, 'private_sql', lambda *a, **k: argparse.Namespace(stdout=stdout)):
                    self.assertEqual(local.idle_seconds(now=1000), expected)

    def test_acquire_marks_a_docker_daemon_it_started(self):
        with mock.patch.object(self.local, 'ensure_docker', lambda: True):
            self.local.local_acquire(self.args)
        self.assertTrue(self.local.docker_marker().exists())
        self.calls.clear()
        self.holder = 'me'
        self.local.local_release(self.args)
        self.assertEqual(self.calls, ['compose down', 'run_cmd', 'lease_release'])
        self.assertFalse(self.stage.exists())

    def test_acquire_removes_what_a_dead_holder_left(self):
        self.stage.mkdir(parents=True)
        (self.stage / 'old').write_text('x')
        self.local.local_acquire(self.args)
        self.assertEqual(self.calls[3], 'compose down')
        self.assertFalse((self.stage / 'old').exists())

    def test_a_failed_start_removes_the_stack_and_frees_the_lease(self):
        with mock.patch.object(self.local, 'login_probe', lambda: False):
            with self.assertRaises(self.local.LockError):
                self.local.local_acquire(self.args)
        self.assertEqual(self.calls[-2:], ['compose down', 'lease_release'])
        self.assertFalse(self.stage.exists())

    def test_a_second_acquire_by_the_holder_is_refused(self):
        self.holder = 'me'
        with self.assertRaises(SystemExit) as raised:
            self.local.local_acquire(self.args)
        self.assertEqual(raised.exception.code, self.local.EXIT_SLOT_HELD)
        self.assertEqual(self.calls, [])

    def test_from_trial_seeds_instead_of_restoring(self):
        self.args.source = 'trial'
        self.local.local_acquire(self.args)
        self.assertIn('seed_trial', self.calls)
        self.assertNotIn('restore', self.calls)

    def test_from_snapshot_restores_that_snapshot(self):
        root = Path(self.tmp.name) / 'snapshots'
        (root / 'fellow-ready').mkdir(parents=True)
        (root / 'fellow-ready' / 'xidb.sql').write_text('')
        restored = []
        self.args.source = 'fellow-ready'
        with mock.patch.object(self.local, 'SNAPSHOT_ROOT', root), \
                mock.patch.object(self.local, 'restore_baseline', lambda d=None: restored.append(d)):
            self.local.local_acquire(self.args)
        self.assertEqual(restored, [root / 'fellow-ready'])

    def test_a_missing_or_bad_snapshot_fails_before_the_lease(self):
        with mock.patch.object(self.local, 'SNAPSHOT_ROOT', Path(self.tmp.name) / 'none'):
            for name in ('absent', 'Bad/Name', 'trial'):
                self.args.source = name
                if name == 'trial':
                    self.assertRaises(self.local.LockError, self.local.snapshot_dir, name)
                    continue
                with self.assertRaises(self.local.LockError):
                    self.local.local_acquire(self.args)
        self.assertEqual(self.calls, [])

    def test_shared_host_copies_locally_and_mounts_its_meshes(self):
        home = Path(self.tmp.name) / 'home'
        for path in ('kuluu-synthetic-provider/baseline/xidb.sql', 'kuluu-synthetic-provider/baseline/baseline.sha256',
                     'kuluu-synthetic-provider/baseline/baseline.tables.json', 'kuluu-trial/login.cert',
                     'kuluu-trial/login.key'):
            (home / path).parent.mkdir(parents=True, exist_ok=True)
            (home / path).write_text(path)
        local = load_local_provider()
        stage = Path(self.tmp.name) / 'shared-stage'
        with mock.patch.object(local, 'STAGE', stage), \
                mock.patch.object(local, 'BASELINE_DIR', stage / 'baseline'), \
                mock.patch.object(local.Path, 'home', lambda: home), \
                mock.patch.object(local, 'ROOT', Path(self.tmp.name) / 'clone'), \
                mock.patch.object(local.shutil, 'copy2', wraps=local.shutil.copy2) as copy, \
                mock.patch.object(local, 'run_cmd') as run:
            with self.assertRaises(OSError):
                # map.lua comes from the clone, which this test leaves out.
                local.fetch_private(shared=True)
            run.assert_not_called()
            self.assertEqual(len(copy.call_args_list), 6)
            self.assertEqual((stage / 'private' / 'login.key').read_text(), 'kuluu-trial/login.key')
            self.assertEqual(local.mesh_volumes(), local.LOCAL_MESHES)
            local.ensure_meshes(shared=True)
            self.assertEqual(local.mesh_volumes(), local.SHARED_MESHES)
            self.assertEqual(local.local_compose_env()['XI_SURVEY_NAVMESHES'], 'xi-trial_navmeshes')

    def test_cpu_guard_counts_running_map_servers(self):
        local = load_local_provider()
        ncpu = mock.Mock(returncode=0, stdout='2\n')
        with mock.patch.object(local, 'run_cmd', return_value=ncpu):
            with mock.patch.dict(os.environ, {'XI_SURVEY_LAZY': '0'}):
                with mock.patch.object(local, 'running_map_servers', return_value=(1, 0)):
                    local.cpu_guard()
                with mock.patch.object(local, 'running_map_servers', return_value=(2, 0)):
                    self.assertRaises(local.LockError, local.cpu_guard)
            with mock.patch.dict(os.environ, {'XI_SURVEY_LAZY': '1'}):
                with mock.patch.object(local, 'running_map_servers', return_value=(2, 2)):
                    local.cpu_guard()

    def test_running_map_servers_splits_lazy_from_full(self):
        local = load_local_provider()
        listed = mock.Mock(returncode=0, stdout='"/server/xi_map --lazy"\n"/server/xi_map"\n"/server/xi_map --ip 1.2.3.4"\n')
        with mock.patch.object(local, 'run_cmd', return_value=listed):
            self.assertEqual(local.running_map_servers(), (2, 1))

    def test_a_local_hold_is_lazy_unless_the_cause_or_a_flag_needs_every_zone(self):
        local = load_local_provider()
        mode = lambda **given: local.zone_mode(argparse.Namespace(**given))
        self.assertEqual(mode(why='db'), 'lazy')
        self.assertEqual(mode(why='transport'), 'full')
        self.assertEqual(mode(why='weather'), 'full')
        self.assertEqual(mode(why='fishing'), 'full')
        self.assertEqual(mode(why='weather', lazy=True), 'lazy')
        self.assertEqual(mode(why='db', full=True), 'full')
        self.assertEqual(mode(why='db', zones='230'), 'subset')
        for bad in ({'full': True, 'lazy': True}, {'zones': '230', 'lazy': True}, {'zones': '230', 'full': True}):
            self.assertRaises(ValueError, mode, why='db', **bad)

    def test_slots_get_their_own_names_and_ports(self):
        slots = [self.local] + [load_local_provider(n) for n in range(1, self.local.LOCAL_SLOTS)]
        two = slots[2]
        self.assertEqual((two.PROJECT, two.LOCK_RESOURCE, two.STAGE.name),
                         ('xi-local-2', 'local-server:2', 'kuluu-local-server-2'))
        self.assertEqual(two.PORTS['auth'], self.local.PORTS['auth'] + 20)
        ports = [port for module in slots for port in module.PORTS.values()]
        self.assertEqual(len(ports), len(set(ports)))
        self.assertFalse(set(ports) & set(provider.PORTS.values()))
        self.assertEqual(len({module.STAGE for module in slots}), len(slots))

    def test_a_held_slot_lease_exits_as_held(self):
        local = load_local_provider(1)
        held = mock.Mock(returncode=local.EXIT_LEASE_HELD)
        with mock.patch.object(local, 'lease_cli', return_value=held):
            with self.assertRaises(SystemExit) as raised:
                local.lease_acquire('me', '2h', '1m', '')
        self.assertEqual(raised.exception.code, local.EXIT_SLOT_HELD)

    def test_any_takes_the_first_free_slot(self):
        codes = iter([provider.EXIT_SLOT_HELD, provider.EXIT_SLOT_HELD, 0])
        seen = []

        idle = []

        def run(argv, env):
            if argv[2:] == ['lock', 'idle-reap']:
                idle.append((env['XI_LOCAL_SLOT'], len(seen)))
                return mock.Mock(returncode=0)
            seen.append((argv[2:], env['XI_LOCAL_SLOT']))
            return mock.Mock(returncode=next(codes))

        with mock.patch.object(provider.subprocess, 'run', run):
            with self.assertRaises(SystemExit) as raised:
                provider.local_dispatch(['any', 'lock', 'acquire', '--owner', 'me'])
        self.assertEqual(raised.exception.code, 0)
        self.assertEqual([slot for _, slot in seen], ['0', '1', '2'])
        self.assertEqual(seen[0][0], ['lock', 'acquire', '--owner', 'me'])
        # Every slot gets its idle check before the first acquire attempt.
        self.assertEqual(idle, [(str(n), 0) for n in range(provider.LOCAL_SLOTS)])

    def test_reap_without_a_slot_reaps_every_slot(self):
        seen = []

        def run(argv, env):
            seen.append(env['XI_LOCAL_SLOT'])
            return mock.Mock(returncode=0)

        with mock.patch.object(provider.subprocess, 'run', run):
            with self.assertRaises(SystemExit):
                provider.local_dispatch(['lock', 'reap'])
        self.assertEqual(seen, [str(n) for n in range(provider.LOCAL_SLOTS)])

    def test_release_needs_the_holder_and_removes_everything(self):
        self.stage.mkdir(parents=True)
        self.holder = 'other'
        with self.assertRaises(self.local.LockError):
            self.local.local_release(self.args)
        self.assertTrue(self.stage.exists())
        self.holder = 'me'
        self.local.local_release(self.args)
        self.assertEqual(self.calls, ['compose down', 'lease_release'])
        self.assertFalse(self.stage.exists())

    def test_reap_removes_only_a_stack_without_a_lease(self):
        self.local.local_reap(self.args)
        self.assertEqual(self.calls, [])
        self.stage.mkdir(parents=True)
        self.holder = 'other'
        self.local.local_reap(self.args)
        self.assertTrue(self.stage.exists())
        self.holder = None
        self.local.local_reap(self.args)
        self.assertEqual(self.calls, ['ensure_docker', 'compose down'])
        self.assertFalse(self.stage.exists())

    def test_reap_removes_containers_that_outlived_the_staging_root(self):
        self.present = True
        self.local.local_reap(self.args)
        self.assertEqual(self.calls, ['ensure_docker', 'compose down'])
        self.assertEqual(self.logged, [('stop', {'owner': '', 'idle_s': 0})])

    def test_the_local_lease_does_not_queue(self):
        seen = []
        local = load_local_provider()
        with mock.patch.object(local, 'lease_cli', lambda *a: seen.append(a) or argparse.Namespace(returncode=0)):
            local.lease_acquire('me', '2h', '1h', 'bead')
        self.assertEqual(seen, [('acquire', 'local-server', '--owner', 'me', '--ttl', '2h', '--note', 'bead')])


class WaitMap(unittest.TestCase):
    def test_since_is_passed_to_docker_logs(self):
        seen = []

        def fake(command, **k):
            seen.append(command)
            return argparse.Namespace(stdout='ready to work', stderr='')
        with mock.patch.object(provider.subprocess, 'run', fake):
            self.assertTrue(provider.wait_map(timeout=5, since='2026-01-01T00:00:00Z'))
        self.assertEqual(seen[0][:4], ['docker', 'logs', '--since', '2026-01-01T00:00:00Z'])


class RacecardFixtures(unittest.TestCase):
    """s2c 0x069 racecard fixtures and the event 210 overlay (docs/chocobo-racing-0x069-research-20261201.md)."""

    DOC = ROOT / 'docs/chocobo-racing-0x069-research-20261201.md'
    IDS = ['cr069-race', 'cr069-choco', 'cr069-sec0', 'cr069-sec1', 'cr069-result', 'cr069-end']

    def encode(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def doc_hex(self, name):
        text = self.DOC.read_text()
        match = re.search(name + r' data \(192 bytes\):\n\n```\n(.*?)```', text, re.S)
        return bytes.fromhex(match.group(1).replace('\n', ''))

    def test_every_packet_is_200_bytes_with_the_doc_header(self):
        for fixture_id in self.IDS:
            packet = self.encode(fixture_id)
            self.assertEqual((len(packet), packet[:2]), (200, bytes.fromhex('6964')), fixture_id)
            self.assertEqual(packet[2:4], bytes(2), fixture_id)

    def test_mode_index_length_match_the_doc_table(self):
        expected = {'cr069-race': (1, 0, 8), 'cr069-choco': (2, 0, 96), 'cr069-sec0': (3, 0, 192),
                    'cr069-sec1': (3, 16, 192), 'cr069-result': (4, 0, 4), 'cr069-end': (5, 0, 0)}
        for fixture_id, (mode, index, length) in expected.items():
            packet = self.encode(fixture_id)
            self.assertEqual((packet[4], packet[5], int.from_bytes(packet[6:8], 'little')),
                             (mode, index, length), fixture_id)

    def test_data_matches_the_doc(self):
        self.assertEqual(self.encode('cr069-race')[8:16], (8).to_bytes(4, 'little') + (0x80000000).to_bytes(4, 'little'))
        self.assertEqual(self.encode('cr069-choco')[8:104], bytes.fromhex('000000006060606000000000') * 8)
        self.assertEqual(self.encode('cr069-sec0')[8:200], self.doc_hex('cr069-sec0'))
        self.assertEqual(self.encode('cr069-sec1')[8:200], self.doc_hex('cr069-sec1'))
        self.assertEqual(self.encode('cr069-result')[8:12], bytes.fromhex('21436587'))
        self.assertEqual(self.encode('cr069-end')[8:], bytes(192))

    def test_sections_carry_positions_and_triggers(self):
        sections = self.encode('cr069-sec0')[8:] + self.encode('cr069-sec1')[8:]
        rows = [sections[i:i + 12] for i in range(0, len(sections), 12)]
        self.assertEqual(len(rows), 32)
        positions = bytes.fromhex('df9b5713')
        self.assertEqual(rows[0], bytes(4) + positions + bytes.fromhex('00000020'))
        for number, row in enumerate(rows[1:], 1):
            self.assertEqual(row[:8], positions * 2, number)
        triggers = {n: row[8:] for n, row in enumerate(rows) if row[8:] != bytes(4)}
        self.assertEqual(triggers, {0: bytes.fromhex('00000020'), 10: bytes.fromhex('01010001'),
                                    20: bytes.fromhex('80800000')})

    def test_overlay_is_registered_and_answers_the_update(self):
        item = provider.fixture(provider.load_registry(), 'cr069-event-210-update')
        self.assertEqual(item['kind'], 'event-overlay')
        self.assertEqual(item['zone']['id'], 70)
        self.assertNotIn('Laujaquetemps', item['overlay']['mount'])
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        self.assertIn('player:startEvent(210, 0, 0, 0, 0, 0, 0, 0, 0)', text)
        self.assertIn('player:updateEvent(0, 0, 0, 0, 0, 0, 0, reply)', text)
        self.assertIn('reply = -5', text)
        self.assertIn("'synR7'", text)
        self.assertTrue(item['probe_variant'] and item['trial_commands'])

    def test_metadata_and_staging(self):
        registry = provider.load_registry()
        for fixture_id in self.IDS + ['cr069-event-210-update']:
            item = provider.fixture(registry, fixture_id)
            self.assertIn('4cb22de1', item['layout_source'], fixture_id)
            self.assertIn('30261102_0', item['layout_source'], fixture_id)
            self.assertIn('chocobo-racing-0x069-research-20261201.md', item['layout_source'], fixture_id)
            self.assertIn('9055', item['expected_reference'], fixture_id)
            self.assertIn('9053', item['expected_reference'], fixture_id)
            self.assertEqual(item['staging']['zone'], 70)
        for fixture_id in self.IDS:
            self.assertIn('cr069-end last', provider.fixture(registry, fixture_id)['staging']['note'])

    def test_inject_lines_stay_within_the_gm_limit(self):
        registry = provider.load_registry()
        for pair in (self.IDS[:2], self.IDS[2:4], self.IDS[4:]):
            line, = provider.inject_command(registry, pair, 15)
            self.assertLessEqual(len(line.encode()), provider.GM_LINE_LIMIT, pair)
        lines = provider.inject_command(registry, self.IDS)
        self.assertEqual(lines[-1], '!inject synthetic/cr069-end.bin')
        self.assertEqual(len(lines), 6)


class TurnClipFixtures(unittest.TestCase):
    """Injected NPC that turns in place with a half-clip model (kuluu-next-w7xb)."""

    GAP = 'Motion stage loop count and half-clip mode (for example ROM/192/98.DAT main)'
    IDS = ['turnclip-0x00e-spawn-2712', 'turnclip-0x00e-dir32', 'turnclip-0x00e-dir0']

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_gap_routes_to_the_three_fixtures(self):
        registry = provider.load_registry()
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        self.assertIn(self.GAP, census)
        gap, = [g for g in registry['gaps'] if g['scenario'] == self.GAP]
        self.assertEqual(gap['fixtures'], self.IDS)
        for fixture_id in self.IDS:
            item = provider.fixture(registry, fixture_id)
            self.assertIn(self.GAP, item['census_gaps'])
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertEqual(item['staging']['zone'], 235)

    def test_spawn_carries_the_turn_model_and_a_free_actor_index(self):
        packet = self.packet(self.IDS[0])
        actor = int.from_bytes(packet[4:8], 'little')
        self.assertEqual(int.from_bytes(packet[8:10], 'little'), actor - 0x1000000 - 235 * 0x1000)
        self.assertGreater(actor - 0x1000000 - 235 * 0x1000, 441)
        self.assertEqual(packet[10], 0x1F)
        self.assertEqual(int.from_bytes(packet[0x30:0x32], 'little'), 0)
        self.assertEqual(int.from_bytes(packet[0x32:0x34], 'little'), 2712)

    def test_turns_change_only_the_facing_of_the_same_actor(self):
        spawn, left, back = (self.packet(i) for i in self.IDS)
        for turn in (left, back):
            self.assertEqual(turn[4:10], spawn[4:10])
            self.assertEqual(turn[10], 0x01)
            self.assertEqual(turn[12:24], spawn[12:24])
        self.assertEqual((spawn[11], left[11], back[11]), (0, 32, 0))


class FellowMarkerFixtures(unittest.TestCase):
    """Fellow speech, memory recall, fellow refusal and marker-class fixtures (survey-e1c4-zz72)."""

    GAPS = {
        'Adventuring Fellow: fellow speech lines from zone dialog personality groups': 'kuluu-next-43ya',
        "Ru'Lude Gardens memory recall menu: 'Fellow Points.' row (zone 243 dialog 12941)": 'kuluu-next-43ya',
        'Adventuring Fellow: party content refusal lines while a fellow is called (6403, 6633, 8004, 12385)': 'kuluu-next-43ya',
        'Gathering sparkle models: efon/efof/pop0/dead effect toggles and init rerun on in-place model change': 'kuluu-next-ak76',
        'Marker-class models hidden or untargetable at entity status 2 or 7': 'kuluu-next-ak76',
    }

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_gaps_route_to_labelled_fixtures_with_exact_census_strings(self):
        registry = provider.load_registry()
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        gaps = {g['scenario']: g for g in registry['gaps']}
        for scenario, bundle in self.GAPS.items():
            self.assertIn(scenario, census)
            gap = gaps[scenario]
            for fixture_id in gap.get('fixtures', [gap.get('fixture')]):
                item = provider.fixture(registry, fixture_id)
                self.assertIn(scenario, item['census_gaps'], fixture_id)
                self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)', fixture_id)
                self.assertTrue(item.get('probe_variant') and item.get('expected_reference'), fixture_id)
                if item['kind'] == 'packet-injection':
                    self.assertEqual(item['lock_bundle'], bundle, fixture_id)

    def test_marker_updates_use_the_decoder_look_offsets(self):
        # Look kind u16 at packet 0x30, model u16 at 0x32, status u8 at 0x20 (entity.rs body offsets + 4).
        for fixture_id, kind, model, status in (
                ('marker-gate-0x00e-std-2423-s0', 0, 2423, 0), ('marker-gate-0x00e-std-2423-s2', 0, 2423, 2),
                ('marker-gate-0x00e-std-2423-s3', 0, 2423, 3), ('marker-gate-0x00e-std-2423-s7', 0, 2423, 7),
                ('marker-gate-0x00e-kind6-2423-s0', 6, 2423, 0), ('marker-gate-0x00e-std-1336-s0', 0, 1336, 0),
                ('marker-gate-0x00e-std-52-s0', 0, 52, 0), ('sparkle-0x00e-2424-s0', 0, 2424, 0),
                ('sparkle-0x00e-2422-s0', 0, 2422, 0)):
            packet = self.packet(fixture_id)
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x00E)
            self.assertEqual(int.from_bytes(packet[4:8], 'little'), 16929269)
            self.assertEqual(int.from_bytes(packet[8:10], 'little'), 16929269 - 0x1000000 - 37 * 0x1000)
            self.assertEqual(packet[10] & 0x12, 0x12, fixture_id)
            self.assertEqual(int.from_bytes(packet[0x30:0x32], 'little'), kind, fixture_id)
            self.assertEqual(int.from_bytes(packet[0x32:0x34], 'little'), model, fixture_id)
            self.assertEqual(packet[0x20], status, fixture_id)
        self.assertEqual(self.packet('sparkle-0x00e-2423-anim1')[0x1F], 1)
        self.assertEqual(self.packet('sparkle-0x00e-2423-sub1')[0x2A], 1)
        self.assertEqual(self.packet('sparkle-0x00e-despawn')[10], 0x20)

    def test_sparkle_wpos_modes_set_the_spawn_byte_on_the_marker(self):
        # s2c 0x05B: id at 0x10, index at 0x14, Mode at 0x16 (survey-67d9-w26).
        marker = self.packet('marker-gate-0x00e-std-2423-s0')
        for fixture_id, mode in (('sparkle-0x05b-2423-mode3', 3), ('sparkle-0x05b-2423-mode6', 6)):
            packet = self.packet(fixture_id)
            self.assertEqual(len(packet), 28, fixture_id)
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x05B, fixture_id)
            self.assertEqual(packet[0x10:0x14], marker[4:8], fixture_id)
            self.assertEqual(packet[0x14:0x16], marker[8:10], fixture_id)
            self.assertEqual(packet[0x16], mode, fixture_id)

    def test_fellow_spawn_is_an_equipped_long_name_dynamic_entity(self):
        packet = self.packet('fellow-0x00e-spawn-zone102')
        actor = int.from_bytes(packet[4:8], 'little')
        self.assertEqual(int.from_bytes(packet[8:10], 'little'), actor - 0x1000000 - 102 * 0x1000)
        self.assertGreaterEqual(int.from_bytes(packet[8:10], 'little'), 0x700)
        self.assertEqual(packet[10], 0x57)
        self.assertEqual(packet[0x18], 0x01)
        self.assertEqual(int.from_bytes(packet[0x30:0x32], 'little'), 1)
        self.assertGreater(len(packet), 0x48)
        self.assertEqual(packet[0x44:0x44 + 12], b'Synthfellow\0')
        for fixture_id, mes_num in (('fellow-speech-0x036-6574', 6574), ('fellow-speech-0x036-6574-type2', 6574),
                                    ('fellow-speech-0x036-6587', 6587), ('fellow-speech-0x036-6424', 6424),
                                    ('fellow-speech-0x043-6574', 6574), ('fellow-speech-0x027-6573-choice1', 6573)):
            speech = self.packet(fixture_id)
            self.assertEqual(int.from_bytes(speech[4:8], 'little'), actor, fixture_id)
            self.assertEqual(speech[8:10], packet[8:10], fixture_id)
            self.assertEqual(int.from_bytes(speech[10:12], 'little'), mes_num, fixture_id)
        self.assertEqual(self.packet('fellow-speech-0x036-6574-type2')[12], 2)
        self.assertEqual(self.packet('fellow-speech-0x043-6574')[16:28], b'Synthfellow\0')
        self.assertEqual(int.from_bytes(self.packet('fellow-speech-0x027-6573-choice1')[16:20], 'little'), 1)

    def test_refusal_lines_use_the_zone_102_indices(self):
        for index in (6403, 6633, 8004, 12385):
            packet = self.packet(f'zone-msg-fellow-refusal-102-{index}')
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x02A)
            self.assertEqual(int.from_bytes(packet[26:28], 'little'), 0x8000 + index)

    def test_archanne_overlay_starts_only_event_10007(self):
        text = (provider.PROVIDER / 'fixtures/archanne-memory-recall-10007/Archanne.lua').read_text()
        self.assertEqual(set(re.findall(r'e = (\d+)', text)), {'10007'})
        self.assertIn('local first = 17772665', text)
        # Preset 1 keeps only row 0 (Nothing) and row 5 (Fellow Points.) of menu 12941 (param 2).
        talk = FellowAndGardenFixtures.rows(text, 'talk')
        self.assertEqual(talk[0][1][2] & 0xFFFFFFFF, 0xFFFFFFFE & ~(1 << 5))
        self.assertEqual(talk[2][1][2], 1 << 5)



class CrowdPackets(unittest.TestCase):
    def test_spawn_layout_matches_the_decoder_offsets(self):
        packet = provider.encode_crowd_pc(3, center=(10.0, 2.0, -20.0))
        self.assertEqual(len(packet), 124)
        self.assertEqual(int.from_bytes(packet[:2], 'little'), 0x00D | 31 << 9)
        self.assertEqual(int.from_bytes(packet[4:8], 'little'), 900003)
        self.assertEqual(int.from_bytes(packet[8:10], 'little'), 0x603)
        self.assertEqual(packet[10], 0x1F)
        x, z, y = struct.unpack_from('<fff', packet, 12)
        self.assertEqual(y, 2.0)  # the wire stores x, z, y
        self.assertAlmostEqual(math.hypot(x - 10.0, z + 20.0), 1.5 * math.sqrt(4), places=3)
        self.assertEqual(packet[30], 100)
        self.assertEqual(packet[90:106], b'Crowd004'.ljust(16, b'\0'))

    def test_look_slots_are_tagged_and_vary(self):
        looks = {provider.crowd_look(n) for n in range(48)}
        self.assertEqual(len(looks), 48)
        for n in range(48):
            slots = struct.unpack('<9H', provider.crowd_look(n))
            self.assertEqual([s >> 12 for s in slots], list(range(9)))
            self.assertEqual((slots[0] >> 8) & 0xF, n % 8 + 1)

    def test_members_are_distinct_actors_and_positions(self):
        packets = [provider.encode_crowd_pc(n) for n in range(60)]
        self.assertEqual(len({p[4:10] for p in packets}), 60)
        self.assertEqual(len({p[12:24] for p in packets}), 60)

    def test_despawn_clears_only_the_actor_flag(self):
        packet = provider.encode_crowd_pc(5, despawn=True)
        self.assertEqual(packet[10], 0x20)
        self.assertEqual(packet[4:10], provider.encode_crowd_pc(5)[4:10])
        self.assertEqual(packet[12:], bytes(112))

    def test_rejects_an_index_outside_the_pc_range(self):
        with self.assertRaises(ValueError):
            provider.encode_crowd_pc(256)
        with self.assertRaises(ValueError):
            provider.encode_crowd_pc(0, index_base=0x6FF + 1)

    def test_command_writes_files_and_the_inject_lines_fit(self):
        with tempfile.TemporaryDirectory() as tmp:
            args = argparse.Namespace(count=40, center=[1.0, 0.0, 2.0], spacing=1.5, id_base=900000,
                                      index_base=0x600, out=tmp)
            provider.cmd_crowd(args)
            self.assertEqual(len(list(Path(tmp).glob('c*.bin'))), 40)
            self.assertEqual(len(list(Path(tmp).glob('d*.bin'))), 40)
            self.assertEqual((Path(tmp) / 'c40.bin').stat().st_size, 124 + 4)
        for line in provider.crowd_inject_lines(40):
            self.assertLessEqual(len(line.encode()), provider.GM_LINE_LIMIT)

class FishingFixtures(unittest.TestCase):
    """Fishing 0x115 fight and 0x037 hook-timer fixtures of kuluu-next-dwfc.2.6 (survey-f8a8-w75)."""

    FIGHT_GAP = 'Fight arrow scoring on the November pin: stamina arithmetic and wrong-direction penalty with a known 0x115'
    HOOK_GAP = 'Hook delay: s2c 0x037 status 56 timer above 255 or with the high byte set'

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_0x115_fight_layout_follows_the_lsb_struct(self):
        data = self.packet('fishing-0x115-fight-known')
        self.assertEqual(len(data), 24)
        self.assertEqual(int.from_bytes(data[0:2], 'little'), 0x115 | 6 << 9)
        words = [int.from_bytes(data[o:o + 2], 'little') for o in range(4, 18, 2)]
        self.assertEqual(words, [1000, 4, 128, 5, 200, 100, 30])
        self.assertEqual(data[18:20], bytes(2))
        self.assertEqual(int.from_bytes(data[20:24], 'little'), 0)
        golden = self.packet('fishing-0x115-fight-golden-intuition100')
        self.assertEqual(int.from_bytes(golden[20:24], 'little'), 100)
        self.assertEqual(golden[:20], data[:20])

    def test_0x115_values_render_with_set(self):
        recipe = provider.fixture(provider.load_registry(), 'fishing-0x115-fight-known')['packet']
        patches = [provider.parse_patch(text) for text in ('0x04:u16=500', '0x14:u32=7')]
        data = provider.render_packet(recipe, patches)
        self.assertEqual(int.from_bytes(data[4:6], 'little'), 500)
        self.assertEqual(int.from_bytes(data[20:24], 'little'), 7)
        self.assertEqual(provider.injection_file(data)[24:], bytes(4))

    def test_0x037_hook_timer_is_u16_at_0x4a_and_neutral(self):
        timer = self.packet('fishing-0x037-hook-timer')
        idle = self.packet('fishing-0x037-hook-idle')
        self.assertEqual(len(timer), 96)
        self.assertEqual((timer[0x30], int.from_bytes(timer[0x4A:0x4C], 'little')), (56, 300))
        self.assertEqual(timer[0x4A:0x4C], bytes([0x2C, 0x01]))
        self.assertEqual((idle[0x30], int.from_bytes(idle[0x4A:0x4C], 'little')), (0, 0))
        self.assertEqual(timer[4:36], b'\xff' * 32)
        self.assertEqual(timer[0x2E], 0)
        self.assertEqual(int.from_bytes(timer[0x34:0x38], 'little'), 0)

    def test_0x037_hook_timer_keeps_the_captured_base(self):
        recipe = provider.fixture(provider.load_registry(), 'fishing-0x037-hook-timer')['packet']
        capture = bytearray(96)
        capture[0:2] = (0x037 | 24 << 9).to_bytes(2, 'little')
        capture[0x2E] = 0xA6
        capture[0x34:0x38] = (0x80000000 | 3 << 21).to_bytes(4, 'little')
        data = provider.render_packet(recipe, [provider.parse_patch('0x24:u32=9'), provider.parse_patch('0x4A:u16=264')],
                                      provider.parse_base(capture.hex() + '0000', recipe))
        self.assertEqual((data[0x30], int.from_bytes(data[0x4A:0x4C], 'little')), (56, 264))
        self.assertEqual(data[0x2E], 0xA6)
        self.assertEqual(int.from_bytes(data[0x34:0x38], 'little'), 0x80000000 | 3 << 21)
        self.assertEqual(data[4:8], bytes(4), 'non-probe recipe fields must not overwrite the capture')

    def test_fixtures_are_labelled_and_linked_to_the_gaps(self):
        registry = provider.load_registry()
        gaps = {g['scenario']: g for g in registry['gaps']}
        for fixture_id, gap_name in (('fishing-0x115-fight-known', self.FIGHT_GAP),
                                     ('fishing-0x115-fight-golden-intuition100', self.FIGHT_GAP),
                                     ('fishing-0x037-hook-timer', self.HOOK_GAP),
                                     ('fishing-0x037-hook-idle', self.HOOK_GAP)):
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['census_gaps'], [gap_name])
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertEqual(item['lock_bundle'], 'kuluu-next-4y3c')
            self.assertEqual(item['owner_bead'], 'kuluu-next-dwfc.2.6')
            self.assertTrue(item['layout_source'] and item['probe_variant'] and item['limits'])
            gap = gaps[gap_name]
            self.assertIn(fixture_id, [gap['fixture'], *gap['also_fixtures']])
        self.assertIn('LSB 76de4fbc', provider.fixture(registry, 'fishing-0x115-fight-known')['layout_source'])
        self.assertIn('ignored', provider.fixture(registry, 'fishing-0x115-fight-known')['limits'])

    def test_serve_fixtures_give_the_server_0x115_the_known_fields(self):
        # kuluu-next-dwfc.2.7: the fish-fight module copies these bytes into the server's own 0x115.
        registry = provider.load_registry()
        gap = {g['scenario']: g for g in registry['gaps']}[self.FIGHT_GAP]
        for serve_id, inject_id in (('fishing-0x115-fight-serve-known', 'fishing-0x115-fight-known'),
                                    ('fishing-0x115-fight-serve-golden-intuition100',
                                     'fishing-0x115-fight-golden-intuition100')):
            item = provider.fixture(registry, serve_id)
            self.assertEqual((item['kind'], item['shim'], item['owner_bead']),
                             ('packet-serve', 'fish-fight', 'kuluu-next-dwfc.2.7'))
            self.assertEqual(self.packet(serve_id), self.packet(inject_id))
            self.assertEqual(item['census_gaps'], [self.FIGHT_GAP])
            self.assertIn(serve_id, gap['also_fixtures'])
            self.assertEqual(provider.injection_file(self.packet(serve_id))[1] & ~1, 12, 'module size check')
        golden = self.packet('fishing-0x115-fight-serve-golden-intuition100')
        self.assertEqual(int.from_bytes(golden[20:24], 'little'), 100)
        self.assertGreaterEqual(100, 2 * 50, 'above two intuition draws of 1 to 50')

    def test_fish_fight_shim_enable_and_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / 'packets').mkdir()
            (stage / 'manifest.json').write_text(json.dumps({'shim_image': 'xi-survey-shim:test'}))
            args = argparse.Namespace(owner='me', code=None, fixture='fishing-0x115-fight-serve-known')
            with mock.patch.object(provider, 'STAGE', stage), \
                    mock.patch.object(provider, 'require_holder', return_value=True), \
                    redirect_stdout(io.StringIO()):
                provider.shim_enable(args)
                args.fixture = 'fishing-0x115-fight-serve-golden-intuition100'
                provider.shim_enable(args)
                self.assertEqual((stage / 'packets/fish-fight.cfg').read_text(),
                                 'fishing-0x115-fight-serve-golden-intuition100.bin\n', 'one fight fixture at a time')
                provider.clear_overlays()
                self.assertFalse((stage / 'packets/fish-fight.cfg').exists(), 'lock release removes the shim')
                with self.assertRaises(SystemExit):
                    provider.shim_enable(argparse.Namespace(owner='me', code=None, fixture='fishing-0x115-fight-known'))


class DoorAndStyleLockFixtures(unittest.TestCase):
    """Promyvion-Holla _0g1 door and s2c 0x11B Style Lock fixtures (kuluu-next-dwfc.4.16, kuluu-next-vxne.45)."""

    DOOR_GAP = 'Effect stop (0x2D) on a live generator or haze field'
    LOCK_GAP = 'Style Lock: server-initiated automatic unlock after an equipment-removal attack (s2c 0x11B)'
    DOOR_PACKETS = {'promyvion-door-0g1-0x00e-open-8': 8, 'promyvion-door-0g1-0x00e-close-9': 9}
    LOCK_PACKETS = {'style-lock-0x11b-unlock-0': 0, 'style-lock-0x11b-lock-1': 1}

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_gaps_route_to_labelled_fixtures_and_bundles(self):
        registry = provider.load_registry()
        census = {g['scenario']: g for g in census_gaps_store.load(root=ROOT)['gaps']}
        gaps = {g['scenario']: g for g in registry['gaps']}
        # `needs` names the real blocker, never a bundle. The door gap was scored and carries no `needs`
        # now; its fixtures still mount under the sgqb lock bundle.
        for scenario, bundle, needs, ids in (
                (self.DOOR_GAP, 'kuluu-next-sgqb', None,
                 ['promyvion-door-0g1-open-close-exec', *self.DOOR_PACKETS]),
                (self.LOCK_GAP, 'kuluu-next-ak76', 'kuluu-next-ak76', list(self.LOCK_PACKETS))):
            self.assertEqual(census[scenario].get('needs'), needs)
            self.assertEqual([gaps[scenario]['fixture'], *gaps[scenario]['also_fixtures']], ids)
            for fixture_id in ids:
                item = provider.fixture(registry, fixture_id)
                self.assertEqual(item['census_gaps'], [scenario])
                self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
                self.assertEqual(item['lock_bundle'], bundle)
                self.assertTrue(item['layout_source'] and item['probe_variant'] and item['expected_reference'])

    def test_door_packets_address_the_published_door_actor(self):
        for fixture_id, animation in self.DOOR_PACKETS.items():
            data = self.packet(fixture_id)
            actor = int.from_bytes(data[4:8], 'little')
            self.assertEqual(actor, 16843054)
            self.assertEqual(int.from_bytes(data[8:10], 'little'), actor - 0x1000000 - 16 * 0x1000)
            self.assertEqual(data[31], animation)
            self.assertEqual(int.from_bytes(data[0x30:0x32], 'little'), 2)
            self.assertEqual(data[0x34:0x38], b'_0g1')
            self.assertEqual(int.from_bytes(data[0x34:0x38], 'little'), 828846175)

    def test_door_exec_commands_parse_as_lua(self):
        lua = require_lua(self)
        item = provider.fixture(provider.load_registry(), 'promyvion-door-0g1-open-close-exec')
        snippets = [c[len('!exec '):].split('  (')[0] for c in item['commands'] if c.startswith('!exec ')]
        self.assertEqual(len(snippets), 2)
        self.assertIn('GetNPCByID(16843054):openDoor(20)', snippets)
        check = ''.join(f'assert(loadstring({json.dumps(s)})) ' for s in snippets)
        done = subprocess.run([*lua, '-e', check], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_style_lock_packet_is_the_8_byte_0x11b_with_state_at_4(self):
        for fixture_id, state in self.LOCK_PACKETS.items():
            data = self.packet(fixture_id)
            self.assertEqual(len(data), 8)
            self.assertEqual(data[0], 0x1B)
            self.assertEqual(data[1] & 1, 1, 'opcode bit 8')
            self.assertEqual(data[4], state)
            self.assertEqual(data[5:], bytes(3))
            self.assertEqual(data[1] >> 1, 2)


class W17Fixtures(unittest.TestCase):
    """Breakga mob cast, Trust Ascension registration reply, Vana'Bout removal reply, header icon T7 (kuluu-next-ak76)."""

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    @staticmethod
    def unpack(data, offset, width):
        """Read bits low bit first, like unpackBitsBE in LSB src/common/utils.cpp."""
        return sum((data[(offset + i) >> 3] >> ((offset + i) & 7) & 1) << i for i in range(width))

    def test_breakga_0x028_follows_the_lsb_pack_order(self):
        data = self.packet('breakga-0x028-mob-cast')
        self.assertEqual(len(data), 36)
        self.assertEqual(int.from_bytes(data[0:2], 'little'), 0x028 | 9 << 9)
        self.assertEqual(data[4], 35, 'workSize = ceil(273 / 8)')
        u = lambda offset, width: self.unpack(data, offset, width)
        self.assertEqual(u(72, 6), 1, 'target count')
        self.assertEqual(u(82, 4), 4, 'cmd_no magic finish')
        self.assertEqual(u(86, 32), 365, 'Breakga')
        self.assertEqual(u(182, 4), 1, 'result count')
        self.assertEqual(u(186, 3), 0, 'resolution hit')
        self.assertEqual(u(191, 12), 271, 'spell animation')
        self.assertEqual(u(230, 10), 236, 'message')
        self.assertEqual(u(271, 1) | u(272, 1), 0, 'no proc or reaction block')

    def test_render_field_patches_caster_and_target_bits(self):
        recipe = provider.fixture(provider.load_registry(), 'breakga-0x028-mob-cast')['packet']
        fields = [provider.parse_field('40:32=0x1000e'), provider.parse_field('150:32=0x1000f')]
        data = provider.render_packet(recipe, [], fields=fields)
        self.assertEqual(self.unpack(data, 40, 32), 0x1000e)
        self.assertEqual(self.unpack(data, 150, 32), 0x1000f)
        self.assertEqual(self.unpack(data, 86, 32), 365, 'neighbouring fields stay')
        self.assertEqual(self.unpack(data, 182, 4), 1)
        for bad in ('40=1', '40:3=8', '40:0=0', '-1:8=1'):
            with self.assertRaises(SystemExit):
                provider.parse_field(bad)
        with self.assertRaises(SystemExit):
            provider.render_packet(recipe, [], fields=[(280, 32, 1)])
        with self.assertRaises(SystemExit):
            provider.render_packet(recipe, [], fields=[(8, 8, 1)])

    def test_trust_ascension_reply_changes_only_the_equipped_list(self):
        base = self.packet('trust-ascension-celestite-0x08f')
        after = self.packet('trust-ascension-celestite-0x08f-after-register')
        self.assertEqual(len(after), 176)
        self.assertEqual(after[66:68], bytes([2, 4]))
        self.assertEqual(after[:66], base[:66])
        self.assertEqual(after[68:], base[68:])
        item = provider.fixture(provider.load_registry(), 'trust-ascension-celestite-0x08f-after-register')
        self.assertIn('char_points SET alter_ego_points', item['staging']['sql'])
        self.assertIn('alter_ego_points', (resolve('build/lsb-server', ROOT) / 'sql/char_points.sql').read_text())

    def test_vanabout_removal_reply_clears_slot_43_only(self):
        base = self.packet('roe-activelog-0x111-slots-43-62')
        after = self.packet('roe-activelog-0x111-vanabout-removed-slot43')
        self.assertEqual(len(after), 260)
        self.assertEqual(int.from_bytes(base[4 + 43 * 4:8 + 43 * 4], 'little') & 0xFFF, 2987)
        self.assertEqual(after[4 + 43 * 4:8 + 43 * 4], bytes(4))
        self.assertEqual(after[:4 + 43 * 4], base[:4 + 43 * 4])
        self.assertEqual(after[8 + 43 * 4:], base[8 + 43 * 4:])
        # LSB answers c2s 0x10D with s2c 0x111, then 0x110.
        text = (LSB_SOURCE / 'src/map/packets/c2s/0x10d_roe_remove.cpp').read_text()
        self.assertIn('DelEminenceRecord', text)
        self.assertIn('GP_SERV_COMMAND_UNITY', text)

    def test_header_icon_t7_sets_gm_icon_and_new_adventurer_bits(self):
        registry = provider.load_registry()
        recipe = provider.fixture(registry, 'header-icon-0x037-self-t7')['packet']
        data = provider.render_packet(recipe, [provider.parse_patch('0x24:u32=0x1000e')])
        self.assertEqual(int.from_bytes(data[0:2], 'little'), 0x037 | 24 << 9)
        self.assertEqual(int.from_bytes(data[0x24:0x28], 'little'), 0x1000e)
        self.assertEqual(int.from_bytes(data[0x2C:0x30], 'little') >> 31, 1)
        self.assertEqual(data[0x38] >> 3 & 1, 1)
        self.assertEqual(data[0x38] >> 2 & 1, 0, 'silence (GM-hide) bit stays clear')
        capture = bytearray(96)
        capture[0:2] = data[0:2]
        capture[0x2C:0x30] = (0x00000123).to_bytes(4, 'little')
        capture[0x38:0x3C] = (0x01000010).to_bytes(4, 'little')
        out = provider.render_packet(recipe, [], bytes(capture))
        self.assertEqual(int.from_bytes(out[0x2C:0x30], 'little'), 0x80000123)
        self.assertEqual(int.from_bytes(out[0x38:0x3C], 'little'), 0x01000018)
        header = (LSB_SOURCE / 'src/map/packets/char_status.cpp').read_text()
        self.assertIn('uint32_t GmIconFlag : 1;', header)
        self.assertIn('uint32_t NewCharacterFlag : 1;', header)

    def test_new_fixtures_are_labelled_and_in_bundle(self):
        registry = provider.load_registry()
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        for fixture_id in ('breakga-0x028-mob-cast', 'trust-ascension-celestite-0x08f-after-register',
                           'roe-activelog-0x111-vanabout-removed-slot43', 'header-icon-0x037-self-t7'):
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['lock_bundle'], 'kuluu-next-ak76')
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
            self.assertTrue(set(item['census_gaps']) <= census, fixture_id)



class SurveyW13LockFixtures(unittest.TestCase):
    """Fixtures of kuluu-next-f6s0.27.2.23, .29.19 and .27.78 (survey-5ef9-w13)."""

    def packet(self, fixture_id):
        return provider.encode_packet(provider.fixture(provider.load_registry(), fixture_id)['packet'])

    def test_npc_allegiance_sets_only_the_flags3_team_byte(self):
        for value in (0, 2, 3, 4, 5, 6):
            packet = self.packet(f'npc-allegiance-0x00e-ceraule-a{value}')
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x00E)
            self.assertEqual(int.from_bytes(packet[4:8], 'little'), 17719297)
            self.assertEqual(int.from_bytes(packet[8:10], 'little'), 17719297 - 0x1000000 - 230 * 0x1000)
            self.assertEqual(packet[10], 0x05)
            flags3 = int.from_bytes(packet[40:44], 'little')
            self.assertEqual(flags3, value << 8)
            self.assertEqual(struct.unpack('<fff', packet[12:24]), struct.unpack('<fff', struct.pack('<fff', -86.077, 1.999, -34.793)))

    def test_fishing_result_statuses_and_gap_routes(self):
        registry = provider.load_registry()
        for status, tag in ((58, 'caught'), (59, 'rod-break'), (60, 'line-break'), (61, 'monster'), (62, 'stop')):
            packet = self.packet(f'fishing-0x037-result-{status}-{tag}')
            self.assertEqual(packet[48], status)
            self.assertEqual(int.from_bytes(packet[74:76], 'little'), 0)
        gap, = (g for g in registry['gaps'] if g['scenario'].startswith('Release delay for rod break'))
        self.assertEqual(len([gap['fixture'], *gap['also_fixtures']]), 5)

    def test_new_fixtures_are_labelled_and_bundled(self):
        registry = provider.load_registry()
        ids = ('michaela-trophy-trade-staging', *(f'npc-allegiance-0x00e-ceraule-a{v}' for v in (0, 2, 3, 4, 5, 6)),
               *(f['id'] for f in registry['fixtures'] if f['id'].startswith('fishing-0x037-result-')))
        for fixture_id in ids:
            item = provider.fixture(registry, fixture_id)
            self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)', fixture_id)
            self.assertTrue(item['lock_bundle'], fixture_id)
            self.assertTrue(item.get('expected_reference') or item.get('limits'), fixture_id)

    def test_michaela_trophy_ids_match_item_basic(self):
        text = (provider.PROVIDER / 'fixtures/michaela-talk-404-405/Michaela.lua').read_text()
        sql = (ROOT / 'vendor/server/sql/item_basic.sql').read_text()
        for item_id, name in ((303, 'crystal_stakes_gold_cup'), (304, 'crystal_stakes_mythril_cup'), (305, 'crystal_stakes_bronze_cup'),
                              (307, 'mythril_trophy'), (308, 'bronze_trophy'), (375, 'cs_gold_stand'), (376, 'cs_mythril_stand'),
                              (377, 'cs_bronze_stand')):
            self.assertIn(f'[{item_id}] = true', text)
            self.assertIn(f"VALUES ({item_id},0,'{name}'", sql)


class SurveyR2Fixtures(unittest.TestCase):
    """Adoulin box placement command and Chacharoon result-scene presets (survey-131d-r2)."""

    def test_adoulin_box_command_is_mounted_beside_the_npc_overlay(self):
        item = provider.fixture(provider.load_registry(), 'adoulin-nm-box-ceizak-5005')
        mounts = {o['mount'] for o in item['overlays']}
        self.assertIn('/server/scripts/commands/synadoulinbox.lua', mounts)
        self.assertIn('/server/scripts/zones/Ceizak_Battlegrounds/npcs/NPC[1e5].lua', mounts)
        for o in item['overlays']:
            self.assertTrue((provider.PROVIDER / o['file']).is_file())
        text = (provider.PROVIDER / 'fixtures/adoulin-nm-box-ceizak-5005/synadoulinbox.lua').read_text()
        for needle in ('Not LSB-produced behaviour', '17846757', 'addItem(ORVAIL_BOX_KEY', 'ORVAIL_BOX_KEY = 1065',
                       'xi.status.NORMAL', 'xi.status.DISAPPEAR', 'BOX_MODEL = 969'):
            self.assertIn(needle, text)
        self.assertLess(text.index('box:setModelId(BOX_MODEL)'), text.index('box:setStatus(xi.status.NORMAL)'))

    def test_chacharoon_scene_presets_match_the_overlay(self):
        item = provider.fixture(provider.load_registry(), 'mog-garden-chacharoon-1075')
        events = [p['e']['Chacharoon'] for p in item['presets']['talk']]
        self.assertEqual(events[5:], [2047, 2048, 2050, 2051, 2052, 2055, 2056, 2057, 2058, 2059, 2061, 2066, 2074])
        self.assertEqual([p['n'] for p in item['presets']['talk']], list(range(1, len(events) + 1)))
        text = (provider.PROVIDER / item['overlays'][0]['file']).read_text()
        self.assertEqual([int(e) for e in re.findall(r'\{ e = (\d+), p =', text)][:len(events)], events)


class FishingMonsterDbFixture(unittest.TestCase):
    """West Ronfaure fishing_mob staging recipe (kuluu-next-de0d, survey-131d-r15)."""

    ID = 'fishing-monster-db-selbina-248'

    def item(self):
        return provider.fixture(provider.load_registry(), self.ID)

    def test_fixture_is_a_labelled_gm_command_in_the_fishing_bundle(self):
        item = self.item()
        self.assertEqual((item['kind'], item['zone']['id'], item['owner_bead']), ('gm-command', 100, 'kuluu-next-f6s0.29.19'))
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        census = {g['scenario'] for g in census_gaps_store.load(root=ROOT)['gaps']}
        for scenario in item['census_gaps']:
            self.assertIn(scenario, census)

    def test_recipe_updates_a_stock_fished_row_inside_the_zone_range(self):
        commands = self.item()['commands']
        self.assertFalse([c for c in commands if '"INSERT INTO' in c])
        updates = [c for c in commands if '"UPDATE fishing_mob' in c]
        self.assertEqual(len(updates), 2)
        zone_first = 16777216 + 100 * 4096
        self.assertTrue(zone_first <= 17186819 <= zone_first + 1023)
        for statement in updates:
            self.assertIn('mobid=17186819', statement)

    def test_recipe_restarts_the_map_and_reverts_the_update(self):
        text = ' '.join(self.item()['commands'])
        self.assertIn('restart map', text)
        self.assertIn('UPDATE fishing_mob SET rarity=1000, areaid=0 WHERE mobid=17186819', text)

    def test_commands_never_touch_the_shared_trial_database(self):
        for command in self.item()['commands']:
            if 'synthetic_provider.py' in command:
                self.assertIn('synthetic_provider.py local N sql', command)


class FishingStageHelper(unittest.TestCase):
    """fishing-stage SQL builder and row parser (kuluu-next-f6s0.29.19)."""

    def test_apply_forces_rare_and_area(self):
        self.assertEqual(provider.fishing_stage_statements('apply', 17186819),
                         ['UPDATE fishing_mob SET rarity=60000, areaid=1 WHERE mobid=17186819;'])

    def test_revert_defaults_to_stock_and_accepts_saved_values(self):
        self.assertEqual(provider.fishing_stage_statements('revert', 17186819),
                         ['UPDATE fishing_mob SET rarity=1000, areaid=0 WHERE mobid=17186819;'])
        self.assertIn('rarity=500, areaid=2', provider.fishing_stage_statements('revert', 17186819, 500, 2)[0])

    def test_rejects_bad_input(self):
        for args in (('apply', 5), ('apply', 17186819, 70000), ('apply', 17186819, 1, 300), ('x', 17186819)):
            with self.assertRaises(ValueError):
                provider.fishing_stage_statements(*args)

    def test_zone_range_and_row_parse(self):
        self.assertEqual(provider.fishing_zone_range(17186819), 100)
        self.assertEqual(provider.parse_fishing_row('rarity\tareaid\n1000\t0\n'), (1000, 0))
        self.assertIsNone(provider.parse_fishing_row(''))

    def test_dry_run_prints_sql_and_restart_without_running(self):
        args = argparse.Namespace(mode='apply', mobid=17186819, dry_run=True, no_restart=False, stock=False)
        out = io.StringIO()
        with mock.patch.object(provider, 'private_sql') as sql, redirect_stdout(out):
            provider.cmd_fishing_stage(args)
        sql.assert_not_called()
        self.assertIn('rarity=60000', out.getvalue())
        self.assertIn('restart map', out.getvalue())

    def test_apply_saves_original_and_revert_restores_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / 'private').mkdir()
            calls = []

            def fake_sql(statement, capture=False):
                calls.append(statement)
                return mock.Mock(stdout='700\t3\n')

            with mock.patch.object(provider, 'STAGE', stage), mock.patch.object(provider, 'LOCAL', True), \
                    mock.patch.object(provider, 'PROJECT', 'xi-local'), \
                    mock.patch.object(provider, 'private_sql', fake_sql), \
                    mock.patch.object(provider, 'compose') as compose, redirect_stdout(io.StringIO()):
                make = lambda mode: argparse.Namespace(mode=mode, mobid=17186819, dry_run=False, no_restart=False, stock=False)
                provider.cmd_fishing_stage(make('apply'))
                provider.cmd_fishing_stage(make('revert'))
            self.assertIn('rarity=60000, areaid=1', calls[1])
            self.assertIn('rarity=700, areaid=3', calls[2])
            self.assertEqual(compose.call_count, 2)
            self.assertFalse((stage / 'private' / 'fishing-mob-17186819.json').exists())



class FishingResultFixture(unittest.TestCase):
    """fishing-stage monster, rodbreak and prep targets, and the fishing_fixture builders."""

    MOBS = ('mobid\tlog\tquest\tnm\tnm_flags\trarity\tareaid\tranking\tlevel\tquest_only\trequired_baitid\t'
            'alternative_baitid\tmin_respawn\tmax_respawn\n'
            '17186817\t255\t255\t0\t0\t1000\t0\t10\t10\t0\t0\t0\t0\t0\n'
            '17186819\t255\t255\t0\t0\t1000\t0\t10\t30\t0\t0\t0\t0\t0\n')

    def args(self, mode, target, **extra):
        values = dict(mode=mode, target=target, mobid=17186819, dry_run=False, no_restart=False, stock=False,
                      char=['Surveynat'], zone=100, quest='0:254', mob_level=10, bait=17396, rod=17391, free=10,
                      spare_stacks=2, spare_rods=3)
        values.update(extra)
        return argparse.Namespace(**values)

    def run_local(self, stage, args, fake_sql, project='xi-local-2'):
        out = io.StringIO()
        with mock.patch.object(provider, 'STAGE', stage), mock.patch.object(provider, 'LOCAL', True), \
                mock.patch.object(provider, 'PROJECT', project), \
                mock.patch.object(provider, 'private_sql', fake_sql), \
                mock.patch.object(provider, 'compose') as compose, redirect_stdout(out):
            provider.cmd_fishing_stage(args)
        return out.getvalue(), compose

    def test_quest_blob_sets_the_current_bit_and_refuses_a_completed_quest(self):
        fixture = provider.fishing_fixture
        self.assertEqual(fixture.parse_quest('0:254'), (0, 254))
        for text in ('0:255', '11:1', 'x', '1'):
            with self.assertRaises(ValueError):
                fixture.parse_quest(text)
        self.assertEqual(fixture.quest_bits(2, 9), (129, 161, 2))
        blob = fixture.quest_accept(b'', 0, 254)
        self.assertEqual(len(blob), 704)
        self.assertEqual((blob[31], sum(blob)), (0x40, 0x40))
        done = bytearray(704)
        done[63] = 0x40
        with self.assertRaises(ValueError):
            fixture.quest_accept(bytes(done), 0, 254)

    def test_monster_sql_makes_quest_nms_and_revert_writes_each_row_back(self):
        fixture = provider.fishing_fixture
        sql = fixture.monster_apply_statements(100, 0, 254, 10)[0]
        for needle in ('nm=1', 'log=0', 'quest=254', 'areaid=0', 'ranking=0', 'quest_only=0',
                       'required_baitid=0', 'WHERE zoneid=100 AND disabled=0'):
            self.assertIn(needle, sql)
        rows = fixture.parse_rows(self.MOBS, fixture.MONSTER_COLUMNS)
        self.assertEqual([r['mobid'] for r in rows], ['17186817', '17186819'])
        back = fixture.monster_revert_statements(rows)
        self.assertIn('log=255, quest=255, nm=0, nm_flags=0, rarity=1000, areaid=0, ranking=10, level=30', back[1])
        self.assertTrue(back[1].endswith('WHERE mobid=17186819;'))
        for bad in ((0, 0, 254, 10), (100, 11, 1, 10), (100, 0, 255, 10), (100, 0, 254, 0)):
            with self.assertRaises(ValueError):
                fixture.monster_apply_statements(*bad)

    def test_writes_refuse_outside_a_local_slot(self):
        for target in ('mob-row', 'monster', 'rodbreak', 'prep'):
            with mock.patch.object(provider, 'LOCAL', False), mock.patch.object(provider, 'private_sql') as sql, \
                    self.assertRaises(SystemExit):
                provider.cmd_fishing_stage(self.args('apply', target))
            sql.assert_not_called()
        with mock.patch.object(provider, 'LOCAL', True), mock.patch.object(provider, 'PROJECT', 'xi-survey'), \
                mock.patch.object(provider, 'private_sql') as sql, self.assertRaises(SystemExit):
            provider.cmd_fishing_stage(self.args('apply', 'monster'))
        sql.assert_not_called()

    def test_dry_runs_touch_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            for target in ('monster', 'rodbreak', 'prep'):
                for mode in ('apply', 'revert'):
                    out = io.StringIO()
                    with mock.patch.object(provider, 'STAGE', stage), mock.patch.object(provider, 'LOCAL', False), \
                            mock.patch.object(provider, 'private_sql') as sql, \
                            mock.patch.object(provider, 'compose') as compose, redirect_stdout(out):
                        provider.cmd_fishing_stage(self.args(mode, target, dry_run=True))
                    sql.assert_not_called()
                    compose.assert_not_called()
                    self.assertTrue(out.getvalue())
            self.assertEqual(list(stage.iterdir()), [])

    def test_monster_apply_saves_rows_and_quests_and_revert_restores_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            calls = []
            quests = '00' * 704

            def fake_sql(statement, capture=False):
                calls.append(statement)
                if statement.startswith('SELECT mobid'):
                    return mock.Mock(stdout=self.MOBS)
                if 'FROM chars c' in statement:
                    return mock.Mock(stdout=f'charid\tquests\tonline\n10\t{quests}\t0\n')
                return mock.Mock(stdout='')

            _, compose = self.run_local(stage, self.args('apply', 'monster'), fake_sql)
            saved = stage / 'private/fishing-monster-zone100.json'
            state = json.loads(saved.read_text())
            self.assertEqual((len(state['rows']), state['chars'][0]['charid']), (2, 10))
            self.assertEqual(oct(saved.stat().st_mode & 0o777), '0o600')
            applied = calls[-1]
            self.assertIn('nm=1', applied)
            self.assertIn("UPDATE chars SET quests=UNHEX('" + '00' * 31 + '40', applied)
            with self.assertRaises(SystemExit):
                self.run_local(stage, self.args('apply', 'monster'), fake_sql)
            self.run_local(stage, self.args('revert', 'monster'), fake_sql)
            self.assertIn('WHERE mobid=17186819;', calls[-1])
            self.assertIn(f"quests=UNHEX('{quests}') WHERE charid=10", calls[-1])
            self.assertFalse(saved.exists())
            self.assertEqual(compose.call_count, 1)

    def test_monster_refuses_a_logged_in_character(self):
        with tempfile.TemporaryDirectory() as tmp:
            def fake_sql(statement, capture=False):
                if statement.startswith('SELECT mobid'):
                    return mock.Mock(stdout=self.MOBS)
                if 'FROM chars c' in statement:
                    return mock.Mock(stdout='charid\tquests\tonline\n10\tNULL\t1\n')
                raise AssertionError(statement)

            with self.assertRaises(SystemExit):
                self.run_local(Path(tmp), self.args('apply', 'monster'), fake_sql)
            self.assertFalse((Path(tmp) / 'private/fishing-monster-zone100.json').exists())

    def test_rodbreak_needs_the_labelled_image_and_revert_removes_the_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            sql = mock.Mock()
            with self.assertRaises(SystemExit):
                self.run_local(stage, self.args('apply', 'rodbreak'), sql)
            (stage / 'manifest.json').write_text(json.dumps({'shim_image': 'xi-survey-shim:old'}))
            old = mock.Mock(returncode=0, stdout='null\n')
            with mock.patch.object(provider, 'run_cmd', return_value=old), self.assertRaises(SystemExit):
                self.run_local(stage, self.args('apply', 'rodbreak'), sql)
            labels = json.dumps({provider.SHIM_MODULES_LABEL: 'synthetic_fish_fight.cpp,synthetic_fish_result.cpp'})
            new = mock.Mock(returncode=0, stdout=labels)
            with mock.patch.object(provider, 'run_cmd', return_value=new):
                self.run_local(stage, self.args('apply', 'rodbreak'), sql)
            self.assertEqual((stage / 'packets/fish-result.cfg').read_text(), 'rodbreak\n')
            self.run_local(stage, self.args('revert', 'rodbreak'), sql)
            self.assertFalse((stage / 'packets/fish-result.cfg').exists())
            sql.assert_not_called()

    def test_build_image_labels_the_modules(self):
        self.assertIn('lsb/synthetic_fish_result.cpp', provider.LSB_MODULES)
        source = (ROOT / 'scripts/synthetic_provider.py').read_text()
        self.assertIn("'--label', f'{SHIM_MODULES_LABEL}={modules}'", source)

    def test_inventory_plan_frees_slots_but_keeps_equipment_rod_and_bait(self):
        fixture = provider.fishing_fixture
        rows = [{'slot': str(n), 'itemId': str(4096 + n), 'quantity': '1', 'bazaar': '0', 'sig': '', 'extra': 'NULL'}
                for n in range(1, 31)]
        rows[29]['itemId'] = '17396'  # slot 30 holds bait
        rows[28]['itemId'] = '17391'  # slot 29 holds a rod
        removed, inserted = fixture.inventory_plan(30, rows, {27}, 17396, 17391, 2, 1, 1)
        self.assertEqual([r['slot'] for r in removed], ['28', '26', '25', '24'])
        self.assertEqual(inserted, [(24, 17396, 99), (25, 17391, 1)])
        with self.assertRaises(ValueError):
            fixture.inventory_plan(30, rows, set(range(1, 31)), 17396, 17391, 1, 0, 0)

    def test_prep_apply_and_revert_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            calls = []
            inventory = ('slot\titemId\tquantity\tbazaar\tsig\textra\n'
                         '1\t17391\t1\t0\t\tNULL\n2\t17396\t4\t0\t\tNULL\n3\t4096\t12\t0\t4A6F6E\t0102\n')

            def fake_sql(statement, capture=False):
                calls.append(statement)
                if 'FROM chars c' in statement:
                    return mock.Mock(stdout='charid\tquests\tonline\n10\t\t0\n')
                if 'FROM char_storage' in statement:
                    return mock.Mock(stdout='inventory\n3\n')
                if 'FROM char_inventory' in statement:
                    return mock.Mock(stdout=inventory)
                if 'FROM char_equip' in statement:
                    return mock.Mock(stdout='slotid\tequipslotid\n1\t2\n2\t3\n')
                return mock.Mock(stdout='')

            args = self.args('apply', 'prep', free=0, spare_stacks=1, spare_rods=0)
            self.run_local(stage, args, fake_sql)
            applied = calls[-1]
            self.assertIn('DELETE FROM char_inventory WHERE charid=10 AND location=0 AND slot=3;', applied)
            self.assertIn('VALUES (10, 0, 3, 17396, 99);', applied)
            self.assertIn('SET quantity=99 WHERE charid=10 AND location=0 AND slot=2;', applied)
            self.run_local(stage, self.args('revert', 'prep'), fake_sql)
            restored = calls[-1]
            self.assertIn('slot=3 AND itemId IN (485, 17396);', restored)
            self.assertIn("VALUES (10, 0, 3, 4096, 12, 0, UNHEX('4A6F6E'), UNHEX('0102'));", restored)
            self.assertIn('SET quantity=4 WHERE charid=10 AND location=0 AND slot=2;', restored)
            self.assertIn('SET itemId=17391, quantity=1 WHERE charid=10 AND location=0 AND slot=1 AND itemId=485;',
                          restored)
            self.assertFalse((stage / 'private/fishing-prep-Surveynat.json').exists())

    def test_cli_parses_the_new_targets(self):
        out = io.StringIO()
        argv = ['synthetic_provider.py', 'fishing-stage', 'apply', 'prep', '--char', 'Surveynat', '--dry-run']
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(provider, 'STAGE', Path(tmp)), \
                mock.patch.object(sys, 'argv', argv), mock.patch.object(provider, 'should_forward', return_value=False), \
                mock.patch.object(provider.signal, 'signal'), mock.patch.object(provider, 'private_sql') as sql, \
                redirect_stdout(out):
            provider.main()
        sql.assert_not_called()
        self.assertIn('frees 10 slots', out.getvalue())
        self.assertIn('3 x item 17391', out.getvalue())

class SynmobDynamicMob(unittest.TestCase):
    """synmob fixture command: SQL builder, dry run and staged overlay (kuluu-next-w7r7.17)."""

    SCRIPT = ROOT / 'scripts/synthetic-provider/fixtures/synmob-dynamic-mob/synmob.lua'

    def test_statements_copy_the_pool_with_the_model_and_seed_the_group(self):
        sql = provider.synmob_statements(270, 0x0114)
        text = '\n'.join(sql)
        self.assertIn("modelid=UNHEX('0000140100000000000000000000000000000000')", text)
        self.assertIn('SELECT * FROM mob_pools WHERE poolid=2385', text)
        self.assertIn("VALUES (990270,990270,270,'Synmob'", text)
        self.assertEqual(len(bytes.fromhex('0000140100000000000000000000000000000000')), 20)
        self.assertNotIn('UPDATE mob_pools', text)
        self.assertIn('poolid=17', '\n'.join(provider.synmob_statements(54, 1, 17)))

    STOCK_MOBS = ('templates:\n\n  Rabbit:\n    id: 1\n\nspawns:\n  17883137:\n    template: Rabbit\n'
                  '\nslots:\n  - id: 1\n')

    def test_race_mobs_join_the_zone_data_once(self):
        seeded = provider.synmob_race_zone_data(self.STOCK_MOBS, 270, 12)
        self.assertEqual(provider.synmob_race_zone_data(seeded, 270, 12), seeded)
        templates, spawns = seeded.split('\nspawns:\n')
        self.assertIn('  Synrace_8:\n', templates)
        self.assertIn('          race: 3\n          face: 12\n', templates)
        self.assertIn('  17884152:\n    template: Synrace_1\n', spawns)
        self.assertLess(spawns.index('Synrace_8'), spawns.index('slots:'))
        for text, face in ((self.STOCK_MOBS, 256), (self.STOCK_MOBS.replace('17883137', '17884152'), 1), ('', 1)):
            with self.assertRaises(ValueError):
                provider.synmob_race_zone_data(text, 270, face)

    def test_zone_data_path_reads_the_zone_from_the_first_mob_id(self):
        listing = '/server/data/zones/a/mobs.yaml:  17002497:\n/server/data/zones/b/mobs.yaml:  17883137:\n'
        self.assertEqual(provider.zone_data_path(listing, 270), '/server/data/zones/b/mobs.yaml')
        with self.assertRaises(ValueError):
            provider.zone_data_path(listing, 271)

    def test_race_seed_copies_the_new_zone_data_into_the_map_container(self):
        path, copied = '/server/data/zones/b/mobs.yaml', []

        def run(command, text, **_):
            if command[1] == 'cp':
                copied.append((Path(command[2]).read_text(), command[3]))
            return mock.Mock(stdout=self.STOCK_MOBS if 'cat' in command else f'{path}:  17883137:\n')

        with mock.patch.object(provider.subprocess, 'run', side_effect=run):
            self.assertEqual(provider.seed_race_mobs(270, 1), path)
        self.assertEqual(copied, [(provider.synmob_race_zone_data(self.STOCK_MOBS, 270, 1),
                                   f'{provider.PROJECT}-map-1:{path}')])

    def test_race_line_stays_inside_the_gm_chat_limit(self):
        line = provider.synmob_race_line(1, [0x1036, 0x2005, 0x3066, 0x4066, 0x5066, 0x610C, 0x7000, 0x8000])
        self.assertEqual(line, '!synmob r1,1036,2005,3066,4066,5066,610c,7000,8000')
        self.assertLessEqual(len(line), 129)
        for args in ((0,), (9,), (1, [0] * 9), (1, [0x10000])):
            with self.assertRaises(ValueError):
                provider.synmob_race_line(*args)

    def test_rejects_bad_input(self):
        for args in ((0, 1), (5000, 1), (270, 70000), (270, -1), (270, 1, 0), (270, 1, 990000)):
            with self.assertRaises(ValueError):
                provider.synmob_statements(*args)
        self.assertEqual(provider.parse_synmob_pos('1,-2.5,3'), (1.0, -2.5, 3.0))
        with self.assertRaises(ValueError):
            provider.parse_synmob_pos('1,2')

    def test_dry_run_prints_sql_restart_and_gm_lines_without_running(self):
        args = argparse.Namespace(zone=270, model=276, pool=2385, pos='1,2,3', dry_run=True, no_restart=False)
        out = io.StringIO()
        with mock.patch.object(provider, 'private_sql') as sql, mock.patch.object(provider, 'compose') as compose, \
                redirect_stdout(out):
            provider.cmd_synmob(args)
        sql.assert_not_called()
        compose.assert_not_called()
        self.assertIn('restart map', out.getvalue())
        self.assertIn('!zone 270\n!pos 1 2 3 270\n!synmob', out.getvalue())

    def test_local_run_seeds_in_one_session_and_restarts_the_map(self):
        args = argparse.Namespace(zone=270, model=276, pool=2385, pos=None, dry_run=False, no_restart=False)
        with mock.patch.object(provider, 'LOCAL', True), mock.patch.object(provider, 'private_sql') as sql, \
                mock.patch.object(provider, 'compose') as compose, mock.patch.object(provider, 'wait_map',
                                                                                     return_value=True), \
                redirect_stdout(io.StringIO()):
            provider.cmd_synmob(args)
        self.assertIn('CREATE TEMPORARY TABLE synmob_pool', sql.call_args[0][0])
        compose.assert_called_once_with('restart', 'map')

    def test_shared_server_run_is_refused(self):
        args = argparse.Namespace(zone=270, model=276, pool=2385, pos=None, dry_run=False, no_restart=False)
        with mock.patch.object(provider, 'LOCAL', False), self.assertRaises(SystemExit):
            provider.cmd_synmob(args)

    def test_overlay_is_registered_and_staged_with_the_slot(self):
        registry = provider.load_registry()
        item = provider.fixture(registry, 'synmob-dynamic-mob')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertTrue(item['lock_server_only'])
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synmob.lua')
        self.assertEqual(provider.PROVIDER / item['overlay']['file'], self.SCRIPT)
        self.assertNotIn('sql', item)
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('   #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLessEqual(len(gm.encode()), 130, gm)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(provider, 'STAGE', Path(tmp)), \
                mock.patch.object(provider, 'shim_image_lines', return_value=([], [])):
            provider.stage(registry)
            self.assertTrue((Path(tmp) / 'overlays/synmob-dynamic-mob/synmob.lua').is_file())
            self.assertIn('/server/scripts/commands/synmob.lua:ro',
                          (Path(tmp) / 'overlays.compose.yaml').read_text())

    def run_synmob(self, modes, zone=270, insert_nil=False):
        lua = require_lua(self)
        mock_lua = (
            "local out={} xi={objType={MOB=0},mobMod={NO_MOVE=11,ROAM_DISTANCE=12}} "
            "local function mk() local m={} "
            "m.setAggressive=function(_,on) out[#out+1]='aggressive '..tostring(on) end "
            "m.setMobMod=function(_,mod,v) out[#out+1]='mobmod '..mod..' '..v end "
            "for _,n in ipairs({'setSpawn','setDropID','clearPath','setPos'}) do m[n]=function() out[#out+1]=n end end "
            "local up=false m.spawn=function() up=true out[#out+1]='spawn' end "
            "m.isSpawned=function() return up end "
            "m.setTP=function(_,tp) out[#out+1]='tp '..tp end "
            "m.useMobAbility=function(_,id,target) out[#out+1]='skill '..id..(target and ' on player' or '') end "
            "m.setModelId=function(_,id,slot) out[#out+1]='model '..id..(slot and ' slot '..slot or '') end "
            "m.addEnmity=function(_,p,a,b) out[#out+1]='enmity '..a..' '..b end "
            "m.getID=function() return 900002 end return m end "
            "function GetMobByID(id) out[#out+1]='get '..id return mk() end "
            "function DespawnMob(id) out[#out+1]='despawn '..id end "
            "local zone={insertDynamicEntity=function(_,t) "
            "out[#out+1]='insert '..t.groupId..' '..t.groupZoneId..' '..t.name return "
            + ("nil" if insert_nil else "mk()") + " end} "
            "local player={getZoneID=function() return " + str(zone) + " end,getZone=function() return zone end,"
            "getRotPos=function() return 0 end,getXPos=function() return 1 end,getYPos=function() return 2 end,"
            "getZPos=function() return 3 end,printToPlayer=function(_,m) out[#out+1]=m end} "
            f"local c=dofile('{self.SCRIPT}') "
            "for _,m in ipairs({" + ','.join(json.dumps(m) for m in modes) + "}) do "
            "local a={} for w in m:gmatch('%S+') do a[#a+1]=w end c.onTrigger(player,a[1],a[2]) end "
            "print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock_lua], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip().split('|')

    def test_command_spawns_chasing_mob_despawns_and_checks_nil(self):
        out = self.run_synmob(['', 'off'])
        self.assertIn('insert 990270 270 Synmob', out)
        self.assertIn('enmity 1 1', out)
        self.assertIn('despawn 900002', out)
        self.assertEqual(out[-1], 'Despawned 1 mobs.')
        self.assertTrue(any('returned nil' in line for line in self.run_synmob([''], insert_nil=True)))
        self.assertEqual('|'.join(self.run_synmob(['bogus'])), '!synmob [off|<model>|hold [model]|skill <id>|r<race>[,<gear word>...]]')

    def test_race_argument_dresses_the_zone_mob_before_the_spawn(self):
        out = self.run_synmob(['r3,1036,2005,3066,4066,5066,610c', 'off'])
        self.assertEqual(out[0], 'get 17884154')
        self.assertEqual(out[1:9], [f'model {word} slot {slot}' for word, slot in (
            (0x1036, 4), (0x2005, 5), (0x3066, 6), (0x4066, 7), (0x5066, 8), (0x610C, 0), (0, 1), (0, 2))])
        self.assertLess(out.index('spawn'), out.index('enmity 1 1'))
        self.assertEqual(out[-1], 'Despawned 1 mobs.')
        self.assertIn('model 0 slot 4', self.run_synmob(['r8']))

    def test_numeric_argument_sets_the_model_before_the_spawn(self):
        out = self.run_synmob(['368'])
        self.assertLess(out.index('model 368'), out.index('spawn'))
        self.assertEqual(out[-1], 'Spawned model 368; mobs: 1.')
        self.assertNotIn('model', '|'.join(self.run_synmob([''])).replace('Spawned mobs', ''))
        self.assertIn('0..65535', self.run_synmob(['70000'])[-1])

    def test_hold_inserts_an_idle_mob_without_enmity(self):
        for line, model in (('hold 2467', 'model 2467'), ('hold', None)):
            out = self.run_synmob([line])
            self.assertLess(out.index('aggressive false'), out.index('spawn'))
            # LSB's spawn wipes mob mods and starts a roam, so the pin and the placement follow it.
            for after_spawn in ('mobmod 11 1', 'mobmod 12 0', 'clearPath', 'setPos'):
                self.assertLess(out.index('spawn'), out.index(after_spawn))
            self.assertNotIn('enmity 1 1', out)
            self.assertEqual(model in out, model is not None)
        out = self.run_synmob(['368'])
        self.assertIn('enmity 1 1', out)
        self.assertNotIn('aggressive false', out)

    def test_skill_makes_a_held_mob_use_it_on_the_player_without_enmity(self):
        out = self.run_synmob(['hold', 'skill 257'])
        self.assertLess(out.index('tp 1000'), out.index('skill 257 on player'))
        self.assertEqual(out[-1], 'Asked 1 mobs to use skill 257.')
        self.assertNotIn('enmity 1 1', out)
        self.assertEqual(self.run_synmob(['skill 257'])[-1], 'Asked 0 mobs to use skill 257.')
        for bad in ('skill', 'skill x', 'skill 70000', 'hold skill'):
            self.assertNotIn('Asked', '|'.join(self.run_synmob(['hold', bad])))

    def test_lua_syntax(self):
        luac = shutil.which('luac')
        if not luac:
            self.skipTest('luac is not installed')
        done = subprocess.run([luac, '-p', str(self.SCRIPT)], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)


class NpcAwayAndShabiPurchaseState(unittest.TestCase):
    """kuluu-next-hyg2 (0x00E away sub-values) and kuluu-next-hr5j (Shabi purchase state)."""

    def test_npc_away_sub_value_packets_follow_the_recorded_offsets(self):
        registry = provider.load_registry()
        ids = [f'npc-away-0x00e-ceraule-s{n}' for n in (5, 6, 7, 0)]
        for sub, fixture_id in zip((5, 6, 7, 0), ids):
            item = provider.fixture(registry, fixture_id)
            self.assertEqual((item['lock_bundle'], item['owner_bead']), ('kuluu-next-ak76', 'kuluu-next-hyg2'))
            self.assertIn('4cb22de1', item['layout_source'])
            packet = provider.encode_packet(item['packet'])
            self.assertEqual(len(packet), 72)
            self.assertEqual(packet[0] | (packet[1] & 1) << 8, 0x00E)
            self.assertEqual(int.from_bytes(packet[4:8], 'little') >> 24, 1, 'NPC id high byte')
            self.assertEqual(packet[10] & 0x04, 0x04, 'General block')
            flags1 = int.from_bytes(packet[32:36], 'little')
            flags3 = int.from_bytes(packet[40:44], 'little')
            self.assertEqual(flags1 >> 14 & 1, 1 if sub else 0, 'away bit')
            self.assertEqual(flags1 & 1, 0, 'monster bit stays clear')
            self.assertEqual(flags3 >> 26 & 1, 1 if sub else 0, 'sub-value path select')
            self.assertEqual(packet[42] & 7, sub)
            self.assertEqual(packet[41], 0, 'allegiance byte stays below the team range')
            self.assertEqual(provider.inject_command(registry, [fixture_id]), [f'!inject synthetic/{fixture_id}.bin'])
        gaps = {g['scenario']: g for g in registry['gaps']}
        gap = gaps['world-render: Target window header icon: allegiance 8/9 0xA9 override and the GM/NPC nameplate-state headers (D3, D5)']
        self.assertEqual([gap['fixture'], *gap['also_fixtures']], ids)

    def shabi_run(self, steps):
        lua = require_lua(self)
        script = provider.PROVIDER / 'fixtures/shabi-talk-5300/Rewardox.lua'
        mock = (
            "local V={} local out={} local now=1000000 os.time=function() return now end "
            "local player={getLocalVar=function(_,k) return V[k] or 0 end,setLocalVar=function(_,k,v) V[k]=v end,"
            "startEvent=function(_,...) out[#out+1]='E'..table.concat({...},',') end,"
            "updateEvent=function(_,...) out[#out+1]='U'..table.concat({...},',') end} "
            "local npc={getID=function() return 17826177 end} "
            f"local e=dofile('{script}') {steps} print(table.concat(out,'|'))")
        done = subprocess.run([*lua, '-e', mock], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_shabi_purchase_state_refuses_a_second_purchase_inside_the_hour(self):
        out = self.shabi_run(
            "V.synH=1 e.onEventUpdate(player,5300,1,npc) now=now+3599 e.onEventUpdate(player,5300,1,npc) "
            "now=now+2 e.onEventUpdate(player,5300,1,npc) V.synBuy=0 e.onEventUpdate(player,5300,1,npc)")
        self.assertEqual(out, 'U0,0,0,0,1065,0,0,0|U0,0,0,1,0,0,0,0|U0,0,0,0,1065,0,0,0|U0,0,0,0,1065,0,0,0')

    def test_shabi_purchase_state_modes_2_and_3_and_the_off_default(self):
        talk = 'E5300,0,0,0,0,0,0,0,0'
        # Mode 3 stages a purchase on the first Talk; mode 2 answers Talk inside the hour with p0 = 0.
        self.assertEqual(self.shabi_run("V.synH=3 V.synS=2 e.onTrigger(player,npc) e.onEventUpdate(player,5300,1,npc)"),
                         'E5300,1,0,0,0,0,0,0,0|U0,0,0,1,0,0,0,0')
        self.assertEqual(self.shabi_run("V.synH=2 V.synS=2 V.synBuy=1000000 e.onTrigger(player,npc) now=now+3600 e.onTrigger(player,npc)"),
                         talk + '|E5300,1,0,0,0,0,0,0,0')
        # synH 0 keeps the synU preset path.
        self.assertEqual(self.shabi_run("V.synU=99 V.synU3=1 e.onEventUpdate(player,5300,1,npc)"), 'U0,0,0,1,0,0,0,0')

    def test_shabi_registry_documents_the_purchase_state(self):
        item = provider.fixture(provider.load_registry(), 'shabi-talk-5300')
        self.assertEqual(set(item['purchase_state']['modes']), {'0', '1', '2', '3'})
        self.assertIn('synBuy', item['purchase_state']['reset'])
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        for needle in ("'synH'", "'synBuy'", 'HOUR = 3600', 'ITEM = 1065'):
            self.assertIn(needle, text)


class PinnedMobFixtures(unittest.TestCase):
    """kuluu-next-dwfc.5.25 synpin command and the third-PC runsheet (kuluu-next-vxne.53)."""

    def test_synpin_is_a_short_command_overlay(self):
        item = provider.fixture(provider.load_registry(), 'synpin-target-mob')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synpin.lua')
        self.assertEqual(item['owner_bead'], 'kuluu-next-dwfc.5.25')
        self.assertEqual(item['provenance'], 'synthetic provider (not LSB-produced behaviour)')
        for command in item['commands'] + item['trial_commands']:
            for part in command.split('!')[1:]:
                gm = '!' + part.split('   #')[0].split(' then')[0].split(',')[0].split(' (')[0].strip()
                self.assertLess(len(gm.encode()), 115, gm)
        # The mob id carries the zone in bits 12 and up.
        self.assertEqual((17187262 >> 12) & 0x3FF, item['zone']['id'])

    def test_synpin_pins_before_the_spawn_in_one_tick(self):
        text = (provider.PROVIDER / 'fixtures/synpin-target-mob/synpin.lua').read_text()
        for needle in ('NO_MOVE', 'NO_DESPAWN', 'setUnkillable(true)', 'setAutoAttackEnabled(false)', 'clearPath', 'free'):
            self.assertIn(needle, text)
        self.assertLess(text.index('setMobMod(xi.mobMod.NO_MOVE, 1)'), text.index('SpawnMob(mobId)'))
        self.assertLess(text.index('SpawnMob(mobId)'), text.index('mob:setPos('))
        # LSB's spawn wipes mob mods, so the pin is applied again after it.
        self.assertIn('holdStill(mob)', text[text.index('SpawnMob(mobId)'):text.index('mob:clearPath()')])

    def test_synpvp_sends_a_pc_to_pc_melee_action(self):
        item = provider.fixture(provider.load_registry(), 'synpvp-battle-action')
        self.assertEqual(item['kind'], 'command-overlay')
        self.assertEqual(item['overlay']['mount'], '/server/scripts/commands/synpvp.lua')
        self.assertEqual(item['owner_bead'], 'kuluu-next-vxne.54')
        self.assertEqual(provider.PROVIDER / item['overlay']['file'],
                         provider.PROVIDER / 'fixtures/synpvp-battle-action/synpvp.lua')
        text = (provider.PROVIDER / item['overlay']['file']).read_text()
        for needle in ('injectActionPacket', 'GetPlayerByName', 'victim:getID()', 'CATEGORY_BASIC_ATTACK = 1'):
            self.assertIn(needle, text)
        for command in item['commands']:
            gm = '!' + command.split('!')[1].split('   #')[0].strip()
            self.assertLess(len(gm.encode()), 115, gm)

    def test_third_pc_runsheet_names_existing_tools(self):
        text = (ROOT / 'docs/damage-display-third-pc-runsheet-survey-131d-t27-20261206.md').read_text()
        for needle in ('headless_partner.py', 'provision_trial_pair.py', '!synpin', 'kuluu-next-vxne.53'):
            self.assertIn(needle, text)
        self.assertTrue((ROOT / 'scripts/headless_partner.py').is_file())
        self.assertTrue((ROOT / 'scripts/provision_trial_pair.py').is_file())


class StageFixture(unittest.TestCase):
    def test_sql_staging_selection_returns_registry_statements(self):
        registry = {'fixtures': [{'id': 'a', 'sql_staging': ['X', 'Y']}, {'id': 'b'}]}
        self.assertEqual(provider.fixture_sql_staging(registry, 'a'), ['X', 'Y'])
        with self.assertRaises(SystemExit):
            provider.fixture_sql_staging(registry, 'b')
        with self.assertRaises(SystemExit):
            provider.fixture_sql_staging(registry, 'missing')

    def test_trove_fixture_has_item_flag_statement(self):
        statements = provider.fixture_sql_staging(provider.load_registry(), 'aman-trove-horlais-139')
        self.assertEqual(len(statements), 3)
        self.assertTrue(statements[2].startswith('UPDATE item_basic'))

    def test_target_check_refuses_shared_server_and_other_holders(self):
        check = provider.stage_fixture_target_error
        self.assertIsNone(check(True, 'xi-local-1', 'w', 'w'))
        self.assertIn('local slot', check(False, 'xi-trial', 'w', 'w'))
        self.assertIn('local slot', check(True, 'xi-trial', 'w', 'w'))
        self.assertIn('held by other', check(True, 'xi-local-1', 'other', 'w'))
        self.assertIn('held by nobody', check(True, 'xi-local-1', None, 'w'))


if __name__ == '__main__':
    unittest.main()
