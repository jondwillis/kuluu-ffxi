#!/usr/bin/env python3
"""Load and save the parity scorecard, which is sharded by family under docs/parity-scorecard/.

Every reader and writer of the scorecard goes through this module.
Layout:
  docs/parity-scorecard/_meta.json         every top-level key except `rows`
  docs/parity-scorecard/<family>.json      {"rows": [...]} for one family
  docs/parity-scorecard/<family>.<n>.json  overflow part n >= 2, used when a family passes SPLIT_BYTES
The row schema is unchanged. `load()` returns the old document shape: meta keys plus `rows`.
Rows keep their order inside a family. Families load in file name order.
`save()` writes `json.dumps(obj, indent=1, ensure_ascii=False) + "\\n"`, drops shards of vanished families,
and leaves unchanged files untouched.
"""
import json
from pathlib import Path
import re
import subprocess
from urllib.parse import quote, unquote

ROOT = Path(__file__).resolve().parent.parent
SHARD_DIR = 'docs/parity-scorecard'
LEGACY_FILE = 'docs/parity-scorecard.json'
META_NAME = '_meta.json'
# A family shard that would pass this size starts the next part. hub_push.py limits files to 2 MB.
SPLIT_BYTES = 1_500_000
_PART = re.compile(r'^(?P<family>.+?)(?:\.(?P<part>[0-9]+))?\.json$')


def dumps(value):
    return json.dumps(value, indent=1, ensure_ascii=False) + '\n'


def is_scorecard_path(name):
    """Report whether a repository path belongs to the scorecard (sharded or legacy)."""
    return name == LEGACY_FILE or name.startswith(SHARD_DIR + '/')


def shard_file(family, part=1):
    """Return the shard file name for a family and part number."""
    base = quote(family, safe='-_').replace('.', '%2E')
    return f'{base}.json' if part == 1 else f'{base}.{part}.json'


def family_of(file_name):
    """Return (family, part) for a shard file name, or None for the meta file and other names."""
    if file_name == META_NAME:
        return None
    found = _PART.match(file_name)
    if not found:
        return None
    return unquote(found['family']), int(found['part'] or 1)


def _resolve(path, root):
    root = Path(root) if root else ROOT
    return root, (Path(path) if path else root / SHARD_DIR)


def load(path=None, root=None):
    """Return the scorecard document. `path` may be the shard directory or a monolithic JSON file."""
    root, path = _resolve(path, root)
    if path.is_file():
        return json.loads(path.read_text(encoding='utf-8'))
    doc = json.loads((path / META_NAME).read_text(encoding='utf-8'))
    shards = sorted((family_of(p.name), p) for p in path.glob('*.json') if family_of(p.name))
    doc['rows'] = [row for _, shard in shards
                   for row in json.loads(shard.read_text(encoding='utf-8'))['rows']]
    return doc


def load_rows(path=None, root=None):
    return load(path, root)['rows']


def _git(args, root):
    return subprocess.check_output(['git', *args], cwd=root or ROOT)


def load_at(revision, root=None):
    """Return the scorecard document at a Git revision, whether it was sharded then or not."""
    listing = _git(['ls-tree', '--name-only', revision, LEGACY_FILE, SHARD_DIR + '/'], root).decode().split()
    if LEGACY_FILE in listing:
        return json.loads(_git(['show', f'{revision}:{LEGACY_FILE}'], root))
    doc = json.loads(_git(['show', f'{revision}:{SHARD_DIR}/{META_NAME}'], root))
    shards = sorted((family_of(name.rsplit('/', 1)[-1]), name) for name in listing
                    if family_of(name.rsplit('/', 1)[-1]))
    doc['rows'] = [row for _, name in shards
                   for row in json.loads(_git(['show', f'{revision}:{name}'], root))['rows']]
    return doc


def split_parts(rows, split_bytes):
    """Split one family's rows into parts that each stay under split_bytes."""
    parts, current, size = [], [], 0
    for row in rows:
        cost = len(dumps(row).encode('utf-8'))
        if current and size + cost > split_bytes:
            parts.append(current)
            current, size = [], 0
        current.append(row)
        size += cost
    return parts + [current]


def save(doc, path=None, root=None, split_bytes=SPLIT_BYTES):
    """Write the document as shards. Return the names of files written or removed."""
    root, path = _resolve(path, root)
    path.mkdir(parents=True, exist_ok=True)
    families = {}
    for row in doc['rows']:
        families.setdefault(row['family'], []).append(row)
    wanted = {META_NAME: dumps({key: value for key, value in doc.items() if key != 'rows'})}
    for family, rows in families.items():
        for number, part in enumerate(split_parts(rows, split_bytes), 1):
            wanted[shard_file(family, number)] = dumps({'rows': part})
    changed = []
    for name, text in wanted.items():
        target = path / name
        if not target.exists() or target.read_text(encoding='utf-8') != text:
            target.write_text(text, encoding='utf-8')
            changed.append(name)
    for stale in path.glob('*.json'):
        if stale.name not in wanted:
            stale.unlink()
            changed.append(stale.name)
    return changed
