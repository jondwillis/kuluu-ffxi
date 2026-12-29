# Wide Scan unnamed entry chart

Read from game 30261102_0 (`python3 scripts/reference_function.py`, and the game's own DAT files).

## Entry without a name

Scenario: `Wide Scan entry the reference cannot name (no zone-table row, or CHAR with empty sName)`.

### Question

Where does each entry type take its name, and what do the list and the map show when that source has no name?

### Rule

An entry without a name shows nothing: no list row, no blank row, no generic label, and no map dot.

Name source, by the Type field of s2c 0x0F4:

- Type 0 (CHAR): the packet's `sName`. The zone table is not consulted.
- Type 1 (NPC) and Type 2 (Mob): the zone's entity name table. The packet's `sName` is not consulted.
- Type 3 to 7: no source, so the entry is skipped.

The entry is skipped when any of these is true:

- Type 0 and ActIndex is the player's own index.
- Type 0 and `sName` starts with a zero byte.
- Type 1 or 2 and no table row matches, which includes a zone without a table file.
- Type 1 or 2 and the matching row has an empty name.
- ActIndex is 0x900 or more, for any type. The packet handler drops it.

Table match for Type 1 and 2:

- Only the low ten bits of ActIndex and of the row's id are compared. The first matching row in file order wins.
- So an ActIndex of 0x400 or more can take the name of an unrelated row. For example, 0x701 takes the row of 0x301.
- Row 0 of every zone file is `none` with id 0. An NPC or Mob whose low ten bits are 0 (0x400, 0x800) therefore shows the row `none`.
- There is no ActIndex range that means "unnamed" by itself.

Effect on the other entries:

- A skipped entry takes no position. Later rows close up, and the list length and the number of dots count only shown entries.
- List rows and dots come from the same shown entries, so row and dot stay paired.
- Rows are in ascending ActIndex, not in packet order. A second entry with the same ActIndex replaces the first.
- The only limit is the 0x900 index slots. A skipped entry uses its own slot and displaces nothing.

### Inputs

- s2c 0x0F4: ActIndex, Type, x, z, `sName`.
- The player's own ActIndex.
- The zone entity name file: 32-byte rows, name at 0 (last usable byte 23), id at 0x1C.
  File id is 0x1A40 + zone below zone 256, 0x150DB + zone from 256, and 0x1055F + id for a sub-area id of 1000 to 1299.

### Where it was read

- Packet handler `f_100f9650` (registered for 0x0F4 in `f_100f9430`), index slots `f_100f95c0`, highest index `f_100f95f0`, clear and request `f_100f94a0`.
- List builder `f_101fcac0`: type branch at `0x101fcbdb`, own index at `0x101fcc16`, name tests at `0x101fcc3a`, shown-entry count at `0x101fccb7`.
- The builder's radius test `f_101fc9a0` passes every entry while the radius is negative. Opening the list sets it to -1 (`f_101fcde0`).
- Table lookup `f_1008a8e0`, table load `f_10095380`, own index set in `f_10094190`.
- List length `f_101f8630`. The map draws the same array and count in `f_101f01a0`, one dot for each in `f_101efd80`.
- DAT: 294 zone files below zone 300 were read. Row 0 is `none` with id 0 in all of them. They hold 5571 later rows with an empty name.
  No row id there has a target index of 0x400 or more. Zone 100 is `ROM/26/37.DAT`.

### Unknowns

- What the player sees when every entry is skipped. The builder's list is empty, but the window text for that case was not followed.
- Whether a server sends an entry for a target index of 0x400 or more, and so shows the borrowed or `none` name.
- How the shown rows look, and how long the list takes to fill.
