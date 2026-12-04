# Lock bundle 4y3c runsheet, survey-a0a0-w66, 2026-12-04

Source: docs/lock-bundle-4y3c-runsheet-20261203.md block B (B1, B2), docs/adoulin-assignments-research-20261202.md F2 and F4, and docs/lock-bundle-4y3c-chunk1-paired-observations-20261203.json.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0. Bundle: kuluu-next-4y3c. Member Beads: kuluu-next-f6s0.27.59, kuluu-next-f6s0.27.59.1, kuluu-next-zdd.26.3.
Server: `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-4y3c` (slot 1, ports 57441,57440,57011,57012). Pair: jwref1102 / jwnat1102 (Shadecheck, Shadenative).
Screen is locked: control-port screenshots and key-drive screenshots matched by sequence, plus chat text. No timed frames. GM lines under 115 bytes, 2 s apart.

Members (match gaps by scenario text):
- [x] Q1 (done w66, slot 1) "Coalition assignment journal and Delve/Skirmish entry menus (Task Delegator 2007, Forri-Porri 7600)": open Quests > Coalition Current and Completed in both clients (zone 256), delve-fracture-ceizak-5501 in zone 261.
- [ ] Q2 (not run: shim image absent on this host) "Colonization Region Info: which page fields come from s2c 0x071 mode 3 (reference packet capture with and without the shim)": needs `shim enable colonization-0x071-mode3`. The image xi-survey-shim:73e01519 was built on this host in w70 (image 547d31a92cb9); stage with `XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519` on `lock acquire`, then `shim enable colonization-0x071-mode3`.
Steps Q1: `!zone 256`; reference main menu Quests, page to Coalition; same in Kuluu; screenshot each. `!zone 261`, `!pos 276 0 -129 261`, Talk to the ??? (event 5501), choices Use, Delve; screenshot each prompt in both clients.
Cleanup: `local 1 lock release`; stop clients by PID; release leases.

Not run in this hold (different starting states):
- Config > Misc. Character Models Displayed threshold changes named crowd membership
- Fight arrow input window on the November pin: how long a shown arrow accepts a press
- Besieged 0x05F night music slot switches the Al Zahbi track during the Vana'diel night period
- Einherjar: chamber music, key item line 8059, re-entry, battle condition text, cancel value and reservation expiry after Glowing
