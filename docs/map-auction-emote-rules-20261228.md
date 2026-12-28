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
