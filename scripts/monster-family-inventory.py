#!/usr/bin/env python3
"""Inventory appearance resources without treating fixture taxonomy as game behavior."""

import argparse
import collections
import hashlib
import json
from pathlib import Path
import struct
try:
    import yaml
except ImportError as error:
    raise SystemExit('Run with a Python environment containing PyYAML.') from error

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--game', required=True, type=Path)
parser.add_argument('--fixture-zones', required=True, type=Path)
parser.add_argument('--output', required=True, type=Path)
parser.add_argument('--public-output', type=Path)
args = parser.parse_args()
GAME = args.game

def digest(data):
    return hashlib.sha256(data).hexdigest()

tables = []
for index in range(1, 10):
    folder = GAME if index == 1 else GAME / f'ROM{index}'
    suffix = '' if index == 1 else str(index)
    vt = folder / f'VTABLE{suffix}.DAT'
    ft = folder / f'FTABLE{suffix}.DAT'
    volume_bytes, file_bytes = vt.read_bytes(), ft.read_bytes()
    if len(file_bytes) != 2 * len(volume_bytes):
        raise SystemExit(f'Inconsistent file and volume table lengths: {folder}')
    tables.append((index, volume_bytes, file_bytes, vt, ft))

def resolve(file_id):
    for index, vt, ft, _, _ in reversed(tables):
        if file_id < len(vt) and vt[file_id] == index:
            word = struct.unpack_from('<H', ft, file_id * 2)[0]
            return GAME / ('ROM' if index == 1 else f'ROM{index}') / str(word >> 7) / f'{word & 127}.DAT'

fixtures = collections.defaultdict(list)
sources = []
for path in sorted(args.fixture_zones.glob('*/mobs.yaml')):
    raw = path.read_bytes()
    sources.append({'path': str(path.relative_to(args.fixture_zones)), 'sha256': digest(raw)})
    zone = yaml.load(raw, Loader=getattr(yaml, 'CSafeLoader', yaml.SafeLoader))
    templates = zone.get('templates', {}) or {}
    for actor, spawn in (zone.get('spawns', {}) or {}).items():
        if not isinstance(spawn, dict):
            continue
        template = templates.get(spawn.get('template'), {})
        look = template.get('attributes', {}).get('render', {}).get('look', {})
        if look.get('type') == 'standard' and isinstance(look.get('model'), int):
            model = look['model']
            fixtures[model].append({'zone': path.parent.name, 'actor_id': actor,
                'template': spawn.get('template'), 'species': template.get('species'),
                'skill_list_id': template.get('skill_list_id'),
                'position': spawn.get('at'), 'region': spawn.get('region'),
                'level': spawn.get('level'),
                'spawn_type': template.get('attributes', {}).get('spawn', {}).get('type')})

records = []
for model in range(4096):
    base = 1300 if model < 1500 else 50295 if model < 3000 else 96907 if model < 3500 else 98239
    file_id = model + base
    path = resolve(file_id)
    record = {'model_index': model, 'file_id': file_id}
    records.append(record)
    if path is None:
        record['state'] = 'unclaimed-file-id'
        continue
    record['dat_path'] = str(path.relative_to(GAME))
    if not path.exists():
        record['state'] = 'missing-file'
        continue
    raw = path.read_bytes()
    record['dat_sha256'] = digest(raw)
    bones, motions, meshes = [], [], 0
    authoring_manifest = raw.startswith(b';rme infomation')
    record['resource_format'] = 'authoring-manifest' if authoring_manifest else 'chunk-stream'
    cursor = 0
    errors = []
    while not authoring_manifest and cursor < len(raw):
        if len(raw) - cursor < 16:
            errors.append('trailing-incomplete-header')
            break
        name = raw[cursor:cursor+4].hex()
        header = struct.unpack_from('<I', raw, cursor+4)[0]
        size, kind = ((header >> 7) & 0x7ffff) * 16, header & 127
        if size < 16:
            break
        if cursor+size > len(raw):
            errors.append('truncated-chunk')
            break
        body = raw[cursor+16:cursor+size]
        if kind == 0x29:
            joints = body[2] if len(body) > 2 else None
            topology = bytes(body[4 + i*30] for i in range(joints)) if joints is not None and len(body) >= 4+joints*30 else None
            bones.append({'name_hex': name, 'sha256': digest(body), 'joints': joints,
                'topology_sha256': digest(topology) if topology is not None else None})
        elif kind == 0x2b:
            motions.append({'name_hex': name, 'sha256': digest(body)})
        elif kind == 0x2a:
            meshes += 1
        cursor += size
    record.update({'state': 'scanned', 'skeletons': bones, 'motions': motions,
        'skinned_mesh_chunks': meshes, 'parse_errors': errors})

groups = collections.defaultdict(list)
for record in records:
    if record.get('skeletons') and record.get('motions') and record.get('skinned_mesh_chunks'):
        key = digest(json.dumps({'skeletons': record['skeletons'], 'motions': record['motions']}, sort_keys=True).encode())
        groups[key].append(record)
roster = []
for key, values in sorted(groups.items(), key=lambda kv: kv[1][0]['model_index']):
    models = [v['model_index'] for v in values]
    candidates = [f for model in models for f in fixtures[model]]
    candidates.sort(key=lambda f:(f['zone'] != 'west_ronfaure', bool(f['spawn_type']), f['zone'], f['actor_id']))
    roster.append({'resource_group_sha256': key, 'model_indices': models,
        'skeletons': values[0]['skeletons'], 'motion_names_hex': [m['name_hex'] for m in values[0]['motions']],
        'fixture_species': sorted({str(f['species']) for f in candidates}),
        'representative_fixture': candidates[0] if candidates else None,
        'fixture_candidates': len(candidates), 'paired_status': 'not-yet-qualified'})
report = {'schema_version': 2, 'scope': 'Candidate ordinary appearance indices 0..4095; resource equality only, not an original semantic monster-family census.',
    'game_dll_sha256': digest((GAME/'FFXiMain.dll').read_bytes()),
    'recipe_sha256': digest(Path(__file__).read_bytes()),
    'tables': [{'path':str(p.relative_to(GAME)), 'sha256':digest(b)} for _,vt,ft,vp,fp in tables for p,b in [(vp,vt),(fp,ft)]],
    'fixture_sources': sources, 'fixture_model_count':len(fixtures),
    'states': dict(collections.Counter(r['state'] for r in records)),
    'self_contained_skeletal_motion_groups': len(roster),
    'groups_with_fixture_candidates': sum(bool(r['representative_fixture']) for r in roster),
    'roster': roster, 'records': records}
args.output.write_text(json.dumps(report, indent=2)+'\n')
if args.public_output:
    symbol_groups = collections.defaultdict(list)
    for record in records:
        if record.get('skeletons') and record.get('motions') and record.get('skinned_mesh_chunks'):
            symbol_groups[tuple(s['name_hex'] for s in record['skeletons'])].append(record)
    symbol_buckets = []
    for symbols, values in sorted(symbol_groups.items(), key=lambda entry: entry[1][0]['model_index']):
        symbol_buckets.append({'skeleton_names_hex': list(symbols),
            'skeleton_names_ascii': [bytes.fromhex(name).decode('ascii', errors='replace') for name in symbols],
            'model_indices': [value['model_index'] for value in values],
            'skeleton_resource_variants': len({tuple(s['sha256'] for s in value['skeletons']) for value in values}),
            'motion_resource_variants': len({tuple(m['sha256'] for m in value['motions']) for value in values}),
            'classification': 'authored-symbol candidate; semantic identity and composition require observation'})
    skeleton_groups = collections.defaultdict(list)
    for group in roster:
        key = tuple(skeleton['sha256'] for skeleton in group['skeletons'])
        skeleton_groups[key].append(group)
    families = []
    for key, groups in sorted(skeleton_groups.items(), key=lambda entry: min(min(g['model_indices']) for g in entry[1])):
        models = sorted(model for group in groups for model in group['model_indices'])
        candidates = [fixture for model in models for fixture in fixtures[model]]
        candidates.sort(key=lambda f:(f['zone'] != 'west_ronfaure', bool(f['spawn_type']), f['zone'], f['actor_id']))
        families.append({'skeleton_sha256': list(key), 'model_indices': models,
            'skeleton_names_hex': [s['name_hex'] for s in groups[0]['skeletons']],
            'joint_counts': [s['joints'] for s in groups[0]['skeletons']],
            'topology_sha256': [s['topology_sha256'] for s in groups[0]['skeletons']],
            'motion_resource_variants': len(groups),
            'fixture_species': sorted({str(f['species']) for f in candidates}),
            'representative_fixture': candidates[0] if candidates else None,
            'paired_status': 'not-yet-qualified'})
    public = {key: value for key, value in report.items() if key not in ['records', 'roster', 'fixture_sources']}
    public.update({'scope': 'Exact skeleton-resource groups; motion variants retained separately. These are candidate trial groups, not original semantic monster families.',
        'fixture_sources_sha256': digest(json.dumps(sources, sort_keys=True).encode()),
        'fixture_source_count': len(sources),
        'skeleton_resource_groups': len(families),
        'authored_symbol_bucket_count': len(symbol_buckets),
        'authored_symbol_buckets': symbol_buckets,
        'skeleton_groups_with_fixture_candidates': sum(bool(f['representative_fixture']) for f in families),
        'families': families,
        'unresolved_models': [{key: record[key] for key in ['model_index', 'file_id', 'dat_path', 'dat_sha256', 'resource_format', 'parse_errors']}
            for record in records if record['state'] == 'scanned' and (record['parse_errors'] or not record['skeletons'] or not record['motions'] or not record['skinned_mesh_chunks'])]})
    args.public_output.write_text(json.dumps(public, indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k in ['states','fixture_model_count','self_contained_skeletal_motion_groups','groups_with_fixture_candidates']}))
