#!/usr/bin/env python3
"""Provision new trial account pairs on the shared xi-trial server.

Each pair is one reference account and one Kuluu account. Each account gets one character
cloned from a template character. The script writes private credential files, adds the
accounts to docs/trial-characters.json, and prints the new names. Passwords are never printed.

Run it when `lease.py acquire --pool pair` exits 3. Agents may run it without asking.
Use only new names. It never changes or deletes an existing account or character.

  python3 scripts/provision_trial_pair.py --dry-run
  python3 scripts/provision_trial_pair.py --pairs 3
  python3 scripts/provision_trial_pair.py --race 7 --place 234:75,-16,-137.1,0 --note "Mithra in Bastok Mines"

Races: 1 Hume M, 2 Hume F, 3 Elvaan M, 4 Elvaan F, 5 Tarutaru M, 6 Tarutaru F, 7 Mithra, 8 Galka.
"""

import argparse
import datetime
import json
import os
import re
import secrets
import string
import subprocess
import sys
from pathlib import Path

from checkout_root import resolve  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "docs/trial-characters.json"
DATABASE_CONTAINER = "xi-trial-database-1"
# Template: Hume NIN/THF 99 outside a Mog House in Bastok Mines (zone 234).
DEFAULT_TEMPLATE = 10
TOWN_ZONES = {230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249}
RACES = {1: "Hume M", 2: "Hume F", 3: "Elvaan M", 4: "Elvaan F", 5: "Tarutaru M", 6: "Tarutaru F",
         7: "Mithra", 8: "Galka"}
# Tables whose rows the trigger on `chars` creates. The clone replaces those default rows.
TRIGGER_TABLES = ("char_equip", "char_exp", "char_history", "char_inventory", "char_jobs", "char_pet",
                  "char_points", "char_profile", "char_storage", "char_unlocks")
# Further per-character tables to copy. Vars, effects, recasts and mail stay empty on purpose.
CLONE_TABLES = TRIGGER_TABLES + ("char_look", "char_stats", "char_skills", "char_spells", "char_style",
                                 "char_flags", "char_merit", "char_job_points", "char_chocobos")
PLACE = re.compile(r"(\d+):(-?[\d.]+),(-?[\d.]+),(-?[\d.]+),(\d+)\Z")


def letters(number):
    """Return a lowercase letter string for a positive number: 1 is a, 27 is aa."""
    text = ""
    while number > 0:
        number, rest = divmod(number - 1, 26)
        text = chr(97 + rest) + text
    return text


def next_tag(used_accounts):
    """Return the first `tp<N>` tag with no account that starts with it."""
    number = 1
    while any(name.startswith(f"tp{number}ref") or name.startswith(f"tp{number}nat") for name in used_accounts):
        number += 1
    return f"tp{number}", number


def plan_names(tag, number, stamp, name_base=None):
    """Return the account and character names for one pair."""
    base = (name_base or f"Trial{letters(number)}").capitalize()
    plan = {
        "reference": {"account": f"{tag}ref{stamp}", "character": f"{base}r", "credentials": f"{tag}-ref-login.json"},
        "kuluu": {"account": f"{tag}nat{stamp}", "character": f"{base}k", "credentials": f"{tag}-nat-login.json"},
    }
    for side in plan.values():
        if not re.fullmatch(r"[a-z0-9]{3,16}", side["account"]):
            raise ValueError(f"Bad account name {side['account']}")
        if not re.fullmatch(r"[A-Z][a-z]{2,14}", side["character"]):
            raise ValueError(f"Bad character name {side['character']}; use letters only, 3 to 15 long")
    return plan


def make_password():
    alphabet = string.ascii_letters + string.digits
    return "".join(secrets.choice(alphabet) for _ in range(14))


def sql_text(value):
    """Quote a plain ASCII value for SQL."""
    if not re.fullmatch(r"[A-Za-z0-9$./_-]*", value):
        raise ValueError("Unexpected character in SQL value")
    return f"'{value}'"


def clone_sql(*, template, charid, accid, name, password_hash, login, columns, race=None, place=None, stamp_now=True):
    """Build the transaction that adds one account and one cloned character.

    columns maps each table to its column names. `chars` and the clone tables must be present.
    """
    for number in (template, charid, accid):
        if type(number) is not int or number <= 0:
            raise ValueError("Identifiers must be positive integers")
    out = ["START TRANSACTION;"]
    out.append(
        "INSERT INTO `accounts` (`id`,`login`,`password`,`current_email`,`registration_email`,`timecreate`,"
        f"`timelastmodify`,`status`,`priv`) VALUES ({accid},{sql_text(login)},{sql_text(password_hash)},"
        "'','',NOW(),NOW(),1,1);")
    chars = columns["chars"]
    overrides = {"charid": str(charid), "accid": str(accid), "original_accid": str(accid),
                 "charname": sql_text(name), "moghouse": "0", "boundary": "0", "playtime": "0",
                 "timecreated": "NOW()", "last_logout": "NOW()"}
    if place:
        zone, x, y, z, rot = place
        overrides.update({"pos_zone": str(int(zone)), "pos_prevzone": str(int(zone)), "pos_x": repr(float(x)),
                          "pos_y": repr(float(y)), "pos_z": repr(float(z)), "pos_rot": str(int(rot))})
    select = [overrides.get(c, f"`{c}`") for c in chars if c != "lastupdate"]
    names = ", ".join(f"`{c}`" for c in chars if c != "lastupdate")
    out.append(f"INSERT INTO `chars` ({names}) SELECT {', '.join(select)} FROM `chars` WHERE `charid`={template};")
    for table in CLONE_TABLES:
        if table not in columns:
            continue
        if table in TRIGGER_TABLES:
            out.append(f"DELETE FROM `{table}` WHERE `charid`={charid};")
        cols = columns[table]
        names = ", ".join(f"`{c}`" for c in cols)
        select = ", ".join(str(charid) if c == "charid" else f"`{c}`" for c in cols)
        out.append(f"INSERT INTO `{table}` ({names}) SELECT {select} FROM `{table}` WHERE `charid`={template};")
    if race is not None:
        out.append(f"UPDATE `char_look` SET `race`={int(race)} WHERE `charid`={charid};")
    out.append("COMMIT;")
    return "\n".join(out)


def registry_entries(plan, accids, charids, note):
    """Return the two registry entries for one pair."""
    entries = []
    for side, account_side in (("reference", "reference"), ("kuluu", "kuluu")):
        other = plan["kuluu" if side == "reference" else "reference"]["account"]
        entry = {"account": plan[side]["account"], "accid": accids[side],
                 "characters": [{"name": plan[side]["character"], "charid": charids[side]}],
                 "credentials": plan[side]["credentials"], "side": account_side, "pair": other}
        if note:
            entry["fixture"] = note
        entries.append(entry)
    return entries


def entry_line(entry):
    return "    " + json.dumps(entry)


def append_entries(text, entries):
    """Append registry lines to the end of the `accounts` array, keeping the one-line-per-account layout."""
    marker = "\n  ],\n  \"excluded\""
    if text.count(marker) != 1:
        raise ValueError("Registry layout changed; add the accounts by hand")
    head, tail = text.split(marker)
    lines = ",\n".join(entry_line(e) for e in entries)
    return head + ",\n" + lines + marker + tail


def parse_place(text):
    match = PLACE.fullmatch(text)
    if not match:
        raise ValueError("--place expects zone:x,y,z,rot")
    zone, x, y, z, rot = match.groups()
    return int(zone), float(x), float(y), float(z), int(rot)


class Database:
    def __init__(self, context):
        known = subprocess.run(["docker", "context", "ls", "--format", "{{.Name}}"], capture_output=True,
                               text=True).stdout.split()
        prefix = ["docker", "--context", context] if context in known else ["docker"]
        self.command = prefix + ["exec", "-i", DATABASE_CONTAINER, "sh", "-c",
                                 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" xidb --batch --raw']

    def run(self, sql):
        result = subprocess.run(self.command, input=sql, text=True, capture_output=True)
        if result.returncode:
            detail = result.stderr.strip().splitlines()[-1:] or ["no message"]
            raise RuntimeError(f"database error: {detail[0]}")
        return result.stdout

    def rows(self, sql):
        lines = self.run(sql).splitlines()
        return [line.split("\t") for line in lines[1:]]

    def scalar(self, sql):
        rows = self.rows(sql)
        return rows[0][0] if rows else None


def bcrypt_hash(user, password):
    """Hash with htpasswd. Password goes by stdin, so it is not in the process list."""
    result = subprocess.run(["htpasswd", "-niBC", "10", user], input=password, text=True, capture_output=True,
                            check=True)
    digest = result.stdout.strip().split(":", 1)[1]
    return digest.replace("$2y$", "$2a$", 1)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--pairs", type=int, default=1, help="number of pairs to create")
    parser.add_argument("--template", type=int, default=DEFAULT_TEMPLATE, help="charid to clone")
    parser.add_argument("--race", type=int, choices=sorted(RACES), help="change the clone's race (appearance)")
    parser.add_argument("--place", help="zone:x,y,z,rot to stand at; default is the template position")
    parser.add_argument("--name-base", help="letters only; characters get r and k suffixes")
    parser.add_argument("--note", help="fixture note stored in the registry")
    parser.add_argument("--dry-run", action="store_true", help="print the plan and SQL; write nothing")
    args = parser.parse_args(argv)
    if not 1 <= args.pairs <= 12:
        parser.error("--pairs must be 1 to 12")
    if args.name_base and (args.pairs > 1 or not re.fullmatch(r"[A-Za-z]{2,13}", args.name_base)):
        parser.error("--name-base needs letters only, 2 to 13 long, and one pair")
    place = parse_place(args.place) if args.place else None
    if place and place[0] not in TOWN_ZONES:
        parser.error("--place must be a town zone")

    data = json.loads(REGISTRY.read_text())
    root = resolve(data["credentials_root"], ROOT)
    db = Database(data["docker_context"])
    template = db.rows(f"SELECT `charid`,`moghouse`,`pos_zone` FROM `chars` WHERE `charid`={args.template}")
    if not template:
        sys.exit(f"template character {args.template} not found")
    if not place and (int(template[0][1]) or int(template[0][2]) not in TOWN_ZONES):
        sys.exit("template stands in a Mog House or outside a town; pass --place")
    tables = {t for (t,) in db.rows("SELECT DISTINCT `table_name` FROM information_schema.columns WHERE "
                                     "table_schema='xidb' AND `column_name`='charid'")}
    needed = {"chars", "char_look", "char_stats"} | set(TRIGGER_TABLES)
    if needed - tables:
        sys.exit(f"database lacks tables: {sorted(needed - tables)}")
    columns = {}
    for table in sorted(tables & set(CLONE_TABLES) | {"chars"}):
        columns[table] = [c for (c,) in db.rows(
            "SELECT `column_name` FROM information_schema.columns WHERE table_schema='xidb' "
            f"AND `table_name`='{table}' AND `extra` NOT LIKE '%GENERATED%' ORDER BY `ordinal_position`")]
    used_accounts = {a["account"] for a in data["accounts"]} | {a["account"] for a in data.get("excluded", [])}
    used_accounts |= {l for (l,) in db.rows("SELECT `login` FROM `accounts`")}
    next_account = int(db.scalar("SELECT MAX(`id`) FROM `accounts`")) + 1
    next_char = int(db.scalar("SELECT MAX(`charid`) FROM `chars`")) + 1
    stamp = datetime.date.today().strftime("%m%d")
    note = args.note or ("template char %d%s%s" % (args.template, f", {RACES[args.race]}" if args.race else "",
                                                    f", placed {args.place}" if args.place else ""))
    created, entries, files = [], [], []
    try:
        for _ in range(args.pairs):
            tag, number = next_tag(used_accounts)
            plan = plan_names(tag, number, stamp, args.name_base)
            taken = {n for (n,) in db.rows("SELECT `charname` FROM `chars`")}
            clash = [s["character"] for s in plan.values() if s["character"] in taken] + \
                    [s["account"] for s in plan.values() if s["account"] in used_accounts]
            if clash:
                sys.exit(f"name collision: {clash}")
            accids, charids, sql = {}, {}, []
            passwords = {}
            for side in ("reference", "kuluu"):
                accids[side], charids[side] = next_account, next_char
                next_account, next_char = next_account + 1, next_char + 1
                passwords[side] = make_password()
                digest = "$2a$10$" + "x" * 53 if args.dry_run else bcrypt_hash(plan[side]["account"], passwords[side])
                sql.append(clone_sql(template=args.template, charid=charids[side], accid=accids[side],
                                     name=plan[side]["character"], password_hash=digest,
                                     login=plan[side]["account"], columns=columns, race=args.race, place=place))
            used_accounts |= {s["account"] for s in plan.values()}
            if args.dry_run:
                print(f"# {tag}: {plan['reference']['account']} / {plan['kuluu']['account']}")
                print(sql[0].replace("\n", "\n  "))
                created.append(plan)
                continue
            for side in ("reference", "kuluu"):
                path = root / plan[side]["credentials"]
                if path.exists():
                    sys.exit(f"credential file exists: {path}")
                fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "w") as handle:
                    json.dump({"user": plan[side]["account"], "password": passwords[side]}, handle)
                files.append(path)
            db.run("\n".join(sql))
            entries += registry_entries(plan, accids, charids, note)
            created.append(plan)
            files = []
    except BaseException:
        for path in files:
            path.unlink(missing_ok=True)
        if entries:
            REGISTRY.write_text(append_entries(REGISTRY.read_text(), entries))
        raise
    if entries:
        REGISTRY.write_text(append_entries(REGISTRY.read_text(), entries))
    for plan in created:
        print("%s %s: %s / %s" % ("would create" if args.dry_run else "created", plan["reference"]["account"],
                                   plan["reference"]["character"], plan["kuluu"]["character"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
