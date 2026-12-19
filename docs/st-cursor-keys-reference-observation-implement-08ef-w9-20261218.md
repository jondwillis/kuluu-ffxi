# `<st>` sub-target cursor keys: reference observation

Bead: `kuluu-next-f6s0.68.2`. Observer: `implement-08ef-w9`, 2026-12-18/19, Mac mini.

## Identity and setup

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- `scripts/run-reference.py --reference-profile baseline`, launch dir `baseline-qcxczns7`, 15 FPS default pacing, 1280x720.
- Keyboard Size Compact 2 (option 0x42 = 2). Shared xi-trial LSB server.
- Zone West Ronfaure (100), near the La Theine gate (about x -118, z 254).
- Observer Shadecheck (charid 7), set to WHM99 with 800 MP by GM for the trial. Partners Shadenative (8) and Surveysevn (23) ran as headless partners about 5 yalms away.
- Nearby: NPCs Goblin Footprint, Laillera, Colmaie, Zovriace, Field Manual. Mobs Tunnel Worm, Wild Rabbit, Ding Bats, Forest Hare. The mobs roam, so their positions changed between runs.
- Key Assignment (Movement) rows 14-17 "Menu/Target Cursor Up/Down/Left/Right" were bound to T/G/B/M. They were cleared again after the trial.
- The Target window name is read with `scripts/reference_target.py --read`, which matches the drawn window. Its `id` field lags, so only the name is used.
- Frames: `build/implement-08ef-w9/f/` (not in Git). Each sequence is saved as `<TAG>_NN_<key>.png`.

## Q1: what each bound key does

### T (Up) and G (Down): party list only

Party of three: Shadecheck, Shadenative, Surveysevn, in that list order.

| Start | Key | Sequence (Dia and Cure the same) | Frames |
| --- | --- | --- | --- |
| caster | G x4 | Shadenative, Surveysevn, Shadecheck, Shadenative | `pcG_*`, `pdG_*` |
| caster | T x4 | Surveysevn, Shadenative, Shadecheck, Surveysevn | `pcT_*` |
| Surveysevn (after Tab) | G | Shadecheck (wraps) | `pXG_*` |
| Goblin Footprint (not in party) | T | Shadecheck | `pXG_*` |

- G steps forward through the party list and wraps. T steps backward and wraps.
- The party window draws a hand cursor on the selected member row (`c_pcG.png`).
- Solo (no party), T and G from the caster do nothing: 4 presses each stayed on Shadecheck (`sTG_*`, `strip_sTG.png`).
- Solo, from a non-caster (Tunnel Worm, reached by Tab), T and G both return to the caster.
- This explains the earlier w277 note "G changed nothing": that cursor was already on the caster, with no party.

### B (Left) and M (Right): all nearby entity kinds, screen-directional

- B and M move among PCs, NPCs and mobs. There is no spell filter: `/ma "Cure" <st>` reaches NPCs (Goblin Footprint, Laillera, Colmaie, Field Manual) and mobs (Tunnel Worm, Ding Bats, Wild Rabbit), the same as Dia.
- The cursor never shows an empty slot. Each step lands on a named entity or on the caster.
- Gate scene, before the party was formed, Dia: M from caster gave Shadenative, Colmaie, Surveysevn, Field Manual, caster. B gave Laillera, caster, Laillera (`dM_*`, `dB_*`).
- Field scene, party formed, Cure, static camera (`S2_*`, `S2_grid.png`): B x7 gave Goblin Footprint, Tunnel Worm, Ding Bats, Wild Rabbit, caster, Goblin Footprint, Tunnel Worm. M x7 from the caster stayed on the caster (`S1_*`).
- From a non-caster, B reverses M (`LR_*`, `RR_*`, `LL_*`).
- Leading hypothesis: B and M step left or right across the screen and stop or wrap through the caster at the edge. The set and order depend on camera and position. The rule is not isolated, because roaming mobs and camera drift changed the sets between runs.

## Q2: start position with a main target set

| Main target before the command | Command | Cursor starts on | Frames |
| --- | --- | --- | --- |
| Shadenative (party member) | `/ma "Cure" <st>` | Shadenative | `q2a_*`, `c_q2a.png` |
| Shadenative | `/ma "Dia" <st>` | Shadenative | `q2c_*` |
| Goblin Footprint (NPC) | `/ma "Cure" <st>` | Goblin Footprint | `q2b_*`, `c_q2bc.png` |
| none | `/ma "Cure" <st>` or `/ma "Dia" <st>` | caster | `S1_00.png`, w277, w286 |

- With Shadenative as main target, the Target window, the bottom-left sub-target label and the party hand cursor (row 2) all show Shadenative. G then moved to Surveysevn.
- Escape ends `<st>` and the Target window returns to the main target.

## Q3: Tab and Shift+Tab during `<st>`

- Tab cycles a ring that excludes the caster. Shift+Tab walks the same ring in reverse.
- Gate scene, before the party: Tab gave Shadenative, Colmaie, Surveysevn, Field Manual, Laillera, then repeated. Shift+Tab gave Laillera, Field Manual, Surveysevn, Colmaie, Shadenative. World Tab, outside `<st>`, gave the same cyclic order (`dTab_*`, `dSTab_*`).
- Field scene, party formed (`S3_*`): Tab gave Ding Bats, Wild Rabbit, Tunnel Worm, Goblin Footprint, then repeated. The party members 5 yalms away were not in this ring.
- Ring membership depends on camera and facing. After a rezone, the ring became Goblin Footprint, Laillera, Shadenative.
- The order rule is not distance and not entity index. It is not isolated.

## Differences from Kuluu

Kuluu state comes from the Bead notes (commits 85512f26b, 6d378bec9).

| Behavior | Reference | Kuluu | Reason class |
| --- | --- | --- | --- |
| G / T | step through party list only, wrap; no-op solo on caster | step through all candidates | `needs-fix` |
| Start with main target set | main target (PC or NPC) | caster | `needs-fix` |
| Candidate filter | none by spell; Cure reaches NPCs and mobs | filtered by spell flags; NPCs removed | `needs-fix` |
| B / M order | screen-directional among all kinds (hypothesis) | list order | `undecided` until the rule is isolated |
| Tab ring | world Tab ring, caster excluded | not compared | `undecided` |

The Bead design assumed a spell-based filter. This observation contradicts it. The original p20 report, "stays on the other player through Left/Right", fits a start on the main target followed by B/M steps that found no other entity on that side.

## Uncertain

- The B/M rule (screen side, wrap or stop, ordering within a side).
- The Tab ring rule. Whether party members leave the `<st>` Tab and B/M rings when a party exists: S2 and S3 left them out, but the LR sequence in the field reached Surveysevn.
- Alliance lists, pets and trusts in the T/G list are unobserved.
- `<stpc>`, `<stnpc>`, `<stal>` and `<stpt>` are unobserved.

## Fixture changes and restore

- Shadecheck key binds T/G/B/M were set, then cleared on the same rows (frame `u13d.png`). They save at logout.
- A party of three was formed, then broken up with `/pcmd breakup`.
- After logout, the DB rows for chars 7, 8 and 23 (zone, position, job, HP, MP) were restored by UPDATE to `build/implement-08ef-w9/before.tsv`. The result was checked.
- Forest Hares 17187003/4 were spawned by GM with NO_MOVE. They reset on respawn.
