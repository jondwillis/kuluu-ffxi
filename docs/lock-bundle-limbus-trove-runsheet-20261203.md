# Lock hold run sheet: Limbus tally coffers and A.M.A.N. Trove

Author: survey-5ef9-w7, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-limbus-trove-paired-observations-<date>.json` and comment on each Bead below.
Format follows the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md). Its section 3 (before the hold), section 9 (after the hold), the pacing rule (GM lines at least 3 s apart) and the PID-stop rule apply unchanged.
Lock bundle: `kuluu-next-4y3c`. Beads: `kuluu-next-f6s0.27.41.1` (part A) and `kuluu-next-f6s0.27.22.2` (part B).

## 1. Census gaps closed (exact scenario text in `docs/feature-census-gaps.json`)

| Part | Census scenario text | Index at 2026-12-03 | Closed by |
| --- | --- | --- | --- |
| A | Limbus matter coffer open path and reward feedback under different tally states | 580 | Blocks A1 to A5 |
| A | Limbus: inspect and open matter treasure chests under different tally states | 579 (scored; residual only) | Blocks A1 to A5 add the open path to its residual |
| B | A.M.A.N. Trove: enter a battlefield and choose whether to exit | 588 | Blocks B1 to B3, B8 to B11 |
| B | A.M.A.N. Trove: chest feedback, appearance, rewards and failure | 589 | Blocks B4 to B9 |

Not closed here: Greyson orb exchange (own fixture), the `0E 00` size sound cue (needs audio capture on the reference first), the exact odds and loot (server rules, not client rows).
Re-derive indices by text if the file changed.

## 2. Offline checks done (no server, no client)

- `python3 scripts/test_synthetic_provider.py LimbusCofferAndTroveFixtures`: 6 tests pass. They run the five coffer overlays and the Trove module under LuaJIT against mock entities.
- `luac -p` on every new Lua file. Registry gap routes and mounts pass the existing registry tests.
- The whole file has 5 failures that exist without this change: three `W17Fixtures` tests need `build/lsb-server`, plus `test_ancestry_inspection_ids_match_the_registry_and_sources` and `test_every_no_provider_gap_is_classified`.
- Image check (read-only, `docker run --entrypoint sh` on `3177d4f6`): every API the Trove module calls exists in the image. The image lacks the battlefield scripts, the Ka-thwack `mob_skills` row and the Ka-thwack skill script, so the fixture adds them.
- Not checked: a real map start with the new files. The first step of part B reads the map log for Lua errors.

## 3. Part A: Limbus tally coffers (`kuluu-next-f6s0.27.41.1`)

Fixtures (already registered): `limbus-coffer-temenos-1027`, `-1028`, `-1029`, `-1030`, `limbus-coffer-apollyon-124-127`. Only Apollyon Coffer #1 is mounted for Apollyon.
Overlay change: the default Talk still cycles the original event. With `synTally` set on the character, Talk answers as below. The route is per character and per coffer actor, so both clients run the same steps independently.

| `synTally` | Talk result | Event end result |
| --- | --- | --- |
| 1 (base tally) | Starts the open event (1027 to 1030, or 124), all-zero params, once | Gives matter x1 (Alabaster 9999 in Temenos, Murky 10000 in Apollyon) with the zone Obtained line |
| 2 (improved tally) | Same | Matter x5, Obtained line, then zone text 7296 (Temenos) or 7304 (Apollyon) with params 28 and 0 |
| 3 (no unique data) | No event. Zone text 7325 (Temenos) or 7333 (Apollyon) | none |
| any, second Talk on an opened coffer | No event. One printed line `[synthetic provider] coffer already opened by this character` | none |

Text ids were decoded from the pinned zone dialog tables: Temenos `ROM3/2/47.DAT` (SHA-256 `21dda16c50203694d1da94aab68c0db6e0bb02f3c93f76c3dfeb7121ff132bcc`), Apollyon `ROM3/2/48.DAT` (SHA-256 `21ddee978ce31bf84de3ac8d5515c9f458ca448d5980fba59fddca6333dd1f78`).
7325: "Acquiring the requisite amount of unique data will unlock one Temenos Coffer in either the north, west, east, or central towers." 7296: "Notorious monster vanquishing information will affect Temenos Coffers in <n> [days/hours/hour or less] (Earth time)." 7333 and 7304 are the Apollyon counterparts.
Limit stated up front: the coffer events carry no text and no parameter (31-byte open-motion bodies). So the tally acts only through the server lines. Whether retail ties the open event to the same tally lines is not established.

### Setup

1. Before launching clients, `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-4y3c` (all fixtures stage). Restart the map once: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1 2>&1 | grep -i -E "error|Cannot open"`.
2. Both characters offline: `python3 scripts/synthetic_provider.py place <char> limbus-coffer-temenos-1029` (Temenos #3, zone 37, `-600 84 -106.5`, heading 64).
3. Clients per mixed2 section 3 steps 7 to 9. Item inventory: at least 3 free slots.

### GM lines

Every line is under 130 bytes. Pace at least 3 s apart. Each client types its own lines.

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| L1 | `!exec player:setLocalVar('synTally',1)` | 38 | Base tally |
| L2 | `!exec player:setLocalVar('synTally',2)` | 38 | Improved tally |
| L3 | `!exec player:setLocalVar('synTally',3)` | 38 | No unique data |
| L4 | `!exec player:setLocalVar('synReset',1)` | 38 | Reopen the next coffer you talk to |
| L5 | `!exec player:setLocalVar('synTally',0)` | 38 | Cleanup |
| L6 | `!zone 37` | 8 | Temenos |
| L7 | `!pos -600 84 -106.5 37 64` | 25 | Coffer #3 pose. Send a second in-zone `!pos` after L6 |
| L8 | `!pos -280 -162 -426.5 37 64` | 27 | Coffer #4 pose (second `!pos` after any cross-zone move) |
| L9 | `!zone 38` | 8 | Apollyon |
| L10 | `!pos -212 0 539.5 38 96` | 23 | Apollyon Coffer #1 pose |

### Blocks (zone 37 first, then zone 38)

| Block | Fixture and pose | Ordered inputs, both clients, same order | Capture | Expected reference result (to record; unobserved) | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | `limbus-coffer-temenos-1029`, Coffer #3 actor 16929364 (index 596), L7 | 1. L1. 2. Target the coffer, Talk once. 3. Wait 10 s. 4. Talk again. | 30 fps burst for 6 s at the first Talk, chat log, `xi.packets.last` for c2s 0x01A on the reference | Event 1029 starts with no dialog and plays the open motion. After the event ends, an Obtained line for Alabaster Matter x1 appears. The second Talk shows nothing in the reference and one printed synthetic line | 580: base-tally open and Obtained line; repeat Talk | L4 before A2 |
| A2 | Same coffer | 1. L2. 2. L4. 3. Talk once. 4. Read the log. | Chat log with the line text and parameter substitution of 7296 | Matter x5 Obtained line, then the 7296 line with "28 days" or the first list word | 580: improved tally lines and the days/hours word choice | L4 |
| A3 | Same coffer | 1. L3. 2. L4. 3. Talk once. | Chat log, burst for 6 s | One 7325 line in the message colour of the zone table, no event, no animation | 580: refusal line | L5 |
| A4 | `limbus-coffer-temenos-1030`, Coffer #4 actor 16929365 (index 597), L8 | Repeat A1 and A2 | As A1 and A2 | As A1 and A2 | 580: second Temenos coffer behaves as the first | L5 |
| A5 | `limbus-coffer-apollyon-124-127`, Apollyon Coffer #1 actor 16933563 (index 699), L9 then L10 | Repeat A1, A2, A3 in order with L1, L2, L3 and L4 between them | As A1 to A3 | Murky Matter x1 and x5, 7304 line, 7333 line | 580: Apollyon text table and matter item | L5, then `!zone 230` |

Pass rule: a row is `matched` when both clients show the same event start, animation, text and colour for each tally state. A difference gets a reason class (`needs-fix`, `intentional`, `undecided`).
Earlier pairs (w63, w5) scored the silent Talk with all-zero state and need no repeat.
Record for each block whether the Obtained line comes before or after the open motion ends in each client.

## 4. Part B: A.M.A.N. Trove (`kuluu-next-f6s0.27.22.2`)

Fixtures: `aman-trove-horlais-139`, `aman-trove-waughroon-144`, `aman-trove-balga-146`. Kind `content-overlay`. Fixture group: three fixtures, each with Mars and Venus battlefield scripts (24/25, 89/90, 120/121), the `Chest_OPlenty`, `Coffer_OPlenty` and `Terminal_Coffer` scripts of that zone. The Horlais fixture also holds the shared module `scripts/globals/aman_trove.lua` and the Ka-thwack skill script.
Source of the contract: [A.M.A.N. Trove research](aman-trove-research-20261202.md). Message ids and offsets come from the pinned zone dialog tables there. Upstream LSB scripts were staging hints only.
Rules in the overlay are probes: odds, loot items, timings and the gil amount are not retail values. GM variables force every random branch.

### Setup (once, after `lock acquire` and before the map restart)

1. Seed the rows the image lacks (the chest mobs are not among them: the image takes zone 139 mobs from `/server/data/zones/horlais_peak/mobs.yaml`). The fixture registry `sql_staging` lists three statements, the third clears the Rare flag of the orbs (B9 re-add). Snapshot `trove-chests` holds the result on the host that built it:
   - `python3 scripts/synthetic_provider.py sql "INSERT IGNORE INTO bcnm_records VALUES (24,139,'aman_trove_mars','nobody',0,1800),(25,139,'aman_trove_venus','nobody',0,1800),(89,144,'aman_trove_mars','nobody',0,1800),(90,144,'aman_trove_venus','nobody',0,1800),(120,146,'aman_trove_mars','nobody',0,1800),(121,146,'aman_trove_venus','nobody',0,1800)"`
   - `python3 scripts/synthetic_provider.py sql "INSERT IGNORE INTO mob_skills VALUES (4167,1798,'ka-thwack',0,0.0,14.0,2000,1000,3,4,0,0,0,0,0)"`
2. `docker compose -p xi-survey restart map`. Run `docker logs xi-survey-map-1 2>&1 | grep -i -E "aman|battlefield|lua|error"`. Expected: no Lua error naming a file in `aman-trove-*`. If the log names `bcnm_records`, record the table layout and stop part B (blocked: fixture).
3. Both characters level 99, `!additem 9275` and `!additem 9276` on each. Both enter zone 139 once; the reference enters first, so it takes area 1 and Kuluu takes area 2.
4. Area ids in Horlais (Mars): area 1 chests 17347035-044, Terminal Coffer 17347045; area 2 chests 17347046-055, coffer 17347056; area 3 chests 17347057-066, coffer 17347067. Venus: area 1 chests 17347068-077, coffer 17347078; area 2 chests 17347079-088, coffer 17347089; area 3 chests 17347090-099, coffer 17347100.
5. Expected client differences from the research (check source, they may have changed): Kuluu has no s2c 0x075 box, no s2c 0x038 `open`/`kesu` and drops dialog code `0E`. Record them as observed; do not skip the rows.

### GM lines

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| T1 | `!additem 9275` | 13 | Mars Orb |
| T2 | `!additem 9276` | 13 | Venus Orb |
| T3 | `!zone 139` | 9 | Horlais Peak |
| T4 | `!pos -500 158.29 -212.5 139 117` | 31 | Beside the entry circle. Adjust within 3 yalms; send a second in-zone `!pos` |
| T5 | `!exec player:setLocalVar('synTier',1)` | 37 | Next open announces tier N (set 1, 2, 3, 4 in turn: noise, thud, loud thud, impossible-to-gauge thud) |
| T6 | `!exec player:setLocalVar('synHint',1)` | 37 | After each open, send hint line 7994 + N - 1 (N 1 to 8) |
| T7 | `!exec player:setLocalVar('synUpgrade',4)` | 40 | On the next non-mimic open, a closed non-mimic chest changes look: 3 gold (model 969), 4 rainbow (model 2426) |
| T8 | `!exec player:getBattlefield():setLocalVar('MimicId',17347044)` | 61 | Area 1 Mars mimic (last chest). Use 17347055 for area 2 (T13), 17347077 and 17347088 for Venus (T18, T19) |
| T9 | `!exec player:setLocalVar('synGil',1)` | 36 | Coffer open pays the gil bonus with line 7993 |
| T10 | `!hp 0` | 5 | With the revealed mimic as the target: kills it, so the Terminal Coffer reappears |
| T11 | `!setbattlefieldtime 1` | 21 | Sets the limit to 1 minute: time-up path |
| T12 | `!exec player:setLocalVar('synTier',0)` | 37 | Cleanup |
| T14 | `!inject synthetic/limbus-timelimit-0x075.bin` | 44 | Fallback 0x075 box. First `render limbus-timelimit-0x075 --set "8:u32=<now-1009810800>" --name limbus-timelimit` |
| T15 | `!zone 144` | 9 | Waughroon Shrine |
| T16 | `!zone 146` | 9 | Balga's Dais |

Set `MimicId` after entry and before the first chest Talk. The default mimic is the first chest in the area list. Level-sync and party rules of the framework still apply.

### Blocks (each with the reference and Kuluu in the same order)

| Block | Fixture and pose | Ordered inputs | Capture | Expected reference result (to record; unobserved) | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| B1 | `aman-trove-horlais-139`, zone 139, T3, T4 | 1. T1. 2. Trade the Mars Orb to Burning Circle 17347120. 3. Read the menu. 4. Pick A.M.A.N. Trove (Mars). 5. Read the lines until the arena loads | Screenshot per prompt, chat log, packet log | Menu 7611 "Which battlefield will you enter?" with "None" first, then the Trove rows (a GM may see all rows). Lines 7548 "A crack has formed on the Mars Orb ..." then 7610 "Entering the battlefield for A.M.A.N. Trove (Mars)!" | 588: entry menu and entry lines for a fresh orb | Stay in the arena for B3 to B7 |
| B2 | Same, after B1 exit | 1. Leave (B8). 2. T3, T4. 3. Trade the same, now worn, Mars Orb again. | Chat log | Line 7547 "There is a crack in the Mars Orb. It no longer contains a monster." and no menu | 588: cracked orb line | none |
| B3 | In the arena after B1 | 1. Check the countdown box at once. 2. If absent in both, T14 once. 3. Wait 30 s and capture again | Screenshot at t0, t0+30 s | A countdown box near 30:00 that ticks. Note the format `%d:%02d` | 588: 30-minute time-limit box | none |
| B4 | In the arena, a closed chest next to the player | 1. T5 with N = 1. 2. Target the chest, Talk. 3. Capture 20 s. Repeat for N = 2, 3, 4 on later chests | 30 fps burst, chat log with colour, packet log (c2s 0x01A, s2c 0x038, 0x02A) | The chest plays the open glow. Each member of the arena gets one tier line (7992, 7991, 7990, 7989) in log mode 121. The chest vanishes about 15 s later, despawns at 18 s | 589: chest open animation and arena-wide tier line; tier-line colour for four sizes; opened chests vanish | T12 |
| B5 | Same | 1. T6 with N = 1 to 8 (one per chest). 2. Read each hint line after the tier line | Chat log | Hint lines 7994 to 8001 in order | 589: remaining-outcome hint lines | `synHint` 0 |
| B6 | Same, chests left | 1. T7 with value 3 before an open, open a chest, watch another chest. 2. T7 with value 4, repeat | 30 fps burst, entity update log | A closed chest swaps to the gold (969) or rainbow (2426) look in place | 589: final chest changes to the metal or rainbow look | `synUpgrade` 0 |
| B7 | Fresh Mars area | 1. T8 (area 1) or T13 (area 2). 2. Talk to the mimic chest. 3. Capture 15 s | Burst, chat log, target window, nameplate | The chest turns into the mimic (model 258), other chests vanish after 3 s, the Terminal Coffer hides, the mimic readies Ka-thwack and engages | 589: mimic reveal, Ka-thwack and engagement | Kill via B8 |
| B8 | Same | 1. T10 on the mimic. 2. Wait for the coffer. 3. T9, T5 with N = 4, Talk the Terminal Coffer. 4. Read the pool window, Obtained lines and the 7993 line. 5. Wait 4 s and read the win events and exit | Burst, pool window, chat log | The coffer reappears, opens with the open glow, tier line, items enter the treasure pool best tier first, gil bonus line 7993 with 5000000 and no prompt, then the win cutscene about 4 s later and the exit | 589: Terminal Coffer open, pool order, gil bonus line; 588: win exit | none |
| B9 | New arena | 1. Enter again with a fresh Mars Orb. 2. Wait to the 5 minute mark, do nothing. 3. T11 | Chat log, packet log | At 1 minute, a time-up line (TIME_IN_THE_BATTLEFIELD_IS_UP 7237 per the image IDs) and the expulsion | 588: time-up expulsion | none |
| B10 | New arena | 1. Talk to an exit Burning Circle (17347121-123). 2. Answer No, then Yes | Screenshot per prompt | Event 32003 "Leave the battlefield?" with a two-row choice. Yes leaves | 588: exit circle prompt and Yes exit | none |
| B11 | Venus, zone 139 | 1. T2, repeat B1 with the Venus row. 2. T18, T9, then repeat B4 and B7 | As B1, B4 and B7 | Venus entry line 7610 names "A.M.A.N. Trove (Venus)". The mimic uses model 259 | 588: Venus entry; 589: Venus mimic look | none |
| B12 | `aman-trove-waughroon-144`, T15, then pose beside circle 17367784 | 1. T1. 2. Trade the Mars Orb. 3. Read the menu rows | Screenshot | The Trove rows at indices 25 and 26 | 588: entry menu rows in Waughroon Shrine | none |
| B13 | `aman-trove-balga-146`, T16, then pose beside circle 17375822 | Same as B12 | Screenshot | The Trove rows at indices 24 and 25 | 588: entry menu rows in Balga's Dais | none |

Row names to put on the scorecard (family `content`), from the research doc "Proposed rows": entry menu Mars and Venus rows; entry lines (fresh and cracked orb); 30-minute time-limit box; exit circle prompt and Yes exit; chest open animation and arena-wide tier line; tier-line colour for four sizes; final chest look; vanish; mimic reveal; Terminal Coffer pool; gil bonus line; hint lines; win exit; time-up. The size sound row needs reference audio capture and stays open.

### Failure branches to record

- Entry menu shows no Trove row: read the map log for `bcnm_records` and battlefield load errors. The fallback is the existing tier-line fixture `aman-trove-tier-lines-139` for the text half only.
- Chest Talk does nothing: the image may not call `onTrigger` for this mob script. Record the log and stop B4 to B9 as blocked: fixture, with the log line.
- No Ka-thwack action: check the `mob_skills` row and that the map was restarted after the insert.
- Mimic death hides the coffer: `!hp 0` needs the mimic as target; use `!exec` on the mimic id with `setHP(0)` if not.

## 5. Order, cost and cleanup

Run order: part A in zones 37 and 38 (about 40 minutes), then part B. Part B takes about 90 minutes: B1 to B3 first (one arena), B4 to B8 in the same arena, B9 and B10 in a fresh arena, then B11 to B13.
Cleanup: send L5 and T12 on both characters, clear `synHint`, `synUpgrade` and `synGil`. `lock release` resets the database (the two SQL inserts and all matter and orb items) and removes the staged overlays. Then follow mixed2 section 9.
Do not run the Trove blocks if the first map-log check shows a Lua error in the fixture files; fix the Lua offline and record the error with the Bead.
