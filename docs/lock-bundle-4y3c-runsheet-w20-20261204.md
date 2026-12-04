# Lock bundle 4y3c runsheet, B4-B9 rerun, survey-a0a0-w20, 2026-12-04

Source: docs/lock-bundle-limbus-trove-runsheet-20261203.md part B (blocks, GM lines) and docs/lock-bundle-4y3c-runsheet-w3-20261203.md.
Prior run: docs/lock-bundle-4y3c-paired-observations-w8-20261204.json (B4-B9 blocked, no chest actors). Bead: kuluu-next-wn9a. Bundle: kuluu-next-4y3c. Part B Bead: kuluu-next-f6s0.27.22.2.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0.
Server: `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-wn9a --from trove-chests`. Fixture aman-trove-horlais-139.

Setup check: after acquire and map restart, the map log must show `aman trove battlefield 24 area 1: 10 chests`. If it does not, stop and report.
Inside the arena use `!exec player:setPos(x, y, z, rot)`, never `!pos`. GM lines are under 130 bytes, 2 s apart.

Members (match gaps by scenario text, "A.M.A.N. Trove: chest feedback, appearance, rewards and failure"):
- [ ] B4 chest open, tier lines (T5), vanish
- [ ] B5 hint lines (T6)
- [ ] B6 final chest look (T7)
- [ ] B7 mimic reveal (T8)
- [ ] B8 Terminal Coffer, pool, gil line (T9, T10)
- [ ] B9 time-up (T11)
Cut order: B9, B6, B5.
Cleanup: synTier 0, synHint, synUpgrade, synGil cleared; local N lock release; stop clients by PID; release leases.

Run result (survey-a0a0-w20): B9 done (matched). B8 coffer open and win exit done without the mimic (coffer opened first). B4-B7 blocked: the reference cannot Talk to a chest (kuluu-next-f6s0.27.22.4). B5, B6 not run. Observations: docs/lock-bundle-4y3c-paired-observations-w20-20261204.json.
