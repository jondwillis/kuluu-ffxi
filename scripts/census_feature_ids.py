#!/usr/bin/env python3
"""Derive canonical feature IDs across census gaps and scorecard rows, and report per-feature coverage.

usage: census_feature_ids.py [--json] [--check]

Design: docs/census/feature-ids.md. The script reads the registers through their stores and writes nothing.
A feature is a connected component of gaps and scorecard rows. A gap joins the rows it links through
`scorecard_rows` (a scored gap with no list links its own scenario). Gaps that link the same row share a feature.
An explicit `feature_id` field on a gap or row wins over derivation and merges everything that carries it.
--check exits nonzero when an explicit feature_id is malformed or a derived ID collides.
"""
import collections
import hashlib
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402
import scorecard_store  # noqa: E402

ID_SHAPE = re.compile(r'^[a-z0-9-]+\.[a-z0-9-]{1,40}-[0-9a-f]{6}$')
EXPLICIT_SHAPE = re.compile(r'^[a-z0-9-]+\.[a-z0-9-]{1,48}$')


def slug(text, limit=40):
    words = re.sub(r'[^a-z0-9]+', '-', str(text).lower()).strip('-')
    return words[:limit].rstrip('-') or 'feature'


def derive_id(anchor_key, kind='gap'):
    """Return `<family>.<slug>-<hash6>` for an anchor key `family: scenario`."""
    family, _, scenario = anchor_key.partition(': ')
    digest = hashlib.sha1(f'{kind}|{anchor_key}'.encode()).hexdigest()[:6]
    return f'{slug(family, 24)}.{slug(scenario)}-{digest}'


class Union:
    def __init__(self):
        self.parent = {}

    def find(self, item):
        self.parent.setdefault(item, item)
        while self.parent[item] != item:
            self.parent[item] = self.parent[self.parent[item]]
            item = self.parent[item]
        return item

    def join(self, a, b):
        self.parent[self.find(a)] = self.find(b)


def build(gaps, rows):
    """Return (features, errors). features maps feature id to {'gaps': [...], 'rows': [...]}."""
    union, errors = Union(), []
    gap_keys, row_keys, explicit = [], [], {}
    for row in rows:
        if row.get('family') and row.get('scenario'):
            key = f"{row['family']}: {row['scenario']}"
            row_keys.append(('row', key))
            union.find(('row', key))
            if row.get('feature_id'):
                explicit.setdefault(row['feature_id'], []).append(('row', key))
    for gap in gaps:
        if not census_gaps_store.key_of(gap) or not gap.get('family') or not gap.get('scenario'):
            continue
        key = census_gaps_store.key_of(gap)
        node = ('gap', key)
        gap_keys.append(node)
        union.find(node)
        links = gap.get('scorecard_rows')
        if links is None and str(gap.get('state', '')).startswith('scored'):
            links = [key]
        for link in links or []:
            if isinstance(link, str):
                union.join(node, ('row', link))
        if gap.get('feature_id'):
            explicit.setdefault(gap['feature_id'], []).append(node)
    for fid, nodes in explicit.items():
        if not EXPLICIT_SHAPE.match(fid) and not ID_SHAPE.match(fid):
            errors.append(f'malformed feature_id {fid!r}')
        for node in nodes[1:]:
            union.join(nodes[0], node)
    members = collections.defaultdict(list)
    for node in list(union.parent):
        members[union.find(node)].append(node)
    named = {union.find(nodes[0]): fid for fid, nodes in explicit.items()}
    features = {}
    for root, nodes in members.items():
        gaps_in = sorted(k for kind, k in nodes if kind == 'gap')
        rows_in = sorted(k for kind, k in nodes if kind == 'row')
        fid = named.get(root) or (derive_id(gaps_in[0]) if gaps_in else derive_id(rows_in[0], 'row'))
        if fid in features:
            errors.append(f'feature id collision {fid!r}')
            continue
        features[fid] = {'gaps': gaps_in, 'rows': rows_in}
    return features, errors


def covered(feature, status_of):
    """Classify a feature by the best status among its rows."""
    states = {status_of.get(key) for key in feature['rows']}
    if 'matched' in states:
        return 'matched'
    if states & {'different', 'missing'}:
        return 'different'
    if states - {None}:
        return 'other'
    return 'unscored'


def report(features, rows):
    status_of = {}
    for row in rows:
        if row.get('family') and row.get('scenario'):
            status_of[f"{row['family']}: {row['scenario']}"] = row.get('status')
    per_family = collections.defaultdict(collections.Counter)
    for fid, feature in features.items():
        per_family[fid.split('.')[0]][covered(feature, status_of)] += 1
    return per_family


def main(argv):
    gaps = census_gaps_store.load_gaps()
    rows = scorecard_store.load_rows()
    rows = rows if isinstance(rows, list) else rows['rows']
    features, errors = build(gaps, rows)
    per_family = report(features, rows)
    if '--json' in argv:
        print(json.dumps({'features': len(features), 'errors': errors,
                          'per_family': {k: dict(v) for k, v in sorted(per_family.items())}}, indent=1))
    else:
        total = collections.Counter()
        for family, counts in sorted(per_family.items()):
            total.update(counts)
            print(f'{family:20} ' + ' '.join(f'{k}={v}' for k, v in sorted(counts.items())))
        print(f'FEATURES {len(features)} ' + ' '.join(f'{k}={v}' for k, v in sorted(total.items())))
        print(f'unlinked gaps (no row): {sum(1 for f in features.values() if f["gaps"] and not f["rows"])}')
        print(f'rows without a gap: {sum(1 for f in features.values() if f["rows"] and not f["gaps"])}')
    for error in errors:
        print('ERROR', error)
    return 1 if errors and '--check' in argv else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
