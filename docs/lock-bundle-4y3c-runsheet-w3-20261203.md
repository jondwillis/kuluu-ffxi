# Lock bundle 4y3c runsheet, survey-a0a0-w3, 2026-12-03

Source: docs/lock-bundle-limbus-trove-runsheet-20261203.md (parts A and B; blocks, GM lines, setup). Local ephemeral server, one pair.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0.
Checks done before acquire: registry fixtures limbus-coffer-temenos-1029/1030, limbus-coffer-apollyon-124-127, aman-trove-horlais-139 exist;
`python3 scripts/test_synthetic_provider.py LimbusCofferAndTroveFixtures` covered the Lua offline per the source sheet; GM lines are all under 115 bytes.

Members and gaps (match by scenario text):
- [x] A1-A3 (done survey-a0a0-w8 2026-12-04, local slot 1) Temenos Coffer #3, zone 37 (kuluu-next-f6s0.27.41.1; gap "Limbus matter coffer open path ... tally states", 599)
- [x] A4 Temenos Coffer #4 (same)
- [ ] A5 Apollyon Coffer #1, zone 38 (same), if time
- [x] B1, B2 and B3 partial (B3: reference box seen, Kuluu has none) Trove entry menu, entry lines, cracked orb, time box (kuluu-next-f6s0.27.22.2; gaps 607 "enter a battlefield")
- [ ] B4, B7, B8 (chest mobs: the image has them in zone data; fixture fallback spawns by id, kuluu-next-wn9a; start with `local any lock acquire --from trove-chests` if that snapshot exists, else stage and apply the fixture sql_staging; after setup the map log must show `aman trove battlefield 24 area 1: 10 chests`); [x] B10 exit prompt done
- [ ] B5, B6, B9, B11-B13 only if time. Inside the arena move with `!exec player:setPos(x, y, z, rot)`, never `!pos` (it re-zones and leaves the battlefield). For B9 a used orb blocks `!additem` (Rare); the fixture sql_staging statement `UPDATE item_basic SET flags = flags & ~32768 ...` plus a map restart lifts it on the private database.
Order: zone 37, 38, then 139 (Horlais). Cut order: B11-B13, B9, B6, B5, A5.
Cleanup: synTally 0, synTier 0, synHint/synUpgrade/synGil cleared; local N lock release; stop clients by PID; release leases.

Run 2026-12-04 survey-a0a0-w8: A1-A4, B1-B3, B10 and Venus entry (B11 part) done; B4-B9 blocked by missing chest mobs (kuluu-next-wn9a); A5, B12, B13 not run. Observations: docs/lock-bundle-4y3c-paired-observations-w8-20261204.json.
