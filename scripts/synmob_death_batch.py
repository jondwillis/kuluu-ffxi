#!/usr/bin/env python3
"""Kuluu-only death check for synmob monster-family rows: body removal and nameplate end (kuluu-next-w7r7).

It drives one Kuluu client that stands in a zone whose synmob group is seeded on a local slot
(`synthetic_provider.py local N synmob --zone Z --model M`, one map restart for any number of zones).
For each batch of up to ten models it sends `!synmob <model>` per model, reads the new mob ids from
the key-drive `entities` query, kills them with `!exec ... setHP(0)` lines of up to five ids, then samples Kuluu
every --interval seconds for --window seconds through the key-drive `model_draws` and `entities` queries.

Each sample records, per mob: whether the entity is present, its wire status, its despawn phase,
and whether its nameplate billboard is shown. `judge` then decides the leg.

Pass rule. The recorded reference half of every row: the reference drops the grey Synmob plate
with the corpse, at the end of the entity (the dynamic mob's DISAPPEAR status, about 18.5 to 20.5 s
after death; reference plate end 18.0 to 19.4 s after setHP 0 in docs/despawn-retrial-survey-131d-w522-20261209.json).
A leg passes when the plate was shown before the kill, the body is removed, the plate is gone, the plate
ends within PLATE_SERVER_LIMIT of the server end of the entity, the body is gone no later than the
plate, and the plate ends within PLATE_DEADLINE of the kill. A leg is void when the mob was not found,
had the wrong model, or showed no plate before the kill.

Output: one JSON file (--out) with the run identity and one record per model; reruns skip models
already recorded unless --redo.

Player-race looks: `--races 1,2 --slot N [--gear WORDS]` seeds the zone's Synmob group with each race through
`synthetic_provider.py local N synmob --race`, spawns it by a bare `!synmob` and judges it the same way.
"""
import argparse
import json
import os
from pathlib import Path
import socket
import sys
import time

# The server ends a dynamic mob with this wire status (LSB STATUS_TYPE::DISAPPEAR).
STATUS_DISAPPEAR = 2
# The plate must end within this many seconds of the server end (the w7r7.18 limit).
PLATE_SERVER_LIMIT = 1.0
# The reference drops the dead actor 17.5 to 24 s after death in the recorded rows.
PLATE_DEADLINE = 25.0
# The body may outlast the plate by at most one sample interval.
BODY_AFTER_PLATE_SLACK = 0.5
MAX_LINE_BYTES = 115
BATCH_LIMIT = 10


def final_change(samples, key):
    """Return the time of the first sample after which `key(sample)` stays False to the end, or None.

    None also when the last sample is still True.
    """
    end = None
    for sample in samples:
        if key(sample):
            end = None
        elif end is None:
            end = sample['t']
    return end


def colour_hidden(sample):
    """A routine colour stage (opcode 0x29 or 0x2A) holds the body at alpha 0."""
    alpha = sample.get('routine_alpha')
    return alpha is not None and alpha <= 0.0


def body_drawn(sample):
    """A body with no despawn phase, such as a player-race look, is gone once the server ended it and no mesh is inherited."""
    ended_bare = sample.get('status') == STATUS_DISAPPEAR and sample.get('meshes_inherited') == 0
    return (sample['present'] and sample.get('phase') not in ('gone', 'disappeared') and not colour_hidden(sample)
            and not ended_bare)


def plate_shown(sample):
    return sample['present'] and bool(sample.get('plate'))


def server_live(sample):
    return sample['present'] and sample.get('status') != STATUS_DISAPPEAR


def body_timing(samples):
    """Return the corpse dissolve times of one leg, seconds after the kill.

    `fade_start_s` is the first sample in the despawn `fade` phase, `removed_s` the first in `gone`,
    `fade_s` their gap (at the sample interval's resolution). A key is None when the phase never shows.
    `colour_fade_s` is the first sample with a routine colour alpha below 1, `colour_hidden_s` the first
    at alpha 0: a `dead` routine colour stage that removes the body before the despawn fade.
    `body_gone_s` is the earlier of `removed_s` and `colour_hidden_s`.
    """
    fade = next((s['t'] for s in samples if s.get('phase') == 'fade'), None)
    gone = next((s['t'] for s in samples if s.get('phase') in ('gone', 'disappeared')), None)
    colour_fade = next((s['t'] for s in samples if (s.get('routine_alpha') is not None
                                                    and s['routine_alpha'] < 1.0)), None)
    hidden = next((s['t'] for s in samples if colour_hidden(s)), None)
    ends = [t for t in (gone, hidden) if t is not None]
    return {
        'fade_start_s': fade,
        'removed_s': gone,
        'fade_s': round(gone - fade, 2) if fade is not None and gone is not None else None,
        'colour_fade_s': colour_fade,
        'colour_hidden_s': hidden,
        'body_gone_s': min(ends) if ends else None,
    }


def judge(pre, samples):
    """Decide one leg from its pre-kill sample and its post-kill samples (times in seconds after the kill).

    A mob with no nameplate before the kill gets verdict `body-only`: its body timing is recorded and
    the plate rule is not applied.
    """
    if not pre or not pre.get('present'):
        return {'verdict': 'void', 'why': 'mob not found before the kill'}
    if not pre.get('plate'):
        return {**body_timing(samples), 'body_end_s': final_change(samples, body_drawn), 'verdict': 'body-only',
                'why': 'no nameplate shown before the kill; body timing only'}
    body_end = final_change(samples, body_drawn)
    plate_end = final_change(samples, plate_shown)
    server_end = final_change(samples, server_live)
    out = {**body_timing(samples), 'body_end_s': body_end, 'plate_end_s': plate_end, 'server_end_s': server_end}
    if body_end is None:
        return {**out, 'verdict': 'fail', 'why': 'body still drawn at the end of the window'}
    if plate_end is None:
        return {**out, 'verdict': 'fail', 'why': 'nameplate still shown at the end of the window'}
    if server_end is None:
        return {**out, 'verdict': 'fail', 'why': 'the server did not end the entity in the window'}
    out['plate_after_body_s'] = round(plate_end - body_end, 2)
    out['plate_after_server_s'] = round(plate_end - server_end, 2)
    if abs(plate_end - server_end) > PLATE_SERVER_LIMIT:
        return {**out, 'verdict': 'fail', 'why': 'nameplate end is not with the server end of the entity'}
    if body_end > plate_end + BODY_AFTER_PLATE_SLACK:
        return {**out, 'verdict': 'fail', 'why': 'nameplate went before the body'}
    if plate_end > PLATE_DEADLINE:
        return {**out, 'verdict': 'fail', 'why': f'nameplate outlives {PLATE_DEADLINE} s after the kill'}
    return {**out, 'verdict': 'pass', 'why': 'body removed, then the plate ends with the entity'}


def particle_count(reply):
    """Return the live actor-bound particle generators in a `particle_census` reply.

    Zone generators loop in the background and are left out. `actor_live` counts actor, routine and
    unlabelled generators with live elements; `by_id` tallies them by generator id.
    """
    by_id = {}
    for gen in reply.get('generators') or []:
        if gen.get('kind') != 'zone' and gen.get('live_particles'):
            by_id[gen.get('id')] = by_id.get(gen.get('id'), 0) + gen['live_particles']
    return {'actor_live': sum(by_id.values()), 'by_id': by_id}


def kill_lines(ids):
    """Return `!exec` lines that set HP 0 on each id, each line within the GM byte limit."""
    lines, group = [], []

    def line(ids_):
        # A nil mob (a despawned id) must not end the loop before the other ids.
        return ('!exec for _,i in ipairs({%s}) do local m=GetMobByID(i) if m then m:setHP(0) end end'
                % ','.join(map(str, ids_)))

    for mob in ids:
        if group and len(line(group + [mob]).encode()) > MAX_LINE_BYTES:
            lines.append(line(group))
            group = []
        group.append(mob)
    if group:
        lines.append(line(group))
    return lines


def sample_of(mob_id, entities, draws):
    """One per-mob sample from an `entities` reply and a `model_draws` reply."""
    entity = next((e for e in entities.get('entities', []) if e.get('id') == mob_id), None)
    plate = next((p for p in draws.get('plates') or [] if p.get('id') == mob_id), None)
    seq = next((d for d in draws.get('despawn') or [] if d.get('id') == mob_id), None)
    actor = next((a for a in draws.get('actors') or [] if a.get('id') == mob_id), None)
    return {
        'present': entity is not None,
        'status': entity.get('status') if entity else None,
        'model': entity.get('model') if entity else None,
        'phase': seq.get('phase') if seq else None,
        'routine_alpha': seq.get('routine_alpha') if seq else None,
        'plate': bool(plate and plate.get('shown')),
        'plate_in_view': plate.get('in_view') if plate else None,
        'meshes_inherited': actor.get('inherited_meshes') if actor else None,
    }


class Client:
    """The Kuluu agent socket (GM lines) and key-drive port (queries)."""

    def __init__(self, agent, key_port, timeout=10.0):
        self.agent, self.key_port, self.timeout = agent, int(key_port), timeout

    def chat(self, line):
        if len(line.encode()) > MAX_LINE_BYTES:
            raise SystemExit(f'GM line over {MAX_LINE_BYTES} bytes: {line}')
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(self.timeout)
            s.connect(self.agent)
            s.sendall((json.dumps({'cmd': 'chat', 'kind': 0, 'text': line}) + '\n').encode())
            time.sleep(0.05)

    def camera_yaw(self, yaw):
        """Set the chase camera yaw (radians) through key-drive."""
        with socket.create_connection(('127.0.0.1', self.key_port), timeout=self.timeout) as s:
            s.sendall((json.dumps({'camera': {'yaw': yaw}}) + '\n').encode())
            time.sleep(0.5)

    def query(self, name):
        with socket.create_connection(('127.0.0.1', self.key_port), timeout=self.timeout) as s:
            s.sendall((json.dumps({'query': name}) + '\n').encode())
            buf = b''
            end = time.monotonic() + self.timeout
            while time.monotonic() < end:
                data = s.recv(1 << 20)
                if not data:
                    break
                buf += data
                for line in buf.split(b'\n')[:-1] if b'\n' in buf else []:
                    try:
                        reply = json.loads(line)
                    except ValueError:
                        continue
                    if reply.get('query') == name:
                        return reply
        raise RuntimeError(f'no reply to key-drive query {name}')


def find_new_mobs(client, models, known, timeout=15.0):
    """Wait for live Synmob entities with each model; return {model: id}. `known` ids are dead legs."""
    found = {}
    end = time.monotonic() + timeout
    while time.monotonic() < end and len(found) < len(models):
        draws = client.query('model_draws')
        dead = {d['id'] for d in draws.get('despawn') or []}
        for entity in client.query('entities').get('entities', []):
            if entity.get('name') != 'Synmob' or entity.get('id') in dead or entity.get('id') in known \
                    or entity.get('status') == STATUS_DISAPPEAR:
                continue
            model = entity.get('model')
            if model in models and model not in found and entity['id'] not in found.values():
                found[model] = entity['id']
        time.sleep(0.5)
    return found


def pre_samples(client, ids):
    """Sample each mob before the kill. A plate the view-depth gate hides (a mob behind the camera, seen
    in Throne Room and Empyreal Paradox) gets the camera turned a quarter at a time, up to a full turn."""
    for turn in range(4):
        entities, draws = client.query('entities'), client.query('model_draws')
        pre = {mob: sample_of(mob, entities, draws) for mob in ids}
        if all(sample['plate'] for sample in pre.values() if sample['present']):
            break
        yaw = client.query('world_input').get('camera', {}).get('chase_yaw')
        if yaw is None:
            break
        client.camera_yaw(yaw + 1.5708)
        time.sleep(1.0)
    return pre


def kill_and_judge(client, ids, records, window, interval, gap, particles=False, expect=None):
    """Kill each {mob id: record key}, sample the traces and update `records`.

    `expect` maps a mob id to the model readback the entity must show; it defaults to the record key.
    """
    expect = expect or ids
    time.sleep(3.0)
    pre = pre_samples(client, ids)
    kills = {}
    baseline = particle_count(client.query('particle_census')) if particles else None
    for n, line in enumerate(kill_lines(list(ids))):
        if n:
            time.sleep(gap)
        stamp = time.monotonic()
        client.chat(line)
        for mob in ids:
            if str(mob) in line:
                kills[mob] = stamp
    start = min(kills.values())
    traces = {mob: [] for mob in ids}
    effects = []
    while time.monotonic() - max(kills.values()) < window:
        tick = time.monotonic()
        entities, draws = client.query('entities'), client.query('model_draws')
        if particles:
            effects.append({'t': round(tick - start, 2), **particle_count(client.query('particle_census'))})
        for mob in ids:
            sample = sample_of(mob, entities, draws)
            sample['t'] = round(tick - kills[mob], 2)
            traces[mob].append(sample)
        time.sleep(max(0.0, interval - (time.monotonic() - tick)))
    for mob, model in ids.items():
        result = judge(pre[mob], traces[mob])
        if pre[mob].get('model') != expect[mob]:
            result = {'verdict': 'void', 'why': f'model readback {pre[mob].get("model")!r}'}
        # The host clock of the kill, so a paired reference capture (capture_windows.py t_mono,
        # reference_packet_tap.py t) can be timed from the same setHP 0 line.
        records[model].update(id=mob, pre=pre[mob], **result, kill_mono=round(kills[mob], 3), trace=traces[mob])
        if particles:
            records[model]['effects'] = effects
            records[model]['effects_before_kill'] = baseline


def run_batch(client, zone, models, window, interval, gap, particles=False):
    """Spawn, kill and sample one batch; return one record per model."""
    client.chat('!synmob off')
    time.sleep(gap)
    for model in models:
        client.chat(f'!synmob {model}')
        time.sleep(gap)
    found = find_new_mobs(client, set(models), known=set())
    records = {m: {'model': m, 'zone': zone} for m in models}
    for model in models:
        if model not in found:
            records[model].update(verdict='void', why='no live Synmob entity with this model appeared')
    ids = {mob: model for model, mob in found.items()}
    if not ids:
        return list(records.values())
    kill_and_judge(client, ids, records, window, interval, gap, particles)
    client.chat('!synmob off')
    time.sleep(gap)
    return list(records.values())


def find_race_mob(client, race, known, timeout=15.0):
    """Wait for a live Synmob entity with a player-race look of `race`; return its id or None."""
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        dead = {d['id'] for d in client.query('model_draws').get('despawn') or []}
        for entity in client.query('entities').get('entities', []):
            model = entity.get('model')
            if entity.get('name') == 'Synmob' and isinstance(model, dict) and model.get('race') == race \
                    and entity['id'] not in dead | known and entity.get('status') != STATUS_DISAPPEAR:
                return entity['id']
        time.sleep(0.5)
    return None


def seed_race_command(slot, zone, race, gear=None):
    """Return the synthetic_provider argv that seeds the zone's Synmob group with a player-race look."""
    argv = [sys.executable, str(Path(__file__).with_name('synthetic_provider.py')), 'local', str(slot), 'synmob',
            '--zone', str(zone), '--race', str(race), '--no-restart']
    return argv + (['--gear', gear] if gear else [])


def run_race(client, zone, label, race, slot, gear, window, interval, gap):
    """Seed one race look, spawn it with a bare `!synmob`, kill and sample it; return one record."""
    import subprocess
    subprocess.run(seed_race_command(slot, zone, race, gear), check=True, capture_output=True)
    client.chat('!synmob off')
    time.sleep(gap)
    client.chat('!synmob')
    time.sleep(gap)
    record = {'model': label, 'zone': zone, 'race': race, 'gear': gear}
    mob = find_race_mob(client, race, known=set())
    if mob is None:
        record.update(verdict='void', why='no live Synmob entity with this race look appeared')
        return record
    kill_and_judge(client, {mob: label}, {label: record}, window, interval, gap, expect={mob: client_model(client, mob)})
    client.chat('!synmob off')
    time.sleep(gap)
    return record


def client_model(client, mob):
    """The `model` field of an entity as the client reports it now."""
    return next(e.get('model') for e in client.query('entities').get('entities', []) if e.get('id') == mob)


def load_out(path):
    if path.exists():
        return json.loads(path.read_text())
    return {'records': []}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--agent', default=os.environ.get('FFXI_AGENT_LISTEN'))
    parser.add_argument('--key-drive', default=os.environ.get('FFXI_KEY_DRIVE'))
    parser.add_argument('--zone', type=int, required=True, help='zone the Kuluu character stands in')
    parser.add_argument('--models', default='', help='comma separated model ids')
    parser.add_argument('--batch', type=int, default=BATCH_LIMIT)
    parser.add_argument('--window', type=float, default=24.0, help='seconds sampled after the kill')
    parser.add_argument('--interval', type=float, default=0.5)
    parser.add_argument('--gap', type=float, default=2.0, help='seconds between GM lines')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--identity', default='', help='executable and server identity for the record')
    parser.add_argument('--particles', action='store_true', help='also sample the live particle element count (use --batch 1)')
    parser.add_argument('--races', help='comma separated player races 1..8 to seed with --slot and spawn by a bare !synmob; each race is one record keyed race<N>[+gear]')
    parser.add_argument('--slot', type=int, help='local server slot, for --races')
    parser.add_argument('--gear', help='slot words head..ranged for every --races look')
    parser.add_argument('--redo', action='store_true', help='rerun models already recorded')
    args = parser.parse_args(argv)
    if not (args.agent and args.key_drive):
        parser.error('needs --agent and --key-drive (or FFXI_AGENT_LISTEN and FFXI_KEY_DRIVE)')
    client = Client(args.agent, args.key_drive)
    out = load_out(args.out)
    out.setdefault('identity', args.identity)
    out['rule'] = (f'pass: plate shown before the kill; body removed; plate gone within {PLATE_SERVER_LIMIT} s '
                   f'of the server end (status {STATUS_DISAPPEAR} or entity gone); body gone no later than the '
                   f'plate (+{BODY_AFTER_PLATE_SLACK} s); plate gone by {PLATE_DEADLINE} s after setHP 0')
    done = {(r['zone'], r['model']) for r in out['records'] if r.get('verdict') in ('pass', 'fail', 'body-only')}
    if args.races:
        if args.slot is None:
            parser.error('--races needs --slot')
        for race in (int(r) for r in args.races.split(',') if r):
            label = f'race{race}' + ('+gear' if args.gear else '')
            record = run_race(client, args.zone, label, race, args.slot, args.gear, args.window, args.interval, args.gap)
            out['records'] = [r for r in out['records'] if (r['zone'], r['model']) != (args.zone, label)] + [record]
            args.out.parent.mkdir(parents=True, exist_ok=True)
            args.out.write_text(json.dumps(out, indent=1) + '\n')
            print(f"{label}:{record.get('verdict')}" + (f"({record.get('plate_end_s')}s)" if record.get('plate_end_s')
                                                         else f"[{record.get('why')}]"), flush=True)
        return 0
    models = [int(m) for m in args.models.split(',') if m]
    todo = [m for m in dict.fromkeys(models) if args.redo or (args.zone, m) not in done]
    batch = max(1, min(args.batch, BATCH_LIMIT))
    for i in range(0, len(todo), batch):
        part = todo[i:i + batch]
        records = run_batch(client, args.zone, part, args.window, args.interval, args.gap, args.particles)
        keep = {(args.zone, m) for m in part}
        out['records'] = [r for r in out['records'] if (r['zone'], r['model']) not in keep] + records
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(out, indent=1) + '\n')
        print(' '.join(f"{r['model']}:{r.get('verdict')}" + (f"({r.get('plate_end_s')}s)" if r.get('plate_end_s')
                                                              else f"[{r.get('why')}]" if r.get('verdict') != 'pass'
                                                              else '') for r in records), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
