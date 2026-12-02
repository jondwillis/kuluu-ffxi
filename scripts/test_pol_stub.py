"""Offline checks for scripts/pol_stub.py; no host, game or account access."""
import io
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(__file__))
import pol_stub as ps  # noqa: E402

FIXTURES = Path(__file__).resolve().parent / 'pol-stub'


def write_fixture(directory, fixture):
    path = Path(directory) / 'fixture.json'
    path.write_text(json.dumps(fixture))
    return path


class EncodingTests(unittest.TestCase):
    def test_handle_record_fields(self):
        record = ps.encode_handle({'name': 'Kuluuone', 'online': 2, 'status_flags': 5, 'slots': [3, None, 0]})
        self.assertEqual(len(record), 0x28)
        self.assertEqual(struct.unpack_from('<Q', record, 0)[0], 1)
        self.assertEqual(record[8:0x18], b'Kuluuone' + bytes(8))
        self.assertEqual(struct.unpack_from('<I', record, 0x18)[0], 2 | 5 << 2)
        self.assertEqual(list(record[0x20:0x28]), [1 | 3 << 1, 0, 1, 0, 0, 0, 0, 0])

    def test_handle_name_keeps_terminator_inside_sixteen_bytes(self):
        record = ps.encode_handle({'name': 'A' * 15})
        self.assertEqual(record[8:0x17], b'A' * 15)
        self.assertEqual(record[0x17], 0)
        with self.assertRaises(ps.FixtureError):
            ps.encode_handle({'name': 'A' * 16})
        with self.assertRaises(ps.FixtureError):
            ps.encode_handle({'name': 'Kuluué'})

    def test_invalid_handle_clears_bit_zero(self):
        record = ps.encode_handle({'valid': False, 'name': 'Gone'})
        self.assertEqual(record[0] & 1, 0)

    def test_content_record_fields(self):
        record = ps.encode_content({'content_id': 0x0DBC05, 'char_id': 0xF00001, 'world': 2, 'handle': 5})
        self.assertEqual(len(record), 0x68)
        self.assertEqual(record[0], 1)
        self.assertEqual(struct.unpack_from('<H', record, 2)[0], 1)
        self.assertEqual(struct.unpack_from('<I', record, 4)[0], 0xF0020001)
        self.assertEqual(struct.unpack_from('<I', record, 8)[0], 0x0DBC05)
        self.assertEqual(struct.unpack_from('<I', record, 0xc)[0], 0)
        q10 = struct.unpack_from('<Q', record, 0x10)[0]
        self.assertTrue(q10 & 0x8000)
        self.assertEqual(q10 >> 16 & 0x3f, 5)
        self.assertEqual(record[0x18:], bytes(0x68 - 0x18))

    def test_unregistered_content_clears_bit_fifteen(self):
        record = ps.encode_content({'content_id': 1, 'char_id': 1, 'world': 1, 'handle': None})
        self.assertEqual(struct.unpack_from('<Q', record, 0x10)[0], 0)

    def test_tables_place_records_by_index_and_leave_blanks(self):
        table = ps.encode_handles([{'index': 0, 'name': 'One'}, {'index': 2, 'name': 'Two'}])
        self.assertEqual(len(table), 64 * 0x28)
        self.assertEqual(table[0x28:0x50], bytes(0x28))
        self.assertEqual(table[0x50 + 8:0x50 + 11], b'Two')
        contents = ps.encode_contents([{'index': 63, 'content_id': 7}])
        self.assertEqual(len(contents), 64 * 0x68)
        self.assertEqual(struct.unpack_from('<I', contents, 63 * 0x68 + 8)[0], 7)
        with self.assertRaises(ps.FixtureError):
            ps.encode_handles([{'index': 1}, {'index': 1}])
        with self.assertRaises(ps.FixtureError):
            ps.encode_contents([{'index': 64}])

    def test_patch_writes_unknown_bytes_inside_the_record(self):
        record = ps.encode_handle({'name': 'X', 'patch': {'0x1c': '01020304'}})
        self.assertEqual(record[0x1c:0x20], bytes([1, 2, 3, 4]))
        with self.assertRaises(ps.FixtureError):
            ps.encode_handle({'patch': {'0x26': '010203'}})

    def test_host_hex_lengths_for_every_bundled_fixture(self):
        paths = sorted(FIXTURES.glob('*.json'))
        self.assertGreaterEqual(len(paths), 3)
        for path in paths:
            with self.subTest(path.name):
                _, env, _ = ps.load_fixture(path)
                self.assertEqual(len(env['FFXI_POL_HANDLES']), 5120)
                self.assertEqual(len(env['FFXI_POL_CONTENTS']), 13312)

    def test_no_handle_fixture_is_all_zero(self):
        _, env, _ = ps.load_fixture(FIXTURES / 'no-handle.json')
        self.assertEqual(set(env['FFXI_POL_HANDLES']), {'0'})
        self.assertEqual(set(env['FFXI_POL_CONTENTS']), {'0'})

    def test_bundled_handle_slots_name_valid_contents(self):
        for path in FIXTURES.glob('*.json'):
            _, env, _ = ps.load_fixture(path)
            handles = bytes.fromhex(env['FFXI_POL_HANDLES'])
            contents = bytes.fromhex(env['FFXI_POL_CONTENTS'])
            for h in range(64):
                for byte in handles[h * 0x28 + 0x20:h * 0x28 + 0x28]:
                    if byte & 1:
                        index = byte >> 1
                        with self.subTest(path.name, handle=h, content=index):
                            self.assertEqual(contents[index * 0x68] & 1, 1)
                            q10 = struct.unpack_from('<Q', contents, index * 0x68 + 0x10)[0]
                            self.assertEqual(q10 >> 16 & 0x3f, h)

    def test_host_default_leaves_variables_unset(self):
        with tempfile.TemporaryDirectory() as temp:
            _, env, _ = ps.load_fixture(write_fixture(temp, {}))
        self.assertEqual(env, {})

    def test_status_line(self):
        line = ps.encode_status({'handle': 0, 'chr': 3, 'mode': 1, 'openstat': 2, 'class': 1,
                                 'member_id': '5349474e', 'member_key': '0'})
        self.assertEqual(line, '0 3 1 2 1 5349474e 0')
        self.assertIsNone(ps.encode_status(None))

    def test_reply_validation(self):
        with tempfile.TemporaryDirectory() as temp:
            for replies in ({'status': {'result': 0}}, {'status': {'payload_hex': '00' * 16}},
                            {'contentlist': {'table': 'other'}}, {'msglist': {'delay_ms': -1}}):
                with self.subTest(replies), self.assertRaises(ps.FixtureError):
                    ps.load_fixture(write_fixture(temp, {'replies': replies}))
            _, _, merged = ps.load_fixture(write_fixture(temp, {'replies': {'status': {'result': -515}}}))
        self.assertEqual(merged['status']['result'], -515)
        self.assertEqual(merged['msglist']['result'], 1)


class ProtocolTests(unittest.TestCase):
    def test_parse_request_lines(self):
        data = struct.pack('<6i', 0, -1, 0, -2, -1, 1)
        self.assertEqual(ps.parse_request(f'[pol-req] begin 17 status {data.hex()}\n'), (17, 'status', data))
        self.assertEqual(ps.parse_request('[pol-req] begin 33 contentlist \n'), (33, 'contentlist', b''))
        self.assertEqual(ps.parse_request('[pol-req] begin 33 contentlist\n'), (33, 'contentlist', b''))
        for line in ('[recomp] game hosts -> 127.0.0.1\n', '[pol-req] begin x status 00\n',
                     '[pol-req] begin -1 status 00\n', '[pol-req] begin 1 status 0\n', 'pol-req 1 1\n'):
            with self.subTest(line):
                self.assertIsNone(ps.parse_request(line))

    def test_decode_requests(self):
        status = struct.pack('<6i', 2, 1, 0, -2, -1, 1)
        self.assertEqual(ps.decode_request('status', status),
                         {'handle': 2, 'chr': 1, 'mode': 0, 'openstat': -2, 'friendauth': -1, 'class': 1})
        self.assertEqual(ps.decode_request('msglist', b'\x10\x00'), {'cap': 16})
        header = bytearray(0x48)
        struct.pack_into('<I', header, 0x38, 300)
        self.assertEqual(ps.decode_request('msgread', bytes(header)), {'body_bytes': 300})

    def test_answer_lines(self):
        self.assertEqual(ps.format_answer(17, 1), 'pol-req 17 1\n')
        self.assertEqual(ps.format_answer(18, -260), 'pol-req 18 -260\n')
        self.assertEqual(ps.format_answer(19, 1, b'\x00\xab'), 'pol-req 19 1 00ab\n')

    def test_stub_answers_and_logs_each_request(self):
        _, env, replies = ps.load_fixture(FIXTURES / 'one-slot.json')
        host_stdin, log = io.StringIO(), io.StringIO()
        ticks = iter([10.0, 10.5, 11.0, 11.5])
        stub = ps.Stub(replies, env, host_stdin, log, clock=lambda: next(ticks))
        status = struct.pack('<6i', 0, -1, 0, -2, -1, 1).hex()
        self.assertFalse(stub.handle('[recomp] unrelated line\n'))
        self.assertTrue(stub.handle(f'[pol-req] begin 16 status {status}\n'))
        self.assertTrue(stub.handle('[pol-req] begin 33 contentlist \n'))
        self.assertTrue(stub.handle('[pol-req] begin 50 friendlist 00\n'))
        answers = host_stdin.getvalue().splitlines()
        self.assertEqual(answers[0], 'pol-req 16 1')
        self.assertEqual(answers[1], 'pol-req 33 1 ' + env['FFXI_POL_CONTENTS'])
        self.assertEqual(answers[2], 'pol-req 50 1')
        records = [json.loads(line) for line in log.getvalue().splitlines()]
        self.assertEqual([r['verb'] for r in records], ['status', 'contentlist', 'friendlist'])
        self.assertEqual(records[0]['decoded']['class'], 1)
        self.assertEqual(records[0]['slot'], 0)
        self.assertEqual(records[0]['gen'], 1)
        self.assertEqual(records[0]['elapsed'], 0.5)
        self.assertEqual(records[1]['reply']['payload_bytes'], 64 * 0x68)
        self.assertTrue(records[2]['unknown_verb'])

    def test_contentlist_without_fixture_table_keeps_host_table(self):
        with tempfile.TemporaryDirectory() as temp:
            _, env, replies = ps.load_fixture(write_fixture(temp, {'handles': []}))
        self.assertEqual(ps.answer_for('contentlist', replies, env), (1, b'', 0))

    def test_run_spawns_host_with_tables_and_answers_on_stdin(self):
        host = ('import os,sys\n'
                'print("[recomp] hello", flush=True)\n'
                'print("[pol-req] begin 16 contentlist ", flush=True)\n'
                'reply = sys.stdin.readline().split()\n'
                'sys.stderr.write("%s %s %d %d %s\\n" % (reply[1], reply[2], len(reply[3]),'
                ' len(os.environ["FFXI_POL_HANDLES"]), sys.argv[1:]))\n'
                'sys.exit(3)\n')
        with tempfile.TemporaryDirectory() as temp:
            script = Path(temp) / 'host.py'
            script.write_text(host)
            log = Path(temp) / 'log.jsonl'
            err = Path(temp) / 'err.txt'
            saved = os.dup(2)
            with err.open('w') as sink:
                os.dup2(sink.fileno(), 2)
                try:
                    out = io.StringIO()
                    real_stdout, sys.stdout = sys.stdout, out
                    try:
                        code = ps.main(['run', '--fixture', str(FIXTURES / 'one-slot.json'), '--log', str(log),
                                        '--', sys.executable, str(script)])
                    finally:
                        sys.stdout = real_stdout
                finally:
                    os.dup2(saved, 2)
                    os.close(saved)
            self.assertEqual(code, 3)
            self.assertEqual(out.getvalue(), '[recomp] hello\n')
            self.assertEqual(err.read_text().strip(), "16 1 13312 5120 ['--pol-status', 'stdio']")
            events = [json.loads(line) for line in log.read_text().splitlines()]
            self.assertEqual([e.get('event', e.get('verb')) for e in events], ['start', 'contentlist', 'exit'])
            self.assertEqual(events[-1]['requests'], 1)


if __name__ == '__main__':
    unittest.main()
