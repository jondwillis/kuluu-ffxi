#!/usr/bin/env python3
"""Vana'diel clock, JST reset, Jeuno airship and ferry planner for time-gated trials.

The module prints GM lines. It never connects to a server and never sends them.
Send `!addtime` only to a leased LOCAL server: it moves the clock of every client on that server.
Never send it to xi-trial. See .agents/skills/verify/references/time-gated.md.

Formulas follow LandSandBoat revision 73e01519 (build/lsb-server), the server the trials run on:
- src/common/earth_time.h: vanadiel_epoch 1009810800 (unix), `now()` adds the `!addtime` offset.
- src/common/vanadiel_clock.h: 1 Vana'diel minute is 2.4 earth seconds, so the clock runs 25 times faster.
- src/common/vana_time.h: calendar, weekday, time of day and moon phase.
- scripts/commands/addtime.lua: `SetTimeOffset(N)` resets the old offset, then adds N earth seconds.
- scripts/globals/transport.lua: ferry schedules and `onDockTimekeeperTrigger`.
- scripts/globals/hobbies/chocobo_racing/schedule.lua: race slots.
These are server rules used as trial input. They are not client authority.
"""
import argparse
import json
import sys
import time
from dataclasses import asdict, dataclass

VANADIEL_EPOCH = 1009810800  # unix seconds; Vana'diel 886-01-01 00:00, a Firesday
SPEED = 25  # Vana'diel seconds per earth second
DAY_VS = 86400  # Vana'diel seconds per Vana'diel day
MONTH_DAYS = 30
YEAR_DAYS = 360
WEEK_DAYS = 8
BASE_YEAR = 886
JST_OFFSET = 9 * 3600

WEEKDAYS = ['Firesday', 'Earthsday', 'Watersday', 'Windsday',
            'Iceday', 'Lightningday', 'Lightsday', 'Darksday']

# The server line limit: GM chat lines over 136 bytes are dropped (trial-server notes).
GM_LINE_LIMIT = 130

# Jeuno airship departure phases: unix seconds mod 864, observed on xi-trial 2026-11.
# Source: docs/trial-server-gm-notes.md, section Scenarios. Not read from the server source.
AIRSHIP_PERIOD = 864
AIRSHIP_DEPARTURE_PHASE = {'bastok': 182.5, 'kazham': 384.5, 'san_doria': 614.5, 'windurst': 830.5}

# Chocobo racing slots (schedule.lua): a race every 900 s, event times are seconds into the slot.
CHOCOBO_PERIOD = 900
CHOCOBO_SLOT = {'bets_close': 47, 'start': 359, 'end': 555}


def _minutes(text):
    hour, minute = text.split(':')
    return int(hour) * 60 + int(minute)


# Ferry legs from transport.lua scheduleTable: (end minute of day, action, 0 arrive or 1 depart).
FERRY_ROUTES = {
    'selbina_mhaura': [('06:40', 0), ('08:00', 1), ('14:40', 0), ('16:00', 1), ('22:40', 0), ('24:00', 1)],
    'open_sea': [('02:40', 0), ('04:00', 1), ('10:40', 0), ('12:00', 1), ('18:40', 0), ('20:00', 1), ('24:00', 0)],
    'silver_sea': [('05:00', 0), ('08:00', 1), ('13:00', 0), ('16:00', 1), ('21:00', 0), ('24:00', 1)],
}
FERRY_ROUTES = {name: [(_minutes(end), action) for end, action in legs] for name, legs in FERRY_ROUTES.items()}


@dataclass
class VanaTime:
    year: int
    month: int
    day: int
    hour: int
    minute: int
    second: int
    weekday: int
    weekday_name: str
    yearday: int
    totd: str
    moon_phase: int
    moon_direction: str
    unique_day: int


def vana_seconds(unix):
    """Vana'diel seconds since the epoch for an earth unix time (the offset clock the server reads)."""
    return round((unix - VANADIEL_EPOCH) * SPEED, 3)


def totd_name(hour):
    """Time-of-day band for a Vana'diel hour, as vana_time.h get_totd."""
    if hour < 4:
        return 'midnight'
    if hour < 6:
        return 'newday'
    if hour == 6:
        return 'dawn'
    if hour < 17:
        return 'day'
    if hour == 17:
        return 'dusk'
    if hour < 20:
        return 'evening'
    return 'night'


def moon_daysmod(days):
    """Position in the 84-day moon cycle, as vana_time.h moon::get_phase."""
    return (days + BASE_YEAR * YEAR_DAYS + 26) % (2 * 42)


def moon_phase(days):
    """Moon percentage 0 to 100. daysmod 0 and 84 are 100, 42 is 0."""
    mod = moon_daysmod(days)
    if mod >= 42:
        return int(100 * ((mod - 42) / 42) + 0.5)
    return int(100 * (1 - (mod / 42)) + 0.5)


def moon_direction(days):
    mod = moon_daysmod(days)
    if mod in (0, 42):
        return 'neither'
    return 'waning' if mod < 42 else 'waxing'


def vana_time(unix):
    """Calendar fields at an earth unix time. Month and day differ from the server only at an exact boundary."""
    total = int(vana_seconds(unix))
    days, rem = divmod(total, DAY_VS)
    hour, rem = divmod(rem, 3600)
    minute, second = divmod(rem, 60)
    weekday = days % WEEK_DAYS
    return VanaTime(
        year=BASE_YEAR + days // YEAR_DAYS, month=(days // MONTH_DAYS) % 12 + 1, day=days % MONTH_DAYS + 1,
        hour=hour, minute=minute, second=second, weekday=weekday, weekday_name=WEEKDAYS[weekday],
        yearday=days % YEAR_DAYS, totd=totd_name(hour), moon_phase=moon_phase(days),
        moon_direction=moon_direction(days), unique_day=days)


def offset_to_vana_minute(now_unix, minute_of_day, lead_vmin=0):
    """Earth seconds N for `!addtime N` so the clock reads minute_of_day minus lead_vmin, counted from now.

    `!addtime` is absolute from the real clock, so pass the real time and ignore any earlier offset.
    The Vana'diel clock keeps running 25 times faster while you type, so keep a lead.
    """
    target = (minute_of_day - lead_vmin) * 60
    delta = (target - vana_seconds(now_unix)) % DAY_VS
    return round(delta / SPEED)


def offset_to_next(now_unix, predicate, hour=12, minute=0, horizon_days=170):
    """Smallest `!addtime` seconds that lands on hour:minute of a Vana'diel day where predicate(VanaTime) holds.

    Returns None when no day inside the horizon matches. 168 days cover two moon cycles.
    """
    now_v = vana_seconds(now_unix)
    first_day = int(now_v // DAY_VS)
    for k in range(horizon_days + 1):
        target_v = (first_day + k) * DAY_VS + hour * 3600 + minute * 60
        if target_v < now_v:
            continue
        seconds = round((target_v - now_v) / SPEED)
        if predicate(vana_time(now_unix + seconds)):
            return seconds
    return None


def ferry_status(route, hour, minute):
    """Mirror of onDockTimekeeperTrigger: seconds left in the current leg and its action (0 arrive, 1 depart)."""
    current = hour * 60 + minute
    for end, action in FERRY_ROUTES[route]:
        if current < end:
            return {'time_left_s': (end - current) * 60 // SPEED, 'action': action, 'leg_end_minute': end}
    raise ValueError(f'no leg after {hour:02d}:{minute:02d} on {route}')


def airship_param0(hour, minute):
    """Attendant event param 0 (seconds into the 6-hour cycle) as the Bastok attendant script computes it."""
    return int(2.4 * ((hour % 6) * 60 + minute))


def offset_to_phase(now_unix, phase, period, lead=0):
    """Earth seconds N so that (unix + N) mod period lands `lead` seconds before phase. N is in [0, period)."""
    return int(((phase - lead) - now_unix) % period)


def jst_next_midnight(unix):
    return ((unix + JST_OFFSET) // 86400 + 1) * 86400 - JST_OFFSET


def jst_next_weekly_reset(unix):
    """Next Monday 00:00 JST, as earth_time::get_next_game_week."""
    weekday = ((unix + JST_OFFSET) // 86400 + 3) % 7  # 1970-01-01 was a Thursday; Monday is 0
    return jst_next_midnight(unix) + (6 - weekday) * 86400


def gm_lines(seconds):
    """GM lines that set the offset: `!addtime` and the equivalent `!exec`."""
    lines = [f'!addtime {int(seconds)}', f'!exec SetTimeOffset({int(seconds)})']
    for line in lines:
        if len(line.encode()) > GM_LINE_LIMIT:
            raise ValueError(f'GM line over {GM_LINE_LIMIT} bytes: {line}')
    return lines


def _emit(args, seconds, note):
    now = args.unix
    report = {
        'addtime_seconds': int(seconds), 'gm_lines': gm_lines(seconds), 'note': note,
        'after': asdict(vana_time(now + seconds)), 'rule': 'local leased server only; never xi-trial',
        'again': 'The clock keeps running; send within about 10 s, and again after each zone change.',
    }
    print(json.dumps(report, indent=2))


def _cmd_now(args):
    print(json.dumps(asdict(vana_time(args.unix)), indent=2))


def _cmd_to(args):
    try:
        hour, minute = (int(part) for part in args.at.split(':'))
    except ValueError:
        sys.exit('--at needs HH:MM')
    if not (0 <= hour < 24 and 0 <= minute < 60):
        sys.exit('--at needs HH:MM inside one day')
    preds = [lambda v: True]
    if args.weekday:
        wanted = [name.lower() for name in WEEKDAYS].index(args.weekday.lower())
        preds.append(lambda v: v.weekday == wanted)
    if args.moon:
        try:
            low, high = (int(part) for part in args.moon.split('-'))
        except ValueError:
            sys.exit('--moon needs LOW-HIGH percent, for example 0-5')
        preds.append(lambda v: low <= v.moon_phase <= high)
    if len(preds) == 1:
        seconds = offset_to_vana_minute(args.unix, hour * 60 + minute, args.lead_vmin)
    else:
        lead = args.lead_vmin * 60
        seconds = offset_to_next(args.unix, lambda v: all(p(v) for p in preds), hour, minute)
        if seconds is not None:
            seconds -= round(lead / SPEED)
    if seconds is None:
        sys.exit('no matching day inside 170 Vana\'diel days')
    if seconds < 0:
        sys.exit('--lead-vmin is longer than the time until the target; use a smaller lead')
    _emit(args, seconds, f'lands {args.lead_vmin} Vana\'diel minutes before {args.at}')


def _cmd_airship(args):
    phase = AIRSHIP_DEPARTURE_PHASE[args.city]
    seconds = offset_to_phase(args.unix, phase, AIRSHIP_PERIOD, args.lead)
    _emit(args, seconds, f'{args.city} departs from Port Jeuno {args.lead} s after the clock lands; phase from xi-trial')


def _cmd_chocobo(args):
    seconds = offset_to_phase(args.unix, CHOCOBO_SLOT[args.event], CHOCOBO_PERIOD, args.lead)
    _emit(args, seconds, f'race {args.event} in {args.lead} s; slots repeat every {CHOCOBO_PERIOD} s')


def _cmd_ferry(args):
    start = FERRY_ROUTES[args.route]
    if not 0 <= args.leg < len(start):
        sys.exit(f'leg must be 0 to {len(start) - 1} for {args.route}')
    end, action = start[args.leg]
    seconds = offset_to_vana_minute(args.unix, end, args.lead_vmin)
    _emit(args, seconds, f'leg {args.leg} ({"depart" if action else "arrive"}) ends {end // 60:02d}:{end % 60:02d}')


def _cmd_reset(args):
    reset = jst_next_midnight if args.kind == 'daily' else jst_next_weekly_reset
    seconds = reset(args.unix + args.lead) - args.lead - args.unix
    _emit(args, seconds, f'{args.kind} JST reset in {args.lead} s after the clock lands')


def build_parser():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('--unix', type=float, default=None, help='earth unix time; default is the real clock')
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('now', help='print Vana\'diel time, weekday and moon').set_defaults(run=_cmd_now)
    to = sub.add_parser('to', help='offset to a Vana\'diel time of day, weekday or moon range')
    to.add_argument('--at', required=True, help='HH:MM Vana\'diel time of day')
    to.add_argument('--weekday', choices=[n.lower() for n in WEEKDAYS] + WEEKDAYS)
    to.add_argument('--moon', help='phase range LOW-HIGH percent, for example 0-5 for a new moon')
    to.add_argument('--lead-vmin', type=int, default=5, help='Vana\'diel minutes before the target')
    to.set_defaults(run=_cmd_to)
    ship = sub.add_parser('airship', help='offset to a Jeuno airship departure')
    ship.add_argument('city', choices=sorted(AIRSHIP_DEPARTURE_PHASE))
    ship.add_argument('--lead', type=int, default=30, help='earth seconds before departure')
    ship.set_defaults(run=_cmd_airship)
    race = sub.add_parser('chocobo', help='offset into a chocobo race slot')
    race.add_argument('event', choices=sorted(CHOCOBO_SLOT))
    race.add_argument('--lead', type=int, default=20, help='earth seconds before the event')
    race.set_defaults(run=_cmd_chocobo)
    ferry = sub.add_parser('ferry', help='offset to the end of a ferry leg')
    ferry.add_argument('route', choices=sorted(FERRY_ROUTES))
    ferry.add_argument('leg', type=int, help='leg index in the route table, from 0')
    ferry.add_argument('--lead-vmin', type=int, default=5)
    ferry.set_defaults(run=_cmd_ferry)
    reset = sub.add_parser('reset', help='offset to a JST daily or weekly reset')
    reset.add_argument('kind', choices=['daily', 'weekly'])
    reset.add_argument('--lead', type=int, default=60, help='earth seconds before the reset')
    reset.set_defaults(run=_cmd_reset)
    for sub_parser in sub.choices.values():
        sub_parser.add_argument('--unix', type=float, default=argparse.SUPPRESS, help='same as the global --unix')
    return parser


def main(argv=None):
    args = build_parser().parse_args(argv)
    if args.unix is None:
        args.unix = time.time()
    args.run(args)


if __name__ == '__main__':
    main()
