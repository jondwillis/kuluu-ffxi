#!/usr/bin/env python3
"""Compare values Kuluu computes with the reference translation, through recomp_oracle.py.

Kuluu's side is restated here from its Rust source; constants and tables are read from that
source, so a changed constant changes the comparison. A verdict covers the computation only.
It moves no scorecard row, which needs a paired observation.

    recomp_oracle_compare.py status-timer --out docs/table.json
    recomp_oracle_compare.py vana-clock --out docs/table.json
"""
import argparse
import ctypes
import json
import math
import pathlib
import re
import sys

import recomp_oracle

ROOT = recomp_oracle.ROOT
RIBBON = 'kuluu-render-windows/src/hud/status_ribbon.rs'
VANA_TIME = 'kuluu-render-core/src/vana_time.rs'
SNAPSHOT = 'kuluu-snapshot/src/lib.rs'
U32 = 1 << 32
SCRATCH = recomp_oracle.SCRATCH

# The status ribbon's per-icon draw callback and the callees that are not part of the label.
DRAW, TIMER_SHOWN, VANA_NOW, ICON_OBJECT, ICON_ID, SPRINTF, DRAW_TEXT = (
    '10229690', '10194e20', '10103b30', '10228f40', '10228710', '10313631', '101cad80')
# The calendar getters that the /clock lines read, each a pure function of the seconds since the epoch.
CALENDAR = {'hour': '10103c60', 'minute': '10103c80', 'weekday': '10103c30', 'day': '10103c00',
            'month': '10103be0', 'year': '10103bd0', 'moon_index': '10103cb0', 'moon_percent': '10103cf0'}
# The twelve phase indices in the order of the names the reference was observed to print
# (docs/moon-phase-names-reference-implement-3417-w20-20261223.json).
NAME_OF_INDEX = ['New Moon', 'Waxing Crescent', 'Waxing Crescent', 'First Quarter Moon', 'Waxing Gibbous',
                 'Waxing Gibbous', 'Full Moon', 'Waning Gibbous', 'Waning Gibbous', 'Last Quarter Moon',
                 'Waning Crescent', 'Waning Crescent']


def constant(path, name, root=ROOT):
    """Return an integer constant of a Rust file, written as a product of literals."""
    match = re.search(rf'\bconst {name}: \w+ = ([0-9_ *]+);', (root / path).read_text())
    if not match:
        raise SystemExit(f'{path} no longer declares the constant {name}; restate Kuluu again')
    return math.prod(int(part.replace('_', '')) for part in match[1].split('*'))


class KuluuTimer:
    """status_icon_expiry_unix, expiry_phase and timer_label."""

    def __init__(self, root=ROOT):
        self.hide_below = constant(RIBBON, 'LABEL_HIDE_REMAINING_SECS', root)
        self.slack = constant(RIBBON, 'HOUR_SLACK_SECS', root)
        self.most_hours = constant(RIBBON, 'MAX_HOURS_SHOWN', root)
        self.cap = constant(SNAPSHOT, 'MAX_STATUS_TIMER_SECS', root)

    def remaining(self, timestamp, vana_now):
        """Return the seconds left that the session stores, or None for no countdown."""
        if timestamp in (0, 0x7FFFFFFF):
            return None
        left = (timestamp - vana_now * 60) % U32 // 60
        return min(left, self.cap) or None

    def label(self, timestamp, vana_now):
        left = self.remaining(timestamp, vana_now)
        if left is None or left < self.hide_below:
            return ''
        if left < 60:
            return str(left)
        if left < 3600:
            return f'{left // 60}m'
        return f'{min((left + self.slack) // 3600, self.most_hours)}h'


def timer_cases():
    """Yield (input class, seconds left, part of a second in 1/60 units)."""
    hours = [h * 3600 for h in (2, 3, 6, 12, 24, 72, 98, 99)]
    for name, values in (
            ('last seconds', range(0, 21)),
            ('seconds to minutes', range(55, 66)),
            ('minute steps', [m * 60 + d for m in (2, 5, 29, 30, 44, 45, 59) for d in (-1, 0, 1)]),
            ('minutes to hours', range(3595, 3606)),
            ('middle of an hour', [h * 3600 + 1800 for h in range(1, 13)]),
            ('just under a whole hour', [h - d for h in hours for d in (1, 2, 3)]),
            ('just over a whole hour', [h + d for h in hours for d in (0, 1, 2)]),
            ('further under a whole hour', [h - d for h in hours for d in (4, 5, 10)]),
            ('99 hour clamp', [356399, 356400, 356401, 359999, 360000, 360001, 1_000_000, 30_000_000]),
            ('expired', [-1, -2, -59, -60, -61, -3600])):
        for value in values:
            yield name, value, 0
    for value in (5, 6, 59, 60, 3599, 3600, 7199):
        for part in (1, 30, 59):
            yield 'part of a second (LSB sends whole seconds)', value, part


def timer_oracle():
    # The draw callback reads its expiry from this object; the stubs stand for the icon lookup
    # that precedes the computation and the print and draw calls that follow it.
    stubs = [recomp_oracle.Stub(TIMER_SHOWN, 1), recomp_oracle.Stub(VANA_NOW),
             recomp_oracle.Stub(ICON_OBJECT, SCRATCH, pop=4), recomp_oracle.Stub(ICON_ID, 1),
             recomp_oracle.Stub(SPRINTF, record=3), recomp_oracle.Stub(DRAW_TEXT)]
    return recomp_oracle.Oracle([DRAW], stubs)


def reference_label(oracle, timestamp, vana_now):
    result = oracle.call(args=[SCRATCH, 0, 0, 0, 0], returns={VANA_NOW: vana_now},
                         memory={SCRATCH + 0x2F0: timestamp.to_bytes(4, 'little')})
    for call in result.calls:
        if call['stub'] == SPRINTF:
            _, form, value = call['args']
            return oracle.text(form) % value
    return ''


def status_timer():
    oracle, kuluu = timer_oracle(), KuluuTimer()
    # Seconds since the epoch: a 2026 value, whose product with 60 wraps u32, and one near zero.
    clocks = {'2026-12-29': 788_000_000, 'early epoch': 100_000}
    rows = []
    for clock, vana_now in clocks.items():
        for name, left, part in timer_cases():
            timestamp = ((vana_now + left) * 60 + part) % U32
            rows.append([name, vana_now, left, part, reference_label(oracle, timestamp, vana_now),
                         kuluu.label(timestamp, vana_now)])
    for vana_now in clocks.values():
        rows.append(['no timer', vana_now, None, 0, reference_label(oracle, 0x7FFFFFFF, vana_now),
                     kuluu.label(0x7FFFFFFF, vana_now)])
    verdicts = {}
    for row in rows:
        entry = verdicts.setdefault(row[0], {'inputs': 0, 'differing': 0})
        entry['inputs'] += 1
        entry['differing'] += row[4] != row[5]
    return oracle, {
        'question': 'Which label does a status icon show for the seconds it has left?',
        'kuluu': [f'{RIBBON} timer_label, expiry_phase', 'kuluu-session/src/session/mod.rs status_icon_expiry_unix'],
        'input_meaning': 'vana_now is the client clock in seconds since the Vana\'diel epoch; the wire timestamp is'
                         ' ((vana_now + seconds_left) * 60 + part) mod 2^32. Both sides get the same clock.',
        'not_covered': 'where the two clients take vana_now from, the icon lookup, the setting that hides the'
                       ' timer, the flashing of the icon and the drawn glyphs',
        'reading': 'The reference floors the hour of the seconds it computes, with no slack; Kuluu adds a slack that'
                   ' was fitted to a screen observation. A timestamp below the client clock draws no label in the'
                   ' reference; Kuluu reads it as a wrapped value and clamps it to the longest timer. The reference'
                   ' also rounds a part of a second up, which the server does not send.',
        'columns': ['class', 'vana_now', 'seconds_left', 'part_60ths', 'reference_label', 'kuluu_label'],
        'rows': rows,
        'verdicts': {k: v | {'verdict': 'differing' if v['differing'] else 'matched'} for k, v in verdicts.items()},
    }


class KuluuClock:
    """VanaDate::from_earth_unix, format_vana_time and moon_phase_label, from the epoch."""

    def __init__(self, root=ROOT):
        source = (root / VANA_TIME).read_text()
        self.per_day = constant(VANA_TIME, 'EARTH_SECS_PER_VANA_HOUR', root) * 24
        self.base_year = constant(VANA_TIME, 'VANA_BASE_YEAR', root)
        self.cycle = constant(VANA_TIME, 'MOON_CYCLE_VANA_DAYS', root)
        self.offset = (self.base_year * 360 + 26) % self.cycle
        table = re.search(r'const MOON_PHASES: [^=]+= \[(.*?)\];', source, re.S)
        full = re.search(r'const FULL_MOON: &str = "([^"]+)"', source)
        if not table or not full or '+ 26) % MOON_CYCLE_VANA_DAYS' not in source:
            raise SystemExit(f'{VANA_TIME} changed its moon computation; restate Kuluu again')
        self.full = full[1]
        self.phases = [(int(day), name.strip('"') if name.startswith('"') else self.full)
                       for day, name in re.findall(r'\((\d+), ("[^"]+"|FULL_MOON)\)', table[1])]

    def fields(self, since):
        days = since // self.per_day
        minutes = since * 25 // 60
        cycle_day = (days + self.offset) % self.cycle
        f32 = lambda x: ctypes.c_float(x).value
        ratio = f32(cycle_day / 42) if cycle_day < 42 else f32(f32(cycle_day - 42) / 42)
        light = f32(1 - ratio) if cycle_day < 42 else ratio
        return {'hour': minutes // 60 % 24, 'minute': minutes % 60, 'weekday': days % 8, 'day': days % 30 + 1,
                'month': days % 360 // 30 + 1, 'year': self.base_year + days // 360,
                'moon_name': next((n for first, n in reversed(self.phases) if cycle_day >= first), self.full),
                'moon_percent': math.floor(f32(light * 100) + 0.5)}


def calendar_cases():
    """Yield (input class, seconds since the epoch)."""
    for t in (0, 1, 2, 3, 143, 144, 145, 3455, 3456, 3457):
        yield 'first day', t
    for day in range(84):
        for edge in (-1, 0, 1):
            yield 'moon cycle day boundaries', (1000 * 84 + day) * 3456 + edge
    for minute in range(0, 1440, 97):
        for edge in (-1, 0, 1):
            yield 'minute boundaries', max(0, 5 * 3456 + (minute * 12 + 4) // 5 + edge)
    for days in (8, 30, 360, 720, 360 * 100):
        for edge in (-1, 0, 1):
            yield 'week, month and year boundaries', days * 3456 + edge
    for t in (788_000_000, 2**31 - 1, 2**31, 2**32 - 1):
        yield 'present and far future', t


def vana_clock():
    oracle = recomp_oracle.Oracle(list(CALENDAR.values()))
    kuluu = KuluuClock()
    names = list(CALENDAR)
    rows, verdicts = [], {}
    for case, since in calendar_cases():
        got = {name: oracle.call(address, [since]).eax for name, address in CALENDAR.items()}
        ours = kuluu.fields(since)
        theirs = got | {'weekday': got['weekday'] % 8, 'day': got['day'] + 1, 'month': got['month'] + 1,
                        'year': got['year'] + kuluu.base_year, 'moon_name': NAME_OF_INDEX[got['moon_index']]}
        differing = [name for name in ours if ours[name] != theirs[name]]
        rows.append([case, since, *(got[n] for n in names), differing])
        entry = verdicts.setdefault(case, {'inputs': 0, 'differing': 0})
        entry['inputs'] += 1
        entry['differing'] += bool(differing)
    return oracle, {
        'question': 'Do the date, time and moon values of the /clock lines agree for the same clock?',
        'kuluu': [f'{VANA_TIME} VanaDate::from_earth_unix, format_vana_time, moon_phase_label'],
        'input_meaning': 'seconds since the Vana\'diel epoch (Earth Unix 1009810800)',
        'not_covered': 'where the clients take the clock from; the phase names come from a game string table, so'
                       ' the check holds the observed order of names against the boundaries of the index;'
                       ' Kuluu adds 1 to day and month, and 886 to the year, as the reference printer does',
        'columns': ['class', 'seconds', *names, 'differing_fields'],
        'rows': rows,
        'verdicts': {k: v | {'verdict': 'differing' if v['differing'] else 'matched'} for k, v in verdicts.items()},
    }


def write(oracle, table, out):
    head = oracle.record() | {k: v for k, v in table.items() if k != 'rows'}
    text = json.dumps(head, indent=1)[:-2]
    rows = ',\n  '.join(json.dumps(row) for row in table['rows'])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(f'{text},\n "rows": [\n  {rows}\n ]\n}}\n')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('comparison', choices=['status-timer', 'vana-clock'])
    parser.add_argument('--out', type=pathlib.Path, required=True)
    args = parser.parse_args(argv)
    try:
        oracle, table = status_timer() if args.comparison == 'status-timer' else vana_clock()
    except recomp_oracle.OracleError as error:
        print(f'recomp_oracle: {error}', file=sys.stderr)
        return 1
    write(oracle, table, args.out)
    print(f'{len(table["rows"])} inputs')
    for name, verdict in table['verdicts'].items():
        print(f'  {name}: {verdict["verdict"]} ({verdict["differing"]}/{verdict["inputs"]})')
    return 0


if __name__ == '__main__':
    sys.exit(main())
