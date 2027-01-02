#!/usr/bin/env python3
"""Load and save the feature census gap register, which is sharded by family under docs/feature-census-gaps/.

Every reader and writer of the register goes through this module.
Layout:
  docs/feature-census-gaps/_meta.json              bead, date and method
  docs/feature-census-gaps/<family>.json           {"gaps": [...]} for one family: the current state of each gap
  docs/feature-census-gaps/<family>.<n>.json       overflow part n >= 2, used when a family passes SPLIT_BYTES
  docs/feature-census-gaps/history/<family>.jsonl  append-only history prose; `.<n>.jsonl` parts split the same way
A gap belongs to the shard named by its own `family` field. A gap is identified by `family` and `scenario`.
History lines are `{"scenario": ..., "field": ..., "value": ...}`. A `triage.<key>` field is one key of the gap `triage`.
The hot path never reads history. `load(full=True)` merges history back; the last line for a field wins.
The legacy single file docs/feature-census-gaps.json is still read when present (see `load`).

  python3 scripts/census_gaps_store.py migrate [--prefer error|shards|legacy]
  python3 scripts/census_gaps_store.py verify [--against-git REV]
  python3 scripts/census_gaps_store.py compact
  python3 scripts/census_gaps_store.py set "<family>: <scenario>" field=text field=json:<value> field=json:null
  python3 scripts/census_gaps_store.py show "<family>: <scenario>" [--history]
  python3 scripts/census_gaps_store.py merge [--take ours|theirs]   resolve a conflicted Git merge of the shards by gap
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

import scorecard_store as store

ROOT = Path(__file__).resolve().parent.parent
SHARD_DIR = 'docs/feature-census-gaps'
LEGACY_FILE = 'docs/feature-census-gaps.json'
META_NAME = store.META_NAME
HISTORY_DIR = 'history'
SPLIT_BYTES = store.SPLIT_BYTES
MAX_BYTES = 2_000_000  # scripts/hub_push.py limit per file
CHART_KULUU = ('same', 'differs', 'missing', 'unknown')

# Top-level fields that carry a date in their name, and the owner history, are history.
_HISTORY_FIELD = re.compile(r'.*_\d{4}_\d{2}_\d{2}(_.*)?$')
HISTORY_FIELDS = {'owner_history'}
# A triage key stays in the shard when it names a current routing, staging or contract pointer.
# Every other key (static passes, survey notes, trial passes) is history.
_TRIAGE_KEEP = re.compile(r'^(fixture_group|provider|reachable_on_xi_trial|staging.*|client_contract|kuluu_state|route_.*)$')


def key_of(gap):
    return f"{gap['family']}: {gap['scenario']}"


def missing_chart_fields(gap):
    """Return the chart fields that a charted gap, or a scored gap with a chart, lacks."""
    words = str(gap.get('state') or '').split(maxsplit=1)
    disposition = words[0].rstrip(':;') if words else ''
    if disposition == 'charted':
        unknowns = gap.get('chart_unknowns')
        missing = []
        if not (isinstance(unknowns, list) and unknowns
                and all(isinstance(item, str) and item.strip() for item in unknowns)):
            missing.append('chart_unknowns')
        if gap.get('chart_kuluu') not in CHART_KULUU:
            missing.append('chart_kuluu')
        return missing
    if disposition == 'scored' and gap.get('chart') and not isinstance(gap.get('chart_held'), bool):
        return ['chart_held']
    return []


def _require_chart_fields(gap):
    missing = missing_chart_fields(gap)
    if missing:
        raise ValueError(f'gap {key_of(gap)!r} needs {", ".join(missing)}')


def is_history_field(name):
    return name in HISTORY_FIELDS or bool(_HISTORY_FIELD.match(name))


def split_gap(gap):
    """Return (slim gap, [(field, value)]) where the list holds the history prose of the gap."""
    slim, moved = {}, []
    for field, value in gap.items():
        if field == 'triage' and isinstance(value, dict):
            slim['triage'] = {k: v for k, v in value.items() if _TRIAGE_KEEP.match(k)}
            moved.extend((f'triage.{k}', v) for k, v in value.items() if not _TRIAGE_KEEP.match(k))
        elif is_history_field(field):
            moved.append((field, value))
        else:
            slim[field] = value
    return slim, moved


def merge_history(gap, entries):
    """Return a copy of the gap with history fields restored."""
    full = dict(gap)
    for field, value in entries.items():
        if field.startswith('triage.'):
            triage = dict(full.get('triage') or {})
            triage[field[len('triage.'):]] = value
            full['triage'] = triage
        else:
            full[field] = value
    return full


def _resolve(docs, root):
    root = Path(root) if root else ROOT
    return root, (Path(docs) if docs else root / 'docs')


def history_file(family, part=1, directory=None):
    name = store.shard_file(family, part)[:-len('.json')] + '.jsonl'
    return name if directory is None else directory / name


def _history_family(name):
    found = re.match(r'^(?P<family>.+?)(?:\.(?P<part>[0-9]+))?\.jsonl$', name)
    if not found:
        return None
    return store.unquote(found['family']), int(found['part'] or 1)


def _apply_entry(history, entry):
    """Apply one history line to {scenario: {field: value}}. A deleted line removes the field."""
    fields = history.setdefault(entry['scenario'], {})
    if entry.get('deleted'):
        fields.pop(entry['field'], None)
    else:
        fields[entry['field']] = entry['value']


def read_history(shard_dir):
    """Return {family: {scenario: {field: value}}} from every history file."""
    result = {}
    directory = Path(shard_dir) / HISTORY_DIR
    files = sorted((_history_family(p.name), p) for p in directory.glob('*.jsonl') if _history_family(p.name)) \
        if directory.is_dir() else []
    for (family, _), path in files:
        for line in path.read_text(encoding='utf-8').splitlines():
            if line.strip():
                _apply_entry(result.setdefault(family, {}), json.loads(line))
    return result


def _read_shards(shard_dir):
    meta_path = shard_dir / META_NAME
    doc = json.loads(meta_path.read_text(encoding='utf-8')) if meta_path.exists() else {}
    shards = sorted((store.family_of(p.name), p) for p in shard_dir.glob('*.json') if store.family_of(p.name))
    doc['gaps'] = [gap for _, shard in shards for gap in json.loads(shard.read_text(encoding='utf-8'))['gaps']]
    return doc


def _with_history(doc, history):
    doc['gaps'] = [merge_history(gap, history.get(gap['family'], {}).get(gap['scenario'], {}))
                   for gap in doc['gaps']]
    return doc


def _union(shard_doc, legacy_doc, prefer='error'):
    """Combine shard and legacy gaps. A gap in both must match unless `prefer` picks a side."""
    legacy = {key_of(g): g for g in legacy_doc['gaps']}
    gaps = []
    for gap in shard_doc['gaps']:
        other = legacy.pop(key_of(gap), None)
        if other is not None and other != gap and prefer != 'shards':
            if prefer == 'legacy':
                gap = other
            else:
                fields = sorted(f for f in set(gap) | set(other) if gap.get(f) != other.get(f))
                raise ValueError(f'gap {key_of(gap)!r} is in the shards and the legacy file with different '
                                 f'{fields}; run `census_gaps_store.py migrate --prefer shards|legacy`')
        gaps.append(gap)
    gaps.extend(legacy.values())
    doc = {**legacy_doc, **shard_doc}
    doc['gaps'] = gaps
    return doc


def load(docs=None, root=None, full=False):
    """Return the register as {bead, date, method, gaps}.

    `docs` may be the docs directory or a monolithic JSON file. Shards win over the legacy file.
    A gap in both with different content is an error. Hot-path callers leave `full` false.
    """
    root, docs = _resolve(docs, root)
    if docs.is_file():
        return json.loads(docs.read_text(encoding='utf-8'))
    shard_dir = docs / Path(SHARD_DIR).name
    legacy = docs / Path(LEGACY_FILE).name
    doc = None
    if shard_dir.is_dir():
        doc = _read_shards(shard_dir)
        if full:
            _with_history(doc, read_history(shard_dir))
    if legacy.exists():
        old = json.loads(legacy.read_text(encoding='utf-8'))
        if doc is None:
            doc = old if full else {**old, 'gaps': [split_gap(g)[0] for g in old['gaps']]}
        else:
            shown = old if full else {**old, 'gaps': [split_gap(g)[0] for g in old['gaps']]}
            doc = _union(doc, shown)
    if doc is None:
        raise FileNotFoundError(f'no census gaps under {docs}')
    return doc


def load_gaps(docs=None, root=None, full=False):
    return load(docs, root, full)['gaps']


def _git(args, root):
    return subprocess.check_output(['git', *args], cwd=root or ROOT)


def load_at(revision, root=None, full=False):
    """Return the register at a Git revision, or None when it did not exist then."""
    listing = _git(['ls-tree', '-r', '--name-only', revision, LEGACY_FILE, SHARD_DIR + '/'], root).decode().split()
    if LEGACY_FILE in listing:
        doc = json.loads(_git(['show', f'{revision}:{LEGACY_FILE}'], root))
        if not full:
            doc['gaps'] = [split_gap(g)[0] for g in doc['gaps']]
        return doc
    if not listing:
        return None
    prefix = SHARD_DIR + '/'
    doc = json.loads(_git(['show', f'{revision}:{prefix}{META_NAME}'], root))
    shards = sorted((store.family_of(n[len(prefix):]), n) for n in listing
                    if '/' not in n[len(prefix):] and store.family_of(n[len(prefix):]))
    doc['gaps'] = [g for _, n in shards for g in json.loads(_git(['show', f'{revision}:{n}'], root))['gaps']]
    if full:
        history = {}
        hist = sorted((_history_family(n.rsplit('/', 1)[-1]), n) for n in listing
                      if n.startswith(prefix + HISTORY_DIR + '/') and _history_family(n.rsplit('/', 1)[-1]))
        for (family, _), name in hist:
            for line in _git(['show', f'{revision}:{name}'], root).decode().splitlines():
                if line.strip():
                    _apply_entry(history.setdefault(family, {}), json.loads(line))
        _with_history(doc, history)
    return doc


def _append_history(shard_dir, family, lines, split_bytes):
    """Append history lines for one family, skipping a line equal to the field's latest value."""
    directory = shard_dir / HISTORY_DIR
    latest = read_history(shard_dir).get(family, {})
    current = latest.get

    def unchanged(line):
        fields = current(line['scenario'], {})
        if line.get('deleted'):
            return line['field'] not in fields
        return line['field'] in fields and fields[line['field']] == line['value']

    fresh = [line for line in lines if not unchanged(line)]
    if not fresh:
        return []
    directory.mkdir(parents=True, exist_ok=True)
    part = 1
    while history_file(family, part + 1, directory).exists():
        part += 1
    target = history_file(family, part, directory)
    written = []
    for line in fresh:
        text = json.dumps(line, ensure_ascii=False) + '\n'
        if target.exists() and target.stat().st_size + len(text.encode('utf-8')) > split_bytes:
            part += 1
            target = history_file(family, part, directory)
        with target.open('a', encoding='utf-8') as handle:
            handle.write(text)
        written.append(target.name)
    return sorted(set(written))


def save(doc, docs=None, root=None, split_bytes=SPLIT_BYTES, authoritative=False):
    """Write the register as shards. History fields in `doc` move to the history files.

    Return the names of files written or removed. Unchanged files stay untouched.
    The legacy file is not touched; `migrate` removes it.
    With `authoritative`, `doc` holds every history field, so a history field that is missing
    from a gap gets a tombstone line.
    """
    root, docs = _resolve(docs, root)
    shard_dir = docs / Path(SHARD_DIR).name
    shard_dir.mkdir(parents=True, exist_ok=True)
    families, moved = {}, {}
    for gap in doc['gaps']:
        slim, entries = split_gap(gap)
        families.setdefault(gap['family'], []).append(slim)
        moved.setdefault(gap['family'], []).extend(
            {'scenario': gap['scenario'], 'field': f, 'value': v} for f, v in entries)
    wanted = {META_NAME: store.dumps({k: v for k, v in doc.items() if k != 'gaps'})}
    for family, gaps in families.items():
        for number, part in enumerate(store.split_parts(gaps, split_bytes), 1):
            wanted[store.shard_file(family, number)] = store.dumps({'gaps': part})
    changed = []
    for name, text in wanted.items():
        target = shard_dir / name
        if not target.exists() or target.read_text(encoding='utf-8') != text:
            target.write_text(text, encoding='utf-8')
            changed.append(name)
    for stale in shard_dir.glob('*.json'):
        if stale.name not in wanted:
            stale.unlink()
            changed.append(stale.name)
    if authoritative:
        latest = read_history(shard_dir)
        for gap in doc['gaps']:
            kept = {f for f, _ in split_gap(gap)[1]}
            for field in latest.get(gap['family'], {}).get(gap['scenario'], {}):
                if field not in kept:
                    moved.setdefault(gap['family'], []).append(
                        {'scenario': gap['scenario'], 'field': field, 'value': None, 'deleted': True})
    for family, lines in moved.items():
        changed.extend(f'{HISTORY_DIR}/{n}' for n in _append_history(shard_dir, family, lines, split_bytes))
    return changed


def migrate(docs=None, root=None, prefer='error'):
    """Convert the legacy file into shards and history, then remove it. Safe to re-run."""
    root, docs = _resolve(docs, root)
    legacy = docs / Path(LEGACY_FILE).name
    if not legacy.exists():
        return None
    old = json.loads(legacy.read_text(encoding='utf-8'))
    shard_dir = docs / Path(SHARD_DIR).name
    doc = old
    if shard_dir.is_dir() and (shard_dir / META_NAME).exists():
        current = _with_history(_read_shards(shard_dir), read_history(shard_dir))
        doc = _union(current, old, prefer)
    changed = save(doc, docs, authoritative=True)
    legacy.unlink()
    return changed


def problems(docs=None, root=None, against=None, ignore_extra=False):
    """Return a list of defects in the store, optionally compared with the legacy file or a revision."""
    root, docs = _resolve(docs, root)
    shard_dir = docs / Path(SHARD_DIR).name
    found = []
    seen = {}
    shards = _read_shards(shard_dir)
    for gap in shards['gaps']:
        if key_of(gap) in seen:
            found.append(f'duplicate gap {key_of(gap)!r}')
        seen[key_of(gap)] = gap
        slim, moved = split_gap(gap)
        if moved:
            found.append(f'{key_of(gap)!r} holds history fields {[f for f, _ in moved]}; run `compact`')
    for path in [*shard_dir.glob('*.json'), *(shard_dir / HISTORY_DIR).glob('*.jsonl')]:
        if path.stat().st_size > MAX_BYTES:
            found.append(f'{path} is over the {MAX_BYTES} byte hub limit')
    for path in shard_dir.glob('*.json'):
        parsed = store.family_of(path.name)
        if parsed:
            for gap in json.loads(path.read_text(encoding='utf-8'))['gaps']:
                if gap['family'] != parsed[0]:
                    found.append(f'{key_of(gap)!r} is in the wrong shard {path.name}')
    if against is not None:
        full = {key_of(g): g for g in _with_history(_read_shards(shard_dir), read_history(shard_dir))['gaps']}
        for key in sorted(against.keys() - full.keys()):
            found.append(f'lost gap {key!r}')
        for key in sorted(set() if ignore_extra else full.keys() - against.keys()):
            found.append(f'extra gap {key!r}')
        for key in sorted(against.keys() & full.keys()):
            if against[key] != full[key]:
                fields = sorted(f for f in set(against[key]) | set(full[key]) if against[key].get(f) != full[key].get(f))
                found.append(f'gap {key!r} differs in {fields}')
    return found


def compact(docs=None, root=None):
    """Move history fields that were added by hand into the history files."""
    root, docs = _resolve(docs, root)
    shard_dir = docs / Path(SHARD_DIR).name
    return save(_read_shards(shard_dir), docs)


def set_fields(gap_key, assignments, docs=None, root=None):
    root, docs = _resolve(docs, root)
    shard_dir = docs / Path(SHARD_DIR).name
    doc = _read_shards(shard_dir)
    for gap in doc['gaps']:
        if key_of(gap) == gap_key:
            dropped = []
            for field, value in assignments.items():
                if value is None:
                    gap.pop(field, None)
                    if is_history_field(field):
                        dropped.append({'scenario': gap['scenario'], 'field': field, 'value': None, 'deleted': True})
                else:
                    gap[field] = value
            _require_chart_fields(gap)
            changed = save(doc, docs)
            if dropped:
                changed.extend(f'{HISTORY_DIR}/{n}' for n in
                               _append_history(shard_dir, gap['family'], dropped, SPLIT_BYTES))
            return changed
    raise KeyError(f'no gap {gap_key!r}')


def _feature_id_for(gap, doc, docs):
    """Return the derived feature ID for a new gap, using the scorecard next to the gap shards when present."""
    import census_feature_ids
    try:
        rows = store.load_rows(Path(docs) / Path(store.SHARD_DIR).name)
    except (OSError, ValueError, KeyError):
        rows = []
    features, _ = census_feature_ids.build(doc['gaps'], rows)
    for fid, feature in features.items():
        if key_of(gap) in feature['gaps']:
            return fid
    return census_feature_ids.derive_id(key_of(gap))


def add_gap(gap_key, assignments, docs=None, root=None):
    """Append an open gap named `<family>: <scenario>` and return the files written.

    A gap without an explicit feature_id gets the derived ID of its feature, so every gap carries one.
    """
    root, docs = _resolve(docs, root)
    family, _, scenario = gap_key.partition(': ')
    if not family.strip() or not scenario.strip():
        raise ValueError(f'the gap must read "<family>: <scenario>" ({gap_key!r})')
    if not assignments.get('owner_bead'):
        raise ValueError('a new gap needs owner_bead=<Bead id>')
    doc = _read_shards(docs / Path(SHARD_DIR).name)
    if any(key_of(gap) == gap_key for gap in doc['gaps']):
        raise ValueError(f'gap {gap_key!r} exists; use set')
    new_gap = {'family': family, 'scenario': scenario, 'state': 'open', 'priority': 3, **assignments}
    _require_chart_fields(new_gap)
    doc['gaps'].append(new_gap)
    if not new_gap.get('feature_id'):
        fid = _feature_id_for(new_gap, doc, docs)
        ordered = {}
        for key, value in new_gap.items():
            ordered[key] = value
            if key == 'scenario':
                ordered['feature_id'] = fid
        doc['gaps'][-1] = ordered
    return save(doc, docs)


def resolve_merge(root=None, take=None):
    """Resolve an in-progress Git merge or cherry-pick of the shards by gap. Return (changed files, conflicts).

    A gap that both sides changed differently stops the merge unless `take` is 'ours' or 'theirs'.
    History files are append-only and stay with Git's own merge.
    """
    base_rev, their_rev = store.merge_sides(root)
    base, ours, theirs = (load_at(rev, root) for rev in (base_rev, 'HEAD', their_rev))
    gaps, conflicts = store.merge_rows(base['gaps'], ours['gaps'], theirs['gaps'])
    metas = [{k: v for k, v in doc.items() if k != 'gaps'} for doc in (base, ours, theirs)]
    meta, meta_conflicts = store.merge_meta(*metas, take == 'theirs')
    reported = conflicts + [(META_NAME, path) for path in meta_conflicts]
    if reported and take is None:
        return [], reported
    if conflicts and take == 'theirs':
        their_map = {store._key(gap): gap for gap in theirs['gaps']}
        gaps = [their_map.get(store._key(g)) if store._key(g) in conflicts else g for g in gaps]
        gaps = [g for g in gaps if g is not None]
        known = {store._key(g) for g in gaps}
        gaps += [their_map[key] for key in conflicts if key not in known and key in their_map]
    return save({**meta, 'gaps': gaps}, root=root), reported


def _value(text):
    if text.startswith('json:'):
        return json.loads(text[len('json:'):])
    if text.startswith(('["', '{"')):
        raise SystemExit(f'census_gaps_store: write a list or object as json:{text[:40]}')
    return text


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='command', required=True)
    mig = sub.add_parser('migrate', help='convert the legacy file to shards and history')
    mig.add_argument('--prefer', choices=['error', 'shards', 'legacy'], default='error')
    ver = sub.add_parser('verify', help='check the store; compare with the legacy file or a Git revision')
    ver.add_argument('--against-git', metavar='REV')
    sub.add_parser('compact', help='move hand-added history fields to the history files')
    setter = sub.add_parser('set', help='set fields of one gap; json:null removes a field')
    setter.add_argument('gap')
    setter.add_argument('assignments', nargs='+')
    adder = sub.add_parser('add', help='add one open gap; owner_bead=ID is required, priority=json:N defaults to 3')
    adder.add_argument('gap', metavar='"FAMILY: SCENARIO"')
    adder.add_argument('assignments', nargs='+', metavar='FIELD=VALUE')
    show = sub.add_parser('show', help='print one gap')
    show.add_argument('gap')
    show.add_argument('--history', action='store_true')
    merger = sub.add_parser('merge', help='resolve an in-progress Git merge of the shards by gap')
    merger.add_argument('--take', choices=['ours', 'theirs'])
    args = parser.parse_args(argv)
    if args.command == 'merge':
        try:
            changed, conflicts = resolve_merge(take=args.take)
        except subprocess.CalledProcessError:
            sys.exit('no merge is in progress')
        for family, name in conflicts:
            print(f'{"took " + args.take if args.take else "CONFLICT"} {family}: {name}')
        if conflicts and not args.take:
            print('both sides changed these gaps; compare them, then rerun with --take ours or --take theirs')
            return 1
        print(f'resolved: {", ".join(changed) or "no file changed"} - stage {SHARD_DIR}/ and commit')
        return 0
    if args.command == 'migrate':
        legacy = ROOT / LEGACY_FILE
        before = json.loads(legacy.read_text(encoding='utf-8')) if legacy.exists() else None
        try:
            changed = migrate(prefer=args.prefer)
        except ValueError as error:
            sys.exit(str(error))
        if changed is None:
            print('nothing to migrate: no legacy file')
            return 0
        print(f'migrated {len(before["gaps"])} gaps; wrote {len(changed)} files; removed {LEGACY_FILE}')
        found = problems(against={key_of(g): g for g in before['gaps']} if args.prefer != 'shards' else None,
                         ignore_extra=True)
        for line in found:
            print('PROBLEM', line)
        return 1 if found else 0
    if args.command == 'verify':
        against = None
        legacy = ROOT / LEGACY_FILE
        if args.against_git:
            doc = load_at(args.against_git, full=True)
            if doc is None:
                sys.exit(f'no register at {args.against_git}')
            against = {key_of(g): g for g in doc['gaps']}
        elif legacy.exists():
            against = {key_of(g): g for g in json.loads(legacy.read_text(encoding='utf-8'))['gaps']}
        found = problems(against=against)
        for line in found:
            print('PROBLEM', line)
        sizes = sorted(p.stat().st_size for p in (ROOT / SHARD_DIR).rglob('*') if p.is_file())
        print(f'{"FAIL" if found else "OK"}: {len(_read_shards(ROOT / SHARD_DIR)["gaps"])} gaps; '
              f'largest file {sizes[-1] if sizes else 0} bytes')
        return 1 if found else 0
    if args.command == 'compact':
        changed = compact()
        print(f'wrote {len(changed)} files' + (': ' + ', '.join(changed) if changed else ''))
        return 0
    if args.command in ('add', 'set'):
        try:
            assignments = {k: _value(v) for k, _, v in (a.partition('=') for a in args.assignments)}
            changed = (add_gap if args.command == 'add' else set_fields)(args.gap, assignments)
        except (KeyError, ValueError) as error:
            sys.exit(str(error))
        print('wrote ' + ', '.join(changed))
        return 0
    gaps = {key_of(g): g for g in load_gaps(full=args.history)}
    if args.gap not in gaps:
        sys.exit(f'no gap {args.gap!r}')
    print(json.dumps(gaps[args.gap], indent=1, ensure_ascii=False))
    return 0


if __name__ == '__main__':
    sys.exit(main())
