#!/usr/bin/env python3
"""List the instructions or callers of a function in the baseline translation.

Reads the generated tree of the baseline game, so an address never comes from
another game version. The output is evidence to read, never text to copy into
Kuluu or a document.

    reference_function.py 1014d240              instruction listing
    reference_function.py 1014d240 --callers    functions that name it
"""
import argparse
import json
import pathlib
import re
import sys

import build_storage

FUNCTION = re.compile(r'^void (f_[0-9a-f]{8})\(Guest\* g\)\n\{.*?^\}', re.M | re.S)
LINE = re.compile(r'^ +/\* ([0-9a-f]{8}: .*?) \*/|^(L_[0-9a-f]+)', re.M)


def baseline_tree(root):
    """Return the generated tree and its build date; refuse one of another build."""
    want = json.loads((pathlib.Path(root) / 'reference/baseline.json').read_text())
    roots = (want['reference_root'], 'reference/xi-on-anything')
    seen = []
    for name in roots:
        tree = pathlib.Path(root) / name / 'generated'
        try:
            build = json.loads((tree / 'build.json').read_text())['build']
        except (OSError, ValueError, KeyError):
            continue
        if build == want['game_build']:
            return tree, build
        seen.append(f'{tree} is {build}')
    raise SystemExit(f"no translation of game build {want['game_build']}: " + ('; '.join(seen) or 'no tree found'))


def functions(tree):
    """Yield (name, body) for every translated function of FFXiMain.dll."""
    for path in sorted((tree / 'all').glob('funcs_*.c')):
        for match in FUNCTION.finditer(path.read_text(errors='replace')):
            yield match[1], match[0]


def listing(body):
    """Return the instruction and label lines of one function body."""
    return [match[1] or match[2] + ':' for match in LINE.finditer(body)]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('address', nargs='+', help='function start, with or without f_ or 0x')
    parser.add_argument('--callers', action='store_true', help='print the functions that name each address')
    args = parser.parse_args(argv)
    names = ['f_' + re.sub(r'^(f_|0x)', '', a.lower()).zfill(8) for a in args.address]
    tree, build = baseline_tree(build_storage.PRIMARY)
    print(f'# {tree} (game build {build})')
    found = {name: [] for name in names}
    for name, body in functions(tree):
        for wanted in names:
            if args.callers:
                if name != wanted and wanted[2:] in body:
                    found[wanted].append(name)
            elif name == wanted:
                found[wanted] = listing(body)
    for name, lines in found.items():
        print(f'== {name}' + ('' if lines else ': not found'))
        print('\n'.join(lines))
    return 0 if all(found.values()) else 1


if __name__ == '__main__':
    sys.exit(main())
