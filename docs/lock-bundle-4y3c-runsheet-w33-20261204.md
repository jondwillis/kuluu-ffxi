# Lock bundle 4y3c runsheet, survey-a0a0-w33, 2026-12-04

Source: docs/lock-bundle-limbus-trove-runsheet-20261203.md blocks B12 and B13, and docs/lock-bundle-4y3c-runsheet-w20-20261204.md.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0.
Server: `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.27.22 --from trove-chests`. Fixtures `aman-trove-waughroon-144`, `aman-trove-balga-146`. Bundle: kuluu-next-4y3c.
Screen is locked: reference control-port screenshots and Kuluu key-drive screenshots, matched by sequence, plus chat text. No timed frames.
GM lines under 130 bytes, 2 s apart.

Members (match gaps by scenario text):
- [ ] B12 Waughroon Shrine entry menu rows ("A.M.A.N. Trove: time-up expulsion, win exit and Waughroon and Balga entry menu rows", kuluu-next-f6s0.27.22)
- [ ] B13 Balga's Dais entry menu rows (same)
Cleanup: local N lock release; stop clients by PID; release leases.

Not run in this hold (different starting states):
- Config > Misc. Character Models Displayed threshold changes named crowd membership
- Fight arrow input window on the November pin: how long a shown arrow accepts a press
- Besieged 0x05F night music slot switches the Al Zahbi track during the Vana'diel night period
- Colonization Region Info: which page fields come from s2c 0x071 mode 3 (reference packet capture with and without the shim)
- Coalition assignment journal and Delve/Skirmish entry menus (Task Delegator 2007, Forri-Porri 7600)
- Einherjar: chamber music, key item line 8059, re-entry, battle condition text, cancel value and reservation expiry after Glowing
