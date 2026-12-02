#!/usr/bin/env python3
"""Check table and column names in recipe SQL against LSB sql/*.sql schema files.

usage: validate_recipes.py SCHEMA_DIR [RECIPES_JSON]
Interop check only: it does not run SQL.
"""
import glob, json, os, re, sys

def load_schema(d):
    s = {}
    for f in glob.glob(os.path.join(d, "*.sql")):
        txt = open(f, encoding="utf-8", errors="replace").read()
        for m in re.finditer(r"CREATE TABLE[^`]*`(\w+)`\s*\((.*?)\)\s*ENGINE", txt, re.S | re.I):
            cols = set(re.findall(r"^\s*`(\w+)`", m.group(2), re.M))
            s[m.group(1)] = cols
    return s

def check(sql, schema, label, errs):
    sql = re.sub(r"--[^\n]*", "", sql)
    for stmt in sql.split(";"):
        st = " ".join(stmt.split())
        m = re.match(r"(?:REPLACE|INSERT)(?: IGNORE)? INTO `?(\w+)`? \(([^)]*)\)", st, re.I)
        if m:
            t, cols = m.group(1), [c.strip(" `") for c in m.group(2).split(",")]
        else:
            m = re.match(r"UPDATE `?(\w+)`? SET (.*?)(?: WHERE |$)", st, re.I)
            if m:
                t = m.group(1)
                cols = re.findall(r"`?(\w+)`?\s*=", m.group(2))
            else:
                m = re.match(r"DELETE FROM `?(\w+)`?(?: WHERE (.*))?$", st, re.I)
                if not m:
                    continue
                t = m.group(1)
                cols = re.findall(r"\b([a-z_]+)\s*(?:=|IN\b|BETWEEN\b)", m.group(2) or "", re.I)
                cols = [c for c in cols if c.lower() not in ("and", "or")]
        if t not in schema:
            errs.append(f"{label}: unknown table {t}")
            continue
        for c in cols:
            if c not in schema[t]:
                errs.append(f"{label}: {t}.{c} not in schema")

def main():
    schema = load_schema(sys.argv[1])
    path = sys.argv[2] if len(sys.argv) > 2 else "docs/trial-staging-recipes-20261201.json"
    doc = json.load(open(path))
    errs, n = [], 0
    for slug, r in doc["recipes"].items():
        for key in ("sql", "stage_sql"):
            if r.get(key):
                check(r[key], schema, f"{slug}.{key}", errs)
                n += 1
    print(f"{len(schema)} tables, {n} sql blocks checked, {len(errs)} errors")
    for e in errs:
        print("ERROR", e)
    sys.exit(1 if errs else 0)

main()
