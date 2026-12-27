#!/usr/bin/env python3
"""List the instructions or callers of a function in the baseline translation.

Reads the generated tree of the baseline game, so an address never comes from
another game version. The output is evidence to read, never text to copy into
Kuluu or a document.

    reference_function.py 1014d240              instruction listing
    reference_function.py 1014d240 --callers    functions that name it
    reference_function.py 0x5e --refs -C 2      instructions that hold the constant or address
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


def references(body, value, context=0):
    """Return the listed lines whose instruction holds the constant, with neighbours."""
    lines = listing(body)
    token = re.compile(rf'\b0x0*{value:x}\b', re.I)
    keep = set()
    for index, line in enumerate(lines):
        if token.search(line.partition(': ')[2]):
            keep.update(range(max(0, index - context), min(len(lines), index + context + 1)))
    return [lines[index] for index in sorted(keep)]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('address', nargs='+', help='function start, with or without f_ or 0x')
    parser.add_argument('--callers', action='store_true', help='print the functions that name each address')
    parser.add_argument('--refs', action='store_true', help='read each argument as a hex constant and list its uses')
    parser.add_argument('-C', '--context', type=int, default=0, help='instructions kept around each --refs use')
    args = parser.parse_args(argv)
    tree, build = baseline_tree(build_storage.PRIMARY)
    print(f'# {tree} (game build {build})')
    if args.refs:
        values = [int(a, 16) for a in args.address]
        uses = {value: [] for value in values}
        for name, body in functions(tree):
            for value in values:
                uses[value].extend(f'{name}  {line}' for line in references(body, value, args.context))
        for value, lines in uses.items():
            print(f'== {value:#x}' + ('' if lines else ': not found'))
            print('\n'.join(lines))
        return 0 if all(uses.values()) else 1
    names = ['f_' + re.sub(r'^(f_|0x)', '', a.lower()).zfill(8) for a in args.address]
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
