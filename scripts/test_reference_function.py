import contextlib
import io
import json
import pathlib
import struct
import tempfile
import unittest
from unittest import mock

import reference_function as rf

C = """void f_1000abcd(Guest* g)
{
    /* 1000abcd: push ebp */
    g->esp -= 4;
L_1000abce:
    /* 1000abce: call 0x1000b000 */
    f_1000b000(g);
}
"""


class ReferenceFunction(unittest.TestCase):
    def setUp(self):
        self.root = pathlib.Path(tempfile.mkdtemp())
        (self.root / 'reference').mkdir()
        (self.root / 'reference/baseline.json').write_text(
            json.dumps({'reference_root': 'build/ref', 'game_build': '2026-11-02'}))

    def tree(self, name, build):
        tree = self.root / name / 'generated'
        (tree / 'all').mkdir(parents=True)
        (tree / 'build.json').write_text(json.dumps({'build': build}))
        (tree / 'all/funcs_000.c').write_text(C)
        return tree

    def test_a_tree_of_another_game_build_is_refused(self):
        self.tree('reference/xi-on-anything', '2026-09-03')
        with self.assertRaisesRegex(SystemExit, '2026-09-03'):
            rf.baseline_tree(self.root)

    def test_the_submodule_serves_when_it_holds_the_baseline_build(self):
        tree = self.tree('reference/xi-on-anything', '2026-11-02')
        self.assertEqual(rf.baseline_tree(self.root), (tree, '2026-11-02'))

    def test_the_listing_holds_instructions_and_labels_only(self):
        (_, body), = rf.functions(self.tree('build/ref', '2026-11-02'))
        self.assertEqual(rf.listing(body), ['1000abcd: push ebp', 'L_1000abce:', '1000abce: call 0x1000b000'])

    def test_references_match_whole_constants_in_operands_only(self):
        (_, body), = rf.functions(self.tree('build/ref', '2026-11-02'))
        self.assertEqual(rf.references(body, 0x1000b000), ['1000abce: call 0x1000b000'])
        self.assertEqual(rf.references(body, 0x1000), [])
        self.assertEqual(rf.references(body, 0x1000b000, 1), ['L_1000abce:', '1000abce: call 0x1000b000'])

    def test_a_function_that_the_host_wraps_lists_its_original_code(self):
        tree = self.tree('build/ref', '2026-11-02')
        wrapped = C.replace('f_1000abcd(Guest', 'f_1000abcd_body(Guest')
        wrapper = 'void f_1000abcd(Guest* g)\n{\n    f_1000abcd_body(g);\n}\n'
        patch = C.replace('f_1000abcd(Guest', 'f_1000abcd_p_mod(Guest').replace('push ebp', 'nop')
        (tree / 'all/funcs_000.c').write_text(wrapped + patch + wrapper)
        out = io.StringIO()
        with mock.patch.object(rf.build_storage, 'PRIMARY', self.root), contextlib.redirect_stdout(out):
            self.assertEqual(rf.main(['1000abcd']), 0)
        self.assertIn('1000abcd: push ebp', out.getvalue())
        self.assertIn('the host can replace', out.getvalue())
        self.assertNotIn('nop', out.getvalue())

    @staticmethod
    def image():
        image = bytearray(0x400)
        struct.pack_into('<I', image, 0x3c, 0x80)
        struct.pack_into('<H', image, 0x86, 1)
        struct.pack_into('<H', image, 0x94, 0xe0)
        struct.pack_into('<I', image, 0xb4, 0x10000000)
        struct.pack_into('<III', image, 0x80 + 24 + 0xe0 + 12, 0x1000, 0x14, 0x200)
        image[0x200:0x214] = struct.pack('<I', 0x1000abcd) + b'Kuluu\0' + bytes(10)
        return bytes(image)

    def test_data_reads_the_loaded_address_and_stops_at_the_section_end(self):
        image = self.image()
        lines = rf.dump(image, 0x10001000, 64)
        self.assertEqual(len(lines), 2)
        self.assertTrue(lines[0].startswith('10001000: 1000abcd '))
        self.assertTrue(lines[0].endswith('....Kuluu.......'))
        self.assertEqual(rf.dump(image, 0x10002000, 16), [])

    def test_a_table_entry_that_holds_the_address_is_found(self):
        self.assertEqual(rf.table_entries(self.image(), 0x1000abcd), [0x10001000])
        self.assertEqual(rf.table_entries(self.image(), 0x1000abce), [])

    def test_a_text_is_found_from_any_part_with_the_address_of_its_start(self):
        image = self.image().replace(b'\x10Kuluu', b'\x00Kuluu')
        self.assertEqual(rf.strings(image, 'uluu'), [(0x10001004, 'Kuluu')])
        self.assertEqual(rf.strings(self.image(), 'absent'), [])

    def test_the_constant_index_finds_the_functions_that_a_scan_finds(self):
        tree = self.tree('build/ref', '2026-11-02')
        index = rf.function_index(tree, self.root / 'functions.json')
        constants = rf.constant_index(tree, self.root / 'constants.json')
        self.assertEqual([name for name, _ in rf.users(tree, index, constants, 0x1000b000)], ['f_1000abcd'])
        self.assertEqual(list(rf.users(tree, index, constants, 0x1000)), [])

    def test_an_address_inside_a_function_names_it_and_the_index_follows_a_new_tree(self):
        tree = self.tree('build/ref', '2026-11-02')

        def run(address):
            out = io.StringIO()
            with mock.patch.object(rf.build_storage, 'PRIMARY', self.root), contextlib.redirect_stdout(out):
                return rf.main([address]), out.getvalue()

        code, text = run('1000abce')
        self.assertEqual(code, 0)
        self.assertIn('f_1000abce is inside f_1000abcd', text)
        self.assertEqual(run('1000abff')[0], 1)
        (tree / 'all/funcs_000.c').write_text(C.replace('abcd', 'aaaa'))
        self.assertEqual(run('1000aaaa')[0], 0)


if __name__ == '__main__':
    unittest.main()
