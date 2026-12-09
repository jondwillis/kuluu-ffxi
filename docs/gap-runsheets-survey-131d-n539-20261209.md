# Run sheets for three reachable census gaps

Author: survey-131d-n539, 2026-12-09. File-only preparation. Nothing here was run. No client, lease, server or character was used.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Every result carries the label `synthetic provider (not LSB-produced behaviour)` where an overlay is used.
Scorer: the coordinator. Do not edit the scorecard or the gap file from a run. Write results to a new `docs/<topic>-survey-<worker>-<date>.json`.
Reference code is evidence of triggers only. Nothing in this sheet is copied from recomp output.

Common set-up for all three sections:

- Use an ephemeral local server: `python3 scripts/synthetic_provider.py local any lock acquire --note <bead>`. It prints the slot and the `--server-ports` values. Release it with `local N lock release`.
  Reason: each fixture below changes character rows, zones or player local variables, and Zurim changes inventory. None may run on `xi-trial`.
- Reserve two accounts (one reference, one Kuluu) and a host reservation. Launch with `scripts/run-reference.py` and `scripts/run-client.py`, baseline profile, as in the verify skill. Pass `--ref-port`, `--agent` and `--key-drive` to `pair_drive.py`.
- Snapshot, then restore by UPDATE. Before any change, save a diff base for both characters:
  `python3 scripts/synthetic_provider.py local N sql "<SELECT ...>"` into `build/<worker>/save-<table>-<char>.tsv` (not tracked) for each table named in the section.
  After the run, log both clients out, write the saved values back with `local N sql "UPDATE ..."`, re-read, and diff against the saved files. Zero diff is the stop condition for cleanup.
  `local N snapshot save <name>` is a separate speed-up for later holds; it is not the restore.
- A killed client's logout can overwrite `!pos`. If the next login is refused (lobby 201), wait 100 s, `UPDATE char_flags SET disconnecting = 0` for the character, then `!pos` again.
- Wait for ports and processes with `scripts/wait_for.py --timeout S`. Do not write sleep loops. Never `pkill -f`; end clients by PID.
- Paired inputs are sent through `pair_drive.py`. Where a step says "gate", wait on a state predicate (menu path or chat line) before the next key. A blind key burst caused the Kuluu input drift seen in w474 and w533.

## 1. Event opcode 0x33 clear branch, zone 143 event 60

Gap (scenario text): `npc: Event actor opcodes 0x33 and 0x94 set +0x120 bit 0x200000 and +0x12C bit 0x20000 as in the reference`. Owner Bead `kuluu-next-f6s0.67`.
Evidence read: `docs/event-op-33-94-flags-survey-131d-w527-20261209.json` (clear branch not scored), `docs/event-vm-opcodes-remaining-runsheet-survey-67d9-w45-20261206.md` section 2 (event actors 6, 8 and 17 appear, no slot shows `event_bit`, the addressed actor was not identified), and fixture `event-vm-renderflag-ev60-z143` in `scripts/synthetic-provider/registry.json`.
The census state asks for either a witness that starts with the bit set, or a confirmed reference run of event 60 so a no-change can be scored.

### Fixture

| Item | Value |
| --- | --- |
| Zone | 143 |
| Position | `!pos 0 0 0 143` is not known to be a safe spot. Use the post-`!zone 143` arrival point; read it with `pair_drive.py state --path player` on both sides before `!cs`. |
| Event line | `!cs 60` (LSB `player:startEvent`, no overlay, no packet) |
| Server | Ephemeral local server. The event needs a fresh session and a 12 s wait after both zone-ins, and `!zone` changes zone state. |
| Character staging | None to the database. Both characters stay at their current rows. Save and restore `chars` (`pos_zone`, `pos_x`, `pos_y`, `pos_z`, `pos_rot`) and `char_flags.disconnecting` for both. Fresh login of both clients before the first `!zone` (the fixture says `fresh_session`). |
| Reference build | `build/reference-november` through `--reference-root`, baseline profile, as in w527. |
| Kuluu build | `target/debug/kuluu` dated after 2026-12-09 11:00 with the flag readback of w527. |

### Plan

Two legs. Leg A confirms that the reference runs event 60 and finds the addressed actor. Leg B only runs if leg A finds a slot that is set before the clear.

Leg A, reference only, no pair needed (`--side ref`):

1. `!zone 143`, wait 12 s. Sample all loaded slots: `python3 scripts/reference_readback.py --port <ref> --actor-flags` (omit `--index` to read every slot; repeat with `--index N` per slot if the tool needs one).
   Record `+0x120`, `+0x124`, `+0x12C` per slot as the pre-event baseline.
2. `!cs 60`. Sample every 0.5 s for 10 s with `--actor-flags`, and also read the event state: the control-port event task read (`--event-ae` shows the 0xAE sub-effect fields of loaded slots and is the closest read-only event task view the tool has). Record which slots appear (w45 saw actors 6, 8 and 17).
3. Enter taps every 2.5 s until the event ends, then sample 6 s later. Capture a frame at +1, +3 and +6 s.
4. Decide:
   - Event run confirmed means: the event actors load, the event task is visible at least once, the scene ends. Then the clear of a bit that is already clear has no reading, and the contract is "no change". Go to leg C.
   - Some slot holds `0x200000` in `+0x120` before the clear: that slot is the witness. Go to leg B with that index.
   - Event run not confirmed (no task, no slot change): stop. File a blocker Bead naming the missing event task read as the cause. Do not score.

Leg B, paired, only with a witness slot N from leg A:

```
# pair_drive.py script: build/<worker>/ev60-legB.jsonl (one JSON step per line)
{"do":"chat","line":"!zone 143"}
{"do":"sleep","s":12}
{"do":"compare","paths":["actors[index=N].words.0x120","actors[index=N].floor_snap_hold"],"require_match":false}
{"do":"chat","line":"!cs 60"}
{"do":"wait","expr":"actors[index=N]","timeout":15,"optional":true}
{"do":"compare","paths":["actors[index=N].words.0x120"],"require_match":false}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"compare","paths":["actors[index=N].words.0x120"],"require_match":false}
{"do":"sleep","s":6}
{"do":"compare","paths":["actors[index=N].words.0x120"],"require_match":false}
{"do":"golden","name":"event-op33-clear-zone143-ev60-<worker>-before","paths":["actors[index=N].words.0x120"]}
```

Run the script as `python3 scripts/pair_drive.py --ref-port P --agent SOCK --key-drive K script build/<worker>/ev60-legB.jsonl`.
Add Enter taps (gap 2.5 s) until the event ends; copy the `key` step as many times as the dialogue needs. Record a second golden `...-after` the same way, one step after the last Enter plus 6 s.
Mask the comparison: `+0x120` under `0x200000`. Kuluu reads edited bits only, so whole-word equality is not tested.

Leg C, no-change score, paired:

```
{"do":"chat","line":"!zone 143"}
{"do":"sleep","s":12}
{"do":"state","path":"player.zone"}
{"do":"chat","line":"!cs 60"}
{"do":"sleep","s":3}
{"do":"compare","paths":["entities[i].name"],"loose":true,"require_match":false}
{"do":"capture","name":"ev60-c1","out":"build/<worker>/cap","expect_change":true}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"sleep","s":6}
{"do":"capture","name":"ev60-c2","out":"build/<worker>/cap"}
{"do":"golden","name":"event-op33-clear-zone143-ev60-<worker>-none","paths":["actors[index=6].words.0x120","actors[index=8].words.0x120","actors[index=17].words.0x120"]}
```

### Expected observations

- Reference: event run visible (actors 6, 8, 17 load; scene ends after the Enter taps). No slot shows `0x200000` at any sample, or the witness slot loses it at the clear.
- Kuluu: its log (`nat.log`) resolves event 60 and opens the cutscene session (seen on 4 sends in w527). No flagged actor. Same masked readings as the reference at the first and last samples.
- If a witness exists, expected: reference bit set before the clear and clear after; Kuluu the same, at the operand 0 step, not only at event end. Compare the sample taken while the dialogue is still open: a clear at event end only would be a difference.

### Stop conditions

- Event run unconfirmed on the reference after two runs: stop, blocker Bead, no score.
- Reference slots show no sample change and no event task in both runs: score no-change only if the event task was seen at least once.
- The client reports an already-logged-in error, lobby 201, or a lost session: stop, restore, do not retry on a shared server.
- Kuluu shows a flagged actor with no reference counterpart: record as different, needs-fix, and stop.

### Restore and release

Restore `chars` and `char_flags` rows from the saved files, diff, log both clients out (`/shutdown`), confirm both PIDs with `wait_for.py --pid`, release the slot, accounts and host reservation.

## 2. Zurim item list paging (owner `kuluu-next-bjbk`)

Gap: Domain Invasion Zurim vendor, item list paging in the 10-point tier (and the refusal-order issue). Evidence read: `docs/zurim-vendor-residual-survey-131d-w533-20261209.json` (member "Item list paging in the 10-point tier": reference paged, Kuluu not observed because input fell out of step after the inventory-full refusal) and `docs/domain-invasion-zurim-vendor-survey-131d-w474-20261208.json` (page 1, purchase and cancel matched).
Rows already settled: refusal, tier 1200 list rows matched; help pane `kuluu-next-yxn4.110` and tier window scrolling `kuluu-next-yxn4.109` are needs-fix and are not re-scored here. Only paging is new.

### Fixture

| Item | Value |
| --- | --- |
| Zone | 252 (Norg) |
| Position | `!pos 20.5 -0.23 23.41 252` |
| NPC | Zurim, from the zone `npcs.yaml` (no `npc_list` row). Reference target: `python3 scripts/reference_target.py --port <ref> --name Zurim` (index 144). Kuluu target: chat `/target Zurim` (not `/targetnpc`, which picked Magephaud). |
| Server | Ephemeral local server, no overlay. The real Norg `Zurim.lua` runs through its second interaction (first Enter gives the busy line "Can't cha see I'm busy? Come back later.", Enter, retarget, Enter). |
| Server vs xi-trial | Local only: the run edits `char_points` and `char_inventory`. |

Character staging (both characters, one UPDATE each, saved first):

1. Save: `SELECT * FROM char_points WHERE charid IN (A,B)` and `SELECT charid, location, slot, itemId, quantity FROM char_inventory WHERE charid IN (A,B)` into `build/<worker>/save-*.tsv`. Also save `chars` position columns.
2. Stage: `UPDATE char_points SET domain_points = 5000 WHERE charid IN (A,B)`. Domain Points 5000 covers every tier and one purchase; paging needs no purchase.
3. Do not fill the inventory. The w533 run filled slots 1 to 30 for the refusal and Kuluu input then desynchronised. Leave the inventory as it is, so this run adds no `char_inventory` change unless a purchase is made. Do not buy anything.
4. `!pos 20.5 -0.23 23.41 252` on both characters while offline, or with the GM command after login.

### Ordered inputs (both clients, gated)

1. Target Zurim (reference by index, Kuluu by chat). Enter. Expect the busy line.
2. Enter, retarget, Enter. Expect "Heya! Got some domain points for me?" and the query "Whadda ya need? (5000 domain points)" with three rows.
3. Down, Enter on "Check the rewards list". Expect "Which list do ya want? (5000 points)".
4. Tier menu: the first row is 10 points. Enter on 10. Expect "What'll it be? (5000 Domain Points)" with Eschalixir +2, Frayed sack of fecundity, Frayed sack of plenty on page 1.
5. Page down: Down x3 from the top (cursor to the third row), then Down again. Reference expectation (w533): the window shows plenty, opulence, Back. Record the visible rows and the cursor row after each Down.
6. Page up: Up x3. Expect the first page again.
7. Escape. Expect the event to end (w474: no step back to the tier menu).

Do not press Enter on a purchase row. If the cursor lands on a row that confirms, press Escape.
Kuluu input hazard: in w474 and w533 an Enter right after an Up onto a confirm row was ignored once. This sheet has no confirm row. Still gate each key on the menu title or cursor label read back, and use `menu-goto` for the Kuluu side.

### pair_drive.py script (compare and golden)

Repair by survey-131d-n541 after the w537 failure (`docs/zurim-paging-survey-131d-w537-20261209.json`). Changes from the first sheet:

- Script verbs use underscores: `menu_seek` and `menu_goto` exist. `menu-seek` with a hyphen is the CLI spelling only and fails as `unknown step verb`.
- The `menu_stack.open==true` wait after the first Enter is gone. The busy line opens no menu.
- The reference has no retarget script verb. Run `reference_target.py` between script A and script B. Kuluu retargets inside the script with `/target Zurim`.
- Each Enter is gated on a chat line per side: the busy line, then "Heya! Got some domain points for me?".
- The reference launch needs `--accept-agreement`, or the lobby stalls on the user agreement and the launch times out.
- The `wait` expression `chat[-1].text~=REGEX` reads the last chat line. If a later system line hides it, replace it with `chat[mode=N].text` for the mode seen in the first run.

Reference launch: `python3 scripts/run-reference.py --accept-agreement ...` with the usual slot flags.

Run order, with `<ref>` the reference control port and `<worker>` the session id:

```
mkdir -p build/<worker>/cap
python3 scripts/reference_target.py --port <ref> --name Zurim
python3 scripts/pair_drive.py script build/<worker>/zurim-paging-a.jsonl
python3 scripts/reference_target.py --port <ref> --name Zurim
python3 scripts/pair_drive.py script build/<worker>/zurim-paging-b.jsonl
```

Script A: first interaction, busy line, Kuluu retarget.

```
# build/<worker>/zurim-paging-a.jsonl
{"do":"chat","line":"!pos 20.5 -0.23 23.41 252","optional":true}
{"do":"sleep","s":2}
{"do":"slash","line":"/target Zurim","side":"kuluu"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"chat[-1].text~=busy","timeout":15}
{"do":"capture","name":"p-busy","out":"build/<worker>/cap"}
{"do":"sleep","s":1}
{"do":"slash","line":"/target Zurim","side":"kuluu"}
```

Script B: second interaction, gated on the Heya line, then the paging steps.

```
# build/<worker>/zurim-paging-b.jsonl
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"chat[-1].text~=Heya","timeout":20}
{"do":"wait","expr":"menu_stack.top.title~=Whadda","timeout":20,"side":"kuluu","optional":true}
{"do":"capture","name":"p0-vendor","out":"build/<worker>/cap","expect_change":true}
{"do":"menu_seek","label":"Check the rewards list."}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"p1-tier","out":"build/<worker>/cap"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"p2-items-page1","out":"build/<worker>/cap"}
{"do":"compare","paths":["menu_stack.top.title","cursor.label"],"loose":true,"require_match":false}
{"do":"key","keys":["down","down","down"],"gap":0.5}
{"do":"capture","name":"p3-cursor-row3","out":"build/<worker>/cap"}
{"do":"key","keys":["down"],"gap":0.5}
{"do":"capture","name":"p4-after-page","out":"build/<worker>/cap"}
{"do":"compare","paths":["cursor.label","cursor.row"],"loose":true,"require_match":false}
{"do":"key","keys":["down"],"gap":0.5}
{"do":"capture","name":"p5-bottom","out":"build/<worker>/cap"}
{"do":"key","keys":["up","up","up","up"],"gap":0.5}
{"do":"capture","name":"p6-back-up","out":"build/<worker>/cap"}
{"do":"golden","name":"zurim-vendor-paging-<worker>","paths":["cursor.label","menu_stack.top.title"]}
{"do":"key","keys":["escape"]}
```

Check before the run: the `menu_seek` label "Check the rewards list." must match the row text on both sides. If a side shows it without the full stop, add `"kuluu_label"` or `"reference_label"`. If `menu_seek` fails on the reference, press `down` then `enter` there (the row is second) and use `menu_goto` for Kuluu only.
Parse check done without a launch: every step line is valid JSON and every `do` is a verb in `run_step`. `pair_drive.py script` has no dry-run option.

The reference side has no `menu_stack`; if a path reads `unknown build` for the reference, rely on the captured frame pair and record row text by eye in the result file. Pair the frames per step with `capture` (fresh, skew at most 0.5 s). The Kuluu `golden` check applies only after a reference golden exists; record it first with `--side ref`, then check with `--side kuluu`.
Tune the Down counts from the first reference frames: w533 showed three rows per window, so the page break sits after the third row.

### Expected observations

- Reference: page 1 shows Eschalixir +2, sack of fecundity, sack of plenty; one more Down scrolls to plenty, opulence, Back, with a scroll bar. Three rows per window.
- Kuluu: w474 matched page 1. Expected difference to look for: all rows listed in one window with no scroll (the same family as `kuluu-next-yxn4.109`). If Kuluu scrolls the same way, score matched. If not, row is `different`, `needs-fix`, owner `kuluu-next-yxn4.109`; do not open a new Bead.
- No Domain Points change: balance stays 5000 on both sides in every header.

### Stop conditions

- Any key lands as a purchase (header balance below 5000, an "Obtained" line): stop, restore points and delete the item row, record as incident.
- Kuluu cancels the event (zone event cancel on a slow server reply, as in the Shiftrix note): rerun on a quiet server before scoring.
- Kuluu input falls out of step twice after gating: stop and record input behaviour as the finding (the unresolved w474 Enter drop), not as a menu difference.
- Reference process exits early: restart once.

### Restore and release

Write the saved `char_points` and `chars` rows back by UPDATE, verify by diff, delete any item row a purchase added, `/shutdown` both clients, confirm PIDs, release the slot, accounts and reservation.

## 3. Dremi: Teleport to the target monster landing and the Kuluu-only wears-off line (owner `kuluu-next-of1q`)

Gap: `content: Domain Invasion: Affi and Shiftrix id variants of the Dremi menu`, owner `kuluu-next-f6s0.27.90`; the residual Bead `kuluu-next-of1q` asks for the landing, the lines and the effect-wears-off line that only Kuluu prints.
Evidence read: `docs/domain-invasion-dremi-teleport-survey-67d9-p53-20261205.json` (server log landing, 0x05C bytes, heading 191 versus 192), `docs/domain-invasion-dremi-fade-survey-67d9-p58-20261205.json` (fade ramp matched), registry fixture `dremi-talk-9700-9704` (selectors, trial commands). Landing coordinates and fade are already paired. The unpaired members are the second-run 0x05C bytes (p58 reference exited early), the reference line id 7709 and the Kuluu-only wears-off line.

### Fixture

| Item | Value |
| --- | --- |
| Zone | 289 (Escha - Ru'Aun) |
| Position | `!pos -10 -34 -457 289` (3 yalms from Dremi at -10 -34 -460, heading 64; registry staging) |
| Overlay | `fixtures/dremi-talk-9700-9704` (Dremi.lua and Zone.lua). Place with `python3 scripts/synthetic_provider.py local N place <char> dremi-talk-9700-9704` while the character is offline. |
| Server | Ephemeral local server, overlay mounted. Not xi-trial. |
| Reference target | `scripts/reference_target.py --port <ref> --index 751` (chat `/target` left the reference target unchanged in p82). Kuluu: `/target Dremi`. |
| Player variables | After the character is in the zone (a `!pos` or zone-in clears player locals): `!exec player:setLocalVar('vsScen',3)`, `vsDi` 1, `vsSeal` 1, `vsTrace` 1 (prints update options and the server position at finish), all with `!exec player:setLocalVar('<name>',1)`. Re-set them after any `!pos`. |
| Staging rows | Save and restore `chars` (position, zone, rot) and `char_flags.disconnecting` for both characters. The overlay keeps its state in local variables and sets no currency or item rows (`vsNoGrant` unset adds a key item only on a purchase; this run buys nothing). |

### Ordered inputs (both clients, gated)

1. Talk to Dremi (target, Enter). First Talk with vsScen 3 runs the 9700 intro; Enter through the intro lines to the main menu. Read the menu rows (seal held shows Teleport to the target monster).
2. Main menu: Down, Down, Enter on "Teleport to the target monster". Expect the query; Up, Enter on "I'm ready".
3. Server prints (`vsTrace 1`): update 9701 option 11, update option 12, then finish after the Enter past "Glad to hear it" line. Press that Enter only when the line is on screen (p58 pressed the wrong Enter once).
4. Run a burst capture across the Enter (`pair_drive.py capture` repeatedly, or `scripts/burst_capture.py` at 15 fps as in p58) and keep the chat log from the moment of option 11 to 60 s after landing.
5. At landing: read the player position and the heading byte on both sides, and the last two 0x05C bytes (Kuluu: `KULUU_TRACE_OUT_IDS=0x05C,0x05B` in the launch environment; reference: a second read before it exits, which p53 and p58 missed because the process exited about 80 s after landing. Read within 30 s).
6. Wears-off line leg: after landing, wait 60 s and dump both chat logs. The line only Kuluu prints is not located in the evidence read; search the Kuluu chat log for "wears off" and for status 602 text. Then force the Escha path for comparison: `!exec player:setLocalVar('vsStatus',3)` and Talk (removes status 602 and sends 7829, registry trial command). Record whether the reference prints any line at the teleport landing itself (p53: no extra line; ids 7709, 7562, 7587 and 7588 were not printed).
   Reason for the force step: it separates the wears-off line printed by the teleport from the 7829 line printed by the status removal path.
7. Restore position: `!pos -10 -34 -457 289` and re-set locals before any repeat.

### pair_drive.py script

```
# build/<worker>/dremi-teleport.jsonl
{"do":"chat","line":"!pos -10 -34 -457 289"}
{"do":"sleep","s":5}
{"do":"chat","line":"!exec player:setLocalVar('vsScen',3)"}
{"do":"chat","line":"!exec player:setLocalVar('vsDi',1)"}
{"do":"chat","line":"!exec player:setLocalVar('vsSeal',1)"}
{"do":"chat","line":"!exec player:setLocalVar('vsTrace',1)"}
{"do":"slash","line":"/target Dremi","side":"kuluu"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"menu_stack.open==true","timeout":20,"optional":true}
{"do":"capture","name":"d1-intro","out":"build/<worker>/cap","expect_change":true}
{"do":"key","keys":["enter"],"gap":2.0}
{"do":"menu-seek","label":"Teleport to the target monster"}
{"do":"key","keys":["enter"]}
{"do":"menu-seek","label":"I'm ready"}
{"do":"capture","name":"d2-ready","out":"build/<worker>/cap"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"chat[-1].text~=Glad to hear it","timeout":20}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":12}
{"do":"compare","paths":["player.pos.x","player.pos.y","player.pos.z","player.heading"],"loose":true,"tol":0.2,"require_match":false}
{"do":"capture","name":"d3-landing","out":"build/<worker>/cap","expect_change":true}
{"do":"golden","name":"dremi-teleport-landing-<worker>","paths":["player.pos.x","player.pos.y","player.pos.z"],"tol":0.2}
{"do":"sleep","s":60}
{"do":"state","path":"chat","scene":true}
{"do":"compare","paths":["chat[-1].text","chat[-2].text","chat[-3].text"],"loose":true,"require_match":false}
```

Replace the player paths with the path names `pair_state.py` reports for position on the running build; run `pair_drive.py state --path player` once first. The reference lines are the monster spell lines at the landing; Kuluu prints the same plus the wears-off line the Bead names. The `golden` step is reference-only the first time (record), Kuluu-only the second (check), per `pair_drive.py golden`.
Run the script once with `--side ref` to record, then once with `--side kuluu` to check, or both sides at once for compare steps.

### Expected observations

- Server log, both: `update 9701 option 11`, `update 12`, `finish csid=9701 option=12 pos=0.000,-43.600,-238.000,<heading>`. Heading 191 reference, 192 Kuluu (known, undecided row `kuluu-next-f6s0.27.16.3`). A different position is a new difference.
- Landing pose, both: x 0.0, height -43.6, LSB z -238 (Kuluu `y` is LSB z).
- 0x05C second run: coordinates agree within one float ulp; direction byte 191 versus 192. A new byte difference outside the direction byte is a new difference.
- Fade: matched in p58, not re-scored.
- Chat: no extra line in the reference after "Glad to hear it" except monster spell lines. Kuluu prints one wears-off line the reference does not. Record its exact text, mode and timing, and the reference chat at the same time. If Kuluu prints it and the reference does not, the row is `different`, `needs-fix`, with the line as the delta.

### Stop conditions

- Dremi cannot be targeted on either side: stop, record the nameplate state (p82 matched; a regression is a finding).
- Menu rows show only three entries (the p53 `menu_race`): that is the unresolved first-meet timing effect. Restart from `!pos`, once; if it recurs, stop and record the race as a finding.
- The reference exits before the 0x05C read: record the first-run bytes only; do not score the second-run row.
- The Enter after "Glad to hear it" lands on "I'm ready": the fade is missed; redo from step 7.
- Server CPU above 100 percent with replies slower than 2 s: stop (Kuluu cancels events at that delay).

### Restore and release

Reset `chars` position and zone and `char_flags.disconnecting` from the saved files, diff, `/shutdown` both clients, confirm PIDs, release the slot, accounts and reservation. The overlay leaves no database rows to remove.

## 1b. Event opcode 0x33 clear of a SET bit, zone 236 event 133 (Hilda)

Author: survey-131d-n543, 2026-12-09. File-only preparation; nothing here was run. Supplements section 1. Owner Bead `kuluu-next-f6s0.67`.
Gap state asks for a witness where `+0x120` bit `0x200000` is set and then cleared by `0x33` operand 0. Sections 1 and the w540 run scored only the clear of a clear bit.

### How the witness was found

- Scratch sweep (not tracked, `build/survey-131d-n543/sweep`): it walks each event of every event DAT on game `30261102_0` (166 zones).
  It uses Kuluu's own width table (`ffxi_event::opcode_meta::OPCODE_META` and `sub_size`) and follows `0x01`, `0x02` and `0x1A` branches.
  It reports, per block and event, the `0x33` sites with bit 0 of the byte at +1 set (set) or clear (clear), and whether a clear is reachable after a set.
  No recomp output was read or copied. The sweep reads DAT bytes only.
- Zone 102 has no reachable `0x33` operand 0 in any block. Event 205 on actor 644 (block 34) has one `0x33 01` at its entry and no clear.
  So the w527 end-of-event clear on actor 644 is event-end cleanup, not operand 0. No sibling event in zone 102 can be the witness.
- 93 block-events reach a clear after a set; 26 have a real event id (not the 65535 wildcard). Zone 236 event 133 is the best route:
  - One owner only: block 65, actor `0x010EC040` (server id 17743936, target index 64, name "Hilda"). Not in the zone master block.
  - The whole event, entry `0x5B` to `0x21` EXECEND at `0x21E`, has no `0x01`, `0x02`, `0x1A` or `0x1B`. Every run takes the same path whatever the params or variables.
  - `0x33 01` at `0x138`, `0x33 00` at `0x15B`. Nine `0x23` message waits: three before the set, six after the clear.

Event 133 bytecode order (opcode names are Kuluu's):

| Step | Offset | What happens | Bit `0x200000` on index 64 |
| --- | --- | --- | --- |
| Boxes 1 to 3 | `0xD1` to `0xE1` | three message boxes, Enter each | clear (baseline) |
| After Enter 3 | `0xE2` to `0x12F` | fade out, `0x1C` wait 60 units (1 s), music, scheduler, fade in, `0x37` places Hilda | clear |
| Set | `0x138` | `0x33 01` | set |
| Walks | `0x13A` to `0x159` | three `0x5A` timed moves of about 1.0, 2.6 and 2.1 yalms; each `0x5A 01` holds until arrival. Box 4 opens at `0x14E` during walk 3 | set |
| Clear | `0x15B` | `0x33 00` | clear |
| Box 4 wait | `0x15D` to `0x167` | `0x1F` move, then the wait for Enter 4 | clear |
| Boxes 5 to 9 | `0x188` to `0x1DA` | five more boxes | clear |
| End | `0x21E` | fade, EXECEND | clear |

The contract to pair: the bit is set during the walks and is clear while box 4 is still open, before Enter 4. A client that clears only at event end shows the bit still set in boxes 4 to 9. That is a difference.

### Fixture

| Item | Value |
| --- | --- |
| Zone | 236 (Port Bastok), a town |
| Position | `!gotoid 17743936` on both sides. Hilda patrols between about (-155, -11, 18) and (-166, -9, 14) in LSB coordinates; repeat `!gotoid` if she walks away before the talk |
| Event target | Talk to Hilda first, then `!cs 133`. LSB `OnTrigger` sets `eventPreparation->targetEntity` to the NPC even when no event follows, and `!cs` (`player:startEvent`) sends that target. Then both clients receive unique number 17743936, index 64, and run block 65 as its own block. |
| Event line | `!cs 133` (no params; the event has no branch) |
| Server | Ephemeral local server (common set-up above). Hilda's LSB talk runs Cid's Secret only when that quest is active; a fresh character gets no quest event. |
| Character staging | Confirm Cid's Secret is not active for both characters. Save and restore `chars` (`pos_zone`, `pos_prevzone`, `pos_x`, `pos_y`, `pos_z`, `pos_rot`, `quests`, `keyitems`), `char_flags.disconnecting`, and `char_vars` rows with `varname LIKE 'Quest[1][%'` (Bastok quest vars). The event-finish handler for 133 gives key item UNFINISHED_LETTER only with the quest active. |
| Reference build | `build/reference-november` through `--reference-root`, baseline profile |
| Kuluu build | `target/debug/kuluu` with the flag readback of w527 |

Readback commands:

- Reference, index 64: `python3 scripts/reference_readback.py --reference-root build/reference-november --port <ref> --actor-flags --index 0x40`. Read `+0x120`; mask `0x200000`.
- Reference event presence: `python3 scripts/pair_drive.py --ref-port <ref> --side ref state --path player.status` (4 during the event).
- Kuluu, index 64: `python3 scripts/pair_drive.py --agent <sock> --key-drive <k> --side kuluu state --path "actors[index=64].words.0x120"`. Kuluu reports edited bits only, so it reads `0x200000` or 0.
- Kuluu event presence: `player.status`. `state --path zone` returns null on Kuluu; do not gate on it.
- Kuluu log: `nat.log` must show event program 133 resolved on actor `0x010EC040` with no "resolved on another participating actor" line. That line means the talk did not set the target.

### Plan

Leg A, reference only (`--side ref`), finds the set window length:

1. Fresh login. `!zone 236`, wait 12 s. `!gotoid 17743936`. Target Hilda (`/targetnpc`, then check the target name) and talk (Enter). Close any dialogue. Gate on `player.status==0`.
2. Read index 64 as the baseline. Expect `0x200000` clear.
3. `!cs 133`. Gate on `player.status==4`. Enter three times, 2.5 s apart, gating on each box.
4. Right after Enter 3, read index 64 in a tight loop about every 0.3 s for 12 s. Do not sleep between reads; each read is one control-port call.
5. Record the first sample with `0x200000` set and the first sample after it with the bit clear. Record whether box 4 is open at the clear sample (frame capture).
6. Enter 4 to 9, 2.5 s apart; read index 64 after each Enter, and 6 s after the event ends (`player.status==0`).
7. Repeat once. If neither run shows the bit set, stop (see stop conditions).

Leg B, paired, only after leg A saw the bit set. Use the delay from Enter 3 to the set and to the clear to place the compares:

```
# pair_drive.py script: build/<worker>/ev133-z236.jsonl
{"do":"chat","line":"!zone 236"}
{"do":"sleep","s":12}
{"do":"chat","line":"!gotoid 17743936"}
{"do":"sleep","s":3}
{"do":"note","text":"target Hilda on both sides and talk once; gate player.status==0 before !cs"}
{"do":"compare","paths":["actors[index=64].words.0x120"],"require_match":false}
{"do":"chat","line":"!cs 133"}
{"do":"wait","expr":"player.status==4","timeout":15}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"]}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"capture","name":"ev133-walk","out":"build/<worker>/cap"}
{"do":"golden","name":"event-op33-setclear-zone236-ev133-<worker>-walk","paths":["actors[index=64].words.0x120"]}
{"do":"sleep","s":4}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"capture","name":"ev133-box4","out":"build/<worker>/cap"}
{"do":"golden","name":"event-op33-setclear-zone236-ev133-<worker>-box4","paths":["actors[index=64].words.0x120"]}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"],"gap":2.5}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":6}
{"do":"compare","paths":["actors[index=64].words.0x120","player.status"],"require_match":false}
```

Insert a `sleep` before the first compare after Enter 3 equal to the leg A delay to the set minus 0.3 s. Keep the six back-to-back compares; they cover the walk window.
Write the `walk` golden only from a compare that read the bit set on the reference. If none did, drop it and score only the leg A record.
The talk step uses the key or target verbs the running build offers; gate it, do not burst keys.

### Expected observations

- Reference: index 64 `+0x120` gains `0x200000` 1 to 3 s after Enter 3 (after the fade in) and loses it before Enter 4, while box 4 is open. It stays clear through boxes 5 to 9 and after the end. Other `+0x120` bits are native and masked.
- Kuluu: `actors[index=64].words.0x120` reads `0x200000` in the same window and 0 at box 4, boxes 5 to 9 and after the end.
- Matched under mask `0x200000` when both sides show set in the walk window and clear at the box 4 compare. Bit still set at box 4 on one side only: `different`, `needs-fix`.
- The set window is short (three walks of about 5.7 yalms in total). Leg A sets the compare timing; a missed set on Kuluu with the set seen on the reference is not a match.

### Stop conditions

- `nat.log` shows event 133 resolved on another participating actor, or the reference flags a slot other than 64: the talk did not set the target. Redo the talk once, then stop and record.
- No reference sample shows `0x200000` set in two leg A runs: record the read interval and stop. Do not score the clear. Fall back to zone 173 event 15 below.
- The event does not start (`player.status` never 4): stop, record the chat reply to `!cs 133`.
- Lobby 201, a lost session, or an already-logged-in error: stop and restore (common set-up).

### Fallback witness

Zone 173 event 15, block 27, actor `0x010AD1C1` (index 449, "Stalagmite"). No branch between `0x33 01` at `0x10DE` and `0x33 00` at `0x1197`; one message wait between them, so the set window holds on an Enter.
Before it, confirm the path from entry `0xE9D` to `0x10DE` (two `0x1A` calls) and that LSB spawns a talkable Stalagmite (it has no LSB NPC script). It is a field zone; use GM hide.
Other set-then-clear events from the sweep have branches or no message wait between set and clear; do not use them without a path check.

### Restore and release

Restore `chars` (with `quests` and `keyitems`), `char_flags` and `char_vars` from the saved files, diff to zero, `/shutdown` both clients, confirm both PIDs with `wait_for.py --pid`, release the slot, accounts and host reservation.
