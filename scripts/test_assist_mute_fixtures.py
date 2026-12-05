"""Checks for the Assist Mute fixtures (kuluu-next-njac) and their SQL."""

import importlib.util
import struct
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import assist_mute_sql as sql  # noqa: E402

spec = importlib.util.spec_from_file_location('synthetic_provider', ROOT / 'scripts/synthetic_provider.py')
provider = importlib.util.module_from_spec(spec)
spec.loader.exec_module(provider)

RANK = 'assist-mute-mastery-rank6-0x01b'
NOTICES = {'assist-mute-notice-311-0x009': 311, 'assist-mute-notice-313-0x009': 313,
           'assist-mute-notice-335-0x009': 335, 'assist-mute-notice-337-0x009': 337,
           'assist-reply-316-0x009': 316}


class MuteList(unittest.TestCase):
    def test_list_statement_reads_the_search_server_fields(self):
        (statement,) = sql.list_sql()
        self.assertIn('accounts_sessions', statement)
        self.assertIn('muted=1', statement)
        self.assertTrue(statement.startswith('SELECT'))

    def test_list_needs_no_char_id(self):
        self.assertEqual(sql.main(['list']), None)

    def test_stage_still_needs_a_char_id(self):
        with self.assertRaises(SystemExit):
            sql.main(['stage'])

    def test_search_server_source_honours_the_bit(self):
        source = ROOT / 'build/lsb-server/src/search/data_loader.cpp'
        if not source.exists():
            self.skipTest('no LSB checkout')
        self.assertIn('player.flags1 |= 0x20000000', source.read_text())


class MasteryRank(unittest.TestCase):
    def setUp(self):
        self.registry = provider.load_registry()
        self.item = provider.fixture(self.registry, RANK)

    def base(self):
        data = bytearray(132)
        struct.pack_into('<H', data, 0, 0x01B | (132 // 4) << 9)
        data[16:32] = bytes(range(1, 17))  # job levels that must survive
        data[102] = 1
        return bytes(data)

    def test_render_over_a_capture_sets_only_the_rank(self):
        base = self.base()
        out = provider.render_packet(self.item['packet'], [], base)
        self.assertEqual(out[102], 6)
        self.assertEqual(out[:102] + out[103:], base[:102] + base[103:])

    def test_encoded_alone_is_refused(self):
        self.assertTrue(self.item['requires_base'])
        with self.assertRaises(SystemExit):
            provider.inject_command(self.registry, [RANK])

    def test_render_without_base_is_refused(self):
        args = provider.argparse.Namespace(fixture=RANK, set=[], id=None, index=None, pos=None, dir=0,
                                           base=None, bit=[], field=[], name=None, out=None)
        with self.assertRaises(SystemExit):
            provider.cmd_render(args)

    def test_rank_offset_matches_the_lsb_layout(self):
        header = (ROOT / 'vendor/server/src/map/packets/s2c/0x01b_job_info.h').read_text()
        self.assertLess(header.index('can_thumbs_up_mentor'), header.index('mentor_rank'))
        self.assertLess(header.index('mentor_rank'), header.index('mastery_rank'))
        offset = 4 + 92 + 4 + 1 + 1  # dancer block, encumbrance, thumbs up, mentor rank
        self.assertEqual(self.item['packet']['fields'][0]['offset'], offset)
        self.assertEqual(self.item['packet']['size'], 0x84)


class Notices(unittest.TestCase):
    def test_each_notice_encodes_its_message_id(self):
        registry = provider.load_registry()
        for fixture_id, mes in NOTICES.items():
            item = provider.fixture(registry, fixture_id)
            data = provider.encode_packet(item['packet'])
            self.assertEqual(struct.unpack_from('<H', data, 10)[0], mes, fixture_id)
            self.assertEqual(item['provenance'], registry['label'], fixture_id)
            self.assertEqual(provider.inject_command(registry, [fixture_id]), [f'!inject synthetic/{fixture_id}.bin'])

    def test_name_notices_carry_both_names(self):
        registry = provider.load_registry()
        data = provider.encode_packet(provider.fixture(registry, 'assist-mute-notice-311-0x009')['packet'])
        self.assertIn(b'string2 Surveyaux string3 Surveyref\0', data)


class MuteSql(unittest.TestCase):
    def test_stage_sets_flag_and_var(self):
        text = '\n'.join(sql.stage_sql(9))
        self.assertIn('UPDATE char_flags SET muted=1 WHERE charid=9;', text)
        self.assertIn("(9,'[ASSIST]Muted',1,2147483647)", text)

    def test_restore_undoes_stage(self):
        text = '\n'.join(sql.restore_sql(9))
        self.assertIn("DELETE FROM char_vars WHERE charid=9 AND varname='[ASSIST]Muted';", text)
        self.assertIn('UPDATE char_flags SET muted=0 WHERE charid=9;', text)

    def test_rejects_unsafe_ids(self):
        for bad in (0, -1, '9; DROP TABLE chars', True, None):
            with self.assertRaises(ValueError):
                sql.stage_sql(bad)

    def test_main_prints_sql_and_rejects_bad_id(self):
        self.assertEqual(sql.main(['save', '--char-id', '9']), None)
        with self.assertRaises(SystemExit):
            sql.main(['stage', '--char-id', '0'])


if __name__ == '__main__':
    unittest.main()
