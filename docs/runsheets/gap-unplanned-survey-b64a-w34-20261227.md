# Open census gaps that had no runsheet

Author: survey-b64a-w34, 2026-12-27. Desk work. No client, server, lease or slot was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `build/lsb-server` HEAD `73e01519`. Every "Expect" line is a prediction, except where it says "recorded".
"Unchecked" marks a fact that only a live step can confirm.

## Contents

- [Before dispatch](#before-dispatch)
- [Partly settled by stored evidence](#partly-settled-by-stored-evidence)
- [Title screen](#title-screen)
- [Login A: shared server, zone:100 lease](#login-a-shared-server-zone100-lease)
- [Login B: shared server, no lease](#login-b-shared-server-no-lease)
- [Login C: shared server, one reference](#login-c-shared-server-one-reference)
- [Login D: local server, injected packets](#login-d-local-server-injected-packets)
- [Login E: local server, five characters](#login-e-local-server-five-characters)
- [Mac mini only](#mac-mini-only)
- [Cannot run on a current host](#cannot-run-on-a-current-host)

## Before dispatch

- Merge state: `implement-084c-stage39` and `-stage40` were unmerged on 2026-12-27. Build Kuluu from `main` after the merge.
- Claim the owner Bead of each gap, lease the pair, and snapshot every row that you stage.
- Script start: `scripts/pair_drive.py preflight`. Keep GM lines at 115 bytes or less, 2 s apart.
- Marks: **timing** needs `--timing` on both launchers. **quiet** needs a quiet host. **focus** takes the focus lease.
- Goldens that `pair_drive` cannot record are frames or traces. File them under `artifacts/<actor>/<golden name>/`.

| Group | Server | Gaps | Clients | Client minutes (estimate) |
| --- | --- | --- | --- | --- |
| T | shared (login only) | 1 | 2 | 15 |
| A | shared, `zone:100` | 5 | 2 | 75 |
| B | shared | 5 | 2 | 60 |
| C | shared | 1 | 1 | 30 |
| D | local `--why inject` | 2 | 2 | 35 |
| E | local `--why db` | 1 | 2 plus 3 headless | 35 |
| M | local, Mac mini | 1 | 2 | 15 |
| none | - | 1 | - | - |

## Partly settled by stored evidence

No gap in this sheet is fully settled. Do not collect these halves again.

| Gap | Stored half | What is left |
| --- | --- | --- |
| Level-up line order (`ptu4.33`) | `artifacts/parity-o9ra1-combo-20261220/summary.json`: one Combo kill, both clients print Surveyref then Surveynat; reference spacing 0.33 s | dense capture, swapped roles, two more fights |
| Name pulse (`f6s0.37.9`) | `docs/targeting-menu-zoom-paired-observations-implement-084c-w778-20261226.json` (stage40): reference at 15 FPS, 1.5 s, 187 to 201.5 | 30 FPS series, `<stnpc>` role, untargeted |
| Shami edges (`f6s0.28.20`) | `artifacts/survey-shami55/cancel-result.png`, `full-result.png` (reference, 2026-11-28) | zero entry, obtain line, Kuluu half |
| Mounted remote player (`fk50.214`) | `docs/two-client-paired-observations-survey-b64a-w20-20261227.json` case A5: first draw matched | re-spawn, `/mount` seen by Kuluu |
| Hidden body shadow (`agai.1`) | `docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json`: only drawn actors cast (code) | the paired frames |
| Shadow on a model (`fk50.39`) | same file: the shadow mesh is terrain triangles (code and draw log) | one paired frame |

## Title screen

### T1. Coplanar flicker in the zone 130 title scene (`kuluu-next-zf1e`), **timing quiet focus**

- Fact: file id 23 lists the title movies. Only `ex1c` names zone 130. The reference picks a movie at random, and it has no override.
- Fixture: a clone of the install where every listed movie is `ex1c`. Both clients use it.
  `python3 docs/runsheet-scripts/title_scene_install_survey_b64a_w34.py --game build/game-installs/30261102_0 --movie ex1c --out build/<actor>/title130`
  (tested offline: 19 stages renamed). Delete the clone at the end.
- Inputs: reference `run-reference.py --timing --game <clone>` with no `--character`. Kuluu
  `env -u KULUU_CREDENTIALS_FILE -u KULUU_CHARACTER KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --timing --graphics-profile saved --game <clone>`.
  Capture 60 s at 30 FPS on each: `burst_capture.py` with `--line '!exec local x=1'`, and `capture_keydrive.py --burst --fps 30 --seconds 60`.
  Unchecked: the reference stays on its title screen with credentials, and `burst_capture.py` runs there. Else use `capture_windows.py`.
- Compare: step the frames for faces that change A-B-A on still geometry (bridges, rock tops). Match the site to the pair list in the Bead note.
  Golden `title130-flicker`.
- Expect: the reference shows no flicker. Kuluu: unknown; one midday pass at 13 FPS showed none. The user report has low sun.
- Score: matched when neither client flickers over the whole scene. A Kuluu-only flicker is `different`, `needs-fix`.

## Login A: shared server, zone:100 lease

`BEADS_ACTOR=<A> python3 scripts/lease.py acquire zone:100 --ttl 30m --note kuluu-next-rlxx8`. Renew; the group runs past 30 minutes.
Two characters, both from the leased pair. Order: A1, A2, A3, A4. A2 needs low jobs; A4 changes jobs and zones.
Restore at the end: held mobs, jobs, exp, Records of Eminence, mounts, positions. Release the lease.

### A1. Settled engaged-lock eye, target straight ahead (`kuluu-next-rlxx8`), **timing quiet**

- Fixture (recorded, `docs/sub-target-cursor-camera-paired-implement-d433-w193-20261227.json`):
  `pair_drive.py face -202 -50.3 195 -202 205`; `pair_drive.py hold-mob 17186864 -202.5 -50.3 201.5` (Wild Rabbit; height unchecked).
- Camera: match the start pose before the engage with `camera_view.py` (same pitch, look-rot and distance).
  Launch the reference with `FFXI_MOTIONLOG=<file>` so that its eye rows are readable.
- Inputs: `!pos` again (it resets the view north), engage, lock. Wait 5 s. Repeat three times from the same start pose.
- Compare: settled eye relative to the player, pitch, yaw. Reference: motion log. Kuluu: key-drive `world_input` camera.
  Also record the achieved FPS of both; discard a run under 28. Golden `lock-pose-ahead`.
- Expect (recorded, at 7 to 12 FPS): reference eye height 1.77, pitch -11.1; Kuluu 2.33, -16.0.
- Score: matched when eye is within 0.1 yalm and pitch within 1 degree.

### A2. Level-up line order (`kuluu-next-ptu4.33`), **timing quiet**

Run it with A3: the same kills advance the objective.

- Fixture: `!changejob MNK 6` and `!capallskills` on both; one party; Tunnel Worm `17186833` (recorded, w36).
  Read exp from the status window. `!givexp <n> <name>` so that each is 20 short of level 7. A Combo kill gave 48 each (recorded).
  Accept the A3 objective before the first kill.
- Inputs, per fight: `!exec GetMobByID(17186833):setHP(1)`, engage, `!tp 3000`, `/ws "Combo" <t>`.
  Start `burst_capture.py --fps 4` (or faster) before the weapon skill. Tap s2c `--ids 0x029,0x02D,0x061 --payload` on the reference.
  Fights 1 and 2: the same roles. Fight 3: Kuluu and the reference exchange characters (relaunch; unchecked that the pool permits it).
  Reset between fights: `!changejob MNK 6`, then `!exec player:delExp(<n>)` to the 20-short value. Unchecked: the exact reset.
- Compare: order of the two "attains level 7!" lines in `chat`, their spacing, and the packet order. Golden `attains-order`, path `chat`.
- Expect: each client prints in packet order (party order of the award), not own-first. Recorded once: Surveyref first on both.
- Score: matched when the three fights give the same order on both. A capture with one line per frame also gives spacing.

### A3. RoE Current row and detail after a kill (`kuluu-next-5syp`)

- Fixture: snapshot `chars.eminence` for both. Record 12 "Vanquish Multiple Enemies I" (goal 200, needs mob exp).
- Inputs on both: Quests > Records of Eminence > Objective List, accept record 12 (category unchecked). Tap `--ids 0x111 --payload`.
  After one A2 kill, open Current; capture row and detail. After A2, log out, log in, and open Current again.
- Compare: `menu_stack`, row text, progress number, detail text, `0x111` slot values. Golden `roe-progress`.
- Expect: 1/200 after the first kill on both, 3/200 after A2, the same after relog. A second timed objective can appear at login.
- Score: matched when both show the same number and text before and after relog. Restore: Remove the objective, compare the snapshot.

### A4. Shadow of one actor on another actor's model (`kuluu-next-fk50.39`, projected shadows only)

- Fixture: Vana hour 6 to 9 or 15 to 18 (low sun), Config Shadows High on both. No GM needed beyond `!pos`.
- Inputs: the two characters stand 1 yalm apart, so that one silhouette crosses the other's legs. Turn the camera to the receiver.
  Capture one frame each. Swap the two positions and capture again.
  On the reference also take one draw log (`scripts/reference-patches/drawlog-frames.patch`; unchecked that a patched root is on this host).
- Compare: a dark projected shape on the model, or none. Golden `actor-shadow-receive`.
- Expect: none on either; the reference draws the silhouette on terrain triangles only.
- Score: matched when neither draws it. The point-light gap of this Bead waits for `kuluu-next-5idj`.

### A5. Mounted remote player: re-spawn, and `/mount` seen by Kuluu (`kuluu-next-fk50.214`)

- Fixture: `!changejob WAR 20`, `!addallmounts` on both. Stand 6 yalms apart on open ground.
- Case 1: the reference rider types `/mount "Chocobo"` (name form unchecked); Kuluu observes. Capture within 5 s.
- Case 2: rider stays mounted. Observer: `!zone 101`, then `!zone 100` and `!pos` back. Capture at 5 s and 15 s.
  Run it once with each client as observer.
- Compare: rider, mount and nameplate drawn; `entities[name=<rider>]` status. Golden `mounted-respawn`.
- Expect: both draw all three in every capture.
- Score: matched when each observer draws all three. Restore: `/dismount`, jobs, position.

## Login B: shared server, no lease

Two characters. Order: B1 (needs fresh clients), B2, B3, B4, B5. No mob is moved.

### B1. MOVE2 leg preempted before arrival (`kuluu-next-f6s0.18.11.8.8`), **timing**

- Source: `docs/event-move2-preempt-candidates-survey-b64a-w13-20261227.json` (static). Zone 23 event 20, actor `16871591`.
- Fixture: `!zone 23`, then `!pos 239 -1 -225 23` (ground there unchecked). Start both clients fresh for each run.
- Inputs: install the traces first: `reference_event_trace.py --port <P> install --ids 16871591` and
  `--socket <S> start` for Kuluu. Then `!exec player:startEvent(20)`. Do not press Enter before the walk ends.
  Poll `pair_drive.py state --scene` every 0.25 s for the walker position until it stops.
- Unchecked: the walker appears (the server has no NPC row for it), and `state` lists it.
  If it does not, use event 48 in zone 116 on the local player.
- Compare: position and height when the second request arrives (about 2.2 s), path, arrival point, speed. Golden `move2-preempt`.
- Expect: the leg to (239.385, 0.070, -241.151) stops one step, then continues at 4.0 yalms per second (1.3 before). No height jump.
- Score: matched when height and arrival are within 0.1 yalm and speed within 5 percent.

### B2. Target name pulse (`kuluu-next-f6s0.37.9`), **timing quiet focus**

- Fixture: zone 230, `!pos -2 -2 50 230`, `/targetnpc` Ephauge (recorded, w778). Fixed camera.
- Inputs: three series of 4 s at 30 FPS on both: hard target, `<stnpc>` candidate (`/check <stnpc>`), untargeted.
  Reference `burst_capture.py --line '!exec local x=1'`; Kuluu `capture_keydrive.py --burst`.
- Compare: green level of the glyph pixels per frame: period, range, shape. Golden `name-pulse`.
- Expect: reference period 0.75 s at 30 FPS (frame-counted: 1.5 s at 15 FPS, recorded), flat top then dip. Kuluu is a sine, 172 to 227.
- Score: period within one frame, amplitude within 10 percent, the same roles pulse.

### B3. Named chocobo in the debug header (`kuluu-next-f6s0.48`)

- Fact from server data: the header `{ChocoboName:0} {ChocoboName:1}` is event string slots 0 and 1. The server sends first and last name
  (`debug_vm.lua`, `startEventString`). No raised chocobo is needed. `!cs2 <csid> <s1> <s2> <s3> <s4>` sends strings.
- Inputs on both: `!zone 234`, then `!cs2 551 Alpha Beta x y` (551 is the Bastok Mines debug event). Capture. Close with Escape.
  Then `!cs2 551 Gamma Delta x y` to prove the slots change.
- Compare: `menu`, `menu_stack`, the header text in frames. Golden `chocobo-name-slots`.
- Expect: "Debug menu for Alpha Beta:" on both. Unchecked: the space between the slots, and that Kuluu keeps the strings of `!cs2`.
- Score: matched when the header text is equal.

### B4. Shami retrieval edges (`kuluu-next-f6s0.28.20`)

- Fixture: `!pos -53.9 0 10.8 246`, `!exec player:addSeals(20,2)`, `!exec player:setCharVar('ShamiPurchasedOrbs',1)`.
  Snapshot `char_points`, the var and the inventory.
- Inputs on both: Talk, Retrieve Kindred's crests, then at "Enter number:": (a) Escape, (b) `0` Enter,
  (c) `5` Enter with free space. (d) Fill the bag with `!exec for i=1,80 do player:addItem(16535)end`, then enter `5` again.
  Read seals after each: `!exec player:printToPlayer(tostring(player:getSeals(2)))`.
- Compare: `chat` lines, `menu_stack`, seal count, `inventory.used`. Golden `shami-edges`, paths `chat`, `menu_stack`.
- Expect (recorded reference): (a) "What? Changing your mind again? ..."; (d) "You cannot obtain the Kindred's crest." and
  "Come back after sorting your inventory.", balance unchanged. (b) probably the line of (a). (c) "You obtain 5 Kindred's crests!", 20 to 15.
- Score: one result per case; matched when lines and balance are equal.
- Restore: delete the swords (`!exec for i=1,80 do player:delItem(16535,1)end`, unchecked), seals, var, position.

### B5. Symbol codes EF 29 and EF 2A (`kuluu-next-nvjp6`)

- Facts from the DAT scan of 30261102_0: only zone 50 entry 6210 uses them, as `[EF 2A/EF 29]` chosen by params 21 to 32.
  The entry is printed inside Sorrowful Sage's event 278 (actor `16982179` block references it).
- Inputs on both: `!zone 50`, `!exec player:startEvent(278,1,0,0,0)`. Choose the preference item rows, then "Low-grade items".
  Capture the list (params 0: EF 2A). Choose one item to add it; capture again (expected EF 29 on that row).
  The menu path is unchecked. The server script ignores the update, so note any stall.
- Fallback for EF 2A only: `!exec player:messageSpecial(6210,0,0,0,0)` prints the list in the log.
- Compare: glyph shape, colour, width (`ink_metrics.py`). Golden `symbol-ef29-ef2a`. Add the reference frame to `reference_frames.py`.
- Expect: two small state marks, one for "not preferred" and one for "preferred". Kuluu prints U+FFFD.
- Score: a new row, `different`, `needs-fix`, until Kuluu maps both. Then matched when both marks agree.

## Login C: shared server, one reference

### C1. Flowerpot glow generator count per zone-in (`kuluu-next-f6s0.24.31`), **timing**

- Fixture: own character, own Mog House. Porcelain flowerpot `216` placed through Layout.
  Then `!exec player:findItem(216,1):setExData({step=10,kind=2})` (step 10 is mature, kind 2 herb, location 1 is the Mog Safe; the live call is unchecked).
  Enter the house again. The model is file `0x8193` with `kah1-3` and `fl00-03`.
- Inputs: reference only. Ten times: leave the house, enter, wait 10 s, run `reference_particle_census.py --port <P> --id effe`.
  Do not open the gardening view. Record Vana time, camera distance and whether this was the first load of the model.
  Ten zone-ins near Vana 22:00, ten near 03:00. A Vana day is 57.6 minutes; each set takes about 3 Vana hours.
- If a zone-in has no instance: set the step to 5, then 10, and census again.
- Compare: instances per generator per zone-in. Golden `flowerpot-generators`. Kuluu is recorded: all 7 every time.
- Expect: 7 of 7 in most entries, with some 0 or `fl00` only.
- Score: a named rule makes a needs-fix row; random counts close the gap. Restore the pot, layout and items.

## Login D: local server, injected packets

`BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why inject`. Order: D1, D2.
Label results `synthetic provider (not LSB-produced behaviour)`.

### D1. Shadow under a hidden body (`kuluu-next-agai.1`)

- Fixture: zone 115, both at open ground with 115 yalms between them (recorded, w27: `320 -4 -85` and `320 -4 -200`; axis order unchecked).
  `!pos X Y Z 115` with ROT 0, so that the view is +X. Per viewer:
  `KULUU_LOCK_SLOT=<N> python3 docs/runsheet-scripts/crowd_depth_survey_b64a_w34.py --center X Y Z`
  (Y is height). Run the printed spawn line from that viewer. Both viewers use one file set: write, spawn, then write the next.
  The layout puts 23 bodies 3 to 6 yalms ahead and `Crowd024` to `026` alone at 7.5 to 9.5 yalms.
- Inputs: Config > Misc. Character Models Displayed 25, camera level behind the player, pitched down to see the feet. Capture.
  Set 50, capture within 10 s from the same camera. Return to 25 and capture again.
- Compare: ground luminance in a box under each of `Crowd024-026`, 25 against 50; Kuluu key-drive `model_draws` for the hidden set.
  Golden `hidden-body-shadow`.
- Expect: reference draws no shadow at 25. Kuluu: recorded a faint ellipse on an old build.
- Score: matched when both draw it, or both do not. Run the printed despawn line.

### D2. Ballista Petra column: the two unopened lists (`kuluu-next-f6s0.27.2.15`)

Run section B of [packet-inject-batch2](packet-inject-batch2-survey-b64a-w6-20261226.md). Only `/sea all` and `/blist` are left
(`docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json` case B).

- Inputs: zone 104, party of two, `!setallegiance 3`, render and run `B-ballista-petra3`; `/sea all`, then `/blist`. Repeat with `petra0`.
- Compare: a column or icon `0x2a4` with the count. Golden `petra-column`.
- Expect: no column in either list; the HUD "x 3" is the only Petra count.
- Score: a list with the column is a new row. No column in any list closes the gap on the HUD row.
- Unchecked: which search server a private slot reaches for `/sea all`.
- Static note: the drawer is `0x101ffc00`, called from `0x101ffd70`; a virtual call hides its owner.
- While here: `kuluu-next-f6s0.27.2.40` needs a c2s tap of `0x01A` for Enter on Quarry. Ask its owner first.

## Login E: local server, five characters

### E1. `<stpt>` and `<stal>` cursors (`kuluu-next-f6s0.37`)

- Server: `local any lock acquire --why db`. Five characters on five accounts: the two clients and three `headless_partner.py` partners.
  Unchecked: five accounts in the private copy, and the host capacity count of headless partners.
- Fixture: party 1 = reference (leader) and Kuluu. Party 2 = H1 (leader) and H2. Then the reference types `/acmd add <H1>`;
  H1 sends `{"cmd":"party_respond","accept":true}`. H3 stays out. All in zone 230, within 5 yalms; Cure needs `!changejob WHM 99`
  and `!addspell 1` on both clients. Unchecked: the alliance command form in both clients.
- Inputs on each client: chat line `/ma "Cure" <stpt>`; record the first candidate, help line, then Tab until it repeats. Escape.
  Repeat with `<stal>`; confirm once on an H1 row and once on self. Then the same from a macro line (one macro on each client).
  Also arrows and `F1` to `F6` once in `<stal>`.
- Compare: candidate names and order, `subtarget` state, help text, cast target (`chat`). Golden `subtarget-stpt-stal`.
- Expect: `<stpt>` offers self and Kuluu or reference only. `<stal>` adds H1 and H2. H3 is never offered.
  The start candidate and the order are unknown for the reference.
- Score: two rows (party, alliance); matched when candidates, order, help and target are equal.
- Restore: break the alliance and parties; `local N lock release` drops the database.

## Mac mini only

### M1. `0x038` `lc01` and `lc02` on a player: sound or silence (`kuluu-next-f6s0.66.27`)

Run section S of [packet-inject-batch2](packet-inject-batch2-survey-b64a-w6-20261226.md). It is already complete; do not copy it here.
It needs the reference sound log: `/Volumes/Kuluu/src/xi-ref-audio` on the mini (unchecked that the root is built there now).
Server: local, `--why inject`. Golden `lc01-lc02-sound`.

## Cannot run on a current host

### X1. Japanese IME composed text (`kuluu-next-7m8.44`), **focus**

- This needs an operating system input method. On the MacBook only the U.S. layout is enabled
  (`defaults read com.apple.HIToolbox AppleEnabledInputSources`, 2026-12-27). The Mac mini is unchecked.
- To run it, the user must enable a Japanese input source. That changes the user's settings, so an agent does not do it.
  The Bead acceptance also allows "route unavailable, with its cause".
- If enabled: focus each window in turn (`focus_cue.py hold`), switch to Hiragana, send real key events `nihongo`, Space, Enter, Enter.
  Text routes (`pair_drive text`, `chat_input`) do not use the input method.
- Compare: composed string in the chat line, sent bytes (tap `0x0B5`), both logs. Golden `ime-kana`.
- Expect: both send Shift-JIS for the composed text, or the reference takes no composed text. Kuluu sent `0x3f` for typed kana (recorded).
- Score: matched when the sent bytes are equal.
