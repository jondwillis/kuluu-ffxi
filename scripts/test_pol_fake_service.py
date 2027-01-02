"""Offline checks for scripts/pol_fake_service.py: a small client signs in over loopback; no game and no server."""
import asyncio
import hashlib
import io
import json
import os
import stat
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, os.path.dirname(__file__))
import lobby_provider as lp  # noqa: E402
import pol_fake_service as pf  # noqa: E402

SIGNIN = {'playonline_id': 'EFKAOYMJ', 'playonline_password': 'polpass', 'square_enix_id': 'TESTMEMBER',
          'square_enix_password': 'hunter2'}
KEY = bytes(range(8))
IV = (0x0BADC0DE, 0xFEEDFACE)
HASH = bytes(range(0x41, 0x51))
VALUE = hashlib.md5(HASH).digest()
ACCOUNT = 1004


def is_prime(n):
    return all(pow(base, n - 1, n) == 1 for base in (2, 3, 5, 7, 11, 13))


def test_key():
    """A modulus and private exponent like the client's ephemeral pair."""
    primes = []
    candidate = (1 << 127) + 1
    while len(primes) < 2:
        if is_prime(candidate) and all((candidate - 1) % factor for factor in (3, 5, 17, 257)):
            primes.append(candidate)
        candidate += 2
    p, q = primes
    return p * q, pow(pf.PUBLIC_EXPONENT, -1, (p - 1) * (q - 1))


class CipherTests(unittest.TestCase):
    """The pinned values are those of the ffxi-pol unit tests."""

    def test_block_and_stream_vectors(self):
        cipher = pf.PolBlowfish(KEY, IV)
        self.assertEqual(cipher.p[:2], [0x217CCE55, 0x0554332E])
        self.assertEqual(cipher.encrypt_block(0x01234567, 0x89ABCDEF), (0xE7AA29D5, 0x3800A019))
        sealed = cipher.stream(b'NICK Testchar:0123456789abcdef\r\n', True)
        self.assertEqual(sealed.hex(), '376b71111913c09a0e12fb61c95d1f298170406b57f36d1b48a1fffbf8fe0d0a')
        self.assertEqual(cipher.stream(b'USER a b c :d\r\n', False).hex(), 'c99c93f92ee4375afa51cd844b0d0a')
        self.assertEqual(pf.PolBlowfish(KEY, IV).stream(sealed, True), b'NICK Testchar:0123456789abcdef\r\n')

    def test_checksum_and_text_codecs(self):
        self.assertEqual(pf.checksum(b'PlayOnline'), 0x483BDA9F)
        self.assertEqual(pf.encode_bits(bytes(range(24)), 5, pf.B32), 'NNNEVNZVNFONS3NY41HEZO1S4A143VEQ3E2D0HZ')
        self.assertEqual(pf.decode_bits(pf.encode_bits(HASH, 6, pf.B64), 6, pf.B64), HASH)
        body, good = pf.open_line(pf.frame_line('USER x 0 * :blob'))
        self.assertEqual((body, good), ('USER x 0 * :blob', True))
        # The line checksum drops the lowest byte of the sum, so the changed byte is not the first one.
        broken = bytearray(pf.frame_line('USER x 0 * :blob'))
        broken[1] ^= 0x20
        self.assertFalse(pf.open_line(bytes(broken))[1])

    def test_nick_has_nine_characters(self):
        nick = pf.member_nick('EFKAOYMJ')
        self.assertEqual((len(nick), nick[0]), (9, 'U'))
        self.assertNotEqual(nick, pf.member_nick('EFKAOYMK'))


class Client:
    """The client half of the protocol, enough to check the service's answers."""

    def __init__(self, ports):
        self.chat_port, self.profile_port, self.data_port, self.view_port = ports

    async def sign_in(self, password=SIGNIN['playonline_password']):
        n, d = test_key()
        modulus = n.to_bytes(32, 'little')
        reader, writer = await asyncio.open_connection(pf.LOOPBACK, self.chat_port)
        challenge = (await reader.readline()).split()[2][:-4].decode()
        writer.write(pf.frame_line(f'USER x 8 * :{pf.encode_bits(modulus, 6, pf.B64)}'))
        payload = pf.open_line(await reader.readline())[0].split()[2]
        plain = pow(int.from_bytes(pf.decode_bits(payload, 6, pf.B64), 'big'), d, n).to_bytes(32, 'big')
        self.cipher = pf.PolBlowfish(plain[-8:][::-1], struct.unpack('<2I', modulus[:8]))
        digest = hashlib.md5((challenge + password).encode()).hexdigest()
        line = pf.frame_line(f"NICK {pf.member_nick(SIGNIN['playonline_id'])}:{digest}:{'T' * 32}")
        writer.write(self.cipher.stream(line, True))
        replies = []
        while not replies or replies[-1][:3] not in ('422', '464'):
            replies.append(pf.open_line(self.cipher.stream(await reader.readline(), True))[0])
        writer.close()
        return [reply[:3] for reply in replies]

    async def transact(self, transaction, body=b'', secret=SIGNIN['playonline_password']):
        reader, writer = await asyncio.open_connection(pf.LOOPBACK, self.profile_port)
        writer.write(bytes(4) + b'\1\0' + bytes(0x22))
        token = (await reader.readexactly(0x18))[0x14:]
        cipher = self.cipher.clone()
        sealed = pf.seal_body(body) if body else b''
        head = bytes([2, *transaction, 0]) + struct.pack('<I', len(sealed)) + bytes(0x10)
        head += hashlib.md5((SIGNIN['playonline_id'] + secret).encode() + token).digest()
        writer.write(cipher.stream(head, True) + cipher.stream(sealed, False))
        reply = cipher.stream(await reader.readexactly(0x18), True)
        size = struct.unpack_from('<I', reply, 4)[0]
        payload = cipher.stream(await reader.readexactly(size), False)
        writer.close()
        return reply[1], payload


def login_body(password=SIGNIN['square_enix_password'], clock=None):
    minute = int(clock or time.time()) // 60 * 60
    body = bytearray(0x3C)
    body[0] = 1
    body[1:11] = b'TESTMEMBER'
    body[0x20:0x34] = pf.login_digest(password, minute)
    return bytes(body)


def status_body(*fields):
    return bytes(0x10) + bytes(fields) + bytes(0x24 - 0x10 - len(fields))


class ServiceTests(unittest.TestCase):
    def run_service(self, scenario, links=(), server_ports=(1, 1, 1, 1)):
        """Run `scenario(client, service)` against a service on free ports; return (its result, the log)."""
        log = io.StringIO()

        async def run():
            service = pf.Service(SIGNIN, server_ports, ('user', 'secret'), list(links), log, version=[2, 2, 0])
            ports = await service.start(0, 0)
            try:
                return await asyncio.wait_for(scenario(Client(ports), service), 30)
            finally:
                await service.close()

        with mock.patch.object(pf, 'local_sign_in', mock.AsyncMock(return_value=(ACCOUNT, HASH))) as self.sign_in:
            result = asyncio.run(run())
        self.log_text = log.getvalue()
        return result, [json.loads(line) for line in self.log_text.splitlines()]

    def test_the_whole_sign_in_answers_and_logs_each_request_in_order(self):
        async def scenario(client, _service):
            return [await client.sign_in(),
                    await client.transact(pf.MEMBER_LOGIN, login_body()),
                    await client.transact(pf.WORLD_SELECT, bytes(0x13) + b'\1'),
                    await client.transact(pf.STATUS, status_body(0, 0, 0, 1, 1, 0, 1, 0, 1, 1)),
                    await client.transact(pf.CONTENT_LIST),
                    await client.transact(pf.STATUS, status_body(2, 1, 3, 1, 1, 0, 1, 0, 1, 1))]

        (chat, login, select, lobby, contents, character), log = self.run_service(scenario, [(8, 2, 3)])
        self.assertEqual(chat, ['300', '422'])
        self.assertEqual(login, (0, b''))
        self.assertEqual((select[0], len(select[1])), (0, 0x80))
        self.assertEqual((lobby[0], len(lobby[1]), lobby[1][:16]), (0, 0x20, VALUE))
        self.assertEqual(character, lobby)
        status, body = contents
        self.assertEqual((status, body[0], len(body)), (0, 1, 8 + 0x68))
        record = body[8:]
        self.assertEqual((record[0], record[4], record[5], record[6]), (0, 1, 2, 3))
        self.assertEqual(struct.unpack_from('<H2xII', record, 8), (1, 8, 8))

        requests = [row for row in log if row['service'] == 'profile' and 'cmd' in row]
        self.assertEqual([(row['cmd'], row['sub']) for row in requests], [(4, 7), (4, 6), (4, 5), (1, 3), (4, 5)])
        self.assertTrue(all(row['authenticator_ok'] and row['checksum_ok'] for row in requests))
        self.assertEqual(requests[4]['decoded'],
                         {'handle': 2, 'character_found': 1, 'character_index': 3, 'login_mode': 1,
                          'contents_class': 1, 'open_status_plus1': 1, 'friend_auth': 0, 'changed': 1, 'constant': 1})
        self.sign_in.assert_awaited_once()

    def test_the_log_holds_no_secret(self):
        async def scenario(client, _service):
            await client.sign_in()
            await client.transact(pf.MEMBER_LOGIN, login_body())
            await client.transact(pf.STATUS, status_body(0))

        self.run_service(scenario)
        for secret in (HASH.hex(), VALUE.hex(), 'polpass', 'hunter2', 'secret', login_body()[0x20:0x34].hex()):
            self.assertNotIn(secret, self.log_text)

    def test_wrong_credentials_are_refused(self):
        async def scenario(client, service):
            refused = await client.sign_in(password='other')
            self.assertIsNone(service.session)
            await client.sign_in()
            return (refused, await client.transact(pf.MEMBER_LOGIN, login_body('other')),
                    await client.transact(pf.STATUS, status_body(0), secret='other'),
                    await client.transact((3, 3), b'\0' * 4))

        (chat, login, status, unknown), _ = self.run_service(scenario)
        self.assertEqual(chat, ['464'])
        self.assertEqual((login[0], status[0], unknown[0]), (0x6F, pf.REFUSED, pf.REFUSED))

    def test_a_failed_local_sign_in_refuses_the_status_request(self):
        async def scenario(client, _service):
            await client.sign_in()
            self.sign_in.side_effect = RuntimeError('the local auth server refused the account: 2')
            return await client.transact(pf.STATUS, status_body(0))

        result, log = self.run_service(scenario)
        self.assertEqual(result, (pf.REFUSED, b''))
        self.assertIn('refused the account', log[-1]['error'])

    def test_the_proxies_write_the_session_hash_and_the_account_id(self):
        received = {}

        async def scenario(client, service):
            async def server(name, size, reader, writer):
                received[name] = await reader.readexactly(size)
                writer.write(b'reply')
                writer.close()

            view = await asyncio.start_server(lambda r, w: server('view', 0x98, r, w), pf.LOOPBACK, 0)
            data = await asyncio.start_server(lambda r, w: server('data', 28, r, w), pf.LOOPBACK, 0)
            service.view_port, service.data_port = (s.sockets[0].getsockname()[1] for s in (view, data))
            await client.sign_in()
            await client.transact(pf.STATUS, status_body(0))
            replies = []
            listing = bytes([lp.DATA_CHAR_LIST_REQ]) + bytes(11) + VALUE
            for port, packet in ((client.view_port, lp.seal(lp.build(lp.C2S_LOGIN, 0x98))), (client.data_port, listing)):
                reader, writer = await asyncio.open_connection(pf.LOOPBACK, port)
                writer.write(bytes(packet))
                replies.append(await reader.read())
                writer.close()
            view.close()
            data.close()
            return replies

        replies, log = self.run_service(scenario)
        self.assertEqual(replies, [b'reply', b'reply'])
        self.assertEqual(received['view'][lp.IDENT], HASH)
        self.assertEqual(struct.unpack('<I', received['data'][lp.DATA_ACCOUNT])[0], ACCOUNT)
        self.assertEqual(received['data'][lp.DATA_HASH], HASH)
        packets = {row['service']: row for row in log if row['request'] == 'packet'}
        self.assertTrue(packets['view']['md5_ok'])
        self.assertEqual(packets['data']['account_id_sent'], 0)

    def test_every_listener_is_on_loopback(self):
        async def scenario(_client, service):
            return [server.sockets[0].getsockname()[0] for server in service.servers]

        self.assertEqual(self.run_service(scenario)[0], ['127.0.0.1'] * 4)


class LaunchFileTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.out = Path(folder.name)
        self.signin = pf.made_up_credentials()
        pf.write_launch_files(self.out, self.signin, (51240, 51220, 6001, 6002), (7001, 7002, 7003, 7004), '/bin/echo')

    def test_the_profile_names_only_loopback_and_the_proxies(self):
        store = json.loads((self.out / 'launcher.json').read_text())
        profile, = store['servers']
        self.assertEqual((profile['host'], profile['flavor']), ('127.0.0.1', 'playonline'))
        self.assertEqual((profile['data_port'], profile['view_port'], profile['search_port']), (6001, 6002, 7004))
        self.assertNotIn('version_check_url', profile)
        self.assertNotIn(self.signin['square_enix_password'], json.dumps(store))

    def test_the_credentials_are_new_each_time_and_private(self):
        self.assertNotEqual(self.signin, pf.made_up_credentials())
        self.assertRegex(self.signin['playonline_id'], r'^[A-Z]{4}[0-9]{4}$')
        self.assertEqual(stat.S_IMODE((self.out / 'signin.json').stat().st_mode), 0o600)

    @unittest.skipUnless(sys.platform == 'darwin', 'macOS sandbox')
    def test_the_sandbox_reaches_loopback_and_no_other_address(self):
        probe = ('import socket,sys\n'
                 's=socket.create_server(("127.0.0.1",0)); socket.create_connection(s.getsockname(),2); print("loopback")\n'
                 'for target in (("192.0.2.1",9),("localhost.invalid",9)):\n'
                 '  try: socket.create_connection(target,2)\n'
                 '  except PermissionError: print("denied")\n'
                 '  except socket.gaierror: print("no name")\n')
        done = subprocess.run(['/usr/bin/sandbox-exec', '-f', str(self.out / 'loopback-only.sb'), sys.executable, '-c', probe],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.stdout.split('\n')[:3], ['loopback', 'denied', 'no name'], done.stderr)

    def test_the_wrapper_sets_the_override_and_refuses_the_players_home(self):
        script = (self.out / 'kuluu-local.sh').read_text()
        self.assertIn('export KULUU_POL_HOST_OVERRIDE=127.0.0.1\n', script)
        done = subprocess.run([str(self.out / 'kuluu-local.sh')], env={'HOME': str(self.out), 'PATH': os.environ['PATH']},
                              capture_output=True, text=True)
        self.assertEqual(done.returncode, 2)


class ArgumentTests(unittest.TestCase):
    def test_links(self):
        self.assertEqual(pf.parse_link('8:0:0'), (8, 0, 0))
        for bad in ('8:0', '0:0:0', '8:64:0', '8:0:8', 'a:b:c'):
            with self.assertRaises(pf.argparse.ArgumentTypeError):
                pf.parse_link(bad)

    def test_the_loader_version_comes_from_the_vendored_server(self):
        self.assertEqual(len(pf.loader_version()), 3)


if __name__ == '__main__':
    unittest.main()
