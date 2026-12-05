# Run sheet: interaction pairs, fixture group `interaction-pairs`

Author: survey-67d9-w8, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Provider: `lsb`. Pins: reference `4cb22de1` baseline, game `30261102_0`. Desk list: [interaction pairs](census/interaction-pairs.md).
Method rules: [verify](../.agents/skills/verify/SKILL.md), [trial driving](../.agents/skills/verify/references/trial-driving.md), [bead-cycle](../.agents/skills/bead-cycle/SKILL.md) (Closing gaps, Shared resources).
Scorer: the coordinator. The runner writes `docs/interaction-pairs-paired-observations-<date>-<actor>.json` and comments on each Bead. It does not edit the scorecard or the census.
A closed Bead does not match a row. Only the paired observation does. Reason classes (`needs-fix`, `intentional`, `undecided`) are the scorer's call.

## Members

| Block | Bead | Gap quoted (census gap `scenario`) | Family |
| --- | --- | --- | --- |
| G1 | kuluu-next-f6s0.72.1 | "Interaction pair: main menu or Magic list opened during Casting Time (gauge, cast outcome and menu stack)" | combat |
| G2 | kuluu-next-f6s0.72.2 | "Interaction pair: turning in place or using a command during Casting Time (interrupt line, gauge teardown and recast)" | combat |
| G3 | kuluu-next-f6s0.72.3 | "Interaction pair: engaged target dies while the command menu or a spell target prompt is open (menu closure, cursor, lock and disengage)" | targeting |
| G7 | kuluu-next-f6s0.72.7 | "Interaction pair: K.O. with the main menu, equipment or item list open, or a window pending (menu closure and rows allowed while K.O.)" | combat |
| G4 | kuluu-next-f6s0.72.4 | "Interaction pair: zone line or warp crossed with the main menu, item list and a submenu open (menu stack, focus and HUD after arrival)" | zone |
| G8 | kuluu-next-f6s0.72.8 | "Interaction pair: NPC shop window, or a player trade, open when the player walks out of range or is attacked (forced close, line and world return)" | vendor |
| G5 | kuluu-next-f6s0.72.5 | "Interaction pair: chat entry, sent line, log scroll and menu keys during a playable event (inputs consumed and cancel binding)" | chat |

`kuluu-next-f6s0.72.6` is not a member: its pair is covered by a scored gap (see the desk list).
Branches that an existing gap scores stay out: movement or damage interruption (G2), partner range loss and partner zoning in a trade (G8), auto-target with no menu (G3), event dialogue at a zone line (G4).
Related, read first, not blockers: `kuluu-next-7m8.9.18.8` (Casting Time presentation), `kuluu-next-f6s0.19.5` (engaged menu and Switch Target), `kuluu-next-f6s0.20.2` (K.O. pose after raise), `kuluu-next-f6s0.18.22` and `kuluu-next-f6s0.18.28` (event cancel input, pending update), `kuluu-next-56mk.6`, `kuluu-next-f6s0.37.2`, `kuluu-next-18or`.
Census gaps for all seven have `needs` empty, so all are reachable. No other open Bead blocks them.

## Server class of each step

| Block | Class | Reason |
| --- | --- | --- |
| G1, G2 | shared-server eligible | Self-cast on the leased pair. Only own MP and position change. |
| G5 | shared-server eligible | `!cs` plays an event on the own character only. |
| G7 | shared-server eligible for `!hp 0`; lock for the mob-kill variant | K.O. of the own character only. The reference needs the leased `reset-sql` cleanup on a forced exit. |
| G4 | shared-server eligible | `!zone`/zone line moves only the leased pair. The warp leaves other sessions alone. |
| G3 | lock-server (local slot) | Needs a spawned mob and a mob kill: `!spawnmob`, `setHP(0)` on a mob id. `xi-trial` has no field mob rows. |
| G8 shop out of range | shared-server eligible | Walk away from an NPC. |
| G8 attacked branches | lock-server (local slot) | Needs a spawned mob that attacks. |
| G8 player trade | needs a second leased pair (partner per side) | Two characters trade on each side. Not cross-client: a cross trade is not a paired observation. |

Because G3 and the G8 attack branches need a mob, run the whole sheet on one ephemeral local slot (one hold, one launch). Never use `xi-trial` or the `server:lock` queue while a local server can start.
Shared-server eligible blocks may instead run on `xi-trial` if a local slot is not free, but then G3 and the attack branches move to a later hold. State that choice in the evidence.
Mark every result `synthetic provider (not LSB-produced behaviour)` where a GM command staged the state (`!hp 0`, `!cs`, `setHP(0)`).

## One shared starting fixture

- Pair lease: `python3 scripts/lease.py acquire --pool pair --note interaction-pairs`, plus one reference control port and one key-drive port. Second pair for G8 trade only (optional, see G8).
- Server: `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note interaction-pairs`. Note slot N, ports, baseline checksum line.
- Save chars-before first: `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,gil,mjob,mlvl FROM chars WHERE charname IN (...)"`.
- Characters, both clients, same lines in the same order, 3 s apart: `!changejob WHM 99`, `!setplayerlevel 99`, `!addspell 1`, `!addspell 2`, `!addspell 3`, `!addspell 4`, `!addspell 28` (Banish; read each answer back, record the spell name printed).
  Pick the cast spell by the reference gauge: the longest of Cure III and Cure IV that gives a gauge of at least 3 s. Use it for G1 and G2. Record the spell and its measured cast time.
- Gear and bag: `!additem` one weapon and one head piece (free slots first), so Equipment and Item list have rows. Restore the full MP and HP with `!exec player:setMP(player:getMaxMP());player:setHP(player:getMaxHP())`.
- Mob (G3 and G8): Forest Funguar `17187262` in West Ronfaure (zone 100). Spawn with `!spawnmob 17187262`; on a fresh slot `!mobhere 17187262` if it answers "already spawned". After each spawn send hold A: `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)` (103 bytes). Holds reset on every spawn.
- Start pose: `!pos 147 -49.7 116 100` (West Ronfaure, proven spot; this is a full zone change when not already in zone 100). Both characters face the mob spot; record Vana time (`!time`) and the effective settings of both sides.
- GM line rules: 3 s apart, one sender at a time, every `!exec` under 115 bytes, nil-check spawns, read back with `printToPlayer`.
- Launch (gated runners; exit 75 means wait):
  - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials <ref creds> --character <ref char> --server-ports <ports>`.
  - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials <nat creds> --character <nat char> --server-ports <ports>`. Use `--graphics-profile saved` for timing blocks (G1, G2). Private HOME per client.
  - Credentials files mode 0600, never printed.
- Driver: all inputs below use `python3 scripts/pair_drive.py --ref-port <P> --agent <SOCK> --key-drive <K> ...`. One key vocabulary: `menu` is the numpad minus key, walk is `numpad8/2/4/6`. Verify a spelling with `pair_drive.py norm KEY`.
  GM lines through `pair_drive.py chat '!...'`; slash lines through `scripts/slash_line.py reference --port <P> '<line>'` and `scripts/slash_line.py kuluu --key-drive <K> '<line>'` (quote ability and spell names).
- Per step capture, both sides: `pair_drive.py state` (full JSON: `menu`, `chat_input`, `input_mode`, `player.zone`, `player.pos`, target), `pair_drive.py capture --out <absolute dir>` (absolute path, wait 0.6 s after the last send), and the chat log lines. Name files `<block>-<step>-<ref|kuluu>`.
  The reference frames arrive 0.4 s after a key and cannot resolve shorter transitions; time with the state poll, label timings `indicative` when the reference runs under 25 fps.
- Before every block: `pair_drive.py reset`, close all menus (`escape` until `menu==""`), confirm both on the same pose and HP/MP, one client acts at a time.

## Run order and why

One launch, one zone move to the city. West Ronfaure blocks first (mob present, no zoning), the zone change last-but-one so the city blocks share the arrival.

1. G1 (zone 100, self-cast, no mob). Casts first so MP is full.
2. G2 (zone 100, same spell, same pose). Reuses the G1 state; each trial needs a recast wait.
3. G3 (zone 100, spawn the held Funguar). Mob death with menus. Needs the lock slot.
4. G8 attacked branch part 1 (zone 100): the trade and attack with the mob present, if a second pair exists. See G8 step 3. Skip cleanly if no second pair.
5. G7 (zone 100): K.O. with menus. Ends in K.O.; the raise recovers the pose. Run after the mob stops mattering.
6. G4 (zone 100 to 230): warp and zone line with menus. Arrival in Southern San d'Oria is the base for the next two blocks.
7. G8 shop (zone 230): shop range loss; shop attacked branch if a city mob id exists.
8. G5 (zone 230): event cutscene, chat entry, log, menu keys. Last because an event leaves a lock-in risk if it hangs; recover with `/shutdown`.

Relaunches: none planned. A relaunch is needed only if a client loses its session (record and rerun the block from step 1 of its section).

## Block G1: main menu and Magic list during Casting Time (kuluu-next-f6s0.72.1)

Server class: shared eligible. Reference first, Kuluu second, then both together for the matched capture. Repeat 3 times per side (timing is a distribution).

1. Baseline control (no menu): `/ma "<spell>" <me>` through slash_line on one side. Record gauge start and end by state poll (1 s), chat lines, HP change. This is the cast with no menu input; the Casting Time gauge rows already cover it.
2. Trial A (main menu): send the cast, then within 0.5 s `pair_drive.py key menu`. Record: `menu` value, whether the menu opens, gauge continues or tears down, cast completes or `Your spell is interrupted.` style line, HP result. Close with `escape` (record each cursor state).
3. Trial B (Magic list): send the cast, `key menu`, move to the Magic row (`down` to Magic, `enter`), then open the list. Record the menu stack depth, the highlighted spell, whether the spell list is selectable while casting, and the outcome as in A. Try `enter` on a second spell and record the refusal line, if any.
4. Trial C (timing edge): open the menu first, then send the cast from the Magic list (`enter` on the spell and `enter` on `<me>`). Record whether the menu closes at cast start, the cursor state when the cast ends, and where focus returns.
5. After each trial: `escape` until closed, wait for recast (read the Recast timer in state; wait for it), `reset`.

Observations to capture per trial, both clients: the `menu` and input-mode values at each second, a frame at gauge start, mid-cast and 1 s after the end, the gauge visibility and fill, the chat lines with order, HP/MP before and after, the Magic list menu stack, cursor row after close.
Scenario text to score: "Interaction pair: main menu or Magic list opened during Casting Time (gauge, cast outcome and menu stack)". Rows: new row per observation under `combat`, linking `menus-level-2: Magic: Casting Time gauge during a self-cast`.
Expected reference-defined limits: none recorded yet. The reference result decides.

## Block G2: turn, move and command during Casting Time (kuluu-next-f6s0.72.2)

Server class: shared eligible. Same spell as G1. Each sub-trial is one cast; wait for recast between them. Only turn-only and command-input branches are open; plain movement and damage are scored in `combat: Spell interrupted by movement or damage: interruption line and recast`, so the movement trial here is a control.

1. T1 turn only: cast, then tap `numpad4` for 0.3 s (stay in place, turn in place). Record whether the cast continues, the heading change, the gauge, the outcome, the line.
2. T2 movement control: cast, then `numpad8` for 0.5 s. Record the interrupt line, gauge teardown timing, whether the recast timer is set, the recast delay before the next cast is accepted (retry every 1 s, record the first accepted time and the refusal line).
3. T3 command: cast, then `/check <me>` through slash_line. Record whether the line runs, the cast outcome, the gauge.
4. T4 job ability: cast, then `/ja "Divine Seal" <me>` (WHM 99). Record the refusal or interrupt line, the gauge, the ability timer. Wait for Divine Seal ready if it fires, to keep later trials clean.
5. T5 second spell: cast, then a second `/ma` of another learned spell. Record the refusal line and whether the first cast continues.
6. After each: `reset`, `escape` to menu closed, restore MP.

Capture per sub-trial: chat lines in order with timestamps, gauge frame before and 0.5 s after the input, recast timer value in state at 0 s, 1 s, 3 s, target and heading.
Scenario text: "Interaction pair: turning in place or using a command during Casting Time (interrupt line, gauge teardown and recast)".

## Block G3: target dies with the command or spell-target menu open (kuluu-next-f6s0.72.3)

Server class: lock (local slot). One mob per trial, held (hold A). Do not send `updateEnmity`.

1. Spawn and hold: `!spawnmob 17187262` (or `!mobhere 17187262`), hold A, `!pos` to put the mob 2.4,-0.8 from the player. Confirm the mob renders in both clients.
2. Engage: reference `/targetnpc` then `/attack <t>`; Kuluu agent `engage`. Wait for `engaged` in state on both.
3. Trial A (engaged command menu): `key enter` (opens the engaged command menu), then kill the mob from the GM line: `!exec GetMobByID(17187262):setHP(0)` (under 115 bytes). Record at death: menu closes or stays, cursor row, target lock (state), disengage, the defeat line, auto-target to the next mob.
4. Respawn the mob and re-hold (hold A resets). Engage again.
5. Trial B (spell target prompt): `key menu`, Magic, Banish (id 28 or any enemy-target spell), `enter` so the target prompt shows on the mob. Kill the mob as in 3. Record the prompt closure, cursor, target lock, the defeat line, whether the cast fires, the menu stack.
6. Trial C (Switch Target control, ties to `kuluu-next-f6s0.19.5`): spawn two mobs (`!spawnmob` a second id from the zone range; if none, skip and say so), open the engaged command menu, switch target, then kill the first. Record only if a second mob exists.
7. Cleanup: despawn the mob (`!despawnmob 17187262`), disengage, `escape` to closed.

Capture: state before and 1 s after the kill (menu, cursor, target, engaged), frames at the kill and +1 s, +3 s, chat lines.
Scenario text: "Interaction pair: engaged target dies while the command menu or a spell target prompt is open (menu closure, cursor, lock and disengage)". Link row `targeting: Auto-target after the battle target dies (Auto-target default ON)`.

## Block G8, part 1: aggro branch with the mob present (kuluu-next-f6s0.72.8)

Only when a second leased pair is held. The partner for each side is the character of the other pair on the same side. If there is no second pair, record `trade branch blocked: needs a second pair` and keep the player-trade branch in the parent state.

1. Spawn and hold the Funguar, partner stands within 4 yalms. Open trade in both clients (reference: `scripts/reference_trade.py`, Trade row 8; Kuluu: trade request through agent `npc_trade offer`). Both windows open before the next step.
2. Release the hold so the mob attacks: `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,0);m:updateEnmity(player)`: only when it fits 115 bytes (use `!getid` on the traded player; if too long, claim by `!mobhere` and engage the partner). Record that you used `updateEnmity` here. This is the single place it is allowed.
3. Record: forced close of the trade window, the log line, cursor and focus after close, whether the offered items return, the character state under attack.
4. Same on the other side. `!despawnmob 17187262`. Return both to the start pose.

Scenario text for the trade half: "Interaction pair: NPC shop window, or a player trade, open when the player walks out of range or is attacked (forced close, line and world return)".

## Block G7: K.O. with menus open (kuluu-next-f6s0.72.7)

Server class: shared eligible for `!hp 0`. One K.O. per trial. Run after G3 so the mob is gone.

1. T1 main menu: `key menu`, confirm `menu` non-empty, then `!hp 0` (own character). Record at the fall: menu closes or stays, `menu` value, cursor, rows enabled or disabled, the K.O. window, HUD (HP bar), the prompt.
2. After the K.O. state is read, open `menu` again and record the allowed rows, the greyed rows, the item list refusal. Then raise: accept the Revival prompt (`Allow yourself to be revived?`) by a Raise from a GM (`!exec player:sendRaise(1)`; if the answer is an error, record `raise route unavailable` and use `!hp` heal via `!exec player:addHP(1)` only for recovery, not for the prompt branch). Record the prompt text, the response, the pose after raise (`kuluu-next-f6s0.20.2`).
3. T2 equipment: open Equipment, `!hp 0`. Same record as T1.
4. T3 item list: open Item list, `!hp 0`. Record the list and cursor.
5. T4 window pending: with a window pending at the fall, such as a Trade request or a party invite (a second character through GM or the partner of the second pair), `!hp 0`. If no pending window is stageable, record `pending-window branch not reached` and keep it in the parent state.
6. Each trial: raise and recover before the next. Record the time from `!hp 0` to the K.O. window and the K.O. window to the prompt.
7. Cleanup: full HP/MP, position back to the start pose. If a client dies unexpectedly, run `python3 scripts/reference_stop.py reset-sql --char-id <id>`.

Scenario text: "Interaction pair: K.O. with the main menu, equipment or item list open, or a window pending (menu closure and rows allowed while K.O.)". Related rows: `combat: Defeat: menu key ignored while defeated`, `combat: Raise: Revival prompt 'Allow yourself to be revived?' and help text`.

## Block G4: zone line or warp with menus open (kuluu-next-f6s0.72.4)

Server class: shared eligible. Do the warp first, then the zone line.

1. Warp trial: open main menu, then Item list, then a submenu (for example the item action list). Verify a three-deep stack in `menu`. Send `!zone 230` (Southern San d'Oria) with the stack open. Wait for arrival (`player.zone==230`). Record, both sides: menu stack at arrival (open or closed, which level), input focus, the HUD (HP bar, party list, area name), whether the first key goes to the world or the menu, the chat lines, the zone-in event.
2. Return trial, same with `!pos 147 -49.7 116 100` (full zone change) once more, but with the main menu only. Record the same.
3. Zone line trial (one yalm from a line): in zone 100, `!pos` next to the line toward the neighbouring zone. Hold `numpad8` toward the line; within the last yalm open the menu. Record whether the character keeps moving with a menu open, whether the zone line triggers, and the menu state at arrival. If movement halts at menu open, record `menu freezes movement; zone line not reachable by input` and keep that branch in the parent state. Choose the line by reading the map; record the zone ids.
4. Link: auction bid at zone (`kuluu-next-56mk.6`), follow cancel on warp (`kuluu-next-f6s0.37.2`): not run here.
5. End in zone 230 for the next blocks. Record the pose.

Capture: state and frame at 0 s before send, at the zone change begin, at arrival +1 s and +5 s, the menu stack, the focus.
Scenario text: "Interaction pair: zone line or warp crossed with the main menu, item list and a submenu open (menu stack, focus and HUD after arrival)".

## Block G8, part 2: NPC shop range and attack (kuluu-next-f6s0.72.8)

Server class: shared eligible for range; lock for attack. In zone 230, near a regular vendor NPC.

1. Pick a vendor: `!gotoname <vendor name>` for a regular shop NPC in Southern San d'Oria; record the name and the NPC id. Same NPC on both sides.
2. Shop open: talk to the NPC (reference `/targetnpc` + Enter; Kuluu agent `npc_talk`). Record the shop window, the first row, and the log lines.
3. Range loss: with the shop window open, force movement away. Window blocks input in the reference, so use `!pos <x> <y> <z> 230` to move 12 yalms away. Record forced close or not, any line, cursor state, camera, where focus returns. Repeat with `numpad2` held after closing the window to see whether the window blocks walking.
4. Attack: look up a mob id in the zone: `python3 scripts/synthetic_provider.py local N sql "SELECT mobid,mobname FROM mob_spawn_points WHERE mobid BETWEEN <zone start> AND <zone end>"`. If a city mob exists, `!spawnmob <id>` beside the player with the shop open, claim it with `!exec` on the mob, record forced close and the line. If no mob exists in the zone, record `no city mob row` and keep the attack-while-shop branch in the parent state.
5. Cleanup: `escape` to closed, `!despawnmob`, return to the start pose.

Scenario text: as G8 part 1.

## Block G5: chat entry and log controls during an event (kuluu-next-f6s0.72.5)

Server class: shared eligible. A playable event: one that holds the player (a normal NPC cutscene with prompts). Use `!cs <id>` on both sides, same id: pick an event with a menu choice from a zone 230 NPC (read the id from a prior recorded trial, for example `!cs 1`, read the answer). Record the id and which event block plays in both clients.

1. Start the event. Confirm in state that the event runs (`input_mode`, `menu`).
2. Inputs, in order, each once, with a state read after each:
   - open chat entry (`/` or Enter), type `hello` through `pair_drive.py text`, send (Enter). Record whether the chat line opens, whether the text is entered, whether the line sends, whether it appears in the log, where focus is.
   - log scroll: page keys (`pageup`, `pagedown`) and the wheel. Record whether the log scrolls and the scroll position.
   - menu key (`menu`). Record whether the menu opens.
   - cancel binding (`escape`). Record whether the event cancels, the cancel line, and the cleanup of the state after the event ends.
3. Repeat with the chat line open first, then the event start: does the event start with chat entry open, and which cancels first.
4. After the event: `reset`, confirm the chat line closed, `menu==""`. The event may need `/shutdown` and a relaunch if the character is stuck; record it and keep the rest in the parent state. Pending-update and missing-acknowledgement behaviour (`kuluu-next-f6s0.18.28`) is not in scope.

Capture: state after each input, frames at the event window, with chat open, after scroll, the chat log lines.
Scenario text: "Interaction pair: chat entry, sent line, log scroll and menu keys during a playable event (inputs consumed and cancel binding)". Related row: `chat: Chat log wrap, indent and line count during events`.

## Evidence JSON

`docs/interaction-pairs-paired-observations-<date>-<actor>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair, second pair if any), per-block per-trial results with state JSON paths, frame paths (absolute), chat lines, GM answers, timings (labelled `indicative` under 25 fps), verdicts, and the cause for anything not run.
Each verdict is one of matched, intentionally different, failed, unverified. Differences carry a reason class. Do not record a score as matched ratio.

## Not reachable or conditional (blockers stated)

| Gap or branch | Condition | Blocker |
| --- | --- | --- |
| G8 player trade, G7 pending-window branch | needs a second leased pair as partner | An empty pair pool: run `python3 scripts/provision_trial_pair.py --pairs 2`. |
| G8 shop attacked branch | needs a mob row in zone 230 | `mob_spawn_points` may be empty in the city; record `no city mob row`. |
| G4 zone line | menu may freeze movement | Observed result in the reference decides; record, do not guess. |
| G7 raise prompt | `sendRaise` route not verified | Unverified GM route; the first try reads the answer. |

No gap is blocked now: every gap has a reachable first step.

## Cleanup

1. `!despawnmob 17187262`, test items removed (`!delitem`), gil, position and job back to the saved chars-before rows (`!pos`, `!changejob`).
2. Reference `/shutdown`, SIGTERM an owned pid only after 45 s, record it. Kuluu `/shutdown`. Confirm both sessions are gone, no `accounts_sessions` row.
3. `python3 scripts/synthetic_provider.py local N lock release`; record the checksum line. Release the pair lease after confirmed logout.
