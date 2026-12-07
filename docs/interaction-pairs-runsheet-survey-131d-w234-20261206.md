# Run sheet: unobserved interaction pairs .72.5, .72.6, .72.8

Author: survey-131d-w234, 2026-12-06. File-only preparation. No client, server, lease or lock was used. Nothing here was run.
Beads: kuluu-next-f6s0.72.5, .72.6, .72.8 (parent kuluu-next-f6s0.72). Fixture group `interaction-pairs`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Method: [verify](../.agents/skills/verify/SKILL.md), [bead-cycle](../.agents/skills/bead-cycle/SKILL.md) (Shared resources, Closing gaps). Base recipe, launch lines, lease and cleanup: [interaction-pairs-runsheet-20261205.md](interaction-pairs-runsheet-20261205.md). This sheet adds only the remaining branches.
Label every result `synthetic provider (not LSB-produced behaviour)` where a GM line staged the state. Scorer: the coordinator. A closed Bead does not match a row.

Scripts (JSON lines for `pair_drive.py script FILE`, `OUT` in every `capture` is a placeholder: replace it with an absolute directory before the run, for example `sed 's#"OUT"#"/abs/dir"#'`):

| Pair | Script |
| --- | --- |
| .72.5 | [interaction-pairs-72-5-event-choice-chat.jsonl](runsheet-scripts/interaction-pairs-72-5-event-choice-chat.jsonl) |
| .72.6 | [interaction-pairs-72-6-full-bag-pool.jsonl](runsheet-scripts/interaction-pairs-72-6-full-bag-pool.jsonl) |
| .72.8 | [interaction-pairs-72-8-shop-range-attack.jsonl](runsheet-scripts/interaction-pairs-72-8-shop-range-attack.jsonl) |

Offline check (pair_drive has none of its own): `python3 scripts/check_pair_script.py docs/runsheet-scripts/*.jsonl`. It parses every step, resolves each key on both sides, compiles wait and compare paths and checks GM line length. Result after the w235 corrections: 82, 74 and 123 steps, 0 problems. The check flags `player.zone`, `player.pos` and `chat_log`, which do not exist live. It does not prove the other live state paths exist.

## Corrections from the w235 run

Survey survey-131d-w235 ran corrected copies under `build/survey-131d-w235/`. The scripts above now match them. `OUT` stays a placeholder.

- Ref zone is `zone.id`; Kuluu zone is `zone_id`. `player.zone` does not exist.
- Ref position is `player.position`; Kuluu position is `published_self_pose.pos`. `player.pos` does not exist.
- Kuluu chat is read from the agent event stream. No `chat_log` key-drive query exists.
- Keep 2 s between GM lines.
- `!gotoid` lands at distance 0 from the target. Walk out to the range edge before reading distance.
- The reference refuses GM lines while K.O. Raise through the Kuluu client with `!raise`.
- `.72.6` has no w235 copy. Its script has none of the flagged paths, so it is unchanged.

## Summary

| Bead | Class | Server | Fixture | Already paired (do not repeat) | Left to observe |
| --- | --- | --- | --- | --- | --- |
| .72.5 | shared-server | `xi-trial`, leased pair | Zone 231, `!cs 862` Explorer Moogle choice menu | dialogue (`!cs 1`, zone 231), cutscene stage (`!cs 155`, zone 80), chat line open before the event: matched. Choice menu with `/`: different, `.72.13` | Enter-opened line and real send over the choice menu, Escape alone, a real slash command, second `!cs` after a finished event |
| .72.6 | mixed: parts 1, 3, 4, 5 shared; part 2 lock | Parts 1, 3, 4, 5: `xi-trial` party of reference leader and Kuluu member. Part 2: local slot | Zone 100, Bronze Cap 12448, Onion Sword 16534 filler, held Forest Funguar 17187262 | `!addtreasure` pool: Cast Lot refused full-bag (colour differs, `0x8c.2`), full-bag winner lost item (matched), free-slot control (docs/multi-client-followup-paired-observations-20261128.json) | Real mob drop into the pool, pool timeout with full bags, 11th item in a 10-slot pool, solo direct award with a full bag |
| .72.8 | parts 1, 2 shared; parts 3, 4, 5 lock | Parts 1, 2: `xi-trial`. Parts 3, 4, 5: local slot (NPC move and level change are world state) | Zone 231, Arlenne 17723446 index 54, `!synaggro` | Shop range loss, shop attacked (0 damage), trade attacked (`.72.8.1`): matched. Walk input with shop open: different, `.72.12` | Exact range threshold, Buy list two levels at range loss, NPC moved away, hits that do damage, K.O. with shop open |

Because parts 3 to 5 of .72.8 and part 2 of .72.6 need a local slot, run the whole sheet on one ephemeral slot in one fixture hold (setup of the base sheet). If only `xi-trial` is free, run the shared parts and leave the lock parts open. Never use `xi-trial` for `!synaggro`, NPC moves or level changes.
Second pair: not needed. .72.6 is a party of two with one reference and one Kuluu character, as in the 8409 trial. .72.5 and .72.8 use one pair.

Run order in one hold: .72.5 (zone 231, shared), .72.8 parts 1 to 5 (zone 231), then `!zone 100`, .72.6 parts 1, 3, 4, 5, then part 2 last (kills a mob; `leave party` for part 5 comes before part 2, rejoin for part 2).

## kuluu-next-f6s0.72.5: chat input and log controls during an event cutscene

Remaining gap: the choice-menu branch. In p24 the reference opened the chat line over the choice menu with `/`; Kuluu consumed every key and Enter picked Nowhere. That is `.72.13`. This script re-runs the branch with more inputs so one fixed Kuluu build can be scored at once.
Event id: the earlier note "no event id known" is resolved: `!cs 862` in Northern San d'Oria (Explorer Moogle): one dialogue page, then choice `Teleport to where? (Cost: 300 gil.)`, rows Nowhere, San d'Oria, Bastok. Evidence: (docs/interaction-pairs-residuals-survey-67d9-p24-20261205.json block G5_event_choice_menu). Never select a teleport row: it costs 300 gil and moves the character.

Inputs (script):
1. Trial A: `!cs 862`, Enter past the page, choice menu shown (reference `menu==query`, golden `w234-evchoice-menu-open`). `/`, typed `s hello`, Enter. Record chat_input, whether `hello` appears as a say line (mode, text), the menu after.
2. Trial B: PageUp, PageDown, menu key, then Escape with no line open. Record whether the choice stays, whether Escape cancels the event or picks a row, then Enter on Nowhere.
3. Trial C: `/time` through the line over the choice menu (a real command). Record the answer line.
4. Trial D (p17 lead): a second `!cs 862` after the event ended. In p17 Kuluu ignored a second `!cs` until a zone change. Run it on Kuluu with the same account state; record whether the event starts.

Compare steps: `compare` of `menu`, `chat_input`, `chat[-1].text` after A. `golden` records the reference choice-menu state; with only Kuluu attached it checks Kuluu against the record.
Expected reference behaviour (observed, p24): `/` opens the line over the choice menu, page keys and the menu key change nothing, Escape closes the typed text, Enter closes the empty line, the choice stays, the event is not cancelled, no `hello` line. Not yet observed: Enter-open, a sent say line, Escape with no line, `/time`. The recomp source was not read in this pass (see open questions).
Expected Kuluu state today: differs (`.72.13` open). After a fix the row should match; until then record the difference again and do not re-file.
Scenario text to score: "Interaction pair: chat entry, sent line, log scroll and menu keys during a playable event (inputs consumed and cancel binding)". Rows: new rows under `chat`, linked to `chat: Interaction pair: chat entry, log scroll, menu key and Escape during an event choice menu`.

## kuluu-next-f6s0.72.6: inventory full when a treasure pool item is won or lotted

The scored gap already covers `!addtreasure` pool items with a full bag. Left: paths that differ in how the item arrives or leaves. Each part ends with the pool window, the chat lines in order (mode and colour), the bag counts and where the item went.
Setup (both sides, party of reference leader and Kuluu member): `!setbag 35`, five `!additem 16534` each, so the bags are 36 of 36. Party formed with `/pcmd add` (slash_line) and accepted, the same as the 8409 trial. Chars-before and restore as in the base sheet.
Parts:
- Part 1, pool item with both bags full (shared). `!addtreasure 12448` from the leader. Record the `Find`/pool lines, the pool window. Lot from the reference, pass from Kuluu, then swap roles. This repeats the matched control once so the later parts have a same-session baseline. Skip the lot if time is short.
- Part 3, pool timeout (shared). Leave both bags full and undecided. Wait about 330 s (limit unmeasured, see questions). Record the line when the timer ends, whether the item is lost or awarded, and whether the window closes.
- Part 4, pool overflow (shared). Add 11 Bronze Caps without a decision. Record the pool row count (reference declares 10 rows in the `loot` menu record, see docs/feature-census-treasure.json), the 11th item's line, and which row is displaced.
- Part 5, solo direct award (shared). Both leave the party (`/pcmd leave`, slash_line), bags full, then `!exec player:addTreasure(12448)`. The GM note says a solo character gets the item at once with no pool. With no free slot the line is not recorded. Record it.
- Part 2, real mob drop (lock slot, last). Mob drop path differs from `!addtreasure`: server awards through the kill. Seed on the slot first:
  `python3 scripts/synthetic_provider.py local N sql "SHOW COLUMNS FROM mob_droplist"` and then an INSERT with dropId 990100, itemId 12448 and an item rate of 1000 using the column names it prints (not verified here). Spawn `!spawnmob 17187262`, wait 8 s, set `setDropID(990100)` and NO_MOVE (one `!exec` under 115 bytes, in the script), `setHP(5)`, then kill by a normal attack from the reference leader (control `target {index:446}`, `/attack <t>`) with both bags full. Repeat with the Kuluu member as killer. Record the defeat line, `Find` line, the pool packet effect (window), and the lot refusal.
  `setHP(0)` from a GM line has no killer and may skip drops; use a real attack.
Server class: parts 1, 3, 4, 5 touch only the own party and use the shared `xi-trial` (the 8409 trial did). Part 2 adds a mob and a droplist row: lock-server.
Compare steps: `golden w234-pool-window-open` after part 1; per part read `chat[-1].text`, `chat[-2].text` and `menu` on both sides; captures named `P1..P5`.
Expected reference behaviour from recorded evidence: Cast Lot with a full bag prints `You cannot cast lots. Your inventory is full.` (mode 123, pink) and sends no lot; a full-bag winner prints `You do not meet the requirements to obtain the bronze cap.` and `Bronze cap lost.` (mode 121); the pool empties and the window closes. Parts 2 to 5 have no reference record yet.
Related: `kuluu-next-0x8c.2` (colours), `kuluu-next-f6s0.24.1.2` (Mog House storage with a full destination; a different surface and not covered here), `kuluu-next-f6s0.26.4` (closed owner of the scored rows).

## kuluu-next-f6s0.72.8: shop or trade window open when the NPC or partner leaves range or the player is attacked

Already paired: shop range loss (setPos 12 yalms away: both close, no line), shop attacked with a Goblin Digger from `!synaggro` (window stays open, 0 damage), trade attacked (`.72.8.1`, windows stay open). Player-trade partner range loss stays in gap `18or`. Walk input with the shop open is `.72.12` (Kuluu cannot walk).
Fixture: zone 231, `!gotoid 17723446` (Arlenne, about 5.9 yalms), shop opened by control `target {index:54}` then Enter on the reference and agent `talk` id 17723446 index 54 on Kuluu. Wall 2 yalms behind the p24 spot: walk with `numpad8`.
Parts:
- Part 1, range threshold (shared, reference only). Open the shop and tap `numpad8` 0.4 s eight times, reading `player.pos`, `entities[name=Arlenne].pos` and `menu` after each. p24 bracketed the close between 5.9 and about 8 yalms. The exact distance feeds the `.72.12` acceptance test. Kuluu half waits for `.72.12`; change `"side":"ref"` to both afterwards.
- Part 2, Buy list (two levels) then walk out (shared, reference only until `.72.12`). Record whether both levels close, the cursor and where focus returns.
- Part 3, NPC leaves the player (lock slot). `!exec` moves Arlenne 14 yalms along x with the shop open, then back. This is the literal "NPC leaves range" branch; every earlier trial moved the player. Risk: the setPos may not reach clients until an entity update (see questions). Restore the position in the script, and in the cleanup compare with the first `entities` read.
- Part 4, hits that do damage (lock slot). The Goblin Digger did 0 damage to level 99. `!setplayerlevel 1` then `!synaggro`, shop open, `!synaggro release`. Record window, input_mode, HP, lines. Restore job and level from chars-before.
- Part 5, K.O. with the shop open (lock slot). `!exec player:setHP(0)`. Check `kuluu-next-f6s0.72.7` evidence first. If it has a shop-open K.O. row, skip part 5.
Server class: parts 1, 2 shared (own character walks). Parts 3, 4, 5 lock (NPC move affects all players in the zone, level change and the mob need a slot).
Expected reference behaviour: range close with no line and about 3 yalms of walking after the shop opens (p24); other parts unobserved.
Scenario text: "Interaction pair: NPC shop window, or a player trade, open when the player walks out of range or is attacked (forced close, line and world return)". New rows under `vendor`.

## Evidence JSON

`docs/interaction-pairs-paired-observations-survey-<actor>-<date>.json`, same layout as the p12 file: identity (host, slot, ports, pins, Kuluu commit and sha, effective settings, pair), per-part results with state paths, absolute frame paths, chat lines, GM answers, timings labelled `indicative` under 25 fps, verdicts (matched, intentionally different, failed, unverified), reason class on differences, cause for anything not run. No matched ratio.

## Open questions

1. Recomp: no generated C was read in this pass. Candidates for static evidence (read, never copy): the forced-close distance of the shop window and whether range is checked per frame or per position update (decides `.72.12`); the pool item limit, pool timer and the full-bag branch for 0xD3 results (decides `.72.6` parts 3 and 4); the chat line focus rules over a choice menu (decides `.72.5`). Treat these as follow-up evidence tasks.
2. The chat-opening key beyond `/`: the sheet assumes `/`; whether plain Enter opens the line in the reference baseline layout is unobserved. Trial A could add an Enter-open variant after one reference probe.
3. The pool item time limit. The census has no measured value; part 3 waits 330 s and is `optional` in the script. If the pool has not ended by then, extend or record `timeout not reached`.
4. The droplist SQL columns. `mob_droplist` column names are unverified; read them on the slot first. Whether a dynamic or GM-set drop id runs the drop code on a normal kill is unknown; fall back to the Funguar stock drop table and a stackable-free 36/36 bag.
5. `NPC:setPos` may not refresh the client without an update call; if the NPC does not visibly move, use `!exec GetNPCByID(17723446):setPos(...)` then `:updateNPCHideTime(0)` or give up part 3 and record the cause.
6. Kuluu cannot read `menu==query`; its choice menu reads `input_mode dialog`. Scripts use frames at those points, so a worker must read the frames before scoring.
7. `compare` on `chat[-1].text` needs both sides to expose the last chat line; the earlier workers read chat through the agent event stream on Kuluu. If `pair_state` lacks it, use the chat log capture.
