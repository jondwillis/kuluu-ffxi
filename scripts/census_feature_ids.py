#!/usr/bin/env python3
"""Derive canonical feature IDs across census gaps, scorecard rows and audit candidates, and report coverage.

usage: census_feature_ids.py [--json] [--check] [--pin]

Design: docs/census/feature-ids.md. The script reads the registers through their stores.
A feature is a connected component of gaps and scorecard rows. A gap joins the rows it links through
`scorecard_rows` (a scored gap with no list links its own scenario). Gaps that link the same row share a feature.
An explicit `feature_id` field on a gap or row wins over derivation and merges everything that carries it.
Each audit candidate maps to the feature IDs of its linked rows and gaps. A candidate with no resolved link
is its own candidate-only feature, anchored on the candidate id and classified by its disposition.
--check exits nonzero on a malformed or misplaced explicit feature_id, a collision, an unresolved audit link,
or a gap or audit candidate without its pinned feature ID. --pin writes the derived IDs to both registers.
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

ROOT = Path(__file__).resolve().parent.parent
AUDIT_FILE = 'docs/feature-census-discovery-audit.json'
ID_SHAPE = re.compile(r'^[a-z0-9-]+\.[a-z0-9-]{1,40}-[0-9a-f]{6}$')
EXPLICIT_SHAPE = re.compile(r'^[a-z0-9-]+\.[a-z0-9][a-z0-9-]{0,159}$')
FEATURE_CLASSES = ('matched', 'different', 'other', 'unscored', 'excluded', 'shared-mechanism', 'unresolved')
CANDIDATE_CLASSES = ('excluded', 'shared-mechanism', 'unresolved')


def slug(text, limit=40):
    words = re.sub(r'[^a-z0-9]+', '-', str(text).lower()).strip('-')
    return words[:limit].rstrip('-') or 'feature'


def derive_id(anchor_key, kind='gap'):
    """Return `<family>.<slug>-<hash6>` for an anchor key `family: scenario`."""
    family, _, scenario = anchor_key.partition(': ')
    digest = hashlib.sha1(f'{kind}|{anchor_key}'.encode()).hexdigest()[:6]
    return f'{slug(family, 24)}.{slug(scenario)}-{digest}'


def candidate_anchor(candidate_id):
    """Return the anchor key `family: candidate id` of a candidate with no resolved link."""
    return f'{candidate_id.split(".", 1)[0]}: {candidate_id}'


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
    explicit = {}
    for row in rows:
        if row.get('family') and row.get('scenario'):
            key = f"{row['family']}: {row['scenario']}"
            node = ('row', key)
            union.find(node)
            if row.get('feature_id'):
                explicit.setdefault(row['feature_id'], []).append((node, row['family']))
    for gap in gaps:
        if not census_gaps_store.key_of(gap) or not gap.get('family') or not gap.get('scenario'):
            continue
        key = census_gaps_store.key_of(gap)
        node = ('gap', key)
        union.find(node)
        links = gap.get('scorecard_rows')
        if links is None and str(gap.get('state', '')).startswith('scored'):
            links = [key]
        for link in links or []:
            if isinstance(link, str):
                union.join(node, ('row', link))
        if gap.get('feature_id'):
            explicit.setdefault(gap['feature_id'], []).append((node, gap['family']))
    for fid, members in explicit.items():
        if not EXPLICIT_SHAPE.match(fid) and not ID_SHAPE.match(fid):
            errors.append(f'malformed feature_id {fid!r}')
        family = members[0][1]
        if fid.split('.')[0] != family:
            errors.append(f'feature_id {fid!r} does not name family {family!r}')
        for node, _ in members[1:]:
            union.join(members[0][0], node)
    members = collections.defaultdict(list)
    for node in list(union.parent):
        members[union.find(node)].append(node)
    named = {union.find(nodes[0][0]): fid for fid, nodes in explicit.items()}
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


def map_candidates(features, gaps, rows, audit):
    """Map each audit candidate id to its sorted feature IDs.

    Return (mapping, extras, errors). extras holds the candidate-only features, keyed by feature ID.
    """
    row_fid = {key: fid for fid, feature in features.items() for key in feature['rows']}
    gap_fid = {key: fid for fid, feature in features.items() for key in feature['gaps']}
    scenario_keys = collections.defaultdict(list)
    for gap in gaps:
        if gap.get('family') and gap.get('scenario'):
            scenario_keys[gap['scenario']].append(census_gaps_store.key_of(gap))
    mapping, extras, errors = {}, {}, []
    for surface, doc in sorted((audit.get('surfaces') or {}).items()):
        for cand in doc.get('candidates', []):
            cid = cand.get('id')
            if not cid:
                errors.append(f'{surface}: audit candidate without an id')
                continue
            if cid in mapping:
                errors.append(f'duplicate audit candidate id {cid!r}')
                continue
            fids = set()
            for link in cand.get('links') or []:
                kind, ref = link.get('kind'), link.get('ref')
                fid = None
                if kind == 'scorecard_row':
                    fid = row_fid.get(ref)
                elif kind == 'census_gap':
                    fid = gap_fid.get(ref)
                    if fid is None:
                        keys = scenario_keys.get(ref, [])
                        if len(keys) == 1:
                            fid = gap_fid[keys[0]]
                if fid is None:
                    errors.append(f'{cid}: {kind} link {ref!r} does not resolve')
                else:
                    fids.add(fid)
            if fids:
                mapping[cid] = sorted(fids)
            else:
                fid = derive_id(candidate_anchor(cid), 'candidate')
                if fid in features or fid in extras:
                    errors.append(f'feature id collision {fid!r}')
                mapping[cid] = [fid]
                extras[fid] = {'gaps': [], 'rows': [], 'candidates': [cid],
                               'disposition': cand.get('disposition') or 'unscored'}
    return mapping, extras, errors


def analyze(gaps, rows, audit=None):
    """Return (features, mapping, errors). features includes the candidate-only features."""
    features, errors = build(gaps, rows)
    mapping = {}
    if audit is not None:
        mapping, extras, link_errors = map_candidates(features, gaps, rows, audit)
        errors.extend(link_errors)
        features = {**features, **extras}
    return features, mapping, errors


def stored_errors(gaps, rows, audit, features, mapping):
    """Return the pinned feature ID errors: a missing or mismatched feature_id on a gap, row or candidate."""
    errors = []
    gap_fid = {key: fid for fid, feature in features.items() for key in feature['gaps']}
    row_fid = {key: fid for fid, feature in features.items() for key in feature['rows']}
    aliases = set()
    for gap in gaps:
        if not gap.get('family') or not gap.get('scenario'):
            continue
        key = census_gaps_store.key_of(gap)
        fid = gap_fid.get(key)
        stored = gap.get('feature_id')
        if not stored:
            errors.append(f'gap {key!r} has no feature_id')
        elif fid is not None and stored != fid:
            errors.append(f'gap {key!r} feature_id {stored!r} != {fid!r}')
        for alias in gap.get('feature_id_aliases') or []:
            if not EXPLICIT_SHAPE.match(alias) or alias.split('.')[0] != gap['family']:
                errors.append(f'gap {key!r} has a malformed feature_id alias {alias!r}')
            elif alias in aliases:
                errors.append(f'gap {key!r} repeats feature_id alias {alias!r}')
            aliases.add(alias)
    for alias in sorted(aliases & set(features)):
        errors.append(f'feature_id alias {alias!r} is also a live feature ID')
    for row in rows:
        stored = row.get('feature_id')
        if stored and row.get('family') and row.get('scenario'):
            key = f"{row['family']}: {row['scenario']}"
            fid = row_fid.get(key)
            if fid is not None and stored != fid:
                errors.append(f'row {key!r} feature_id {stored!r} != {fid!r}')
    if audit is not None:
        for surface, doc in sorted((audit.get('surfaces') or {}).items()):
            for cand in doc.get('candidates', []):
                cid = cand.get('id')
                if cid not in mapping:
                    continue
                stored = cand.get('feature_ids')
                if not stored:
                    errors.append(f'{surface}: audit candidate {cid!r} has no feature_ids')
                elif list(stored) != mapping[cid]:
                    errors.append(f'{surface}: audit candidate {cid!r} feature_ids {stored!r} != {mapping[cid]!r}')
    return errors


def covered(feature, status_of):
    """Classify a feature by the best status among its rows, or by the disposition of a candidate-only feature."""
    if not feature['rows'] and not feature['gaps'] and feature.get('candidates'):
        disposition = feature.get('disposition')
        return disposition if disposition in CANDIDATE_CLASSES else 'unscored'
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


def totals(per_family):
    total = collections.Counter()
    for counts in per_family.values():
        total.update(counts)
    return total


def candidates_of(audit):
    if not audit:
        return []
    return [cand for _, doc in sorted((audit.get('surfaces') or {}).items())
            for cand in doc.get('candidates', [])]


def summary(gaps, rows, audit):
    """Return the feature-ID summary for check-census: coverage totals, pinned counts and errors."""
    features, mapping, errors = analyze(gaps, rows, audit)
    errors = errors + stored_errors(gaps, rows, audit, features, mapping)
    per_family = report(features, rows)
    gap_list = [gap for gap in gaps if gap.get('family') and gap.get('scenario')]
    cand_list = candidates_of(audit)
    return {
        'features': len(features),
        'coverage': dict(totals(per_family)),
        'per_family': per_family,
        'errors': errors,
        'gaps': len(gap_list),
        'gaps_pinned': sum(1 for gap in gap_list if gap.get('feature_id')),
        'candidates': len(cand_list),
        'candidates_pinned': sum(1 for cand in cand_list if cand.get('feature_ids')),
        'candidate_only': sum(1 for feature in features.values() if feature.get('candidates')),
        'row_only': sum(1 for feature in features.values() if feature['rows'] and not feature['gaps']),
    }


def with_field(item, field, value, after):
    """Return a copy of item with field set; a new field follows the `after` key, a present one keeps its place."""
    if field in item:
        return {**item, field: value}
    out, placed = {}, False
    for key, current in item.items():
        out[key] = current
        if key == after:
            out[field] = value
            placed = True
    if not placed:
        out[field] = value
    return out


def pin(gaps_doc, rows, audit, docs_dir, audit_path):
    """Write the derived feature_id on every gap and feature_ids on every audit candidate.

    Return (gaps written, candidates written, errors). Nothing is written when an error is found.
    """
    gaps = gaps_doc['gaps']
    features, mapping, errors = analyze(gaps, rows, audit)
    if errors:
        return 0, 0, errors
    gap_fid = {key: fid for fid, feature in features.items() for key in feature['gaps']}
    changed_gaps = 0
    for index, gap in enumerate(gaps):
        if not gap.get('family') or not gap.get('scenario'):
            continue
        fid = gap_fid[census_gaps_store.key_of(gap)]
        if gap.get('feature_id') != fid:
            gaps[index] = with_field(gap, 'feature_id', fid, 'scenario')
            changed_gaps += 1
    if changed_gaps:
        census_gaps_store.save(gaps_doc, docs_dir)
    changed_candidates = 0
    for _, doc in sorted((audit.get('surfaces') or {}).items()):
        candidates = doc.get('candidates', [])
        for index, cand in enumerate(candidates):
            want = mapping.get(cand.get('id'))
            if want and cand.get('feature_ids') != want:
                candidates[index] = with_field(cand, 'feature_ids', want, 'id')
                changed_candidates += 1
    if changed_candidates:
        audit_path.write_text(json.dumps(audit, indent=1, ensure_ascii=False) + '\n', encoding='utf-8')
    return changed_gaps, changed_candidates, []


def main(argv):
    gaps_doc = census_gaps_store.load()
    gaps = gaps_doc['gaps']
    rows = scorecard_store.load_rows()
    audit_path = ROOT / AUDIT_FILE
    audit = json.loads(audit_path.read_text(encoding='utf-8')) if audit_path.exists() else None
    if '--pin' in argv:
        changed_gaps, changed_candidates, errors = pin(gaps_doc, rows, audit, ROOT / 'docs', audit_path)
        for error in errors:
            print('ERROR', error)
        if not errors:
            print(f'pinned gaps: {changed_gaps}; pinned audit candidates: {changed_candidates}')
        return 1 if errors else 0
    data = summary(gaps, rows, audit)
    per_family = data['per_family']
    if '--json' in argv:
        print(json.dumps({'features': data['features'], 'errors': data['errors'],
                          'per_family': {k: dict(v) for k, v in sorted(per_family.items())},
                          'coverage': data['coverage'], 'gaps': data['gaps'],
                          'gaps_pinned': data['gaps_pinned'], 'candidates': data['candidates'],
                          'candidates_pinned': data['candidates_pinned'],
                          'candidate_only': data['candidate_only'], 'row_only': data['row_only']}, indent=1))
    else:
        for family, counts in sorted(per_family.items()):
            print(f'{family:20} ' + ' '.join(f'{k}={v}' for k, v in sorted(counts.items())))
        coverage = data['coverage']
        print(f"FEATURES {data['features']} "
              + ' '.join(f'{k}={coverage.get(k, 0)}' for k in FEATURE_CLASSES))
        print(f'gaps with feature_id: {data["gaps_pinned"]}/{data["gaps"]}')
        print(f'audit candidates with feature_ids: {data["candidates_pinned"]}/{data["candidates"]}')
        print(f'candidate-only features: {data["candidate_only"]}')
        print(f'rows without a gap: {data["row_only"]}')
    for error in data['errors']:
        print('ERROR', error)
    return 1 if data['errors'] and '--check' in argv else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
