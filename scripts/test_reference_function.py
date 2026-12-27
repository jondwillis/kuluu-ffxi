import json
import pathlib
import tempfile
import unittest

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


if __name__ == '__main__':
    unittest.main()
