#!/usr/bin/env python3
"""Classify the monster families without a scripted mob skill by the effect and motion mechanisms they add.

Reads the pinned install's model, mob-skill and global effect DATs plus the LSB SQL tables. Read-only.
Writes a per-family class TSV and a greedy set-cover trial queue for the mechanisms that no compared
family exercises. Runsheet: docs/runsheets/monster-unscripted-actions-survey-b64a-w103-20261227.md.
"""
import argparse
import collections
import csv
from pathlib import Path
import re
import struct
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(ROOT / 'scripts'))
import signature_queue_survey_b64a_w33 as queue33  # noqa: E402
from turn_clip_models import chunks  # noqa: E402

GENERATOR, ROUTINE, SKELETON, CLIP = 0x05, 0x07, 0x29, 0x2B
MOTION_OP = 0x05
CALL_OPS = {0x03, 0x09, 0x0A, 0x3B, 0x3C, 0x57, 0x73}
# Routine names every actor uses for lifecycle, damage, casting, swings and turns. The family rows for
# idle, melee and death and the player and monster casting rows exercise them.
GENERIC_ROUTINE = re.compile(
    r'^(init|pop0|dead|corp|cor\d|dea\d|sdam|ldam|damg|sway|chit|cate|gurd|gur\d|pary|ntob|lhit|shot|'
    r'sh(wh|bk|bl|sm|nj|so|it)|ca(st|bk|wh|sm|nj|so|it|s\d)|atk\d|at[fi]\d|at(nn|ss|sw|ww|ee|es|wn|ne)|'
    r'[ab]\d([if]\d|nn|ss|sw|ww|ee|es|wn|ne)|b[tf]\d|vatk|vded|vdam|vswy|skaz|@t[lr]\d)$')
# Clip prefixes of the same generic set.
GENERIC_CLIP = re.compile(r'^(idl|wlk|run|btl|cor|ded|ma\d|at.|d[bf][im]|gud|eye|mou|dft|\d..)')
# Model id to file id: kuluu-render look_resolver npc_dat_id.
NPC_BASES = ((1500, 1300), (3000, 50295), (3500, 96907), (1 << 16, 98239))
# Mob-skill animation id to file id: ffxi-vocab action_anim MOB_SKILL_FILE_TABLE_BANDS.
SKILL_BASES = ((0x200, 0x0F3C), (0x600, 0xC1EF), (0x800, 0xE739), (1 << 16, 0x14B07))
GLOBAL_EFFECT_FILE_ID = 0


def banded(value, bands):
    return value + next(base for limit, base in bands if value < limit)


class Install:
    def __init__(self, game):
        self.game = Path(game)
        self.tables = []
        for index in range(1, 10):
            folder = self.game if index == 1 else self.game / f'ROM{index}'
            suffix = '' if index == 1 else str(index)
            self.tables.append((index, (folder / f'VTABLE{suffix}.DAT').read_bytes(),
                                (folder / f'FTABLE{suffix}.DAT').read_bytes()))

    def read(self, file_id):
        for index, volumes, files in reversed(self.tables):
            if file_id < len(volumes) and volumes[file_id] == index:
                word = struct.unpack_from('<H', files, file_id * 2)[0]
                path = self.game / ('ROM' if index == 1 else f'ROM{index}') / str(word >> 7) / f'{word & 127}.DAT'
                return path.read_bytes() if path.exists() else None
        return None


def stages(chunk):
    """Yield (opcode, stage bytes) of a kind 0x07 chunk, header included."""
    cursor = struct.unpack_from('<I', chunk, 0x24)[0] if len(chunk) >= 0x28 else 0
    while 0x30 <= cursor < len(chunk):
        word = struct.unpack_from('<I', chunk, cursor)[0]
        opcode, length = word & 0xFF, (word >> 8) & 0x1F
        if opcode == 0 or length == 0:
            return
        yield opcode, chunk[cursor:cursor + length * 4]
        cursor += length * 4


def loop_kind(byte):
    """The loop byte selects once, one pass or repeats; bit 7 is a separate form."""
    if byte & 0x80:
        return 'loopbit7'
    return 'loop0' if byte == 0 else 'loop1' if byte == 1 else 'loopn'


def generator_features(chunk):
    """Linked kind, blend bytes, attach mode and section opcodes of a kind 0x05 chunk."""
    body = chunk[16:]
    out = set()
    if len(body) < 0x80:
        return out
    out.add(f'gen:attach:{body[0] & 0x0F:x}')
    for section, at in enumerate((0x70, 0x74, 0x78, 0x7C), 1):
        cursor = struct.unpack_from('<I', body, at)[0] - 16
        if cursor < 0x80:
            continue
        while cursor + 4 <= len(body):
            opcode, size = body[cursor], (body[cursor + 1] & 0x1F) * 4
            if opcode == 0 or size == 0 or cursor + size > len(body):
                break
            out.add(f'gen:s{section}:{opcode:02x}')
            payload = cursor + 4
            if section == 2 and opcode == 0x01 and size >= 36:
                out.add(f'gen:link:{body[payload + 29]:02x}')
            if section == 2 and opcode in (0x1E, 0x43) and size >= 8:
                out.add(f'gen:{"blend" if opcode == 0x1E else "groundblend"}:{body[payload]:02x}')
            cursor += size
    return out


class Dat:
    """Routines, generators, clips and skeletons of one DAT. Same-named chunks are all kept."""

    def __init__(self, data):
        self.routines = collections.defaultdict(list)
        self.generators = collections.defaultdict(list)
        self.clips = set()
        self.skeletons = []
        for offset, name, kind, size in chunks(data):
            size_chunk = data[offset:offset + size]
            if kind == ROUTINE:
                self.routines[name].append(size_chunk)
            elif kind == GENERATOR:
                self.generators[name].append(size_chunk)
            elif kind == CLIP:
                self.clips.add(name.decode('latin1'))
            elif kind == SKELETON:
                self.skeletons.append(size_chunk[16:])

    def called(self):
        """Routine names that another routine of this DAT names."""
        out = set()
        for name, bodies in self.routines.items():
            for body in bodies:
                out |= {s[8:12] for op, s in stages(body) if op in CALL_OPS and len(s) >= 12 and s[8:12] != name}
        return out

    def motion_names(self):
        return {s[8:12].decode('latin1') for bodies in self.routines.values() for body in bodies
                for op, s in stages(body) if op == MOTION_OP and len(s) >= 12}

    def reach(self, root, shared):
        """Mechanism features of `root`, its callees (this DAT, then `shared`) and their generators."""
        features, seen, generators = set(), set(), []
        todo = [(self, root)]
        while todo:
            dat, name = todo.pop()
            if (id(dat), name) in seen:
                continue
            seen.add((id(dat), name))
            for body in dat.routines.get(name, ()):
                for op, stage in stages(body):
                    features.add(f'op:{op:02x}')
                    if op == MOTION_OP and len(stage) >= 0x20:
                        wild = '?' if b'?' in stage[8:12] else '-'
                        features.add(f'motion:mode{stage[0x1F] >> 4}:{loop_kind(stage[0x1E])}:{wild}')
                    if len(stage) < 12:
                        continue
                    ref = stage[8:12]
                    if ref in dat.generators:
                        generators.append((dat, ref))
                    elif op in CALL_OPS:
                        owner = dat if ref in dat.routines else shared
                        if owner is not None and ref in owner.routines:
                            todo.append((owner, ref))
        done = set()
        while generators:
            dat, name = generators.pop()
            if (id(dat), name) in done:
                continue
            done.add((id(dat), name))
            for body in dat.generators[name]:
                features |= generator_features(body)
                # A child emitter is named inside the parent's body.
                generators += [(dat, child) for child in dat.generators if child != name and child in body[16:]]
        return features


def special_roots(dat):
    called = dat.called()
    return sorted(name for name in dat.routines
                  if name not in called and not GENERIC_ROUTINE.match(name.decode('latin1')))


def orphan_clips(dat, skill_prefixes):
    """Clip prefixes that a mob-skill DAT can name and no routine of the model names."""
    named = {n[:2] for n in dat.motion_names()}
    return sorted({c[:2] for c in dat.clips
                   if not GENERIC_CLIP.match(c) and c[:2] in skill_prefixes and c[:2] not in named})


def classify(new, orphans, actions):
    """c: new mechanism. d: special clips whose effect DAT is unknown. b: all exercised. a: nothing."""
    if new:
        return 'c'
    if orphans:
        return 'd'
    return 'b' if actions else 'a'


def set_cover(actions, universe, limit):
    """Greedy cover. actions: [(family, model, kind, ident, features)]. Returns [(action, new features)]."""
    left, chosen, families = set(universe), [], set()
    while left:
        def gain(action):
            return len(action[4] & left)
        usable = [a for a in actions if gain(a) and (a[0] in families or len(families) < limit)]
        if not usable:
            break
        best = max(usable, key=lambda a: (gain(a), a[0] in families, a[2] == 'skill', -a[1]))
        chosen.append((best, sorted(best[4] & left)))
        families.add(best[0])
        left -= best[4]
    return chosen


def trigger(kind, ident, skill):
    """GM line for the targeted mob: LSB sends one packet that every player in range receives."""
    if kind == 'routine':
        return f"!exec target:entityAnimationPacket('{ident}')"
    return f'!exec target:injectActionPacket(player:getID(),11,{ident},0,0,185,{skill},5)'


def alias_samples(actions, rows):
    """One `sp??` routine and one other action of class b, each with the most features."""
    b = {r['family'] for r in rows if r['class'] == 'b'}
    out = []
    for special in (True, False):
        usable = [a for a in actions if a[0] in b
                  and (a[2] == 'routine' and a[3].startswith('sp')) == special]
        if usable:
            out.append(max(usable, key=lambda a: (len(a[4]), -a[1])))
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--server', type=Path, required=True, help='LSB server source root (build/lsb-server)')
    parser.add_argument('--game', type=Path, required=True, help='pinned install folder')
    parser.add_argument('--out', type=Path, required=True, help='folder for the class and queue TSV files')
    parser.add_argument('--limit', type=int, default=25, help='most families in the queue')
    args = parser.parse_args(argv)

    install = Install(args.game)
    sql = {n: (args.server / 'sql' / f'{n}.sql').read_text(encoding='utf-8', errors='replace')
           for n in ('mob_pools', 'mob_skills', 'mob_skill_lists')}
    by_model, members, info = queue33.parse_sql(sql['mob_pools'], sql['mob_skills'], sql['mob_skill_lists'])
    scripted = {p.stem for p in (args.server / 'scripts/actions/mobskills').glob('*.lua')}
    scenarios = []
    for path in sorted(ROOT.glob('docs/parity-scorecard/world-render*.json')):
        import json
        scenarios += [r['scenario'] for r in json.loads(path.read_text(encoding='utf-8'))['rows']]
    _, unreachable = queue33.queue(queue33.families_without_signature(scenarios), by_model, members, info, scripted)

    shared = Dat(install.read(GLOBAL_EFFECT_FILE_ID))
    cache = {}

    def load(file_id):
        if file_id not in cache:
            data = install.read(file_id)
            cache[file_id] = Dat(data) if data else None
        return cache[file_id]

    def model_dat(model):
        return load(banded(model, NPC_BASES))

    def skill_dat(anim):
        return load(banded(anim, SKILL_BASES))

    skill_prefixes = set()
    for anim, _, _ in info.values():
        dat = skill_dat(anim)
        if dat:
            skill_prefixes |= {n[:2] for n in dat.motion_names()}

    exercised = set()
    with (HERE / 'signature-queue-survey-b64a-w33.tsv').open(encoding='utf-8') as handle:
        compared = [line.rstrip('\n').split('\t') for line in handle if line.strip()]
    for row in compared:
        exercised |= skill_dat(int(row[3])).reach(b'main', shared)
    skill_only = set(exercised)
    for row in compared:
        dat = model_dat(int(row[1]))
        for name in dat.routines:
            if GENERIC_ROUTINE.match(name.decode('latin1')):
                exercised |= dat.reach(name, shared)

    # Skeleton bytes to the skill lists of the server models that share them.
    by_skeleton = collections.defaultdict(set)
    for model, lists in by_model.items():
        dat = model_dat(model)
        if dat and dat.skeletons:
            by_skeleton[tuple(dat.skeletons)] |= lists

    rows, actions = [], []
    for family, models in unreachable:
        features, mine, roots, orphans, listed, borrowed, unread = set(), [], set(), set(), [], False, []
        for model in models:
            dat = model_dat(model)
            if dat is None:
                unread.append(model)
                continue
            for name in special_roots(dat):
                label = name.decode('latin1')
                got = dat.reach(name, shared)
                roots.add(label)
                features |= got
                mine.append((family, model, 'routine', label, got))
            orphans |= set(orphan_clips(dat, skill_prefixes))
            lists = by_model.get(model) or by_skeleton.get(tuple(dat.skeletons), set())
            borrowed |= bool(lists) and not by_model.get(model)
            for skill in sorted({s for lst in lists for s in members.get(lst, ()) if s in info}):
                skill_data = skill_dat(info[skill][0])
                if skill_data is None:
                    continue
                got = skill_data.reach(b'main', shared)
                features |= got
                listed.append(info[skill][0])
                mine.append((family, model, 'skill', (info[skill][0], skill, info[skill][1]), got))
                orphans -= {n[:2] for n in skill_data.motion_names()}
        new = features - exercised
        cls = 'unread' if unread and not mine else classify(new, orphans, mine)
        actions += mine
        rows.append({'family': family, 'class': cls, 'models': ','.join(map(str, models)),
                     'routines': ','.join(sorted(roots)), 'skill_anims': ','.join(map(str, sorted(set(listed)))),
                     'skill_source': ('skeleton' if borrowed else 'model') if listed else '',
                     'unattributed_clips': ','.join(sorted(orphans)), 'new_mechanisms': len(new)})

    universe = set().union(*(a[4] for a in actions)) - exercised if actions else set()
    chosen = set_cover(actions, universe, args.limit)
    samples = [(action, ['alias-sample']) for action in alias_samples(actions, rows)]
    args.out.mkdir(parents=True, exist_ok=True)
    with (args.out / 'monster-unscripted-classes-survey-b64a-w103.tsv').open('w', newline='') as handle:
        writer = csv.DictWriter(handle, fieldnames=list(rows[0]), delimiter='\t', lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)
    with (args.out / 'monster-unscripted-queue-survey-b64a-w103.tsv').open('w', newline='') as handle:
        writer = csv.writer(handle, delimiter='\t', lineterminator='\n')
        writer.writerow(['order', 'family', 'model', 'kind', 'action', 'trigger', 'new_mechanisms'])
        for order, ((family, model, kind, ident, _), new) in enumerate(chosen + samples, 1):
            action = ident if kind == 'routine' else ident[0]
            writer.writerow([order, family, model, kind, action,
                             trigger(kind, action, ident[1] if kind == 'skill' else None), ' '.join(new)])

    counts = collections.Counter(r['class'] for r in rows)
    covered = set().union(*(set(n) for _, n in chosen)) if chosen else set()
    skill_only_c = sum(1 for f, _ in unreachable if any(a[0] == f and a[4] - skill_only for a in actions))
    print('families', len(rows), 'classes', dict(sorted(counts.items())))
    print('exercised features', len(exercised), 'from skill DATs alone', len(skill_only))
    print('new features', len(universe), 'covered', len(covered), 'queue actions', len(chosen),
          'queue families', len({a[0] for a, _ in chosen}))
    print('class c if only skill DATs counted as exercised', skill_only_c)
    print('skill clip prefixes', ' '.join(sorted(skill_prefixes)))
    print('new feature kinds', dict(collections.Counter(f.rsplit(':', 1)[0] for f in universe)))
    print('uncovered', ' '.join(sorted(universe - covered)))


if __name__ == '__main__':
    main()
