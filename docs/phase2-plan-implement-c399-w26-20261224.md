# Phase 2 runsheet: live checks for the integrated implement-8d80 batch

Branch `implement-c399-w26` merges `implement-8d80-w20` and `implement-8d80-w24` into `main` at d3b434e35.
Unit tests, the workspace check and Clippy pass. No live check has run on the merged tree.
Each Bead id below has the `kuluu-next-` prefix. The details of each check are in the Bead notes.

Build (keep it): `.claude/worktrees/implement-c399-w26/build/implement-c399-w26/kuluu-e314751e4`.

Do not merge this branch to `main` until the terrain-order views in worker A pass.
The views test 2795ff1f7 (f6s0.20.41 and f6s0.32.7.14).

## Worker A: shared server, one client

Run these back to back on one leased character.

1. f6s0.20.41: `!pos -344.5 -0.07 -171 288`, `--timing`; stored half `artifacts/implement-8d80-w11/portal/refpair.jpg`.
2. Terrain-order views, A/B against `build/implement-1462/kuluu-batch33` at the same pose, then the matched rows' stored frames:
   sea and horizon; `!pos -12.88 -4 -66.41 232`; Selbina dock lamp; North Gustaberg waterfall;
   `!pos -30 17.7 105 102`; Ifrit's Cauldron lava (`artifacts/survey-485f/w11/lava-ref/p10.png`);
   `!pos 0.1 -13.3 -430 33`; West Ronfaure brazier.
3. 7w8w: Selbina bank, daylight, Shadows Normal, cast, camera pitched down. Needs a reference capture (see Reference).
4. dwfc.5.47: `--timing`, `!pos 54.229 0 119.506 48`, then `!cs 6`, `8`, `5`, `11`, each after the last one closes; stored halves exist.
5. dwfc.8.9: key item 8, 200 gil, `!pos -62 0.5 -8 236`, door 17743957, Pay 200 gil, Yes. Kuluu only.
6. f6s0.20.17 and f6s0.20.15: `!pos 125 -4.213 62.5 50`, KI 762, `addTeleport` runic_portal bit 0x02.
   Choose Not yet for f6s0.20.17 (`artifacts/survey-c8a2/wm/ref`), then run one departure for f6s0.20.15.
7. f6s0.27.69.7: `!pos 486 -227.6 -20 78`, `!exec player:startEvent(4)`, `burst_capture.py`, 3 runs.
   Then the five event checks of the coordinator comment on the Bead.
8. f6s0.27.23.14: Monstrosity fixture, `!pos -358 -3.15 -470 285`, Stalk prey; stored half `artifacts/f6s0.27.23.13/ref/s12_f.png`.
9. smjg.7: set `mhflag=7`, `moghouse=charid` on the leased character, log in, Enter per line. Then a Selbina ferry arrival.

## Worker B: local server and the party pair

Acquire with `python3 scripts/synthetic_provider.py local any lock acquire --why <cause>`.

1. zdd.23.13, zdd.23.15, zdd.23.16 (`--why inject`, `XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519`): `!zone 48`;
   `/bmap`, `/besiegemap`, `/colmap`, `/colonizationmap`, `/campaignmap` and both Region Info menu rows.
   Then enable `besieged-0x05e-region-info`, and then a new fixture with u8 0x9C = 0.
2. 7m8.42 (`--why db`; never change `zone_settings` on the shared server): frames at +0.4, +0.7, +1.6, +2.4 and +5.9 s
   after the refusal, against `artifacts/zoneline-refusal-ref-20261130/`.
3. f6s0.30.13 (`--why transport`): KI 617, Manaclipper Dhalmel Rock tour, burst 40 s from the zone 3 exit.
   Also one plain login and one plain zone change.
4. f6s0.32.7.14 (`--why overlay`): overlay `ancestry-moogle-talk-479-480`, synS 4, scene 744, Galka, r1 and g1 to g6;
   stored half `artifacts/build-survey-131d-w530/shots/j_side_ref.png`.
5. f6s0.38.1 (`--why db`, `--timing`): the b978-w68 recipe; stored halves `artifacts/implement-b978-w68/{shield,potion}-ref.json`.
6. mwmc.8 (shared server, `--pair`): same party, zone 230, host Open Mog, visitor talks to Fulchia;
   stored half `artifacts/survey-485f/w24/` V2 to V4.

## Reference

Only 7w8w needs a live reference. Its stored frames `artifacts/survey-fish1/ref/shadow_rod.png` and
`shadow_idle.png` are not on this host. Copy them from the other host, or capture them again.
All other checks use a stored half or are Kuluu only.
