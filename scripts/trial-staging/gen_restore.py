#!/usr/bin/env python3
"""gen_restore.py BEFORE.sql 'charids' 'accids' > restore.sql   (DELETE/INSERT for charid tables, UPDATE for chars)"""
import re, sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from fixture_restore_sql import character_update_from_dump
before, chars, accs = sys.argv[1], [int(x) for x in sys.argv[2].split(',')], [int(x) for x in sys.argv[3].split(',')]
ins = {}; chars_rows = {}; tables = set()
for line in open(before, 'rb'):
    t0 = re.match(rb'-- TABLE (\w+)', line)
    if t0: tables.add(t0[1].decode()); continue
    m = re.match(rb"INSERT INTO `(\w+)`", line)
    if not m: continue
    t = m[1].decode()
    if t == 'chars':
        chars_rows[int(re.match(rb"INSERT INTO `chars`.*? VALUES \((\d+),", line)[1])] = line.decode('utf-8')
    elif t != 'accounts_sessions':
        ins.setdefault(t, []).append(line.rstrip(b'\n'))
ids = ','.join(map(str, chars)); out = sys.stdout.buffer
def P(x): out.write((x if isinstance(x, bytes) else x.encode()) + b'\n')
P('SET autocommit=0; SET FOREIGN_KEY_CHECKS=0; START TRANSACTION;')
for t in sorted((tables | set(ins)) - {'chars', 'accounts_sessions'}):
    P(f"DELETE FROM `{t}` WHERE charid IN ({ids});")
    for l in ins.get(t, []): P(l)
for c, a in zip(chars, accs):
    P(character_update_from_dump(chars_rows[c], char_id=c, account_id=a))
P('COMMIT; SET FOREIGN_KEY_CHECKS=1;')
