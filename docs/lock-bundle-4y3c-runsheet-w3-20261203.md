# Lock bundle 4y3c runsheet, survey-a0a0-w3, 2026-12-03

Source: docs/lock-bundle-limbus-trove-runsheet-20261203.md (parts A and B; blocks, GM lines, setup). Local ephemeral server, one pair.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0.
Checks done before acquire: registry fixtures limbus-coffer-temenos-1029/1030, limbus-coffer-apollyon-124-127, aman-trove-horlais-139 exist;
`python3 scripts/test_synthetic_provider.py LimbusCofferAndTroveFixtures` covered the Lua offline per the source sheet; GM lines are all under 115 bytes.

Members and gaps (match by scenario text):
- [ ] A1-A3 Temenos Coffer #3, zone 37 (kuluu-next-f6s0.27.41.1; gap "Limbus matter coffer open path ... tally states", 599)
- [ ] A4 Temenos Coffer #4 (same)
- [ ] A5 Apollyon Coffer #1, zone 38 (same), if time
- [ ] B1-B3 Trove entry menu, entry lines, cracked orb, time box (kuluu-next-f6s0.27.22.2; gaps 607 "enter a battlefield")
- [ ] B4, B7, B8, B10 chest tier line, mimic, Terminal Coffer, exit prompt (same; gap 608 "chest feedback")
- [ ] B5, B6, B9, B11-B13 only if time
Order: zone 37, 38, then 139 (Horlais). Cut order: B11-B13, B9, B6, B5, A5.
Cleanup: synTally 0, synTier 0, synHint/synUpgrade/synGil cleared; local N lock release; stop clients by PID; release leases.
