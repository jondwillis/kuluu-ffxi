#!/usr/bin/env python3
"""Synthetic PlayOnline service on loopback, so Kuluu's in-house PlayOnline sign-in can reach a local server.

  pol_fake_service.py serve --credentials FILE --server-ports AUTH,DATA,VIEW,SEARCH --out DIR --kuluu BINARY
                            [--link CONTENT_ID:HANDLE:POSITION ...]

It answers the chat service (51240), the profile service (51220) and, through two proxies, the lobby of a
local server. It logs each request with its decoded fields to DIR/requests.jsonl.

The protocol is the one that this repository's ffxi-pol crate speaks. So a run proves the order and the
bytes of Kuluu's requests. It does not prove that the real service accepts them.

serve writes these files to DIR for the launch:
  signin.json       made-up PlayOnline and Square Enix credentials, drawn at each start (mode 0600)
  launcher.json     a PlayOnline server profile that names 127.0.0.1 and the two proxy ports
  loopback-only.sb  a macOS sandbox profile that refuses each network peer except loopback, and name lookups
  kuluu-local.sh    runs BINARY in that sandbox with KULUU_POL_HOST_OVERRIDE=127.0.0.1
Launch with: scripts/run-client.py --executable DIR/kuluu-local.sh (no --credentials and no --character).

The service needs the local server's own account (--credentials), because the lobby accepts only a session
hash that its auth port issued. The status reply carries the MD5 of that hash as the session value, as the
server's own profile service does, because the server seeds the map key with that MD5.
The server reads the hash itself from each view packet header, where a PlayOnline client puts a packet MD5,
and from the data packets 0xFE and 0xA1, where Kuluu sends the session value. It also wants the account ID in
0xA1, where Kuluu sends 0. The proxies write these values.
"""
import argparse
import asyncio
import hashlib
import json
import math
import os
import re
import secrets
import shlex
import ssl
import struct
import sys
import time
from pathlib import Path

import lobby_provider as lp

ROOT = Path(__file__).resolve().parents[1]
# The only address this program binds or dials. There is no option to change it.
LOOPBACK = '127.0.0.1'
CHAT_PORT = 51240
PROFILE_PORT = 51220
MASK32 = 0xFFFFFFFF

# --- ffxi-pol crypto.rs ---------------------------------------------------------------------------------
SINES = tuple(int(abs(math.sin(i + 1)) * 2 ** 32) & MASK32 for i in range(64))
SHIFTS = (7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21)
MD5_IV = (0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476)
EXPAND_BYTES = 0x1000
LINE_BREAKS = b'\r\n'


def md5_transform(state, block):
    words = struct.unpack('<16I', block)
    a, b, c, d = state
    for i in range(64):
        if i < 16:
            f, g = (b & c) | (~b & d), i
        elif i < 32:
            f, g = (d & b) | (~d & c), (5 * i + 1) & 15
        elif i < 48:
            f, g = b ^ c ^ d, (3 * i + 5) & 15
        else:
            f, g = c ^ (b | (~d & MASK32)), (7 * i) & 15
        total = (a + (f & MASK32) + SINES[i] + words[g]) & MASK32
        shift = SHIFTS[(i // 16) * 4 + i % 4]
        a, d, c, b = d, c, b, (b + ((total << shift | total >> (32 - shift)) & MASK32)) & MASK32
    return tuple((x + y) & MASK32 for x, y in zip(state, (a, b, c, d)))


def md5_from(state, data):
    """MD5 of `data` from a given initial state. The key schedule needs a zero one after its first round."""
    padded = data + b'\x80' + bytes((55 - len(data)) % 64) + struct.pack('<Q', len(data) * 8)
    for offset in range(0, len(padded), 64):
        state = md5_transform(state, padded[offset:offset + 64])
    return struct.pack('<4I', *state)


def expand_key(key):
    out = bytearray(key)
    state = MD5_IV
    while len(out) < EXPAND_BYTES:
        out += md5_from(state, bytes(out))
        state = (0, 0, 0, 0)
    return bytes(out[:EXPAND_BYTES])


class PolBlowfish:
    """The key-derived Blowfish variant in output feedback; `stream` both enciphers and deciphers."""

    def __init__(self, key, iv):
        buf = expand_key(key)
        self.s = list(struct.unpack('>1024I', buf))
        self.p = [struct.unpack_from('>I', buf, i)[0] ^ self.s[i] for i in range(18)]
        for table in (self.p, self.s):
            for i in range(0, len(table), 2):
                table[i:i + 2] = self.encrypt_block(0, 0)
        self.iv = iv
        self.run = iv
        self.pos = 0

    def clone(self):
        other = object.__new__(PolBlowfish)
        other.__dict__.update(self.__dict__)
        return other

    def encrypt_block(self, left, right):
        s = self.s
        for i in range(16):
            left ^= self.p[i]
            mixed = (s[left >> 24] + s[256 + (left >> 16 & 0xFF)]) & MASK32
            right ^= ((mixed ^ s[512 + (left >> 8 & 0xFF)]) + s[768 + (left & 0xFF)]) & MASK32
            left, right = right, left
        return right ^ self.p[17], left ^ self.p[16]

    def stream(self, data, restart):
        """`restart` begins again at the IV (a line or a header). A body continues after its header."""
        if restart:
            self.run, self.pos = self.iv, 0
        out = bytearray()
        for plain in data:
            if self.pos % 8 == 0:
                self.run = self.encrypt_block(*self.run)
            mixed = plain ^ (self.run[self.pos % 8 // 4] >> 8 * (self.pos % 4) & 0xFF)
            self.pos += 1
            out.append(plain if plain in LINE_BREAKS or mixed in LINE_BREAKS else mixed)
        return bytes(out)


def checksum(data):
    """A wrapping sum of little-endian dwords; the last 1 to 3 bytes fill a dword from its top."""
    whole = len(data) // 4 * 4
    total = sum(struct.unpack(f'<{whole // 4}I', data[:whole]))
    tail = data[whole:]
    return (total + int.from_bytes(bytes(4 - len(tail)) + tail, 'little')) & MASK32


# --- ffxi-pol rsa.rs --------------------------------------------------------------------------------------
B64 = 'TSG8IncW3HFKokOg79qzeCmZs2yBYEQVAUxR5rbwi4P@jMDLtpvad0f_J1hlN6uX'
PUBLIC_EXPONENT = 0xFFFF
MODULUS_BYTES = 32


def encode_bits(data, width, alphabet):
    """Most significant bit first, without padding; the last character carries the remaining bits."""
    count = -(-len(data) * 8 // width)
    value = int.from_bytes(data, 'big') << (count * width - len(data) * 8)
    return ''.join(alphabet[value >> width * i & (1 << width) - 1] for i in reversed(range(count)))


def decode_bits(text, width, alphabet):
    value = 0
    for char in text:
        value = value << width | alphabet.index(char)
    size = len(text) * width // 8
    return (value >> len(text) * width - size * 8).to_bytes(size, 'big')


def encrypt_session_key(key, modulus_le, random=secrets.token_bytes):
    """Numeric 300's payload: the reversed key in a PKCS#1 v1.5 type-2 block under the client's modulus."""
    filler = b''
    while len(filler) < MODULUS_BYTES - 3 - len(key):
        filler += random(1).replace(b'\0', b'')
    block = b'\0\2' + filler + b'\0' + key[::-1]
    modulus = int.from_bytes(modulus_le, 'little')
    sealed = pow(int.from_bytes(block, 'big'), PUBLIC_EXPONENT, modulus)
    return encode_bits(sealed.to_bytes(MODULUS_BYTES, 'big'), 6, B64)


# --- ffxi-pol chat.rs -------------------------------------------------------------------------------------
B32 = 'N43OVHBJ1Y2C0WSXED5QFILRZMUTAPGK'
ID_ALPHABET = 'EFKAOYMJVNGTDSWBQLPCIRHZXU6328401795'


def frame_line(body):
    raw = body.encode()
    total = checksum(raw)
    return raw + bytes((total >> shift & 0x3F) + 0x3F for shift in (26, 20, 14, 8)) + b'\r\n'


def open_line(raw):
    """Return (body, checksum is right) of a received line."""
    line = raw.rstrip(b'\r\n')
    body = line[:-4].decode('latin-1')
    return body, len(line) >= 4 and frame_line(body).rstrip(b'\r\n') == line


def greeting_record(clock, client_ip, client_port):
    record = bytearray(0x18)
    struct.pack_into('>I', record, 0, clock)
    record[4:8] = bytes(int(part) for part in client_ip.split('.'))
    struct.pack_into('>H', record, 0x14, client_port)
    return bytes(record)


def routing_record(region, host_index):
    """The routing struct in wire order: the first 16-bit word of each 4-byte group is big-endian."""
    return struct.pack('>HB', region, host_index) + bytes(0x15)


def member_nick(member_id):
    """The nine-character NICK of a member ID."""
    value = 0
    for char in member_id:
        value = value * 36 + ID_ALPHABET.index(char)
    guard = 0xC000 << 32
    value = value & (1 << 41) - 1 | guard
    for k in (4, 3, 2, 1, 0):
        value ^= 0xFF << 8 * k & value >> 8
    value &= ~guard
    digits = ''
    for _ in range(8):
        digits = ID_ALPHABET[value % 36] + digits
        value //= 36
    return 'U' + digits


# --- ffxi-pol profile.rs, authcode.rs, status.rs, content.rs ------------------------------------------------
REQUEST_HEADER = 0x28
REPLY_HEADER = 0x18
MEMBER_LOGIN, WORLD_SELECT, STATUS, CONTENT_LIST = (4, 7), (4, 6), (4, 5), (1, 3)
TRANSACTIONS = {MEMBER_LOGIN: 'member-login', WORLD_SELECT: 'world-select', STATUS: 'status',
                CONTENT_LIST: 'content-list'}
# The client shows its generic service error for this status. The service sends it for a request it cannot serve.
REFUSED = 0xE2
SELECT_REPLY = 0x7C
STATUS_REPLY = 0x1C
CONTENT_RECORD = 0x68
CONTENTS_CLASS_DEFAULT = 0x3E8


def seal_body(payload):
    return payload + struct.pack('<I', checksum(payload))


def decode_status(body):
    """The status fields by the names in docs/playonline-status-request-fields-implement-5f9d-w22-20261228.md."""
    return {'handle': body[0x10], 'character_found': body[0x11], 'character_index': body[0x12],
            'login_mode': body[0x13], 'contents_class': struct.unpack_from('<H', body, 0x14)[0],
            'open_status_plus1': body[0x16], 'friend_auth': body[0x17], 'changed': body[0x18],
            'constant': body[0x19]}


def login_digest(password, minute):
    """The member-login proof: SHA-1 over the salted password digest in hex and the minute as decimal."""
    inner = hashlib.sha1(password.encode('latin-1')).hexdigest()
    secret = hashlib.sha1(f'{inner}playonline'.encode()).hexdigest()
    return hashlib.sha1(f'{secret}{minute}'.encode()).digest()


def content_record(index, content_id, handle, position):
    record = bytearray(CONTENT_RECORD)
    record[0], record[4], record[5], record[6] = index, 1, handle, position
    struct.pack_into('<H', record, 0x08, 1)
    # The local server reuses the character ID as the content ID and has one world, number 0.
    struct.pack_into('<II', record, 0x0C, content_id & 0xFFFF | (content_id >> 16 & 0xFF) << 24, content_id)
    return bytes(record)


def parse_link(text):
    try:
        content_id, handle, position = (int(part) for part in text.split(':'))
    except ValueError:
        raise argparse.ArgumentTypeError('a link is CONTENT_ID:HANDLE:POSITION') from None
    if not (0 < content_id < 1 << 24 and 0 <= handle < 64 and 0 <= position < 8):
        raise argparse.ArgumentTypeError('a link takes a content ID up to 24 bits, handle 0..63, position 0..7')
    return content_id, handle, position


# The authCode field of the 0x26 lobby login, as build_lobby_login in kuluu-session writes it.
AUTH_CODE = slice(0x34, 0x74)
DATA_HELLO = 0xFE


# --- the local server's auth port ---------------------------------------------------------------------------
LOGIN_ATTEMPT = 0x10
LOGIN_SUCCESS = 1


def loader_version():
    """The loader version that the vendored auth server accepts."""
    source = (ROOT / 'vendor/server/src/login/auth_session.h').read_text()
    found = re.search(r'SupportedXiloaderVersion[^{;]*\{\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\}', source)
    if not found:
        raise SystemExit('auth_session.h names no SupportedXiloaderVersion')
    return [int(part) for part in found.groups()]


async def local_sign_in(port, user, password, version):
    """Sign in at the local auth port. Return (account ID, session hash)."""
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    # The peer is this host's own server with its self-signed certificate.
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    for _ in range(8):
        reader, writer = await asyncio.open_connection(LOOPBACK, port, ssl=context)
        try:
            writer.write(json.dumps({'command': LOGIN_ATTEMPT, 'username': user, 'password': password,
                                     'version': version}).encode())
            await writer.drain()
            raw = b''
            while True:
                chunk = await asyncio.wait_for(reader.read(65536), 15)
                raw += chunk
                try:
                    reply = json.loads(raw)
                    break
                except ValueError:
                    if not chunk:
                        raise RuntimeError('the local auth server closed without a reply') from None
        finally:
            writer.close()
        if reply.get('result') != LOGIN_SUCCESS:
            raise RuntimeError(f"the local auth server refused the account: {reply.get('error_message') or reply.get('result')}")
        session = bytes(reply['session_hash'])
        # The server cuts the hash at a zero byte, so its lobby cannot find a hash that has one.
        if len(session) == 16 and 0 not in session:
            return reply['account_id'], session
    raise RuntimeError('the local auth server gave no usable session hash')


# --- the service --------------------------------------------------------------------------------------------
class Session:
    """One chat sign-in. Its cipher serves each later profile transaction."""

    def __init__(self, clock):
        self.clock = clock
        self.started = time.monotonic()
        self.key = secrets.token_bytes(8)
        self.cipher = None
        self.account_id = None
        self.hash = None

    def minutes(self):
        """The minute stamps that a client with a small clock difference can send."""
        now = self.clock + int(time.monotonic() - self.started)
        return [now // 60 * 60 + step for step in (0, -60, 60)]


class Service:
    def __init__(self, signin, server_ports, server_login, links, log, version=None):
        self.signin = signin
        self.auth_port, self.data_port, self.view_port, _ = server_ports
        self.server_login = server_login
        self.links = links
        self.stream = log
        self.version = version
        self.session = None
        self.started = time.monotonic()
        self.count = 0
        self.servers = []
        self.connections = set()

    def log(self, service, request, **fields):
        self.count += 1
        self.stream.write(json.dumps({'n': self.count, 'wall': round(time.time(), 3),
                                      'elapsed': round(time.monotonic() - self.started, 3),
                                      'service': service, 'request': request, **fields}) + '\n')
        self.stream.flush()

    # chat
    async def chat(self, reader, writer):
        host, port = writer.get_extra_info('peername')[:2]
        session = Session(int(time.time()))
        challenge = encode_bits(greeting_record(session.clock, host, port), 5, B32)
        self.log('chat', 'connect')
        writer.write(frame_line(f'020 target {challenge}'))
        body, good = open_line(await reader.readline())
        found = re.fullmatch(r'USER x (\d+) \* :(\S+)', body)
        modulus = decode_bits(found[2], 6, B64)[:MODULUS_BYTES] if found else b''
        self.log('chat', 'USER', checksum_ok=good, mode=found and int(found[1]), modulus_bytes=len(modulus))
        if not good or len(modulus) != MODULUS_BYTES:
            return
        session.cipher = PolBlowfish(session.key, struct.unpack('<2I', modulus[:8]))
        writer.write(frame_line(f'300 target {encrypt_session_key(session.key, modulus)}'))
        body, good = open_line(session.cipher.stream(await reader.readline(), True))
        nick, _, rest = body.removeprefix('NICK ').partition(':')
        digest, _, token = rest.partition(':')
        want = hashlib.md5((challenge + self.signin['playonline_password']).encode()).hexdigest()
        nick_ok = nick == member_nick(self.signin['playonline_id'])
        self.log('chat', 'NICK', checksum_ok=good, nick_ok=nick_ok, digest_ok=digest == want,
                 token_chars=len(token))
        if not (good and nick_ok and digest == want):
            writer.write(session.cipher.stream(frame_line('464 target :Password incorrect'), True))
            return
        routing = encode_bits(routing_record(0, 0), 5, B32)
        for line in (f'300 target {routing}', '422 target :MOTD File is missing'):
            writer.write(session.cipher.stream(frame_line(line), True))
        self.session = session
        while line := await reader.readline():
            body, good = open_line(session.cipher.stream(line, True))
            self.log('chat', 'line', checksum_ok=good, text=body)
        self.log('chat', 'close')

    # profile
    async def profile(self, reader, writer):
        handshake = await reader.readexactly(REQUEST_HEADER)
        token = secrets.token_bytes(4)
        writer.write(bytes(0x14) + token)
        session = self.session
        if session is None:
            self.log('profile', 'handshake', error='no chat sign-in')
            return
        cipher = session.cipher.clone()
        head = cipher.stream(await reader.readexactly(REQUEST_HEADER), True)
        transaction = head[1], head[2]
        declared = struct.unpack_from('<I', head, 4)[0]
        if declared > 0x10000:
            self.log('profile', 'malformed', header_hex=head[:0x18].hex())
            return
        body, body_ok = b'', True
        if declared:
            raw = cipher.stream(await reader.readexactly(declared), False)
            body = raw[:-4]
            body_ok = seal_body(body) == raw
        identity = (self.signin['playonline_id'] + self.signin['playonline_password']).encode()
        fields = {'cmd': transaction[0], 'sub': transaction[1], 'magic': head[0], 'declared': declared,
                  'family': struct.unpack_from('<H', handshake, 4)[0],
                  'authenticator_ok': head[0x18:] == hashlib.md5(identity + token).digest(),
                  'checksum_ok': body_ok, 'body_hex': body.hex()}
        status, reply = await self.answer(session, transaction, body, fields)
        if not (fields['authenticator_ok'] and body_ok):
            status, reply = REFUSED, b''
        self.log('profile', TRANSACTIONS.get(transaction, 'unknown'), **fields,
                 reply={'status': status, 'bytes': len(reply)})
        header = bytearray(REPLY_HEADER)
        header[1] = status
        struct.pack_into('<I', header, 4, len(reply))
        writer.write(cipher.stream(bytes(header), True) + cipher.stream(reply, False))

    async def answer(self, session, transaction, body, fields):
        """Return (status, reply body) and add the decoded request to `fields`."""
        if transaction == MEMBER_LOGIN and len(body) == 0x3C:
            name = body[1:0x12].split(b'\0')[0].decode('latin-1')
            proofs = [login_digest(self.signin['square_enix_password'], minute) for minute in session.minutes()]
            fields['decoded'] = {'mode': body[0], 'name_ok': name == self.signin['square_enix_id'],
                                 'digest_ok': body[0x20:0x34] in proofs, 'otp': any(body[0x12:0x18])}
            # The digest is a proof of the password, made up or not, so the log leaves it out.
            fields['body_hex'] = body[:0x20].hex() + '..'
            good = fields['decoded']['name_ok'] and fields['decoded']['digest_ok']
            return (0, b'') if good else (0x6F, b'')
        if transaction == WORLD_SELECT and len(body) == 0x14:
            fields['decoded'] = dict(zip(('content_index', 'service_available', 'service_index', 'context_unset'),
                                         body[0x10:0x14]))
            reply = bytearray(SELECT_REPLY)
            struct.pack_into('<H', reply, 4, CONTENTS_CLASS_DEFAULT)
            return 0, seal_body(bytes(reply))
        if transaction == STATUS and len(body) == 0x24:
            fields['decoded'] = decode_status(body)
            if session.hash is None:
                try:
                    session.account_id, session.hash = await local_sign_in(
                        self.auth_port, *self.server_login, self.version or loader_version())
                except (OSError, RuntimeError, asyncio.TimeoutError) as error:
                    fields['error'] = str(error)
                    return REFUSED, b''
            value = hashlib.md5(session.hash).digest()
            return 0, seal_body(value + bytes(STATUS_REPLY - 16))
        if transaction == CONTENT_LIST and not body:
            records = b''.join(content_record(i, *link) for i, link in enumerate(self.links))
            fields['decoded'] = {}
            return 0, bytes([len(self.links)]) + bytes(7) + records
        return REFUSED, b''

    # lobby proxies
    async def view(self, reader, writer):
        async def requests(server):
            async for packet in lp.frames(reader):
                head = packet and lp.header(packet)
                if not head:
                    break
                packet = bytearray(packet)
                fields = {'cmd': f'{head[1]:#04x}', 'bytes': len(packet), 'md5_ok': lp.sealed(packet)}
                if head[1] == lp.C2S_LOGIN:
                    fields['auth_code_set'] = any(packet[AUTH_CODE])
                if head[1] == lp.C2S_SELECT:
                    fields['content_id'] = struct.unpack_from('<I', packet, 0x1C)[0]
                self.log('view', 'packet', **fields)
                if self.session and self.session.hash:
                    packet[lp.IDENT] = self.session.hash
                server.write(bytes(packet))
                await server.drain()

        await self.bridge(writer, self.view_port, requests)

    async def data(self, reader, writer):
        async def requests(server):
            # Each client packet on this port is 28 bytes.
            while packet := bytearray(await reader.readexactly(28)):
                fields = {'cmd': f'{packet[0]:#04x}'}
                if packet[0] in (DATA_HELLO, lp.DATA_CHAR_LIST_REQ) and self.session and self.session.hash:
                    packet[lp.DATA_HASH] = self.session.hash
                if packet[0] == lp.DATA_CHAR_LIST_REQ and self.session and self.session.hash:
                    fields['account_id_sent'] = struct.unpack('<I', packet[lp.DATA_ACCOUNT])[0]
                    packet[lp.DATA_ACCOUNT] = struct.pack('<I', self.session.account_id)
                self.log('data', 'packet', **fields)
                server.write(bytes(packet))
                await server.drain()

        await self.bridge(writer, self.data_port, requests)

    async def bridge(self, writer, port, requests):
        """Join a client to the local server; `requests` forwards its packets, and replies pass unchanged."""
        server_reader, server_writer = await asyncio.open_connection(LOOPBACK, port)
        replies = asyncio.create_task(lp.pipe(server_reader, writer))
        try:
            await requests(server_writer)
        finally:
            server_writer.close()
            await replies

    def guarded(self, name, handler):
        async def run(reader, writer):
            self.connections.add(writer)
            self.log(name, 'accept')
            try:
                await handler(reader, writer)
                await writer.drain()
            except (asyncio.IncompleteReadError, ConnectionError):
                self.log(name, 'closed by peer')
            except OSError as error:
                self.log(name, 'error', error=str(error))
            finally:
                self.connections.discard(writer)
                writer.close()
        return run

    async def start(self, chat_port=CHAT_PORT, profile_port=PROFILE_PORT):
        """Listen on loopback. Return the ports of chat, profile, data and view."""
        for name, handler, port in (('chat', self.chat, chat_port), ('profile', self.profile, profile_port),
                                    ('data', self.data, 0), ('view', self.view, 0)):
            self.servers.append(await asyncio.start_server(self.guarded(name, handler), LOOPBACK, port))
        return [server.sockets[0].getsockname()[1] for server in self.servers]

    async def close(self):
        for server in self.servers:
            server.close()
        for writer in list(self.connections):
            writer.close()
        await asyncio.sleep(0)


# --- launch files --------------------------------------------------------------------------------------------
PROFILE_NAME = 'Local PlayOnline trial'

# The later rule wins. DNS goes through the mDNSResponder socket, so a name lookup fails too.
SANDBOX = '''(version 1)
(allow default)
(deny network-outbound)
(allow network-outbound (remote ip "localhost:*"))
(allow network-outbound (remote unix-socket))
(deny network-outbound (literal "/private/var/run/mDNSResponder"))
'''


def made_up_credentials():
    letters, digits = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', '0123456789'

    def pick(alphabet, count):
        return ''.join(secrets.choice(alphabet) for _ in range(count))

    return {'playonline_id': pick(letters, 4) + pick(digits, 4), 'playonline_password': pick(letters.lower(), 10),
            'square_enix_id': 'SYN' + pick(letters, 6), 'square_enix_password': pick(letters.lower(), 10)}


def launcher_store(signin, data_port, view_port, server_ports):
    profile = {'name': PROFILE_NAME, 'host': LOOPBACK, 'auth_port': server_ports[0], 'data_port': data_port,
               'view_port': view_port, 'search_port': server_ports[3], 'flavor': 'playonline',
               'terms_acknowledged': True}
    account = {'server_name': PROFILE_NAME, 'username': signin['playonline_id'], 'remember_password': False,
               'square_enix_id': signin['square_enix_id']}
    return {'servers': [profile], 'accounts': [account], 'last_used': [PROFILE_NAME, signin['playonline_id']]}


def wrapper(out, kuluu):
    sandbox, store, binary = (shlex.quote(str(path)) for path in (out / 'loopback-only.sb', out / 'launcher.json', kuluu))
    return f'''#!/bin/sh
# Runs Kuluu with loopback as its only network. Written by scripts/pol_fake_service.py.
set -eu
# The launcher gives each trial its own HOME. Without one, this would replace the player's server list.
case "$HOME" in */verification-runtime/*) ;; *) echo "kuluu-local: launch through scripts/run-client.py" >&2; exit 2;; esac
config="$HOME/Library/Application Support/kuluu"
mkdir -p "$config"
install -m 600 {store} "$config/launcher.json"
export KULUU_POL_HOST_OVERRIDE={LOOPBACK}
exec /usr/bin/sandbox-exec -f {sandbox} {binary} "$@"
'''


def write_private(path, text, mode=0o600):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode)
    with os.fdopen(fd, 'w') as handle:
        handle.write(text)
    path.chmod(mode)


def write_launch_files(out, signin, ports, server_ports, kuluu):
    _, _, data_port, view_port = ports
    write_private(out / 'signin.json', json.dumps(signin, indent=2) + '\n')
    write_private(out / 'launcher.json', json.dumps(launcher_store(signin, data_port, view_port, server_ports), indent=2) + '\n')
    write_private(out / 'loopback-only.sb', SANDBOX)
    write_private(out / 'kuluu-local.sh', wrapper(out, kuluu), 0o700)


async def serve(args):
    login = json.loads(args.credentials.read_text())
    args.out.mkdir(parents=True, exist_ok=True)
    signin = made_up_credentials()
    with open(args.out / 'requests.jsonl', 'a') as log:
        service = Service(signin, args.server_ports, (login['user'], login['password']), args.link, log)
        ports = await service.start()
        write_launch_files(args.out, signin, ports, args.server_ports, args.kuluu.resolve())
        service.log('service', 'start', links=args.link, listen=dict(zip(('chat', 'profile', 'data', 'view'), ports)))
        print(f"fake PlayOnline service on {LOOPBACK}: chat,profile,data,view {','.join(map(str, ports))}; files in {args.out}",
              flush=True)
        try:
            await asyncio.Event().wait()
        finally:
            await service.close()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='command', required=True)
    run = sub.add_parser('serve', help='run the service until it is interrupted')
    run.add_argument('--credentials', type=Path, required=True, help="private JSON file with the local server account's user and password")
    run.add_argument('--server-ports', type=lp.parse_ports, required=True, help='loopback auth,data,view,search ports of the local server')
    run.add_argument('--out', type=lambda text: Path(text).resolve(), required=True, help='directory for the request log and the launch files')
    run.add_argument('--kuluu', type=Path, required=True, help='Kuluu executable that kuluu-local.sh runs')
    run.add_argument('--link', type=parse_link, action='append', default=[], metavar='CONTENT_ID:HANDLE:POSITION',
                     help='one content ID list record, registered to a handle; repeatable')
    args = parser.parse_args(argv)
    if sys.platform != 'darwin':
        parser.error('the loopback-only launch uses the macOS sandbox; run this on a Mac.')
    try:
        asyncio.run(serve(args))
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == '__main__':
    sys.exit(main())
