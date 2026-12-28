#!/usr/bin/env python3
"""Load and save the parity scorecard, which is sharded by family under docs/parity-scorecard/.

Every reader and writer of the scorecard goes through this module.
Layout:
  docs/parity-scorecard/_meta.json         every top-level key except `rows`
  docs/parity-scorecard/<family>.json      {"rows": [...]} for one family
  docs/parity-scorecard/<family>.<n>.json  overflow part n >= 2, used when a family passes SPLIT_BYTES
The row schema is unchanged. `load()` returns the old document shape: meta keys plus `rows`.
Rows keep their order inside a family. Families load in file name order.
`save()` writes `json.dumps(obj, indent=1, ensure_ascii=False) + "\\n"` and drops shards of vanished families.
It does not rewrite a family whose rows are unchanged, even when its files are split or formatted differently.
`python3 scripts/scorecard_store.py merge` resolves a conflicted Git merge of the shards row by row, and the metadata
key by key.
`python3 scripts/scorecard_store.py set SCENARIO --status ... --evidence ...` scores one row by its exact scenario text.
It refuses evidence that cites a path under build/ or inside a worktree. A cited artifacts/ path must be in the main
checkout or the shared index, and a cited docs/ path must exist. Bead ids, commits, and other text pass.
"""
import json
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import quote, unquote

ROOT = Path(__file__).resolve().parent.parent
SHARD_DIR = 'docs/parity-scorecard'
LEGACY_FILE = 'docs/parity-scorecard.json'
META_NAME = '_meta.json'
# A family shard that would pass this size starts the next part. hub_push.py limits files to 2 MB.
SPLIT_BYTES = 1_500_000
# Rows stay in their part until it would pass this size, so a small edit does not move a row to another part.
KEEP_BYTES = 1_900_000
_SCENARIO = re.compile(r'^\s*"scenario": (".*"),?$', re.MULTILINE)
_PART = re.compile(r'^(?P<family>.+?)(?:\.(?P<part>[0-9]+))?\.json$')


def dumps(value):
    return json.dumps(value, indent=1, ensure_ascii=False) + '\n'


def is_scorecard_path(name):
    """Report whether a repository path belongs to the scorecard (sharded or legacy)."""
    return name == LEGACY_FILE or name.startswith(SHARD_DIR + '/')


def shard_file(family, part=1):
    """Return the shard file name for a family and part number."""
    base = quote(family, safe='-_').replace('.', '%2E')
    return f'{base}.json' if part == 1 else f'{base}.{part}.json'


def family_of(file_name):
    """Return (family, part) for a shard file name, or None for the meta file and other names."""
    if file_name == META_NAME:
        return None
    found = _PART.match(file_name)
    if not found:
        return None
    return unquote(found['family']), int(found['part'] or 1)


def _resolve(path, root):
    root = Path(root) if root else ROOT
    return root, (Path(path) if path else root / SHARD_DIR)


def load(path=None, root=None):
    """Return the scorecard document. `path` may be the shard directory or a monolithic JSON file."""
    root, path = _resolve(path, root)
    if path.is_file():
        return json.loads(path.read_text(encoding='utf-8'))
    doc = json.loads((path / META_NAME).read_text(encoding='utf-8'))
    shards = sorted((family_of(p.name), p) for p in path.glob('*.json') if family_of(p.name))
    doc['rows'] = [row for _, shard in shards
                   for row in json.loads(shard.read_text(encoding='utf-8'))['rows']]
    return doc


def load_rows(path=None, root=None):
    return load(path, root)['rows']


def _git(args, root):
    return subprocess.check_output(['git', *args], cwd=root or ROOT)


def load_at(revision, root=None):
    """Return the scorecard document at a Git revision, whether it was sharded then or not."""
    listing = _git(['ls-tree', '--name-only', revision, LEGACY_FILE, SHARD_DIR + '/'], root).decode().split()
    if LEGACY_FILE in listing:
        return json.loads(_git(['show', f'{revision}:{LEGACY_FILE}'], root))
    doc = json.loads(_git(['show', f'{revision}:{SHARD_DIR}/{META_NAME}'], root))
    shards = sorted((family_of(name.rsplit('/', 1)[-1]), name) for name in listing
                    if family_of(name.rsplit('/', 1)[-1]))
    doc['rows'] = [row for _, name in shards
                   for row in json.loads(_git(['show', f'{revision}:{name}'], root))['rows']]
    return doc


def split_parts(rows, split_bytes):
    """Split one family's rows into parts that each stay under split_bytes."""
    parts, current, size = [], [], 0
    for row in rows:
        cost = len(dumps(row).encode('utf-8'))
        if current and size + cost > split_bytes:
            parts.append(current)
            current, size = [], 0
        current.append(row)
        size += cost
    return parts + [current]


def keep_parts(rows, current, split_bytes, keep_bytes):
    """Split rows as `current` (one list of scenarios per part) does, or return None when that is not possible.

    A new row follows the row before it. A row added after a last part of split_bytes starts the next part.
    Return None when a part passes keep_bytes, or when the kept split would change the row order.
    """
    home = {scenario: number for number, part in enumerate(current) for scenario in part}
    parts, sizes = [[]], [0]
    for row in rows:
        cost = len(dumps(row).encode('utf-8'))
        number = home.get(row['scenario'])
        if number is None:
            full = len(parts) >= len(current) and sizes[-1] + cost > split_bytes and parts[-1]
            number = len(parts) if full else len(parts) - 1
        if number < len(parts) - 1:
            return None
        while len(parts) <= number:
            if not parts[-1]:
                return None
            parts.append([])
            sizes.append(0)
        parts[number].append(row)
        sizes[number] += cost
    return parts if max(sizes) <= keep_bytes else None


def save(doc, path=None, root=None, split_bytes=SPLIT_BYTES, keep_bytes=None):
    """Write the document as shards. Return the names of files written or removed."""
    keep_bytes = keep_bytes or split_bytes * KEEP_BYTES // SPLIT_BYTES
    root, path = _resolve(path, root)
    path.mkdir(parents=True, exist_ok=True)
    families = {}
    for row in doc['rows']:
        families.setdefault(row['family'], []).append(row)
    wanted = {}
    meta = {key: value for key, value in doc.items() if key != 'rows'}
    if _read_json(path / META_NAME) != meta:
        wanted[META_NAME] = dumps(meta)
    kept = {META_NAME}
    for family, rows in families.items():
        current = _parts_on_disk(path, family)
        names = [shard_file(family, number) for number in range(1, len(current) + 1)]
        if _holds(path, names, rows, keep_bytes):
            kept.update(names)
            continue
        parts = keep_parts(rows, current, split_bytes, keep_bytes)
        for number, part in enumerate(parts or split_parts(rows, split_bytes), 1):
            wanted[shard_file(family, number)] = dumps({'rows': part})
    changed = []
    for name, text in wanted.items():
        target = path / name
        if not target.exists() or target.read_text(encoding='utf-8') != text:
            target.write_text(text, encoding='utf-8')
            changed.append(name)
    for stale in path.glob('*.json'):
        if stale.name not in wanted and stale.name not in kept:
            stale.unlink()
            changed.append(stale.name)
    return changed


def _read_json(target):
    """Return the parsed file, or None when it is absent or is not JSON."""
    try:
        return json.loads(target.read_text(encoding='utf-8'))
    except (FileNotFoundError, ValueError):
        return None


def _holds(path, names, rows, keep_bytes):
    """Report whether these part files already hold exactly these rows, each part within keep_bytes."""
    parts = [_read_json(path / name) for name in names]
    if not parts or None in parts:
        return False
    if any(sum(len(dumps(row).encode('utf-8')) for row in part['rows']) > keep_bytes for part in parts):
        return False
    return [row for part in parts for row in part['rows']] == rows


def _parts_on_disk(path, family):
    """Return the scenarios in each part file of a family. This also reads a file with Git conflict markers."""
    parts = []
    while (target := path / shard_file(family, len(parts) + 1)).exists():
        parts.append([json.loads(text) for text in _SCENARIO.findall(target.read_text(encoding='utf-8'))])
    return parts


def _key(row):
    return row['family'], row['scenario']


def merge_rows(base, ours, theirs):
    """Merge three row lists by (family, scenario). Return (rows, conflicts) in our order, then new rows of theirs.

    A row that one side changed takes that side's version. A row that both sides changed differently is a conflict
    and keeps our version. A row that one side removed and the other side left unchanged is removed.
    """
    base_map = {_key(row): row for row in base}
    our_map = {_key(row): row for row in ours}
    their_map = {_key(row): row for row in theirs}
    rows, conflicts = [], []
    for row in ours:
        key = _key(row)
        old, their = base_map.get(key), their_map.get(key)
        if their is None:
            if old is None or old != row:
                rows.append(row)
                if old is not None:
                    conflicts.append(key)
        elif their == row or their == old:
            rows.append(row)
        elif row == old:
            rows.append(their)
        else:
            rows.append(row)
            conflicts.append(key)
    for key, their in their_map.items():
        if key in our_map:
            continue
        if key not in base_map:
            rows.append(their)
        elif their != base_map[key]:
            conflicts.append(key)
    return rows, conflicts


_ABSENT = object()


def merge_meta(base, ours, theirs, take_theirs=False, path=()):
    """Merge three versions of the metadata by key. Return (value, conflicts); each conflict is a dotted key path.

    A value that one side changed, added, or removed takes that side's version. Objects merge key by key, in our
    order, then the new keys of theirs. Any other value that both sides changed differently is a conflict.
    A conflict keeps our version unless `take_theirs` is set.
    """
    if ours == theirs or theirs == base:
        return ours, []
    if ours == base:
        return theirs, []
    if not (isinstance(ours, dict) and isinstance(theirs, dict)):
        return (theirs if take_theirs else ours), ['.'.join(path)]
    old = base if isinstance(base, dict) else {}
    merged, conflicts = {}, []
    for key in [*ours, *(key for key in theirs if key not in ours)]:
        value, found = merge_meta(old.get(key, _ABSENT), ours.get(key, _ABSENT), theirs.get(key, _ABSENT),
                                  take_theirs, (*path, key))
        conflicts += found
        if value is not _ABSENT:
            merged[key] = value
    return merged, conflicts


def _meta_of(doc):
    return {key: value for key, value in doc.items() if key != 'rows'}


def merge_sides(root=None):
    """(base, theirs) revisions of the merge or cherry-pick in progress. Exit when there is none."""
    root = root or ROOT
    for head in ('MERGE_HEAD', 'CHERRY_PICK_HEAD'):
        if not subprocess.run(['git', 'rev-parse', '-q', '--verify', head], cwd=root, capture_output=True).returncode:
            if head == 'CHERRY_PICK_HEAD':
                return f'{head}^', head
            return _git(['merge-base', 'HEAD', head], root).decode().strip(), head
    sys.exit(f'no merge or cherry-pick in progress in {root}')


def resolve_merge(root=None, take=None):
    """Resolve an in-progress Git merge or cherry-pick of the scorecard shards by rows. Return (changed files, conflicts).

    The metadata merges by key, so an evidence identity that either side added stays for the rows that cite it.
    A conflict is a (family, scenario) row key, or (META_NAME, key path) for a metadata value.
    Rows and values that both sides changed stop the merge unless `take` names the side that wins: 'ours' or 'theirs'.
    """
    base_rev, their_rev = merge_sides(root)
    base, ours, theirs = (load_at(rev, root) for rev in (base_rev, 'HEAD', their_rev))
    rows, conflicts = merge_rows(base['rows'], ours['rows'], theirs['rows'])
    meta, meta_conflicts = merge_meta(_meta_of(base), _meta_of(ours), _meta_of(theirs), take == 'theirs')
    reported = conflicts + [(META_NAME, path) for path in meta_conflicts]
    if reported and take is None:
        return [], reported
    if conflicts and take == 'theirs':
        their_map = {_key(row): row for row in theirs['rows']}
        rows = [their_map.get(_key(row)) if _key(row) in conflicts else row for row in rows]
        rows = [row for row in rows if row is not None]
        known = {_key(row) for row in rows}
        rows += [their_map[key] for key in conflicts if key not in known and key in their_map]
    return save({**meta, 'rows': rows}, root=root), reported


ROW_FIELDS = ('status', 'reason_class', 'reason', 'bead', 'evidence', 'identity', 'intent')


def set_row(doc, scenario, family=None, add=False, needs=None, **fields):
    """Set fields on the row with this exact scenario text and return it. A value of '' removes the field.

    `family` picks the row when two families share the scenario text. `add` appends a new row when none matches.
    `needs` lists the fix Beads. A new `bead` drops the old list, because a closed fix Bead there queues a re-trial.
    """
    found = [row for row in doc['rows'] if row.get('scenario') == scenario
             and (family is None or row.get('family') == family)]
    if len(found) > 1:
        raise ValueError(f'{len(found)} rows have this scenario in families '
                         f"{sorted(row.get('family') for row in found)}; pass --family")
    if not found:
        if not add:
            raise ValueError(f'no row has the scenario {scenario!r}' + (f' in family {family!r}' if family else '')
                             + '; check the text or pass --add with --family')
        if not family:
            raise ValueError('--add needs --family')
        found = [{'family': family, 'scenario': scenario}]
        doc['rows'].append(found[0])
    row = found[0]
    if needs is None and fields.get('bead') and fields['bead'] != row.get('bead'):
        needs = []
    if needs:
        row['needs'] = list(needs)
    elif needs is not None:
        row.pop('needs', None)
    for key, value in fields.items():
        if value is None:
            continue
        if value == '':
            row.pop(key, None)
        else:
            row[key] = value
    return row


def evidence_problem(text, root=None):
    """Return why evidence text cites a path that a later reader may not find, or None. Reads only the paths."""
    import artifact_store
    problems = artifact_store.durability_problems(text, root or ROOT)
    if not problems:
        return None
    lines = [f'  {path}: {reason}' for path, reason in problems]
    return '\n'.join(['the evidence cites paths that do not last:', *lines, artifact_store.durability_fix()])


def _set_cli(argv):
    import argparse
    import parity_scorecard
    parser = argparse.ArgumentParser(prog='scorecard_store.py set', description=set_row.__doc__)
    parser.add_argument('scenario', help='exact scenario text, without the family prefix')
    parser.add_argument('--family')
    parser.add_argument('--add', action='store_true', help='append the row when no row has this scenario')
    for key in ROW_FIELDS:
        parser.add_argument('--' + key.replace('_', '-'), dest=key)
    parser.add_argument('--needs', help="comma-separated fix Beads; '' removes them. A new --bead drops the old list")
    args = parser.parse_args(argv)
    if args.evidence:
        problem = evidence_problem(args.evidence)
        if problem:
            sys.exit(f'scorecard_store set: not saved: {problem}')
    doc = load()
    try:
        row = set_row(doc, args.scenario, family=args.family, add=args.add,
                      needs=None if args.needs is None else [need for need in args.needs.split(',') if need],
                      **{key: getattr(args, key) for key in ROW_FIELDS})
    except ValueError as error:
        sys.exit(f'scorecard_store set: {error}')
    errors = parity_scorecard.validate({'identities': doc.get('identities', {}), 'rows': [row]})
    if errors:
        sys.exit('scorecard_store set: not saved: ' + '; '.join(errors))
    changed = save(doc)
    print(json.dumps(row, indent=1, ensure_ascii=False))
    print('saved:', ', '.join(changed) or 'no file changed')


if __name__ == '__main__':
    args = sys.argv[1:]
    if args[:1] == ['set']:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        _set_cli(args[1:])
        sys.exit(0)
    if args not in (['merge'], ['merge', '--take', 'ours'], ['merge', '--take', 'theirs']):
        sys.exit('usage: scorecard_store.py merge [--take ours|theirs]  (resolve an in-progress merge of the shards by row)\n'
                 '       scorecard_store.py set SCENARIO [--family F] [--status S] [--reason-class C] [--reason R] '
                 '[--bead ID] [--evidence E] [--identity I] [--intent I] [--add]  (score one row)')
    take = args[2] if len(args) == 3 else None
    changed, conflicts = resolve_merge(take=take)
    for family, scenario in conflicts:
        print(f'conflict: [{family}] {scenario}' + (f' (took {take})' if take else ''))
    if conflicts and not take:
        sys.exit('both sides changed these rows or metadata values; compare them, then rerun with --take ours or '
                 '--take theirs')
    print('resolved:', ', '.join(changed) or 'no file changed', '- stage docs/parity-scorecard/ and commit')
