#!/usr/bin/env python3
"""List monster families that have a model pair but no signature-action pair, with a forcible skill for each.

Reads the world-render scorecard shards and the LSB SQL tables. Read-only; prints TSV:
family, model, skill id, skill animation, skill range, skill script name, models of the family with a row.
Runsheet: docs/runsheets/gap-solo-combat-survey-b64a-w33-20261227.md.
"""
import argparse
import collections
import glob
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
ROW = re.compile(r'^Monster family (?P<family>.+?) (?:\([^)]*?\) )*?\(model (?P<model>\d+)\)')
NAMED = re.compile(r'^Monster famil(?:y|ies) (?P<family>[A-Za-z_]+)')
SIGNATURE = re.compile(r'mobskill|mob skill|skill \d|special|ready pose|signature|breath|TP move|weapon ?skill', re.I)
POOL = re.compile(r"^INSERT INTO `mob_pools` VALUES \((?P<id>\d+),'[^']*','[^']*',\d+,0x(?P<model>[0-9A-Fa-f]{40}),(?P<rest>.*)\);")
SKILL = re.compile(r"^INSERT INTO `mob_skills` VALUES \((\d+),(\d+),'([^']*)',\d+,[\d.]+,([\d.]+),")
LIST = re.compile(r"^INSERT INTO `mob_skill_lists` VALUES \('[^']*',(\d+),(\d+)\);")
# Index of skill_list_id among the columns after modelid.
SKILL_LIST_COLUMN = 19


def families_without_signature(scenarios):
    """Return {family: sorted models} for families with a `(model N)` row and no signature-action row."""
    models = collections.defaultdict(set)
    signed = set()
    for scenario in scenarios:
        named = NAMED.match(scenario)
        if named and SIGNATURE.search(scenario):
            signed.add(named['family'].lower())
        found = ROW.match(scenario)
        if found:
            models[found['family']].add(int(found['model']))
    return {family: sorted(ids) for family, ids in models.items() if family.split()[0].lower() not in signed}


def model_of(blob):
    """Model id of a standard-look `modelid` blob, or None for an equipped look."""
    data = bytes.fromhex(blob)
    if data[:2] != b'\0\0':
        return None
    return int.from_bytes(data[2:4], 'little')


def parse_sql(pools, skills, lists):
    """Return ({model: skill list ids}, {list id: skill ids}, {skill id: (anim, name, range)})."""
    by_model = collections.defaultdict(set)
    for line in pools.splitlines():
        found = POOL.match(line)
        if not found:
            continue
        model = model_of(found['model'])
        skill_list = int(found['rest'].split(',')[SKILL_LIST_COLUMN])
        if model is not None and skill_list:
            by_model[model].add(skill_list)
    members = collections.defaultdict(list)
    for line in lists.splitlines():
        found = LIST.match(line)
        if found:
            members[int(found[1])].append(int(found[2]))
    info = {}
    for line in skills.splitlines():
        found = SKILL.match(line)
        if found:
            info[int(found[1])] = (int(found[2]), found[3], float(found[4]))
    return by_model, members, info


def queue(families, by_model, members, info, scripted):
    """One entry per family: the lowest scripted skill of the first model that has one."""
    out, unreachable = [], []
    for family, models in sorted(families.items()):
        choice = None
        for model in models:
            ids = sorted({s for lst in by_model.get(model, ()) for s in members.get(lst, ())
                          if s in info and info[s][1] in scripted})
            if ids:
                choice = (family, model, ids[0], *info[ids[0]])
                break
        if choice:
            out.append((*choice, models))
        else:
            unreachable.append((family, models))
    return out, unreachable


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--server', type=Path, required=True, help='LSB server source root (build/lsb-server)')
    parser.add_argument('--unreachable', action='store_true', help='list the families with no scripted skill instead')
    args = parser.parse_args(argv)
    scenarios = [row['scenario'] for path in glob.glob(str(ROOT / 'docs/parity-scorecard/world-render*.json'))
                 for row in json.loads(Path(path).read_text(encoding='utf-8'))['rows']]
    sql = {name: (args.server / 'sql' / f'{name}.sql').read_text(encoding='utf-8', errors='replace')
           for name in ('mob_pools', 'mob_skills', 'mob_skill_lists')}
    scripted = {path.stem for path in (args.server / 'scripts/actions/mobskills').glob('*.lua')}
    if not scripted:
        sys.exit('signature_queue: no mob skill scripts under --server')
    tables = parse_sql(sql['mob_pools'], sql['mob_skills'], sql['mob_skill_lists'])
    out, unreachable = queue(families_without_signature(scenarios), *tables, scripted)
    if args.unreachable:
        for family, models in unreachable:
            print(family, ','.join(map(str, models)), sep='\t')
        return
    for family, model, skill, anim, name, reach, models in out:
        print(family, model, skill, anim, reach, name, ','.join(map(str, models)), sep='\t')


if __name__ == '__main__':
    main()
