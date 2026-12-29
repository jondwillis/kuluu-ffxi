import contextlib
import hashlib
import io
import json
import re
import socket
import ssl
import struct
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import lobby_provider  # noqa: E402
import serverless_provider as sp  # noqa: E402
import synthetic_provider  # noqa: E402

ss = sp.ss
FIXTURE = 'std-message-324-master-level-sync'
needs_reference = unittest.skipUnless(ss, 'the reference submodule is not checked out')


def walk_decompress(data, bits):
    """Decode with LSB's decompress.dat jump table, as ffxi-proto/src/zlib.rs does."""
    raw = (sp.HUFFMAN / 'decompress.dat').read_bytes()
    nodes = list(struct.unpack(f'<{len(raw) // 4}I', raw))
    base = nodes[0] - 4
    nodes = [(v - base) // 4 if v > 0xFF else v for v in nodes]
    out, node = bytearray(), nodes[0]
    for i in range(bits - 8):
        node = nodes[node + (data[1 + i // 8] >> (i & 7) & 1)]
        if nodes[node] == nodes[node + 1] == 0:
            out.append(nodes[node + 3] & 0xFF)
            node = nodes[0]
    assert node == nodes[0], 'the stream ends inside a code'
    return bytes(out)


def packet(opcode, sequence, body=b''):
    size = (4 + len(body) + 3) // 4
    return struct.pack('<HH', opcode | size << 9, sequence) + body.ljust(size * 4 - 4, b'\0')


def split(payload):
    out, at = [], 0
    while at < len(payload):
        word = struct.unpack_from('<H', payload, at)[0]
        out.append((word & 0x1FF, payload[at:at + (word >> 9) * 4]))
        at += (word >> 9) * 4
    return out


class MapClient:
    """The client half of the map transport, after kuluu-session/src/map_client.rs."""

    def __init__(self, port, seed):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.settimeout(5)
        self.sock.connect((sp.LOOPBACK, port))
        self.seed, self.sent, self.ack = bytearray(seed), 0, 0
        self.cipher, self.huffman = ss.zone_cipher(self.seed), ss.Huffman(sp.HUFFMAN)

    def login(self, char_id):
        self.sent, self.ack = 1, 0
        body = bytearray(packet(0x00A, 1, bytes(88)))
        struct.pack_into('<I', body, 12, char_id)
        frame = struct.pack('<HHH', 1, 0, 1).ljust(ss.HDR, b'\0') + body
        self.sock.send(frame + hashlib.md5(bytes(body)).digest())
        return self.receive()

    def exchange(self, *packets):
        payload = b''
        for opcode, body in packets:
            self.sent += 1
            payload += packet(opcode, self.sent, body)
        data, bits = self.huffman.compress(payload)
        data += struct.pack('<I', bits)
        data += hashlib.md5(data).digest()
        frame = bytearray(struct.pack('<HHH', self.sent, self.ack, self.sent).ljust(ss.HDR, b'\0') + data)
        self.cipher.run(frame, ss.HDR, len(data) // 4 & ~1, True)
        self.sock.send(frame)
        return self.receive()

    def receive(self):
        frame = bytearray(self.sock.recv(4096))
        self.cipher.run(frame, ss.HDR, (len(frame) - ss.HDR) // 4 & ~1, False)
        assert hashlib.md5(frame[ss.HDR:-16]).digest() == frame[-16:], 'the digest does not match'
        self.ack = struct.unpack_from('<H', frame)[0]
        return split(walk_decompress(frame[ss.HDR:-20], struct.unpack_from('<I', frame, len(frame) - 20)[0]))

    def rotate(self):
        struct.pack_into('<I', self.seed, 16, struct.unpack_from('<I', self.seed, 16)[0] + 2 & 0xFFFFFFFF)
        self.cipher = ss.zone_cipher(self.seed)


def view_packet(command, size=0x2C):
    return bytes(lobby_provider.build(command, size))


def read_view(sock):
    head = sock.recv(4, socket.MSG_WAITALL)
    return head + sock.recv(struct.unpack('<I', head)[0] - 4, socket.MSG_WAITALL)


class LoopbackTest(unittest.TestCase):
    def test_only_loopback_addresses_bind(self):
        for address in ('0.0.0.0', '192.0.2.1', '::', 'example.com', ''):
            with self.assertRaisesRegex(SystemExit, 'loopback only'):
                sp.listen(socket.SOCK_STREAM, 0, address)
        with sp.listen(socket.SOCK_DGRAM, 0) as sock:
            self.assertEqual(sock.getsockname()[0], '127.0.0.1')

    def test_there_is_no_bind_option(self):
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            sp.main(['run', '--bind', '0.0.0.0'])


class FixtureTest(unittest.TestCase):
    registry = synthetic_provider.load_registry()

    def test_a_registry_packet_is_encoded_as_on_the_lsb_provider(self):
        recipe = synthetic_provider.fixture(self.registry, FIXTURE)['packet']
        self.assertEqual(sp.staged_packet(self.registry, FIXTURE), synthetic_provider.encode_packet(recipe))
        patched = sp.staged_packet(self.registry, FIXTURE, (0x10001, 0x400))
        self.assertEqual(struct.unpack_from('<IH', patched, 4), (0x10001, 0x400))

    def test_fixtures_that_need_more_than_a_packet_are_refused(self):
        overlay = next(f['id'] for f in self.registry['fixtures'] if f['kind'] == 'event-overlay')
        based = next(f['id'] for f in self.registry['fixtures'] if f.get('requires_base'))
        login = {'fixtures': [{'id': 'x', 'kind': 'packet-injection',
                               'packet': {'opcode': '0x00B', 'size': 8, 'fields': []}}]}
        for registry, name in ((self.registry, overlay), (self.registry, based), (login, 'x')):
            with self.assertRaisesRegex(SystemExit, 'needs the LSB provider'):
                sp.staged_packet(registry, name)

    def test_the_inject_path_of_the_lsb_provider_names_the_fixture(self):
        line = synthetic_provider.inject_command(self.registry, [FIXTURE])[0]
        self.assertEqual(sp.fixture_of(line.split()[1]), FIXTURE)


@needs_reference
class CryptoTest(unittest.TestCase):
    def test_the_cipher_tables_are_the_ones_kuluu_builds_from(self):
        source = (sp.ROOT / 'vendor/server/src/common/blowfish.cpp').read_text()
        table = re.search(r'uint8 subkey\[4168\] = \{(.*?)\}', source, re.S)[1]
        raw = bytes(int(value, 16) for value in re.findall(r'0x([0-9A-Fa-f]{2})', table))
        self.assertEqual(list(struct.unpack('<1042I', raw)), ss._PI)

    def test_blocks_round_trip_and_the_header_stays_clear(self):
        plain = bytes(i * 7 & 0xFF for i in range(ss.HDR + 48))
        frame = bytearray(plain)
        cipher = ss.zone_cipher(bytes(range(20)))
        cipher.run(frame, ss.HDR, 12, True)
        self.assertNotEqual(frame[ss.HDR:], plain[ss.HDR:])
        self.assertEqual(frame[:ss.HDR], plain[:ss.HDR])
        cipher.run(frame, ss.HDR, 12, False)
        self.assertEqual(frame, plain)

    def test_compression_agrees_with_the_decompress_table(self):
        huffman = ss.Huffman(sp.HUFFMAN)
        for data in (b'', b'\0', b'\1\2\3', b'hello world', bytes(range(256))):
            packed, bits = huffman.compress(data)
            self.assertEqual(walk_decompress(packed, bits), data)
            self.assertEqual(huffman.decompress(packed, bits), data)


@needs_reference
class ServeTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.log = io.StringIO()
        silent = mock.patch.object(ss, 'log', lambda *_: None)
        silent.start()
        self.addCleanup(silent.stop)

    def client(self, index=0, **options):
        client = sp.Client(index, FixtureTest.registry, base_port=0, log=self.log, **options)
        self.addCleanup(client.close)
        return client.start(sp.tls_context(*sp.tls_files(Path(self.temp.name))))

    def tcp(self, port):
        sock = socket.create_connection((sp.LOOPBACK, port), timeout=5)
        self.addCleanup(sock.close)
        return sock

    def auth(self, client, password):
        context = ssl.create_default_context(cafile=Path(self.temp.name) / 'login.cert')
        context.check_hostname = False
        with context.wrap_socket(self.tcp(client.ports['auth'])) as sock:
            sock.sendall(json.dumps({'username': sp.ACCOUNT, 'password': password, 'command': 16}).encode())
            return json.loads(sock.recv(4096))

    def sign_in(self, client):
        """Run Kuluu's lobby order (kuluu-session/src/lobby_client.rs) and return the seed it derives."""
        session = bytes(self.auth(client, client.password)['session_hash'])
        data, view = self.tcp(client.ports['data']), self.tcp(client.ports['view'])
        data.sendall(b'\xfe'.ljust(12, b'\0') + session)
        view.sendall(view_packet(0x26))
        counter = struct.unpack_from('<I', read_view(view), 0x1C)[0] + 1
        view.sendall(view_packet(0x1F))
        self.assertEqual(data.recv(5, socket.MSG_WAITALL)[0], 0x01)
        view.settimeout(0.1)
        with self.assertRaises(TimeoutError):  # an early view reply is a refusal to Kuluu
            view.recv(1)
        view.settimeout(5)
        data.sendall(b'\xa1\1'.ljust(12, b'\0') + session)
        self.assertEqual(data.recv(0x148, socket.MSG_WAITALL)[:2], b'\x03\x01')
        roster = lobby_provider.decode_roster(read_view(view))
        self.assertEqual(roster[0]['name'], sp.CHARACTER)
        view.sendall(view_packet(0x24))
        self.assertEqual(read_view(view)[8], 0x23)
        view.sendall(view_packet(0x07, 0x58))
        self.assertEqual(data.recv(5, socket.MSG_WAITALL)[0], 0x02)
        # Two steps for each list, one for the 0x07 and three for the connection (lobby_wire.rs map_key_seed).
        seed = hashlib.md5(session).digest() + struct.pack('<I', counter + 2 + 2 + 1 + 3)
        data.sendall(b'\xa2' + seed + bytes(7))
        handoff = read_view(view)
        self.assertEqual((handoff[8], len(handoff)), (0x0B, 0x48))
        self.assertTrue(lobby_provider.sealed(handoff))
        self.assertEqual(handoff[56:60], socket.inet_aton(sp.LOOPBACK))
        self.assertEqual(struct.unpack_from('<I', handoff, 60)[0], client.ports['zone'])
        self.assertIn('"matches_client": true', self.log.getvalue())
        return seed

    def enter(self, client):
        game = MapClient(client.ports['zone'], self.sign_in(client))
        self.addCleanup(game.sock.close)
        self.assertEqual([op for op, _ in game.login(client.char['char_id'])], [0x04F, 0x051, 0x01C, 0x00A])
        return game

    def drain(self, game, *packets):
        out = game.exchange(*packets)
        while more := game.exchange():
            out += more
        return out

    def test_the_map_seed_matches_kuluus_vector(self):
        # EXPECTED_MAP_SEED in kuluu-session/src/lobby_client.rs, for a session hash of sixteen 0x5A bytes.
        seed = hashlib.md5(b'\x5a' * 16).digest() + struct.pack('<I', ss.VIEW_KEY + 1 + 2 + 2 + sp.SELECT_STEPS)
        self.assertEqual(seed.hex(), 'da3e47efef640970730e56d1aa4aa9c158e05dad')

    def test_a_client_signs_in_enters_the_zone_and_gets_the_staged_packet_once(self):
        client = self.client(fixtures=[FIXTURE], after=0.3, zone=230)
        game = self.enter(client)
        first = self.drain(game, (0x00C, bytes(8)))
        self.assertTrue({0x008, 0x01B, 0x037, 0x061, 0x0DF, 0x00D, 0x01D} <= {op for op, _ in first})
        self.assertNotIn(0x009, [op for op, _ in first])
        time.sleep(0.3)
        staged = [raw for op, raw in self.drain(game) if op == 0x009]
        want = sp.staged_packet(FixtureTest.registry, FIXTURE)
        self.assertEqual([raw[:2] + raw[4:] for raw in staged], [want[:2] + want[4:]])
        self.assertNotIn(0x009, [op for op, _ in self.drain(game)])

    def test_an_unacknowledged_datagram_is_sent_again(self):
        game = self.enter(self.client())
        reply = game.exchange((0x00C, bytes(8)))
        number, game.ack = game.ack, game.ack - 1
        self.assertEqual(game.exchange(), reply)
        self.assertEqual(game.ack, number)

    def test_a_zone_change_moves_the_key(self):
        client = self.client()
        game = self.enter(client)
        self.drain(game, (0x00C, bytes(8)))
        out = game.exchange((0x0B5, b'\0\0!zone 231\0'))
        self.assertEqual([op for op, _ in out], [0x00B])
        game.rotate()
        login = dict(game.login(client.char['char_id']))[0x00A]
        self.assertEqual(struct.unpack_from('<I', login, 4 + 0x2C)[0], 231)

    def test_inject_reaches_every_client_and_chat_only_its_own(self):
        clients = [self.client(i) for i in range(2)]
        request = {'cmd': 'inject', 'fixtures': [FIXTURE]}
        self.assertEqual(sp.control_reply(clients, request)['sent'], {0: False, 1: False})
        games = [self.enter(client) for client in clients]
        for game in games:
            self.drain(game, (0x00C, bytes(8)))
        self.assertEqual(sp.control_reply(clients, request)['sent'], {0: True, 1: True})
        for game in games:
            self.assertEqual([op for op, _ in self.drain(game)].count(0x009), 1)
        self.drain(games[0], (0x0B5, f'\0\0!inject synthetic/{FIXTURE}.bin\0'.encode()))
        self.assertIn('"staged", "client": 0', self.log.getvalue())
        self.assertEqual([op for op, _ in self.drain(games[1])].count(0x009), 0)
        self.assertFalse(sp.control_reply(clients, {'cmd': 'inject', 'fixtures': ['no-such']})['ok'])

    def test_only_the_generated_login_is_accepted_and_no_secret_is_logged(self):
        client = self.client()
        self.assertEqual(self.auth(client, 'wrong-secret'), {'result': sp.LOGIN_ERROR})
        seed = self.sign_in(client)
        text = self.log.getvalue()
        for secret in ('wrong-secret', client.password, client.hash.hex(), seed.hex()):
            self.assertNotIn(secret, text)

    def test_a_client_that_is_not_on_loopback_gets_no_reply(self):
        client = self.client()
        with mock.patch.object(client.session_class, 'incoming') as incoming:
            self.assertIsNone(client.zone_datagram(bytes(64), ('192.0.2.7', 4000)))
            incoming.assert_not_called()
        near, far = socket.socketpair()
        self.addCleanup(far.close)
        listener = mock.Mock()
        listener.accept.side_effect = [(near, ('192.0.2.7', 4000)), OSError]
        client.accept(listener, self.fail)
        self.assertEqual(far.recv(1), b'')

    def test_the_credential_file_is_private_and_synthetic(self):
        client = self.client()
        path = sp.write_credentials(client, Path(self.temp.name))
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(json.loads(path.read_text()), {'user': sp.ACCOUNT, 'password': client.password})


if __name__ == '__main__':
    unittest.main()
