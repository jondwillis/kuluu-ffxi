#!/usr/bin/env python3
"""Serve staged synthetic packets to trial clients with no LSB server, database, docker stack or lease.

  serverless_provider.py run --fixture std-message-324-master-level-sync --after 30
  serverless_provider.py inject std-message-324-master-level-sync     send it now to every client in the zone
  serverless_provider.py status                                       show each client's sign-in and zone state

`run` starts one independent loopback server for each client (default 2: reference and Kuluu). Each one signs
in one synthetic character, holds it in an empty zone and sends the `packet` recipes of
scripts/synthetic-provider/registry.json. `run` prints the launcher options for each client.
In the client's chat, `!inject synthetic/<fixture>.bin` sends one fixture to that client, as on the LSB provider.

Label every result `synthetic provider (not LSB-produced behaviour)`. Fixtures that need database rows, Lua,
zone state or a second character still need scripts/synthetic_provider.py.
The lobby and map protocol come from tools/staticserver.py in the pinned reference checkout (MIT).
The provider opens no outbound game connection, and it serves only loopback clients.
"""
import argparse
import importlib.util
import ipaddress
import json
import os
import re
import secrets
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

import lobby_provider
import synthetic_provider
from checkout_root import resolve

ROOT = Path(__file__).resolve().parents[1]
STATIC_SERVER = 'reference/xi-on-anything/tools/staticserver.py'
HUFFMAN = ROOT / 'vendor/server/res'
STATE = Path(os.environ.get('KULUU_SERVERLESS_STATE') or Path.home() / 'kuluu-serverless-provider')
LABEL = 'synthetic provider (not LSB-produced behaviour)'
LOOPBACK = '127.0.0.1'
# Each client's port block: auth, data, view, search, zone. No process listens on the search port.
BASE_PORT, PORT_STEP, CONTROL_PORT = 56431, 10, 56430
MAX_CLIENTS = 4
ACCOUNT = 'synthetic'
CHARACTER = 'Synthetic'
NO_LOBBY_SERVER = 332  # view error code LSB sends when it has no data connection
LOGIN_ERROR = 2  # auth `result` for a refused name or password
DATA_MESSAGE = 28  # 0xFE, 0xA1 and 0xA2 have this size in both clients
STEP_TIMEOUT = 10.0
LIVE_SECONDS = 10.0  # a client in a zone sends a datagram more often than this
# Key counter steps from the last list reply to the map key, the 0x07 included (lobby_wire.rs map_key_seed).
SELECT_STEPS = 4
ZONE_PACKETS = frozenset({0x00A, 0x00B})  # they move the session, so a fixture must not send them


def load_static():
    """The reference checkout's static server module, or None without that checkout."""
    path = resolve(STATIC_SERVER, ROOT)
    if not path.is_file():
        return None
    spec = importlib.util.spec_from_file_location('xi_staticserver', path)
    module = importlib.util.module_from_spec(spec)
    keep, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = keep
    # Its `data` and `auth` lines hold the map key and the account name.
    module.log = lambda tag, text: tag == 'zone' and print(f'[zone] {text}', file=sys.stderr, flush=True)
    return module


ss = load_static()


def is_loopback(host):
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def listen(kind, port, bind=LOOPBACK):
    """A bound loopback socket. Any other address is refused."""
    if not is_loopback(bind):
        raise SystemExit(f'serverless provider: refusing to bind {bind}: loopback only')
    sock = socket.socket(socket.AF_INET, kind)
    if kind == socket.SOCK_STREAM:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        sock.bind((bind, port))
    except OSError as error:
        sock.close()
        raise SystemExit(f'serverless provider: port {port}: {error.strerror}; choose another --base-port')
    if kind == socket.SOCK_STREAM:
        sock.listen(8)
    return sock


def staged_packet(registry, fixture_id, self_ids=None):
    """Encode one registry packet fixture; refuse a fixture that needs more than a packet."""
    item = synthetic_provider.fixture(registry, fixture_id)
    if item['kind'] != 'packet-injection' or 'packet' not in item:
        raise SystemExit(f"{fixture_id} is a {item['kind']} fixture: it needs the LSB provider")
    if item.get('requires_base'):
        raise SystemExit(f'{fixture_id} patches a captured packet: it needs the LSB provider')
    if int(item['packet']['opcode'], 16) in ZONE_PACKETS:
        raise SystemExit(f'{fixture_id} moves the map session: it needs the LSB provider')
    patches = synthetic_provider.self_patches(*self_ids) if self_ids else ()
    return synthetic_provider.render_packet(item['packet'], patches)


def fixture_of(path):
    """The fixture id in an `!inject` path such as synthetic/<id>.bin."""
    return Path(path).name.removesuffix('.bin')


class Client(ss.Server if ss else object):
    """The sign-in, lobby and zone of one client. Its state is never shared with another client."""

    def __init__(self, index, registry, fixtures=(), after=None, zone=None, pos=None, base_port=BASE_PORT,
                 self_ids=False, log=None):
        self.registry = registry
        self.after = after
        self.self_ids = (ss.DEFAULT_CHAR['char_id'], ss.TARGID) if self_ids else None
        self.staged = [(name, staged_packet(registry, name, self_ids and self.self_ids)) for name in fixtures]
        self.password = secrets.token_hex(12)
        self.log_file = log
        self.index = index
        self.tcp = {name: listen(socket.SOCK_STREAM, base_port and base_port + offset)
                    for offset, name in enumerate(('auth', 'data', 'view'))}
        self.udp = listen(socket.SOCK_DGRAM, base_port and base_port + 4)
        self.ports = {name: sock.getsockname()[1] for name, sock in self.tcp.items()}
        self.ports['search'] = base_port + 3 if base_port else 9
        self.ports['zone'] = self.udp.getsockname()[1]
        char = dict(ss.DEFAULT_CHAR, name=CHARACTER, server_name='Synthetic')
        if zone is not None:
            char['zone'] = zone
        char['pos'] = pos
        # ASCII: Kuluu reads only unsigned bytes here and signs in again for a hash that starts with zero.
        args = argparse.Namespace(public_ip=LOOPBACK, session_hash=f'KULUUSYNTHETIC{index:02d}'.encode().hex(),
                                  zone_port=self.ports['zone'], motd='Synthetic provider: no LSB server.')
        super().__init__(args, char, ss.Zones(None), ss.Huffman(HUFFMAN))
        self.base_key = bytes(self.key[:16])
        self.steps = 0
        self.data = None
        self.data_event = threading.Condition()
        self.data_seen = []
        self.zone_lock = threading.Lock()

    def log(self, event, **fields):
        record = {'ev': event, 'client': self.index, 'mono': round(time.monotonic(), 6), **fields}
        print(json.dumps(record), file=self.log_file or sys.stderr, flush=True)

    # sign-in ---------------------------------------------------------------------------------------
    def serve_auth(self, conn, addr):
        """Accept only the generated synthetic login. The request is never logged."""
        try:
            request = json.loads(conn.recv(8192).rstrip(b'\0').decode())
            good = (request.get('username'), request.get('password')) == (ACCOUNT, self.password)
            reply = {'result': 1, 'account_id': self.char['account_id'], 'session_hash': list(self.hash)} if good \
                else {'result': LOGIN_ERROR}
            self.log('auth', accepted=good)
            conn.sendall(json.dumps(reply).encode())
        except (OSError, ValueError, AttributeError):
            self.log('auth', accepted=False)
        finally:
            conn.close()

    def serve_data(self, conn, addr):
        """Follow the loader's data connection: 0xFE, then 0xA1 and 0xA2 as answers to 0x01 and 0x02."""
        with self.data_event:
            self.data, self.data_seen = conn, []
        buf = b''
        try:
            while chunk := conn.recv(4096):
                buf += chunk
                while len(buf) >= DATA_MESSAGE:
                    message, buf = buf[:DATA_MESSAGE], buf[DATA_MESSAGE:]
                    with self.data_event:
                        self.data_seen.append(message)
                        self.data_event.notify_all()
        except OSError:
            pass
        finally:
            with self.data_event:
                if self.data is conn:
                    self.data = None
                self.data_event.notify_all()
            conn.close()

    def ask_data(self, code, answer):
        """Send a 5-byte request on the data connection and return the client's message `answer`, or None."""
        with self.data_event:
            if not self.data_event.wait_for(lambda: self.data and self.data_seen, STEP_TIMEOUT):
                return None
            self.data_seen = [m for m in self.data_seen if m[0] != answer]
            self.data.sendall(bytes([code, 0, 0, 0, 0]))
            found = lambda: next((m for m in self.data_seen if m[0] == answer), None)  # noqa: E731
            self.data_event.wait_for(lambda: found() or self.data is None, STEP_TIMEOUT)
            message = found()
            self.data_seen = self.data_seen[:1]
            return message

    def data_list(self):
        """The 0x03 list: Kuluu reads it, the reference host ignores it (docs/lobby-provider.md)."""
        entry = {'content_id': self.char['char_id'], 'char_id': self.char['char_id'], 'world_id': 0}
        return lobby_provider.encode_data_list([entry])

    def view_reply(self, cmd, pkt):
        """As the static server, with the data-port exchange that both clients run before the reply.

        Kuluu reads a view reply that comes before the data-port message as a refusal.
        """
        if cmd == lobby_provider.C2S_LOGIN:
            self.steps = 1
        elif cmd == lobby_provider.C2S_GET_CHARS:
            if self.ask_data(0x01, 0xA1) is None:
                self.log('lobby_error', cmd='0x1f', error='no 0xA1 on the data port')
                return lobby_provider.encode_error(NO_LOBBY_SERVER)
            self.data.sendall(self.data_list())
        elif cmd == lobby_provider.C2S_SELECT:
            counter = (ss.VIEW_KEY + self.steps + SELECT_STEPS) & ss.M32
            self.key = bytearray(self.base_key + struct.pack('<I', counter))
            handoff = self.ask_data(0x02, 0xA2)
            if handoff is None:
                self.log('lobby_error', cmd='0x07', error='no 0xA2 on the data port')
                return lobby_provider.encode_error(NO_LOBBY_SERVER)
            self.log('map_key', matches_client=bytes(self.key) == handoff[1:21])
        reply = super().view_reply(cmd, pkt)
        if reply and cmd not in (lobby_provider.C2S_LOGIN, lobby_provider.C2S_SELECT):
            self.steps += lobby_provider.key_steps(cmd, reply[8])
        if reply and cmd == lobby_provider.C2S_SELECT:
            reply = bytearray(reply)
            struct.pack_into('<I', reply, 0x44, self.ports['search'])
            reply = lobby_provider.seal(reply)
        self.log('lobby', cmd=f'{cmd:#04x}', reply=f'{reply[8]:#04x}' if reply else None)
        return reply

    # plumbing --------------------------------------------------------------------------------------
    def accept(self, sock, handler, tls=None):
        while True:
            try:
                conn, addr = sock.accept()
            except OSError:
                return
            if not is_loopback(addr[0]):
                conn.close()
                continue
            threading.Thread(target=self.serve_one, args=(conn, addr, handler, tls), daemon=True).start()

    def serve_one(self, conn, addr, handler, tls):
        if tls:
            conn.settimeout(STEP_TIMEOUT)
            try:
                conn = tls.wrap_socket(conn, server_side=True)
            except OSError as error:
                self.log('tls_error', error=type(error).__name__)
                conn.close()
                return
        handler(conn, addr)

    def serve_zone(self, sock):
        while True:
            try:
                datagram, addr = sock.recvfrom(4096)
            except OSError:
                return
            if (out := self.zone_datagram(datagram, addr)) is not None:
                sock.sendto(out, addr)

    def zone_datagram(self, datagram, addr):
        """The reply to one map datagram, or None. A client that is not on loopback gets none."""
        if not is_loopback(addr[0]):
            return None
        with self.zone_lock:
            try:
                out = self.session_class.incoming(self, self.sessions.get(addr), addr, bytearray(datagram))
                if out is not None:
                    self.sessions[addr].heard = time.monotonic()
                return out
            except (struct.error, IndexError, ValueError) as error:
                self.log('zone_error', error=type(error).__name__)
                return None

    def start(self, tls):
        for name, handler in (('auth', self.serve_auth), ('data', self.serve_data), ('view', self.serve_view)):
            threading.Thread(target=self.accept, daemon=True,
                             args=(self.tcp[name], handler, tls if name == 'auth' else None)).start()
        threading.Thread(target=self.serve_zone, args=(self.udp,), daemon=True).start()
        return self

    def close(self):
        for sock in (*self.tcp.values(), self.udp):
            sock.close()

    def ready_session(self):
        """The newest session that is in the zone and still sends, or None."""
        now = time.monotonic()
        ready = [s for s in list(self.sessions.values())
                 if s.zone_ready is not None and not s.zoning and now - s.heard < LIVE_SECONDS]
        return max(ready, key=lambda s: s.zone_ready, default=None)

    def inject(self, fixtures):
        """Queue fixtures for the live zone session; return whether there is one."""
        packets = [(name, staged_packet(self.registry, name, self.self_ids)) for name in fixtures]
        with self.zone_lock:
            session = self.ready_session()
            if session is not None:
                session.stage(packets)
        return session is not None


class Session(ss.ZoneSession if ss else object):
    """An empty zone that also sends the staged packets, once, `after` seconds from the client's 0x00C."""

    def __init__(self, srv, addr):
        super().__init__(srv, addr)
        self.zone_ready = None  # when the client's 0x00C came
        self.heard = 0.0
        self.pending = list(srv.staged) if srv.after is not None else []

    def on_login(self):
        self.zone_ready = None
        super().on_login()

    def after_zone_in(self):
        super().after_zone_in()
        self.zone_ready = time.monotonic()
        self.srv.log('zone_in', zone=self.zone)

    def stage(self, packets):
        for name, packet in packets:
            self.queue.append(ss.Msg(packet))
            self.srv.log('staged', fixture=name, opcode=f'{struct.unpack_from("<H", packet)[0] & 0x1FF:#05x}')

    def command(self, words):
        if words[:1] != ['inject']:
            return super().command(words)
        try:
            self.stage([(fixture_of(word), staged_packet(self.srv.registry, fixture_of(word), self.srv.self_ids))
                        for word in words[1:]])
        except SystemExit as error:
            self.say(str(error))

    def build(self, client_hdr, next_id=True):
        if self.pending and self.zone_ready is not None and time.monotonic() - self.zone_ready >= self.srv.after:
            packets, self.pending = self.pending, []
            self.stage(packets)
        return super().build(client_hdr, next_id)


Client.session_class = Session


# --- start -------------------------------------------------------------------------------------------
def tls_files(state=None):
    """The provider's own self-signed certificate and key, made once."""
    state = STATE if state is None else state
    state.mkdir(mode=0o700, parents=True, exist_ok=True)
    cert, key = state / 'login.cert', state / 'login.key'
    if not (cert.is_file() and key.is_file()):
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '3650', '-subj',
                        '/CN=localhost', '-keyout', str(key), '-out', str(cert)], check=True, capture_output=True)
        key.chmod(0o600)
    return cert, key


def tls_context(cert, key):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(cert, key)
    return context


def write_credentials(client, state=None):
    """A private launcher credential file for the synthetic account of one client."""
    path = (STATE if state is None else state) / f'client-{client.index}.json'
    synthetic_provider.write_private(path, json.dumps({'user': ACCOUNT, 'password': client.password}) + '\n')
    return path


def control_reply(clients, request):
    """Answer one control request: {"cmd": "status"} or {"cmd": "inject", "fixtures": [...]}."""
    if request.get('cmd') == 'inject':
        try:
            return {'ok': True, 'sent': {c.index: c.inject(request['fixtures']) for c in clients}}
        except SystemExit as error:
            return {'ok': False, 'error': str(error)}
    if request.get('cmd') == 'status':
        return {'ok': True, 'label': LABEL, 'clients': {c.index: {
            'signed_in': c.data is not None, 'zone': c.char['zone'], 'in_zone': c.ready_session() is not None} for c in clients}}
    return {'ok': False, 'error': 'unknown command'}


def serve_control(sock, clients):
    while True:
        try:
            conn, addr = sock.accept()
        except OSError:
            return
        with conn:
            if not is_loopback(addr[0]):
                continue
            conn.settimeout(STEP_TIMEOUT)
            try:
                line = conn.makefile('r').readline()
                conn.sendall((json.dumps(control_reply(clients, json.loads(line))) + '\n').encode())
            except (OSError, ValueError, KeyError, TypeError, AttributeError):
                continue


def ask_control(port, request):
    try:
        with socket.create_connection((LOOPBACK, port), timeout=STEP_TIMEOUT) as conn:
            conn.sendall((json.dumps(request) + '\n').encode())
            return json.loads(conn.makefile('r').readline())
    except (OSError, ValueError) as error:
        raise SystemExit(f'serverless provider: no answer on control port {port}: {error}')


def cmd_run(args):
    if ss is None:
        raise SystemExit(f'serverless provider: {STATIC_SERVER} is missing: initialize the reference submodule')
    registry = synthetic_provider.load_registry()
    os.umask(0o077)
    cert, key = tls_files()
    log = open(args.log, 'a') if args.log else None
    control = listen(socket.SOCK_STREAM, args.control_port)
    clients = [Client(i, registry, args.fixture, args.after, args.zone, args.pos, args.base_port + i * PORT_STEP,
                      args.self_ids, log) for i in range(args.clients)]
    print(LABEL)
    for client in clients:
        client.start(tls_context(cert, key))
        ports = [str(client.ports[name]) for name in ('auth', 'data', 'view', 'search')]
        print(f'client {client.index}: --credentials {write_credentials(client)} --character {CHARACTER}\n'
              f'  run-reference.py: --server-ports {",".join(ports[:3])}\n'
              f'  run-client.py:    --server-ports {",".join(ports)} --certificate {cert}')
    print('Give each client its own number. Stop with Ctrl-C or SIGTERM.', flush=True)
    try:
        serve_control(control, clients)
    except KeyboardInterrupt:
        pass


def position(text):
    values = [float(value) for value in text.split(',')]
    if len(values) not in (3, 4):
        raise argparse.ArgumentTypeError('give x,y,z or x,y,z,rotation')
    return values[:3] + [int(values[3]) if len(values) == 4 else 0]


def client_count(text):
    if not re.fullmatch(r'\d+', text) or not 1 <= int(text) <= MAX_CLIENTS:
        raise argparse.ArgumentTypeError(f'give 1 to {MAX_CLIENTS}')
    return int(text)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--control-port', type=int, default=CONTROL_PORT)
    sub = parser.add_subparsers(dest='cmd', required=True)
    run = sub.add_parser('run', help='serve the clients in the foreground')
    run.add_argument('--fixture', action='append', default=[], help='a registry packet fixture; repeat for more')
    run.add_argument('--after', type=float, help='send the fixtures this many seconds after the first zone-in')
    run.add_argument('--zone', type=int, help='zone id (default 246, Port Jeuno)')
    run.add_argument('--pos', type=position, help='x,y,z[,rotation]; y is the height')
    run.add_argument('--self-ids', action='store_true', help="write the character's ids into UniqueNo and ActIndex")
    run.add_argument('--clients', type=client_count, default=2)
    run.add_argument('--base-port', type=int, default=BASE_PORT)
    run.add_argument('--log', help='append JSON event lines here (default stderr)')
    inject = sub.add_parser('inject', help='send fixtures now to every client in the zone')
    inject.add_argument('fixture', nargs='+')
    sub.add_parser('status', help='show each client')
    args = parser.parse_args(argv)
    if args.cmd == 'run':
        return cmd_run(args)
    request = {'cmd': 'status'} if args.cmd == 'status' else {'cmd': 'inject', 'fixtures': args.fixture}
    reply = ask_control(args.control_port, request)
    print(json.dumps(reply))
    failed = not reply.get('ok') or (args.cmd == 'inject' and not all(reply['sent'].values()))
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
