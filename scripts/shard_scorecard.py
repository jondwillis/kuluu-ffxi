#!/usr/bin/env python3
"""Re-shard docs/parity-scorecard.json into docs/parity-scorecard/<family>.json, then remove the monolith.

usage: shard_scorecard.py [--keep]

Idempotent. While docs/parity-scorecard.json exists it is the source of truth and the shards are
rewritten from it. Without it, the script reports that the scorecard is already sharded.
Run it at merge time to pick up rows that other workers added to the monolithic file.
--keep leaves the monolithic file in place.
"""
import subprocess
import sys

import scorecard_store as store


def main(argv):
    legacy = store.ROOT / store.LEGACY_FILE
    if not legacy.exists():
        print('already sharded: no docs/parity-scorecard.json')
        return 0
    doc = store.load(legacy)
    changed = store.save(doc)
    print(f"{len(doc['rows'])} rows, {len(changed)} shard files written")
    if '--keep' not in argv:
        tracked = subprocess.run(['git', 'ls-files', '--error-unmatch', store.LEGACY_FILE],
                                 cwd=store.ROOT, capture_output=True).returncode == 0
        if tracked:
            subprocess.check_call(['git', 'rm', '-q', '-f', store.LEGACY_FILE], cwd=store.ROOT)
        else:
            legacy.unlink()
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
