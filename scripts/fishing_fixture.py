"""Fishing result fixtures for a local LSB slot: SQL builders and plans, with no I/O.

`synthetic_provider.py local N fishing-stage` runs these. The reasons come from the pinned LSB
source (LSB_REVISION in synthetic_provider.py, src/map/utils/fishingutils.cpp):

- Monster (status 61). FishingCheck picks fish, item, monster, chest or nothing by weight. In a
  field zone the monster pool weighs 15 to 30 and the others about 100 together. Only a dead mob
  that is not hooked can join, and `fishing_mob.rarity` is read only for NM rows, so raising the
  rarity of a plain row changes nothing. Each NM row whose (log, quest) the character has accepted
  adds 1000 to the monster weight. With the five West Ronfaure rows staged, about 90 percent of
  casts hook a monster while one of those mobs is despawned, and about 98 percent while all five
  are. Ranking 0 keeps the lose, line-snap and rod-break chances at 0 for every rod, so a won fight
  then always ends in 61.
- Rod break (status 59). ReelCheck rolls lose, line snap and rod break in that order. Each chance
  is capped at 55 percent or less, and a rod break needs a ranking that also enables a line snap. No row makes a rod
  break certain. The shim module `lsb/synthetic_fish_result.cpp` forces that roll instead.
- Preparation. LSB loads quests and inventory at login and saves them at logout, so these edits
  need the character logged out.
"""

import re

# questlog_t is current[32] then complete[32]; chars.quests holds MAX_QUESTAREA of them.
QUEST_LOG_BYTES = 64
QUEST_AREAS = 11
# San d'Oria log, an index that no quest script uses, so its current bit changes no NPC.
# It must stay below 255: LSB treats log or quest 255 as "no quest".
DEFAULT_QUEST = (0, 254)

MONSTER_COLUMNS = ('mobid', 'log', 'quest', 'nm', 'nm_flags', 'rarity', 'areaid', 'ranking', 'level',
                   'quest_only', 'required_baitid', 'alternative_baitid', 'min_respawn', 'max_respawn')

INVENTORY_COLUMNS = ('slot', 'itemId', 'quantity', 'bazaar', 'sig', 'extra')
# Equipment slot ids (battle_entity.h SLOT_RANGED, SLOT_AMMO). Location 0 is the main inventory.
SLOT_RANGED, SLOT_AMMO = 2, 3
BAIT_STACK = 99
CHAR_NAME = re.compile(r'^[A-Za-z]{3,15}$')


def parse_quest(text):
    """Parse 'LOG:QUEST' into (log, quest); log 0..10 and quest 0..254."""
    try:
        log, quest = (int(part) for part in text.split(':'))
    except ValueError:
        raise ValueError(f'quest {text!r} is not LOG:QUEST') from None
    if not (0 <= log < QUEST_AREAS and 0 <= quest < 255):
        raise ValueError(f'quest {text!r}: log must be 0..{QUEST_AREAS - 1} and quest 0..254')
    return log, quest


def quest_bits(log, quest):
    """Return (current byte offset, complete byte offset, bit mask) inside chars.quests."""
    base = log * QUEST_LOG_BYTES + quest // 8
    return base, base + 32, 1 << (quest % 8)


def quest_completed(blob, log, quest):
    _, complete, mask = quest_bits(log, quest)
    return complete < len(blob) and bool(blob[complete] & mask)


def quest_accept(blob, log, quest):
    """Return the quest blob with the current bit of (log, quest) set, padded to full size.

    getQuestStatus reports a completed quest as completed even when its current bit is set, so a
    completed quest cannot be used and raises ValueError.
    """
    if quest_completed(blob, log, quest):
        raise ValueError(f'quest {log}:{quest} is completed on this character; pick another with --quest')
    current, _, mask = quest_bits(log, quest)
    data = bytearray(blob.ljust(QUEST_LOG_BYTES * QUEST_AREAS, b'\0'))
    data[current] |= mask
    return bytes(data)


def parse_rows(text, columns):
    """Parse mariadb batch output (a header line, then tab-separated rows) into dicts."""
    rows = []
    for line in text.splitlines():
        fields = line.split('\t')
        if len(fields) != len(columns) or tuple(fields) == columns:
            continue
        rows.append(dict(zip(columns, fields)))
    return rows


def check_zone(zone):
    if not (isinstance(zone, int) and 0 < zone < 1024):
        raise ValueError(f'zone {zone!r} is not 1..1023')


def monster_select(zone):
    check_zone(zone)
    return (f'SELECT {", ".join(MONSTER_COLUMNS)} FROM fishing_mob '
            f'WHERE zoneid={zone} AND disabled=0 ORDER BY mobid;')


def monster_apply_statements(zone, log, quest, level):
    """Make every enabled fishing_mob row of `zone` a quest NM that any area and bait can hook."""
    check_zone(zone)
    if not (0 <= log < QUEST_AREAS and 0 <= quest < 255 and isinstance(level, int) and 1 <= level <= 99):
        raise ValueError('log, quest or level is out of range')
    return [f'UPDATE fishing_mob SET nm=1, nm_flags=0, log={log}, quest={quest}, rarity=1000, areaid=0, '
            f'ranking=0, level={level}, quest_only=0, required_baitid=0, alternative_baitid=0, '
            f'min_respawn=0, max_respawn=0 WHERE zoneid={zone} AND disabled=0;']


def monster_revert_statements(saved_rows):
    """Write each saved row's original values back, by mobid."""
    statements = []
    for row in saved_rows:
        values = {name: int(row[name]) for name in MONSTER_COLUMNS}
        sets = ', '.join(f'{name}={values[name]}' for name in MONSTER_COLUMNS if name != 'mobid')
        statements.append(f'UPDATE fishing_mob SET {sets} WHERE mobid={values["mobid"]};')
    return statements


def char_name(name):
    if not CHAR_NAME.match(name or ''):
        raise ValueError(f'character name {name!r} is not 3..15 letters')
    return name


def inventory_plan(size, rows, equipped, bait, rod, free, spare_stacks, spare_rods):
    """Plan inventory edits so the character has room and bait for a long fishing run.

    `rows` are INVENTORY_COLUMNS dicts for location 0; `equipped` is the set of location 0 slots that
    char_equip names. Items that are equipped, or that are the bait or the rod, stay. Other items
    leave from the highest slot down until `free` slots stay empty after the spares go in.
    Returns (removed rows, inserted (slot, item, quantity) tuples). Raises ValueError when the bag
    cannot make room.
    """
    if not (0 < size <= 80):
        raise ValueError(f'inventory size {size} is not 1..80')
    used = {int(row['slot']): row for row in rows if 1 <= int(row['slot']) <= size}
    keep = {slot for slot, row in used.items()
            if slot in equipped or int(row['itemId']) in (bait, rod)}
    need = free + spare_stacks + spare_rods
    empty = [slot for slot in range(1, size + 1) if slot not in used]
    removed = []
    for slot in sorted(used, reverse=True):
        if len(empty) >= need:
            break
        if slot in keep:
            continue
        removed.append(used[slot])
        empty.append(slot)
    if len(empty) < need:
        raise ValueError(f'only {len(empty)} slots can be freed; {need} are needed')
    empty.sort()
    items = [(bait, BAIT_STACK)] * spare_stacks + [(rod, 1)] * spare_rods
    inserted = [(slot, item, quantity) for slot, (item, quantity) in zip(empty, items)]
    return removed, inserted


def inventory_apply_statements(charid, removed, inserted, ammo_slot):
    """SQL for an inventory plan. `ammo_slot` is the equipped bait slot to fill to a full stack, or None."""
    statements = [f'DELETE FROM char_inventory WHERE charid={charid} AND location=0 AND slot={int(row["slot"])};'
                  for row in removed]
    statements += [f'INSERT INTO char_inventory (charid, location, slot, itemId, quantity) '
                   f'VALUES ({charid}, 0, {slot}, {item}, {quantity});' for slot, item, quantity in inserted]
    if ammo_slot is not None:
        statements.append(f'UPDATE char_inventory SET quantity={BAIT_STACK} '
                          f'WHERE charid={charid} AND location=0 AND slot={ammo_slot};')
    return statements


def inventory_revert_statements(charid, saved, broken_rod):
    """SQL that removes the spares (and broken rods in their slots) and puts the removed items back.

    A rod break replaces the rod in its slot with the broken rod, so a spare slot may hold either.
    A removed item goes back to its own slot; the DELETE before it clears that slot if a spare or a
    catch took it.
    """
    spare_items = {int(item) for _, item, _ in saved['inserted']} | {broken_rod}
    items = ', '.join(str(item) for item in sorted(spare_items))
    statements = [f'DELETE FROM char_inventory WHERE charid={charid} AND location=0 AND slot={slot} '
                  f'AND itemId IN ({items});' for slot, _, _ in saved['inserted']]
    for row in saved['removed']:
        slot = int(row['slot'])
        extra = f"UNHEX('{row['extra']}')" if row['extra'] not in ('', 'NULL') else 'NULL'
        statements.append(f'DELETE FROM char_inventory WHERE charid={charid} AND location=0 AND slot={slot};')
        statements.append(
            'INSERT INTO char_inventory (charid, location, slot, itemId, quantity, bazaar, signature, extra) '
            f"VALUES ({charid}, 0, {slot}, {int(row['itemId'])}, {int(row['quantity'])}, {int(row['bazaar'])}, "
            f"UNHEX('{row['sig']}'), {extra});")
    if saved.get('ammo_slot') is not None:
        statements.append(f"UPDATE char_inventory SET quantity={int(saved['ammo_quantity'])} "
                          f"WHERE charid={charid} AND location=0 AND slot={int(saved['ammo_slot'])};")
    return statements
