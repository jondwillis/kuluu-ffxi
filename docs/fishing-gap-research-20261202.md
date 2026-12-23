# Fishing census gaps: static reference research

## Sources

- Beads: `kuluu-next-dwfc.2.3`, `kuluu-next-f6s0.29.3`, `kuluu-next-f6s0.29.4`, `kuluu-next-dwfc.2.2`, `kuluu-next-dqg`, `kuluu-next-f6s0.29.11`.
- Actor: `survey-e1c4-zz69`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no lease, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Recomp read: `generated/all/funcs_*.c` instruction comments. Nothing was copied. The rules below are observable descriptions.
- DAT read: `build/game-installs/30261102_0/ROM/21/57.DAT` (zone 248 event DAT, SHA-256 `c12f9ee791574528e5587f283324993b9d00f56c63a1eddde3503116d0ded270`) with `scripts/event_dat_blocks.py`.
- Guest addresses are locators only. Kuluu code must implement the rules, not the addresses.
- Timing note: the reference steps game time in whole 1/60 s ticks. At 30 FPS each frame is 2 ticks. Every fishing countdown below decrements in whole ticks.
- Packet offsets: "body" offsets exclude the 4-byte packet header, as Kuluu parses them.

Prior evidence reused, not repeated:

- `docs/selbina-fishing-location-observations-20261120.json` (SHA-256 `928914da…`): Selbina transect, pink refusal, bite at (46, −2.5, −47.5) heading 64.
- `docs/reference-citation-fishing-contracts.json` (FI-C1): open questions Q1–Q5. Its fight evidence is the October identity, not the November pin.
- `docs/fishing-recovery-arithmetic.md`, `docs/fishing-warning-observations.md`: October fight arithmetic. The November code below agrees with it.
- `kuluu-next-dqg` comments: phase-1 zone change and server `!logoff` during a status-57 fight.
- `kuluu-next-f6s0.29.11` notes and the 2026-11-29 actor-bound Chenon trial on xi-trial.
- `docs/trial-staging-recipes-20261201.json` recipe `fishing-bait-and-contest`.

## Status classes used below

- Status 50 (`0x32`): old fishing machine. Statuses 56–62 (`0x38`–`0x3E`): new fishing machine.
- 56 = waiting for a bite. 57 = fight. 58–62 = result and stop statuses.
- The new machine runs every frame for the own player (`0x10089100`, called from `0x1008e9a0`). The old machine is `0x100883e0`. Both have the same structure.
- LSB on xi-trial uses the new machine (56–62). The old-machine rules are listed only where they differ.

## Item 1. Hook timer width and status gate (`kuluu-next-dwfc.2.3`)

### Rule

1. s2c `0x037` carries the hook timer as an unsigned 16-bit value in seconds at body `0x46`. The status byte is at body `0x2C`.
2. The client converts the timer to 60 Hz ticks (value × 60).
3. The client arms the timer only on a transition into status 56 (or 50 for the old machine). The previous status must differ and the value must be above 0.
4. A repeat `0x037` with the same status does not rearm the timer.
5. If the actor's "status locked" flag is set, the client ignores the whole status update, including the timer.
6. On entry to fishing status, if no server timer arrived, the client picks a random wait of 900–1500 ticks (15.00–25.00 s, uniform over 601 values).
7. Entry also starts a 180-tick (3.00 s) input lockout and clears the early-reel flag.
8. While waiting, the client counts the timer down each frame. At zero it sends c2s `0x110` mode 2 (CheckHook) with zero parameters. Then it enters the fight phase.
9. During the wait, Enter or a direction key sets an early-reel flag. The timer stops counting while the flag is set.
10. After the 3 s lockout, Esc or the early-reel flag sends c2s `0x110` mode 3 with para 201, then goes to release. Early reel and cancel both send 201, not 200.
11. Enter or Esc during the first 3 s is not lost. The flag is kept and acts when the lockout ends.

### Locators

- s2c `0x037` handler `0x1009d0f0`, gate block `0x1009d477`–`0x1009d4e6`.
- Status-entry branch `0x10090b7e`–`0x10090c9d` in `0x1008f740`.
- Wait phase `0x100891c0`. c2s `0x110` sender `0x10088380`.

### Confidence

High for rules 1–8 and 10. Medium for rules 9 and 11: the early-reel predicate includes action codes that look like direction keys, but the exact key binding is unconfirmed.

### Paired-trial recipe (lock server: timing)

- Server: lock server (`server:lock`), FISHING_ENABLE=true. Timing needs packet timestamps without other users.
- Character: one leased character per client. Fishing skill staged by the SQL in `fishing-bait-and-contest`.
- Gear: Willow Fishing Rod (17391) in ranged, Little Worm (17396) ×12 in ammo.
- Position: `!pos 46 -2.5 -47.5 248`, then face heading 64 (sea). This position accepted /fish on both clients.
- Graphics: both clients at 30 FPS. Kuluu with `--graphics-profile saved` and matched settings.
- Inputs:
  1. Type `/fish`. Do not press any key until the bite or the miss result.
  2. Repeat 5 times.
  3. Type `/fish`, press Enter at about 1 s (inside the lockout). Wait.
  4. Type `/fish`, press Enter at about 5 s (after the lockout).
  5. Type `/fish`, press Esc at about 5 s.
- Capture on both clients: the server packet log with monotonic timestamps. Record each s2c `0x037` status 56 and its body `0x46` value. Record each c2s `0x110` with mode and para.
- Timing method: compute (c2s `0x110` mode 2 time) − (s2c `0x037` status 56 time). Expect body `0x46` seconds ± 2 frames. For steps 3–5, expect mode 3 para 201 no earlier than 3.0 s after status 56.
- Optional: a provider overlay that omits the timer (body `0x46` = 0). Expect mode 2 between 15 and 25 s.

## Item 2. Fish command refusal and bite label (`kuluu-next-f6s0.29.3`)

### Rule: refusal order

The `/fish` command runs these client checks in order. The first failing check stops the command.

1. Silent refusals: three state checks (a global event flag, the targeted entity state, and the player animation state). No message. Their exact game meaning is unconfirmed.
2. Status refusals: the client checks several player states (bit mask `0x75`). Each failure prints its own system message from message table 7, in chat mode 123 (pink). No packet is sent.
3. Facing-water check (see below). Failure prints message table 7 entry 73, "You cannot fish here.", in chat mode 123 (pink).
4. A global value equal to `0xD3` (likely zone 211) also prints entry 73 in pink.
5. If the client is already fishing, the command does nothing.
6. Otherwise the client sends the fish action (action category `0x0E`).

The client does not check the rod or the bait. The server checks them after the action arrives. A missing rod or bait never shows when the water check fails, because no packet is sent. The precedence is therefore: client status checks, then water, then the server's rod and bait checks.

### Rule: facing-water check

1. A debug override flag makes the check pass. It is off in normal play.
2. The client takes the player position and heading.
3. It builds a probe point 4.0 units ahead along the heading, raised 1.0 unit.
4. It casts a segment from the raised player position to the probe. Any collision on that segment fails the check (a wall or rail in front blocks fishing).
5. It casts a ray down from the probe point, up to 100 units.
6. The check passes only if that ray hits a surface of type 9 (water).
7. During the fight phase the client repeats this check every 64 frames. On failure it sends c2s `0x110` mode 3 para 200 (give up) and goes to release.

This explains the Selbina transect. The reference refused at x40 and x43 and accepted at x44.5 and x45 on z −44.5. Only the last two positions have water 4 units ahead.

### Rule: bite label

1. The s2c `0x115` handler shows no text. The bite and feeling lines come only from server message packets.
2. If the server sends no hook message, the reference shows no bite text. The overhead "Fish" gauge and the fight prompts still appear.
3. On fight start, the client selects a music slot. Size flag clear selects song 129 (`0x81`). Size flag set selects song 136 (`0x88`). The size flag is body 14 bit 0 of s2c `0x115`.
4. If body 14 bit 1 is set, the client plays a cue (id `0x389`) on the player actor.

### Locators

- Fish command `0x1007abf0`. Status check `0x101cd6a0`. Water check wrapper `0x10178d00`, body `0x10182ba0`.
- Refusal message `0x1012b220` (table at `0x10377478`, entry 7 = mode 123, message 73). Status messages `0x1012b2c0` (mode 123).
- Periodic recheck in the fight phase `0x100892b8`. Music slot write `0x100898b5`, consumer `0x10093f68`.

### Confidence

- Refusal order and pink colour: high. The colour matches the stored reference observation.
- Probe distance and surface type: medium-high. The constants are clear; the axis mapping of the 4.0 and 1.0 offsets is inferred.
- Bite label with no hook message: medium. The handler prints nothing, but the server message path was not traced end to end.
- Music slot meaning: medium.

### Paired-trial recipe (xi-trial)

- Server: xi-trial. No timing. Leased character per client.
- Gear: as item 1. A second character copy has no rod (unequip ranged) and a third has no bait.
- Inputs, at Selbina (`!pos <x> -2.5 -44.5 248`, heading 64):
  1. x = 40, 43, 44.5, 45, 46: type `/fish` at each.
  2. At x = 40 (dry), unequip the rod. Type `/fish`. Expect "You cannot fish here." (water before rod).
  3. At x = 46 (water), unequip the rod. Type `/fish`. Expect the server rod message.
  4. At x = 46, rod equipped, no bait. Type `/fish`. Expect the server bait message.
  5. At x = 46, face a wall or rail at 2 units if one exists, or face inland. Type `/fish`.
- Capture: chat line text and colour per step, and whether c2s `0x01A` category `0x0E` was sent (packet log).
- For the bite label, use a provider overlay that sends `0x037` status 56 and `0x115` with no message packet. Capture the screen 1 s after `0x115`.

## Item 3. Fight scoring, warning, timeout and release (`kuluu-next-f6s0.29.4`, `kuluu-next-dwfc.2.2`)

### Rule: fight setup from s2c `0x115`

- A second `0x115` during a fight is ignored.
- Field rules (body offsets, u16 unless noted):
  - stamina max and current = body 0;
  - arrow delay = max(body 2, 1);
  - regeneration = body 4 − 128 (signed);
  - arrow rate = max(body 6, 1) × 20;
  - success damage = body 8;
  - miss heal = body 10;
  - time limit = body 12 × 60 ticks;
  - size flag = body 14 bit 0; cue flag = body 14 bit 1;
  - intuition = u32 body 16.
- These match the October rules in `docs/fishing-recovery-arithmetic.md`.

### Rule: per-frame scoring

1. Elapsed ticks for passive recovery are capped at 4 per frame.
2. A golden prompt is chosen per arrow: two values a and b are drawn in 1–50 (0 becomes 1). The arrow is golden when intuition ≥ a + b.
3. Arrow wait: an accumulator grows by (ticks × arrow rate). When it reaches 6000, an arrow appears.
4. The arrow direction is random (left or right).
5. The arrow window is (rand mod (2 × arrow delay) + 2) × 10 ticks. A golden arrow window is × 0.7.
6. Early-input recovery: after 30 ticks of waiting, each frame with a direction input adds stamina: ticks × miss heal × 0.5. Corrected 2026-12-23 (`docs/fishing-november-arithmetic-20261223.json`).
7. While the arrow shows, the first frame with a direction input decides it:
   - correct direction: stamina −= success damage (× 2 if golden);
   - wrong direction: stamina += max(miss heal (× 0.25 if golden), 1).
8. If the window runs out with no input, the arrow ends with no stamina change.
9. While the arrow shows, the fish plays a small or large hit motion every 5–10 s (random, in whole seconds).
10. Every frame: stamina += regeneration × min(ticks, 4). Stamina is clamped to 0..max.
11. Gauge: the displayed value eases toward stamina by 15 % per frame. If that step is 1 or less, it snaps. The overhead gauge shows displayed × 100 / max.
12. When stamina reaches 0, the prompts stop. The fight waits for Enter.

### Rule: terminal actions in the fight phase

Checked each frame, in this order:

1. Enter: send c2s `0x110` mode 3 with para = trunc(current × 100 / max) and para2 = intuition.
2. Esc: send mode 3 para 200 (give up).
3. Time limit: count down. At 0, send mode 3 para 300 (time out).
4. Warning: when the remaining time first drops below 420 ticks (7 s), send mode 5 with para = trunc(remaining / 60). It is sent once, and only marked sent on success.

After any terminal send, the client waits for the result status (58–62).

### Rule: release

1. There is no fixed 3.25 s release delay in the client.
2. On a result status, the client stops the prompt motions.
3. It waits while any result motion (`fsh2`–`fsh6`) is still playing.
4. On the first frame after that motion ends, it sends c2s `0x110` mode 4 (Release) with zero parameters.
5. The delay therefore equals the length of the result motion. It depends on race and result.
6. If the status changes to idle or another non-fishing status first, no Release is sent. For statuses 1–4 the client sends Release at once.

The 3.25 s figure is a property of the result motion, not a client constant. Kuluu must take it from the motion length, or from a measured table per race and result.

### Locators

- s2c `0x115` handler `0x1009fd30`. Golden selector `0x10089ee0`.
- Scoring `0x10089850`. Constants: 6000 (`0x1770`), 30 (`0x1E`), 0.5, 0.7, 0.25, 0.15, 100.0.
- Fight phase `0x100892b8`. Result wait `0x100894bd`. Release `0x1008953a`.

### Confidence

- Setup, terminal actions, warning and release gate: high.
- Scoring steps 3–9: medium-high. Branch order is clear; the direction sign convention is not confirmed.
- Release delay per race: unknown until measured.

### Paired-trial recipe (lock server: timing and packet order)

- Server: lock server. Gear and position as item 1. Both clients at 30 FPS.
- Use a provider overlay or a GM fight fixture so that s2c `0x115` values are known.
  - Example values: stamina 1000, delay 6, regeneration 128, rate 10, damage 100, heal 20, time 20 s, flags 0, intuition 0.
- Inputs:
  1. Fight A: press no keys. Expect mode 5 para 6 near 13 s after `0x115`, then mode 3 para 300 at 20 s.
  2. Fight B: press Esc at 3 s. Expect mode 3 para 200.
  3. Fight C: press the shown direction for every arrow, then Enter when the gauge is empty. Expect mode 3 para 0.
  4. Fight D: press the wrong direction once. Record the gauge rise.
- Capture: packet log timestamps for `0x115`, every c2s `0x110`, each result `0x037`, and the Release. Record video of the gauge.
- Timing method: compute (Release time) − (result status time) per result. Repeat for each race available on leased characters.

## Item 4. Cleanup at zone change, logoff and disconnect (`kuluu-next-dqg`)

### Rule

1. Status exit: if the player status leaves 56–62 (and 1–4) while the machine is past the wait phase, the client:
   - hides the overhead gauge;
   - frees the fight state;
   - returns to the idle phase;
   - sends no packet.
2. The client sends no Release or give-up packet on any teardown path.
3. Scene teardown (zone change, logout, disconnect to the title) frees all fight state for both machines.
4. Zone-in initialisation clears the "fishing busy" flag and the early-reel flag. `/fish` works again in the new zone.
5. Actor reset clears the hook timer, the fallback timer and the input lockout.
6. s2c `0x052` with type 4 clears the "fishing busy" flag. The fish command sets this flag when it sends the action.
7. The fishing machine also clears the busy flag once it runs in a fishing status.

Per phase, the result is the same: wait, fight and release all end in the idle phase with no client packet. Server state cleanup is the server's job.

### Locators

- Status-exit cleanup `0x1008977e` in `0x10089100`.
- Scene teardown `0x10093b70` (called from `0x10014c10` and `0x10014c90`).
- Zone-in initialisation `0x10093720`. Actor reset `0x1008a350`.
- s2c `0x052` handler `0x100a2050` (type 4 at `0x100a20d5`). Busy flag set in `0x1007abf0`.

### Confidence

High for rules 1, 3 and 6. Medium for rules 2, 4 and 7: no send was found on these paths, but not every callee was read.

### Paired-trial recipe (xi-trial)

- Server: xi-trial. Gear and position as item 1. One leased character per client. A second leased GM character runs the server commands.
- Inputs, one cycle per phase (wait, fight, result):
  1. Zone change: `!zone 249` from the GM character on the angler, or walk to the zone line. Return. Type `/fish`.
  2. Logoff: server `!logoff` on the angler. Log in again. Type `/fish`.
  3. Disconnect: block the client's map traffic until timeout. Log in again. Type `/fish`.
- Capture: c2s `0x110` packets after the trigger (expect none), the gauge on screen, and whether `/fish` works after return.
- This item does not need the lock server. Packet absence is enough.

## Item 5. Chenon Fish Ranking contest (`kuluu-next-f6s0.29.11`)

### Rule

1. Chenon is actor 17793134 (`0x010F806E`) in Selbina (zone 248).
2. The zone 248 event DAT has one block for that actor, with events 65535 (default), 10006, 10007, 10008 and 10010.
3. Event 10006 is the contest menu. It has a client menu opcode `0xB3` sub `0x07` at entry + 36 (reused from prior notes). Kuluu currently cancels at opcode `0xB3`.
4. The reference menu, observed on 2026-11-29: "Ask about what?" with "Current rules", "Confirm an entry", "Withdraw an entry".
5. An explanation menu (GM `startEvent`) lists: "What is Fish Ranking?", "Explain the rules.", "How to register.", "Viewing results.", "Awards.", "No, thanks."
6. Events 10007, 10008 and 10010 are unmapped. Their roles (entry, ranking list, award) need a trial.

### Provider

- LSB implements the contest. Provider files on the trial image: `scripts/zones/Selbina/npcs/Chenon.lua`, `scripts/globals/fishing_contest.lua`, `src/map/fishingcontest.cpp`, and SQL tables `fishing_contest*`.
- xi-trial had contest status 2, fish 4469 (giant catfish), greatest size, and zero entries on 2026-11-29.
- The ranking list uses s2c `0x04D` fragments.
- The contest is one global row shared by all users. Any change needs the lock server.

### Locators

- `ROM/21/57.DAT` block 91. Menu opcode `0xB3` handled by the event VM in `generated/all/funcs_012.c`.

### Confidence

High for the actor and event ids. Medium for the role of event 10006. Low for 10007–10010.

### Paired-trial recipe (lock server: global state)

- Server: lock server. Stage the contest row with the `fishing-bait-and-contest` SQL (inspect first, then set).
- Character: one leased character per client, with a catch of the contest fish in inventory.
- Inputs:
  1. Talk to Chenon. Select each option of "Ask about what?" in order.
  2. Register an entry with the contest fish. Confirm the entry. Withdraw it.
  3. Advance the contest to the results stage. Talk to Chenon again.
- Capture: each menu and dialog frame, the event id in s2c `0x032`/`0x034`, the c2s `0x05B` options, and the s2c `0x04D` fragments.
- Restore the global contest row after the run.

## Items by trial need

| Item | Server | Reason |
| --- | --- | --- |
| 1. Hook timer | lock server | timing |
| 2. Refusal, water, bite label | xi-trial | text, colour and packet presence only |
| 3. Fight, warning, release | lock server | timing and packet order |
| 4. Cleanup | xi-trial | packet absence and resumed `/fish` |
| 5. Chenon contest | lock server | global contest row |

## Open questions

- Q-A: the exact key set behind the early-reel predicate (Enter and direction keys assumed).
- Q-B: the sign convention between the arrow direction and the left/right input.
- Q-C: the result motion length per race and result. This sets the Release delay.
- Q-D: the roles of Chenon events 10007, 10008 and 10010.
- Q-E: the music ids 129 and 136 as fight music. Confirm by audio capture.
