# Stage 49 on-screen checks

Author: implement-d433-w309, 2026-12-27. Nothing here was run or built. No Rust of stage 49 is compiled yet.
Build: branch `implement-d433-w309`, which contains stages 45 to 48. Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives `KD`, `AS`, `$BIN`, the probe, score and golden commands.
Here `OUT` is `artifacts/<actor>/s49`. `LOG` is the Kuluu log. Run the tests in each Bead's "Next check" note first.
`artifacts/` paths are in the main checkout. Not on this host: the frames of survey-b64a-w92, w104 and w107.
A row that says "differs" moves to matched only from a paired comparison within 0.9.

## Launches

| L | Server | Clients | Flags | Order | Time (estimate) |
| --- | --- | --- | --- | --- | --- |
| 1 | local `--why inject` | Kuluu only | `--timing --sound --master-volume 0.001`, `RUST_LOG=info,combat=debug` | 37, 627, 2732, 569, 608, 1443, song pose | 35 min |
| 2 | shared | Kuluu only, leased GM character | `--timing --sound --master-volume 0.001`, `RUST_LOG=info,combat=debug` | solo chain, shallow water | 20 min |
| 3 | local `--why other` | pair, LIVE reference, two `headless_partner.py` | `--timing` | Valkurm footmarks, mount, then party | 45 min |
| 4 | local `--why overlay --zones 70,280` | Kuluu only | default, `RUST_LOG=info,chat_log=debug` | race, then garden | 30 min |

Launch and local-server commands are as in the stage 45 sheet. Keep GM lines 2 s apart (3 s for a partner).
`!exec ...injectActionPacket(player:getID(),...)` targets the character of the client that sends it. Send every L1 line from Kuluu.

## L1: local inject, Kuluu only, zone 270

Fixture: GM character at `-180 30 -314` in zone 270. `!synmob <model>`, then target the mob. `id` is the mob id.
Seed with `local N synmob --zone 270 --model <model>` before login if `!synmob` needs it. Capture each with `motion_trace.py` or a 10 fps burst.

### w7r7.182 and w7r7.183 (one injection)
- `!synmob 37`, `!exec GetMobByID(id):injectActionPacket(player:getID(),11,169,0,0,185,147,5)`.
- Line: reads `Tachi: Kagero`, with the colon. Reference line stored (w104 JSON).
- Popup: `LOG` shows `POPUP target=<own id> text=5 style=SelfDamage`; the number is salmon red.
  If it is white with the own id as target, that is a real defect; record `self_char_id`.
- Stored half: the text is enough for the line. The popup colour frame is not on this host.
  The w104 capture sent the line from the reference, so its white popup does not count. If red, record it on w7r7.183 as not a Kuluu bug.
- Rows: `world-render` "Monster family huf (model 37): mob skill animation 169 ..." (needs motion and effect too, so a live reference);
  `combat` "Damage popup colour on the local player for a monster skill hit ...".
- Golden: none.

### w7r7.181 cnt0
- `!synmob 627`, idle, `!exec GetMobByID(id):entityAnimationPacket('cnt0')`.
- Pass: the jump motion plays and a puff shows. The puff is inferred from `dcnt` to `damg`; record what you see.
- Also run it while the mob walks: the front routine `cnf0` plays.
- Stored half: w104 JSON text only. Scoring the motion and puff needs a live reference.
- Row: `world-render` "Monster family ork (model 627): model routine cnt0 ...". Golden: none.

### w7r7.180 point hold
- `!synmob 2732`, stand 10 yalms away, `!exec GetMobByID(id):injectActionPacket(player:getID(),11,1036,0,0,185,1395,5)`.
- Pass: clip, flash and burst show. The mob stands on you for 98/60 s (from the stage's start), then returns at once.
- Stored half: not enough (frames absent). Score with a live reference; otherwise record the trace on the Bead.
- Row: `world-render` "Monster family humes_Ingrid (model 2732): mob skill animation 1036 ...". Golden: none.

### w7r7.185 attach mode 10
- `!synmob hold 569`, `!exec target:injectActionPacket(player:getID(),11,222,0,0,185,478,5)`; capture 3.4 to 4.0 s.
- Pass: the dust stands at your feet, not at shoulder height beside you.
- Stored half: enough for the placement (w107 JSON). Height in detail needs a live reference.
- Row: `world-render` "Monster family skel (model 569): ... mob skill animation 222 ...". Golden: none.

### w7r7.186 velocity tracks
- `!synmob 608`, `!exec target:injectActionPacket(player:getID(),11,655,0,0,185,953,5)`; capture 1.5 to 4.5 s.
- Pass: the stream starts on the target side within 0.3 s of 3.6 s, with a similar extent.
- Stored half: enough for the start time. The extent needs a live reference.
- Row: `world-render` "Monster family ryu_ (model 608): ... mob skill animation 655 ...". Golden: none.

### w7r7.188 monster range byte
- `!synmob hold 1443`, then `!exec target:entityAnimationPacket('calg')`, then `'shlg'`, then `'lc01'` as the control.
- Pass: no motion for `calg` and `shlg`; `lc01` still moves the arm.
- Stored half: enough (the reference plays nothing).
- Rows: `world-render` "Monster family tar (model 1443): ... model routine calg ..." and the `shlg` row. Golden: none.
- At risk: a player with no ranged weapon still sings with `lc00`. Cheap check: `!changejob BRD 75`, empty ranged slot, cast one song.

### L1 risk checks
- Attach mode 10 is on 1312 generators in 63 files, 29 of them zone files; velocity tracks on 159 generators in 63 files.
  No matched row is named. Cheap check: one look at the zone ambience of L1 and L2; unit test `matrix_modes_turn_with_the_joint_of_the_caster_or_the_target`.
- Weapon skill names: also a monster skill with id below 256 now reads the install name. Test `weapon_skill_names_come_from_the_install_command_table`.
- cnt0 and counters (991 files): combat counters reach `cnt0` through `dam0` spikes kind 63. Cheap check: one solo counter on a MNK.
  The door NPC row "DAT-only keys ... silent in both clients" lists `cnt0`; no `cnt0` there, expected unchanged.
- Point hold: only files 50683, 4117, 50703 and 61017 carry stage 0x7A.

## L2: shared server, Kuluu only

### ptu4.41 Skillchain line timing
- Fixture: leased GM character, MNK or WAR with a club, any safe zone with a mob that survives two weapon skills.
- Inputs: equip Ash Club 17024, `!tp 3000`, Brainshaker, `!tp 3000`, Shining Strike (Impaction).
- Measure: from the `uses Shining Strike` line to `Skillchain: Impaction`. Pass: 1.0 to 1.2 s, and the `uses` line time is unchanged.
  `LOG` line `ADDITIONAL EFFECT caster=` marks the stage. A line at 8 s means the viewer never reported the stage.
- Stored half: enough (`docs/skillchain-menu-paired-observations-survey-b64a-w105-20261227.json`).
- Row: `combat` "Battle log: the Skillchain line prints with the chain effect, about 1 s after the weapon skill line". Golden: none.
- At risk: skillchain lines and line order around a chain. Cheap check: kill with the closing skill and read the order of the
  defeat line and the chain line. Record the order; the reference order is not observed.

### fk50.231 shallow water
- Inputs: `!pos 250 4 -158 103`, run 5 s in the water, stop, walk 5 s. Census the step generators (`0800`, `a801` to `a804`, `w800`).
- Pass: running spawns `0800` and `a801` to `a804`; walking spawns `w800`; droplets show in one frame.
- Stored half: ids in `docs/mount-footmark-spirit-paired-survey-b64a-w106-20261227.json`. If it has no frame on this host, do this block in L3.
- Row: `world-render` "Footstep step splash generators on shallow water (ground material 8)". Golden: none.
- At risk: material 9 ripple rows. Cheap check: one run through material 9 water, ripples unchanged.

## L3: local, pair with LIVE reference, two headless partners

Fixture: Kuluu K and reference R, same party later. Partners H1 (leader) and H2 (away). `!zone 103` for K and R.

### fk50.229 footmarks of another runner
- Inputs: K and R about 1 yalm apart on dry sand. R holds numpad 8 for 5 to 6 s while K stands. Census `fmrk` in both each 0.2 s.
  Repeat with both running, then with R more than 30 yalms from K's camera.
- Pass: K draws R's footmarks and puffs, count within one element per 3 s of running; none beyond 30 yalms.
- Stored half: `docs/footmark-remote-runner-paired-survey-b64a-w98-20261227.json` is enough; the live reference is the runner.
- Row: `world-render` "Footstep Effects: footmarks behind another player running on dry ground". Golden: none.
- At risk: own footmark and dust rows, and particle counts in crowds. Cheap check: the both-run census (own count unchanged).

### f6s0.30.32 remote rider of a non-chocobo mount
- Inputs: R `!addallmounts`, `/mount Raptor`; K traces 10 s with `motion_trace.py`. Dismount (`!deleffect 252`).
  Then mount again, K `!zone 230` and back `!zone 103`, and check the already mounted rider.
- Pass: no `chi0` in K's trace (idl straight to `5hi0` or `6hi0`); after zone-in R sits on the mount, not in `idl`.
- Stored half: enough (w106 JSON). Row: `world-render` "Mount start seen by another player: rider clip before the non-chocobo mount clip".
- Golden: none (`remote-mount-after-spawn` is named in an older sheet but is not in `docs/trial-goldens/`).
- At risk: own mount start and chocobo rider seat rows. Cheap check: K mounts a chocobo (`!mount 0`) and a Raptor once; R and K watch.

### f6s0.37.19 party row order, and f6s0.37.18 sub-target cursor
- Fixture: H1 invites H2, then K, then R. H2 `!zone 100`. K job DRG/WHM with a wyvern out (`/ja "Call Wyvern" <me>`).
- Order (needs LIVE reference; the non-leader reference view was never captured): frame both party windows.
  Pass: K reads K, H1, H2, R; R reads R, H1, H2, K. H2 (away, index 0) is not above H1.
- H2 `!zone 103` and back to 100: order unchanged. H1 removes H2 and invites again: H2 goes last.
- `/pcmd` tokens: `/echo <p1> <p2>` follows the rows.
- Cursor: K types `/ma "Cure" <stpt>`. Down visits rows, never the wyvern. Tab does nothing. Marker is blue-violet.
  Enter on H2 prints `You cannot attack that target.` A macro with the cast and then `/echo done` prints after confirm.
- One value to record: R's marker colour on a same-zone member beyond 25 yalms with the cursor open.
- Stored half for the cursor: `docs/stage45-checks-implement-d433-w299-20261227.json`.
- Rows: `targeting` "Party sub-target cursor <stpt>: own pet in the cycle and Tab stepping" and "... confirm on a member in another zone".
  f6s0.37.19 has no scorecard row (census gaps f6s0.37.21 and .22 are separate and not fixed). Golden: none.
- At risk, same party, one pass:
  - `party` "Alliance party list window ...", "Member leaves the party (/pcmd leave) and both lists update",
    "Party list: member in another zone drawn dim with zone", "Party menu Chg. Leader and Rmv. Member ...":
    covered by the zone, leave and invite steps. Alliance order needs unit test `party_windows_keep_the_list_order` only.
  - `party` "Party list arrow cursor on the targeted member's row" and "Party menu Rearrange ...": target H1, then one Rearrange swap.
  - `targeting` "Party sub-target cursor <stpt> on a typed line ..." (same cast) and "Sub-target cursor with Target Cursor keys
    bound to T, G, B, M" (bind, then move a world sub-target four ways once).
  - `targeting` "/target <pN> and <aNN> ..." and `chat` "Text placeholders for pets, party slots ...": the `/echo` step and `/target <p1>`.
  - Other pointers drawn from `menu_cell_art.rs` keep their colour: open the main menu once.

## L4: local overlay, Kuluu only

### 5ezze (trace only, no fix)
- Fixture: zone 70 race desk, setup of `docs/runsheets/race-garden-brenner-overlays-survey-b64a-w12-20261227.md` sections 3 to 5 A.
- Inputs: `!exec player:setLocalVar('synE',427)`, Talk on Alangriche, run the official race to the black screen.
- Read the last `log hold` line with `kind=Social`: `event_open`, `protected_rows`, `shown_rows`.
  `event_open=true`: record the dialog's choices or grid. `protected_rows` over 1: record the dialog prompt and the newest race line.
  Both false or 0 with `shown_rows` frozen: record it as a pointer or cursor hold.
- Stored half: not needed for the trace. Row stays: `chat` "Chat log window height on the black screen after the chocobo race (event 427)".
- Golden: `chocobo-race-desk-official-70-427` (setup check only).

### f6s0.24.15.3 script words 0x1100 to 0x113F
- Fixture: `!zone 280`. Run event 1039 (actor 17924137) with parameter 0 set to a node mask: `!cs 1039 <mask>`.
- Pass: during the event, and after a second event reads the words, exactly one actor of each grove pair is visible.
  Count with `target_probe.py` or the entity list. Also record whether the hide lasts after the event (unknown).
- Unchecked: that `!cs` passes parameter 0 to this event, and that it binds actor 17924137.
- Stored half: none. The static chart `docs/charts/content-garden-node-model.md` decides the count. Scoring needs a live reference.
- Row: none. Golden: `event-keep-mog-garden-susuroon` is a cheap check that another garden event still keeps its actor.
- At risk: any event that used these words read 0 before. Unit test `a_later_event_reads_the_script_words_an_earlier_one_wrote`.

## Cannot decide here

| Check | Missing |
| --- | --- |
| w7r7.180, .181 scoring | w104 frames; a live reference |
| w7r7.185, .186 extent and height | w107 frames; a live reference |
| f6s0.37.18 marker red and yellow ranges | not implemented |
| 5ezze fix | cause unknown until the L4 trace |
| f6s0.24.15.3 hide after the event | not observed in either client |
