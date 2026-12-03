# Lock fixtures: NPC allegiance, fishing results, Michaela trophy trade (survey-5ef9-w13, 2026-12-03)

Every fixture here is `synthetic provider (not LSB-produced behaviour)`. It scores client response to the same input only.
No client ran and no lease was taken to write it. Registry: `scripts/synthetic-provider/registry.json`.
Check: `python3 scripts/test_synthetic_provider.py` (class `SurveyW13LockFixtures`).
Staging lines stay under 130 bytes (GM chat limit 136).

## 1. NPC allegiance (`kuluu-next-f6s0.27.2.23`, hold: `kuluu-next-ak76`)

Fixtures: `npc-allegiance-0x00e-ceraule-a2`, `-a3`, `-a4`, `-a5`, `-a6` and `-a0` (clear).
Gap: `nameplate: NPC allegiance team colour in nameplates`.
Packet: s2c 0x00E for Ceraule (actor 17719297, ActIndex 1, zone 230, at -86.077 1.999 -34.793, dir 115).
SendFlg 0x05 (position and General). Allegiance is the byte at packet offset 41 (Flags3 bits 8..15).
Layout source: `ffxi-proto/src/decode/entity.rs` (PosHead flags, `flags3::BALLISTA_TEAM`).

Staging (type in each client):
- `!zone 230`
- `!pos -86 2 -31 230` (3.8 yalms north of Ceraule; repeat once in-zone to fix height)
- `/targetnpc` or target index 1 so the name draws.

Ordered inputs (one line per step, 3 s apart, both clients at the same time):
1. Capture the plate and target panel with no injection (baseline).
2. `!inject synthetic/npc-allegiance-0x00e-ceraule-a2.bin`, capture.
3. Same for `a3`, `a4`, `a5`, `a6` (continue only if value 2 changed colour or glyph).
4. `!inject synthetic/npc-allegiance-0x00e-ceraule-a0.bin` (clear), capture.
Print the lines with `python3 scripts/synthetic_provider.py inject-command <id> ...`.

Expected reference result: unknown, observe.
Static prediction (evidence only, `docs/conflict-nameplate-colour-research-20261202.md` F5, F6):
the plate stays NPC colour (row 4) and a nation glyph (0x9E, 0x9F, 0xA0, 0xA3, 0xA4) may prefix the name.
The 0x00E store of the allegiance byte is not located. A nil result in both clients is a valid finding.
Capture: plate crop and target panel per value in both clients, the packet tap of the injected 0x00E, the Kuluu entity log line.
Restore: zone out and back in. `lock release` resets the database (nothing was changed in it).

## 2. Fishing results (`kuluu-next-f6s0.29.19`, hold: `kuluu-next-4y3c`)

Fixtures: `fishing-0x037-result-58-caught`, `-59-rod-break`, `-60-line-break`, `-61-monster`, `-62-stop`.
Gap: `craft: Release delay for rod break, monster and fsh7-9 results and other races`.
Packet: s2c 0x037 self status, status byte at 0x30, hook timer 0. Layout source: the `fishing-0x037-hook-timer` fixture.
Status values (58 caught, 59 rod break, 60 line break, 61 monster, 62 stop) are server leads from `docs/fishing-rod-observations.json`.

What this does and does not do:
- It forces the client leg only. The server still holds the real cast.
- No server route forces a rare result. LSB fishing is C++ with database pools, so a Lua overlay cannot replace the catch.
- fsh7-9 are minigame nudge routines (`docs/fishing-rod-observations.json`), not results. They play during the arrow phase.

Staging (xi-survey, as in `docs/fishing-paired-observations-20261202.json`):
- `!zone 248`, `!pos 44.5 1.04 -44.5 248`, rod 17391 and bait 17396 by `!additem`, skill as in that record.
- Capture each character's live 0x037 as the base: reference `xi.packets.last(false, 0x37)`.
- Render per character (the line stays short):
  `python3 scripts/synthetic_provider.py render fishing-0x037-result-61-monster --base <hex> --set 0x24:u32=<id> --name r61--<char>`
- Type the printed line: `!inject synthetic/r61--<char>.bin`.

Ordered inputs per result (61, 60, 59, then controls 58 and 62), both clients:
1. `/fish` (real cast). Wait for the bite and the server 0x115 (status 57).
2. Type the inject line for the result. Note the wall time.
3. Do not press keys. Watch the client send Release after the result motion.
4. Time = server idle 0x037 minus inject time. Record the race and the rod.
Expected reference result: unknown, observe. Rule (high confidence, unmeasured per race): delay equals the result motion length.
Earlier pair (Hume M): status 60 reference 5.31 s, Kuluu 3.5 s; status 62 matched at 3.2 to 4.3 s.
Open: whether the server returns to idle after a result it did not choose. If not, read the Release from the client log instead.
Capture: packet tap (0x037 in, 0x110 in the guest log if present), the Kuluu agent events, video of the motion.
Restore: `Esc` or zone out and back in. `lock release` resets the database.
Next check: first run `SHOW CREATE TABLE` on the `fishing_*` tables through `synthetic_provider.py sql` (read only) to decide a database route
to force monster catches on the server (not done here; the schema is not in `vendor/server/sql`).

## 3. Michaela trophy trade (`kuluu-next-f6s0.27.78`, hold: `kuluu-next-9mxi`)

Fixture: `michaela-trophy-trade-staging` (gm-command) plus the trophy route added to
`scripts/synthetic-provider/fixtures/michaela-talk-404-405/Michaela.lua`.
Gap: `activities: Chocobo Racing: combine same-type race trophies into one display`.
The overlay already mounted a Trade handler. Now a Trade whose first item is in the trophy set starts 404, then 405 on the next one.
Parameters (arbitrary probes): p0 first item id, p1 item count, p2 mixed flag. Nothing is consumed or given.
Item ids (`vendor/server/sql/item_basic.sql`, same as the xi-trial read in `kuluu-next-f6s0.27.19`):
cups 303 gold, 304 mythril, 305 bronze; trophies 307 mythril, 308 bronze; stands 375 gold, 376 mythril, 377 bronze.
Unknown: the gold trophy id (no row for 306). The earlier note that item_basic has no trophy rows was wrong.

Staging:
- `!zone 70`, `!pos -319.4 0 -527 70`; target Michaela (index 204).
- `!additem 303 1` twice (cups are Ex, not Rare, stack size 1), `!additem 304 1`, optional `!additem 375 1`.
- Trophies 307 and 308 are Rare, so only one can be held. For a same-type pair of trophies on the lock server:
  `python3 scripts/synthetic_provider.py sql "UPDATE item_basic SET flags=flags&~32768 WHERE itemid IN (307,308)"`,
  `docker compose -p xi-survey restart map`, then `!additem 307 1` twice. Item data load at map start is assumed, unverified.

Ordered inputs, both clients:
1. Talk once (404 greeting) as a control, then end.
2. Trade two 303. Capture event, menu rows, default row.
3. Trade 303 and 304 (mixed). Capture. Trade one 303 with Never mind or Esc (cancel).
4. Repeat with 307 pair if staged. Record inventory before and after each step.
Expected reference result: unknown, observe. The event ids and parameters for a retail combine are undecoded.
Capture: frames per step, reference `xi.packets.last(false, 0x32)` event id and params, Kuluu `event_dialog` log lines, inventory dump.
Restore: `lock release` resets `xidb` (item flags, inventory).
