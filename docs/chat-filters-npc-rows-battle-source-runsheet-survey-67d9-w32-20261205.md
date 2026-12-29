# Chat Filters NPC rows 42-45: battle-line source and runsheet (kuluu-next-ij6n)

Author: survey-67d9-w32, 2026-12-05. Code-only research. No client, server or lease was used. Nothing here was run live.
Serves gap: "Config > Chat Filters: allies rows 24-29, NPC rows 42-45 and Campaign-Related Data suppress their lines" (owner kuluu-next-1yjl.20).
This sheet replaces "Phase N" of `docs/chat-filters-alliance-npc-runsheet-survey-67d9-w31-20261205.md`. That sheet's other phases still apply.
Pins: reference `4cb22de1` (build 2026-11-02, `FFXiMain.unpacked.dll` sha256 `9ffe724c…`), game `30261102_0`, baseline profile; LSB `73e01519`.
Row numbers and bits follow `docs/chat-filter-option-words.md`.

## What the reference files under rows 42-45

Source: a static reading of the pinned recompilation and the data tables of `FFXiMain.unpacked.dll`. It is unobserved; the live run below must confirm it.
Function names are the recomp's generated names. They locate evidence only. No recomp code is copied into Kuluu.

### Actor kind (the relation rule)

The battle-line filter (`f_100ade80`) takes a message id, reads a category byte from a 1024-entry table (`0x1035ce48`), and tests one filter bit.
The bit comes from one of 11 key tables. The relation classifier (`f_100ad950`/`f_100ad970`) picks the table, first match wins:

| Table | Relation | Rows |
| --- | --- | --- |
| 0, 1 | actor or target is you or your pet | self rows |
| 2, 3 | actor or target is a party member or a party member's pet | party rows |
| 4, 5 | actor or target is an alliance member | allies rows 24-29 |
| 6, 7 | actor or target is a mob claimed by your party (or by you) | foe rows |
| 8, 9 | actor or target is a PC (entity id high byte 0) | others' rows |
| 10 | none of the above, or an entity is missing from the client entity table | NPC rows 42-45 |

Pet rule (second static reading of `f_100ad970`, implement-2d89-w47, 2026-12-28; unobserved):

- "Your pet" is the non-PC entity at the pet index of your own entity record. The entity kind is not tested, so a charmed monster counts.
- "A member's pet" is the non-PC entity at the pet index of a party or alliance member's entity record. Both tables 2/3 and 4/5 test it.
- A member whose actor side matches wins over a member on the target side.
- The member-pet test also reads a flag (member entity `+0x12c` bit 22) whose meaning is unknown.
- Tables 6/7 have a second entry condition on your own entity record (`+0x18c` set and `+0x130` bit 25 clear). Its meaning is unknown.

So an NPC line has a non-PC actor (mob, pet, trust or dynamic entity) and a non-PC target, with no link to the observer.
Neither side may be the observer, the observer's party or alliance (or their pets), or a mob claimed by them.
Mob versus mob, an unpartied trust or pet versus an unclaimed mob, and a mob on itself all qualify.

### Chat modes

The mode selector (`f_1009e700`) has one mode table per relation: actor you, target you, actor party, target party, actor alliance, target alliance, other.
NPC lines use the "other" table, as others' lines do. So the mode alone cannot tell row 38 (attacks by others) from row 44 (attacks by NPCs).

| Row | Bit | Mode | Message ids (examples) |
| --- | --- | --- | --- |
| 42 NPC actions started | B25 | 52 | 3, 327, 716 ("starts casting") |
|  |  | 90 | 28 |
|  |  | 110 | 43 ("readies"), 326, 675 |
| 43 NPC effects | B10 | 43 | 7, 24, 25, 26, 102, 103 (recovery) |
|  |  | 64 | 64, 82, 83, 93, 230, 266 |
|  |  | 65 | 113, 119, 136 |
|  |  | 91 | 23, 350 |
|  |  | 92 | 401 |
|  |  | 111 | 100, 101, 186, 194, 241 ("gains the effect") |
|  |  | 112 | 127, 231, 242, 277 ("is <status>") |
|  |  | 191 | 203-206, 531 |
| 44 NPC attacks | B11 | 40 | 1, 2, 33, 44, 67, 77, 110, 157, 185, 252, 264, 352, 353, 576, 577 |
|  |  | 41 | 14, 535, 592 |
|  |  | 42 | 152, 161, 187, 225 |
|  |  | 43 | 132, 383, 606, 781 |
| 45 NPC missed | B12 | 41 | 15, 30, 31, 32, 63, 69, 70, 354 |
|  |  | 69 | 75, 76, 85, 86, 114, 156, 189 |
|  |  | 114 | 137, 139, 153, 158, 188, 221, 282, 324 |

Cross-checks with earlier observations: message 1 gives mode 40 and message 15 gives mode 41 (others' melee, observed 40/41). Message 43 gives mode 110 (foe readies, observed 110).

### Kuluu consequence

`kuluu-render/src/chat_filter.rs` maps only modes to rows and does not consume rows 42-45.
A Kuluu fix must class each battle line by actor and target relation, as above, before it tests the row bit. Mode alone is not enough.

## Why earlier attempts gave no NPC line

- Mob versus mob (p71, brrx N1): both mobs had the same allegiance. The LSB mob controller drops a target of its own allegiance (`TryDeaggro`), so no fight started.
- Carbuncle (N2): the pet did not engage.
- Trust Shantotto (p68): the trust was in the observer's own party, so its lines are party rows. It also did not fight.
- The held mob was invisible: it had no model.

## Battle source: `!synnpcfight`

Fixture `npc-battle-lines-synnpcfight` in `scripts/synthetic-provider/registry.json`. Overlay `scripts/synthetic-provider/fixtures/npc-battle-lines-synnpcfight/synnpcfight.lua`, mounted as GM command `synnpcfight` (permission 4).
It follows the LSB garrison route (`scripts/globals/garrison.lua`): dynamic MOB entities from `mob_groups` groupid 1 in zone 210 (GM_HOME), fought through `addEnmity`.

- `!synnpcfight hold` inserts two masterless combatants east of the GM, 1.5 yalms apart. Both are passive, unkillable and cannot move.
  - Synth_Soldier, 8 yalms east: allegiance PLAYER, a garrison PC look.
  - Synth_Funguar, 9.5 yalms east: allegiance MOB, model 376 (Forest Funguar), skill list 116.
- `!synnpcfight fight` gives each enmity for the other and engages both. They auto-attack.
- `!synnpcfight skill 308` makes the Funguar use Frogkick on the Soldier. `309` is Spore. Add `ally` to make the Soldier use it on the Funguar.
- `!synnpcfight off` despawns both.

The allegiances differ, so neither combatant drops its target. Neither is a PC, a party member or a pet.
LSB claims a mob only for a PC attacker or a PC's pet, so the Funguar stays unclaimed. Every observer files the lines under table 10.
Lines this source gives, with the expected row:

| Stimulus | Message | Line | Row, mode |
| --- | --- | --- | --- |
| melee hit | 1 | "Synth Soldier hits Synth Funguar for N points of damage." | 44, 40 |
| melee critical | 67 | "... scores a critical hit!" | 44, 40 |
| melee miss | 15 | "Synth Soldier misses Synth Funguar." | 45, 41 |
| skill readies | 43 | "Synth Funguar readies Frogkick." | 42, 110 |
| Frogkick hit | 185 | "... Synth Soldier takes N points of damage." | 44, 40 |
| skill miss | 188 | "... but misses Synth Soldier." | 45, 114 |
| Spore lands | 242 | "... Synth Soldier is paralyzed." | 43, 112 |
| Spore no effect | 189 | "... No effect on Synth Soldier." | 45, 69 |

The Garrison job (WAR) has no MP. So this source gives no "starts casting" line (row 42, mode 52). Row 42 uses the "readies" line.

## Live run

Lock-server work on a local slot only. Never on xi-trial. Two observers: R (reference) and K (Kuluu). No partners and no party are needed.

1. Capacity and reservation as in `.agents/skills/bead-cycle/references/environment.md`. Then hold the pair: `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-ij6n`.
2. `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-ij6n`. Record slot N, ports and host. The acquire stages every registry overlay, so `synnpcfight` loads at map start.
3. GM level: `local N sql "select charname,gmlevel from chars where charname in ('<R char>','<K char>')"`. If a level is below 4, set it to 5 before login.
4. Credentials with `local N creds`. Launch R and K as in the r22 sheet "Fixture" steps 4 and 5. Use Kuluu minimal-ui with `--chat-keep-visible` and `FFXI_AGENT_LISTEN`.
5. Position. Stage both observers by `UPDATE chars SET pos_zone=100,pos_x=147,pos_y=-49.7,pos_z=116 WHERE charid IN (...)` through `local N sql` before launch. Never use `!pos` to change zone. Both observers stay unpartied.
   Set `XI_CONTROL_PORT` to the leased `reference-port` for the reference launch and for `pair_drive.py --ref-port`.
6. Esc out of Config before testing. The reference applies a Chat Filters row to new lines only after you leave every Config level (four Esc presses); a pass taken with the menu open shows every line and is void. Do this after each toggle.
   Chat Filters: every row OFF on R and K. Capture rows 42-45 on both.
7. From R only, 3 s apart: `!synnpcfight hold`. Capture R and K: both combatants are visible, 8-10 yalms east.
   If the reply says `insertDynamicEntity returned nil`, check `local N sql "select * from mob_groups where groupid=1 and zoneid=210"`.
8. Baseline pass (rows OFF): `!synnpcfight fight`. Watch 30 s. Then `!synnpcfight skill 308`, wait 10 s, then `!synnpcfight skill 309`, wait 10 s.
   Capture the chat on R and K. Record each line, its message class and its mode on R (reference chat trace).
9. ON pass: rows 42-45 ON together on R and K. Repeat step 8 (the fight continues; send only the skill lines again). Record which classes are hidden.
10. Single-row passes: one row ON at a time (42, then 43, 44, 45). Send `skill 308` and `skill 309` and watch 20 s of melee each. Record which classes each row hides.
11. Control: rows 42-45 OFF, rows 36-39 ON. NPC lines must stay visible. This tests the relation rule, because both row sets share modes.
12. Cleanup: `!synnpcfight off`. Rows back OFF on R and K; capture the page. `/shutdown` R and K, then wait 90 s before any relogin.
13. `local N lock release`, `python3 scripts/lease.py release --all`, `python3 scripts/host_capacity.py release --actor <actor>`.

## Evidence and scoring

- File: `docs/config-chat-filters-npc-rows-paired-observations-<actor>-<date>.json`.
- Per row: stimulus, line text, message id and mode on R, Kuluu screenshot path, OFF and ON result, verdict (`matched`, `different`, `no line to filter`).
- Also record the slot, host and executable hashes. Mark both combatants `synthetic provider (not LSB-produced behaviour)`.
- Expected Kuluu result: rows 42-45 hide nothing, because Kuluu does not consume them. That is `different` with reason class `needs-fix`.
- The coordinator scores. A row with no observed line is `unobserved`, not `matched`.

## Open points for the live run

- Untried live: whether the Soldier auto-attacks with `NO_MOVE` at 1.5 yalms. If not, send `!synnpcfight skill 308 ally` for Soldier lines.
- If the reference files a line under rows 38-41 instead of 42-45, record it. That refutes the relation rule above.
- If `mob:spawn()` resets the Funguar skill list, the Funguar uses no TP move by itself. The `skill` subcommand does not depend on the list.

## Run notes (survey-67d9-p75, 2026-12-05, kuluu-next-brrx)

- Row 43 proven. Use a fresh cycle (`off`, `hold`, `fight`, wait 10 s, `skill 309`) so the Soldier is not already paralysed. With row 43 ON the mode 112 line is hidden and a second Spore prints mode 69 "No effect", which shows the status landed. Evidence: `docs/config-chat-filters-alliance-row43-paired-observations-survey-67d9-p75-20261205.json`.
- A Spore sent during `hold` (before `fight`) paralyses the Soldier silently and later Spores print only "No effect".
- Reference menu route: `numpad-` twice, Enter (Config), Enter (Chat Filters); the cursor is remembered, so check it with a capture first. Kuluu keeps its own page and list cursor: capture after each step.
