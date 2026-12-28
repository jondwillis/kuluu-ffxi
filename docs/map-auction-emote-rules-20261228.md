# Change Map regions, Map side menu, Sales Status footer, event emote 39

Static reads of the pinned reference (game 30261102_0). No generated code is reproduced.
Nothing here was compiled or paired after the change.

## Change Map region list

Paired observation: `artifacts/survey-b64a-w108/mapall/` (both characters hold all 134 map key items).
It is on the other host.

Rule:

- The 50 rows and their zone lists are those of `change-map-region-observations.json`.
- Row names come from the `d_msg` table with file id 55654 (`ROM/165/78.DAT`), indexed by the row's name id.
  It has 55 entries, ids 0..54. The XISTRING table of 34 names (`ROM/97/48.DAT`) is not the one the list uses.
- The region page and the area page apply one test to each zone.
  Take the zone's first zone-map row whose byte 3 is not 0.
  The zone counts when the player holds the key item that row names.
  A zone with no such row does not count. A row naming no item, or item 383, does not count.

Locators: `FFXiMain.dll` at `0x101fdcb0` (region page), `0x101fddf0` (area page),
`0x101f8950` with its row lookup `0x101f8a40` and key item `0x101f8a90`.
The row tables are at `0x10386970` (zone lists) and `0x10386a38` (name ids).

Check against the install: with every key item held, the rule gives each count the Bead
records for the reference. Examples: West Aht Urhgan 3, Ruins of Alzadaal 1, Abyssea 9, East Ulbuka 15.

Not covered:

- The area page also opens a floor page from the rows of a zone with a non-zero byte 3 (`0x101fdf80`).
  Kuluu still lists every owned map of the zone as a floor.
- The row for Empire of Aht Urhgan points at memory filled at run time. Its zones are not read.

## Map side menu row

Paired observation: `artifacts/survey-b64a-w108/mapcursor/reopen_*.png` (other host).

Rule:

- On close, a menu writes its selected row and scroll into its loaded menu definition. On open it reads them back.
- The definition lives as long as the loaded menu data. Zone change code does not reload it.
- So the row survives close, reopen and zone change. A relog starts on Markers (observed).
- The close skips the write for two kinds of entry (entry type 0x10, entry id 0xF).
  Neither was matched to a Map row.

Locators: `FFXiMain.dll` close `0x1015fcb0` to `0x10119cc0` (store `0x1011c7f0`), open `0x10119d00` (load `0x1011c7c0`).
Menu manager teardown `0x1015efb0`, called from the client teardown `0x100108b0`.

The zone change half is a static reading and has no trial.

## Sales Status card with an empty slot

Paired observation: `artifacts/survey-b64a-w111/maa-ref-sales-empty.png` and `maa-kuluu-sales-empty.png` (other host).

Rule, from the observation only:

- With no listing under the cursor, the card below the list holds one empty item slot and no text.
- The observation covers the screen with no listings at all. Kuluu applies it to any empty slot under the cursor.

## Event emote 39 and the other event-only ids

Paired observation: `artifacts/survey-b64a-w110/dwfc33-event105-clips.txt`.
After `dig0` the reference plays `rx00`, `rs00`, `rx20`.

Rule:

- The client maps an emote id to a routine index through a signed word table at `0x1035c880`.
  Index N is routine `em0(N % 8)` of emote file N / 8 (`0x100a0d80`, consumed at `0x1008c0a1`).
- Id 39 is index 39: file 4, `em07`. In the Hume male file (`ROM/32/44.DAT`) that routine names `rx0?`, `rs0?`, `rx2?`.
  Races 5 and 6 name only `rs0?` there, and race 8 names `rx0?`, `rh0?`, `rx2?`.
- Ids 37, 38 and 40 to 44 already agree with the table.
- Ids 45 to 47 are file 10 `em00` to `em02`, 48 to 55 are file 32, 57 to 63 are file 34, and 64 is file 36 `em01`.
  Kuluu dropped these ids too. Their files hold the named routines for races 1 and 8. No trial covers them.
- None of these ids has a player command, so the player send gate is unchanged.

Not covered:

- Id 56 takes its index from the weapon (value `0x7D`, base `0x108`).
- A performer in one other state uses a second table at `0x1035c6f0` (`0x100a0d00`). Kuluu has no such branch.
