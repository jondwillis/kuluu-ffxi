"""SQL that stages and restores the Assist Mute state of a leased trial character.

The Mute drop rule is `char_flags.muted = 1` together with a non-zero `[ASSIST]Muted` char var
(docs/two-client-social-fixtures-20261203.md F3). Mastery rank 6 is not stored in the database, so the
rank comes from the 0x01B fixture assist-mute-mastery-rank6-0x01b. This module only prints SQL; it never
connects to a server.
"""

import argparse
import sys

MUTED_VAR = '[ASSIST]Muted'
FAR_EXPIRY = 2147483647


def _charid(value):
    if isinstance(value, bool) or not isinstance(value, int) or value <= 0:
        raise ValueError(f'char id must be a positive integer, got {value!r}')
    return value


def stage_sql(char_id):
    """Statements that make `char_id` a muted character. Run them while the character is offline."""
    char_id = _charid(char_id)
    return [
        f"UPDATE char_flags SET muted=1 WHERE charid={char_id};",
        f"INSERT INTO char_vars (charid,varname,value,expiry) VALUES ({char_id},'{MUTED_VAR}',1,{FAR_EXPIRY}) "
        "ON DUPLICATE KEY UPDATE value=VALUES(value), expiry=VALUES(expiry);",
    ]


def restore_sql(char_id):
    """Statements that remove the Mute state again. Login also clears `muted` when the var is gone."""
    char_id = _charid(char_id)
    return [
        f"DELETE FROM char_vars WHERE charid={char_id} AND varname='{MUTED_VAR}';",
        f"UPDATE char_flags SET muted=0 WHERE charid={char_id};",
    ]


def save_sql(char_id):
    """Read-only statements whose output records the state to compare after a restore."""
    char_id = _charid(char_id)
    return [
        f"SELECT muted FROM char_flags WHERE charid={char_id};",
        f"SELECT varname,value,expiry FROM char_vars WHERE charid={char_id} AND varname LIKE '[ASSIST]%';",
    ]


def list_sql():
    """Read-only statement that mirrors what the LSB search server returns for the Mute List request.

    The search server (src/search/data_loader.cpp) reads `accounts_sessions` joined with `char_flags`. It sets
    FLAGS2 bit 29 (0x20000000) for `muted = 1`. The Mute List request filters on that bit. Only online
    characters appear, so stage the SQL, log the character in, then open the list.
    """
    return ["SELECT charid,charname FROM accounts_sessions LEFT JOIN chars USING (charid) "
            "LEFT JOIN char_flags USING (charid) WHERE charname IS NOT NULL AND muted=1 ORDER BY charname;"]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('action', choices=('save', 'stage', 'restore', 'list'))
    parser.add_argument('--char-id', type=int, help='charid of the leased character that is muted')
    args = parser.parse_args(argv)
    if args.action == 'list':
        print('\n'.join(list_sql()))
        return
    if args.char_id is None:
        parser.error('--char-id is required for save, stage and restore')
    try:
        lines = {'save': save_sql, 'stage': stage_sql, 'restore': restore_sql}[args.action](args.char_id)
    except ValueError as error:
        parser.error(str(error))
    print('\n'.join(lines))


if __name__ == '__main__':
    sys.exit(main())
