#!/usr/bin/env python3
"""Log workflow decisions and open questions beside the trial, so the dashboard can show why things changed.

usage: decisions.py decide TEXT [--why WHY] [--bead ID] [--by WHO]
       decisions.py ask TEXT [--bead ID] [--by WHO]
       decisions.py answer N TEXT [--by WHO]
       decisions.py list [--open]

The log is .agents/goals/decisions.jsonl, one JSON object per line. Commit it like trial.json.
A decision records a choice and its reason. A question records something that needs a human ruling.
`answer` closes question N (its line number in `list`) and records the answer as a decision.
Workflow changes under test stay in trial.json `changes`; flow_report.py shows both lists together.
"""
import argparse
import datetime
import json
import os
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOG = ROOT / '.agents' / 'goals' / 'decisions.jsonl'


def log_path():
    return pathlib.Path(os.environ.get('KULUU_DECISIONS_FILE') or LOG)


def load():
    """Return the entries oldest first, each with its 1-based `n`. Unreadable lines are skipped."""
    path = log_path()
    if not path.exists():
        return []
    entries = []
    for line in path.read_text(encoding='utf-8').splitlines():
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        if isinstance(entry, dict):
            entries.append({**entry, 'n': len(entries) + 1})
    return entries


def append(entry):
    path = log_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('a', encoding='utf-8') as handle:
        handle.write(json.dumps(entry, ensure_ascii=False) + '\n')


def rewrite(entries):
    log_path().write_text(''.join(json.dumps({k: v for k, v in e.items() if k != 'n'}, ensure_ascii=False) + '\n'
                                  for e in entries), encoding='utf-8')


def actor(given):
    return given or os.environ.get('BEADS_ACTOR') or os.environ.get('USER') or ''


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='command', required=True)
    decide = sub.add_parser('decide')
    decide.add_argument('text')
    decide.add_argument('--why', default='')
    ask = sub.add_parser('ask')
    ask.add_argument('text')
    for command in (decide, ask):
        command.add_argument('--bead', default='')
        command.add_argument('--by', default='')
    answer = sub.add_parser('answer')
    answer.add_argument('n', type=int)
    answer.add_argument('text')
    answer.add_argument('--by', default='')
    listing = sub.add_parser('list')
    listing.add_argument('--open', action='store_true', help='only unanswered questions')
    args = parser.parse_args(argv)
    today = datetime.date.today().isoformat()

    if args.command in ('decide', 'ask'):
        entry = {'date': today, 'kind': 'decision' if args.command == 'decide' else 'question', 'text': args.text,
                 'by': actor(args.by)}
        if args.command == 'decide' and args.why:
            entry['why'] = args.why
        if args.bead:
            entry['bead'] = args.bead
        append(entry)
        print(f"{log_path()}: {entry['kind']} {len(load())} recorded")
    elif args.command == 'answer':
        entries = load()
        target = next((e for e in entries if e['n'] == args.n), None)
        if not target or target.get('kind') != 'question':
            sys.exit(f'entry {args.n} is not a question')
        if target.get('answer'):
            sys.exit(f"question {args.n} was answered on {target.get('answered')}")
        target.update(answer=args.text, answered=today, answered_by=actor(args.by))
        rewrite(entries)
        print(f'question {args.n} answered')
    else:
        for e in load():
            if args.open and (e.get('kind') != 'question' or e.get('answer')):
                continue
            state = '' if e.get('kind') != 'question' else (' [answered]' if e.get('answer') else ' [open]')
            print(f"{e['n']:3} {e.get('date', '?')} {e.get('kind', '?')}{state}: {e.get('text', '')}")
            for key in ('why', 'answer'):
                if e.get(key):
                    print(f'      {key}: {e[key]}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
