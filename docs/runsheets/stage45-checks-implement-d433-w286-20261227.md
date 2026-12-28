# Stage 45 on-screen checks

Author: implement-d433-w286, 2026-12-27. Nothing here was run.
Build: branch `implement-d433-w223` (tip da10b8360). Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
Readings: `docs/stage45-reference-readings-implement-d433-w272-20261227.json` (w272) and `docs/paired-questions-implement-d433-w259-20261227.json` (w259).

## Before the first launch

- If the stage 46 build already exists, run both sheets on it. Then skip the zdd.155 and rvly.47 blocks here.
- The w272 frames are not on the Mac mini. Score from the numbers in the JSON; they were recorded for this use.
- Shorthand: `KD` key-drive port, `AS` agent socket, `$BIN` the stage binary. `OUT` is `artifacts/<actor>/s45`.
- In each script, replace `WORKER` with your actor, then run
  `python3 scripts/pair_drive.py --key-drive KD --agent AS --side kuluu script FILE`.
- Scripts are in `docs/runsheet-scripts/`, prefix `stage45-`, suffix `-implement-d433-w286.jsonl`.
- Probe: `python3 docs/runsheet-scripts/kuluu_probe_implement-d433-w286.py cam KD` (camera and pose) or `axis KD AXIS VALUE SECONDS`.
- Score: `python3 scripts/scorecard_store.py set "<Row>" --family <f> --status matched --bead <id> --evidence <path> --identity <build>`.
  A census gap has no scorecard row; add `--add` when you score one.
- Golden: none unless a block names one. These values are pixels, or paths that `pair_drive` does not read.

## Launches

| L | Server | Clients | Flags | Order | Time |
| --- | --- | --- | --- | --- | --- |
| 1 | shared | Kuluu only, one leased GM character | `--timing --sound --master-volume 0.001`, `RUST_LOG=info,audio=info,audio::fade=info,audio::bgm=info,kuluu_session::event_dialog=debug` | any: zdd.155, zdd.156, f6s0.72.40; 235: wws.16.3, r5ksr; 234; 258, 268, 130, 61, 7, 50; 232; Mog House: zm81.27.3, zdd.154; stick | 35 min |
| 2 | local `--why db` | Kuluu only | default | sea (104), RoE freeze (any town) | 15 min |
| 3 | local `--why transport` (full) | Kuluu only | `--timing` | night: 236, zone 2, 238 | 20 min |
| 4 | same slot as L3 | pair, LIVE reference | `--timing`; reference `--silent-audio`, `FFXI_SOUND_LOG=1`; Kuluu `--sound --master-volume 0.001` | 100, 232 or 102, party, synmob, monstrosity | 45 min |

Launch: `python3 scripts/run-client.py --executable $BIN --character <name> --credentials <file> <flags>`.
L2 to L4: `python3 scripts/synthetic_provider.py local any lock acquire --why <cause>`, then `local N creds SOURCE OUT`.

## L1: shared server, Kuluu only

### zdd.155 primer keys (superseded by stage 46 for zoom and framing)
- Inputs: `/helpdesk`, Down, Enter, Enter, Enter (Movement page). Hold numpad8/2/4/6 0.8 s each; press the arrows; Enter.
- Expect: 8/2/4/6 show top/bottom/left/right. Arrows do nothing. The character does not move. Enter resets the pan. Speed 450-480 px/s, +-15%.
- Row: `help-desk` "Adventuring Primer page view: movement keys pan the page and the character stays"

### zdd.156 Search area mouse
- Inputs: `/sea` menu, Area. Move the pointer on a region row, click; same on a zone row. Use `scripts/pointer_window.py move` (takes `focus:<host>`).
- Expect: hover moves the cursor; a region click opens its zones; a zone click runs the search (recorded by survey-b64a-w72).
- Rows: `communication` "Search > Area region list: mouse hover and click open the region's zone list"; "Search > Area zone list: a mouse click runs the search"

### r5ksr trade reopen
- Inputs: target a standing NPC in 235, then script `trade-reopen`.
- Expect (exact row): empty slot 2 reopens on the last list row; filled slot 1 reopens on the last list row, not its item; a new window starts at row 0.
- Row: `trade` "Trade window: the item list row when it is reopened on the next empty slot"
- Golden at risk only: `trade-cancel-return-w9` needs a partner; skip in this launch.

### f6s0.72.40 cast bar after a lock
- Inputs: script `castbar-lock` (ends in a teleport; `!changejob` back).
- Expect: bar present while locked; gone 1 s after unlock; the teleport still completes (chart reading, not a stored frame).
- Row: `ui` "Casting bar open when a lock ends during the cast (freeze flag)"

### wws.16.3.1.1.1.4 Zon-Fobun first pose
- Inputs: `motion_trace.py kuluu --socket AS start --ids 17739841`, script `zon-fobun`, three reads.
- Expect (clip exact): moving at load, `wlk?` from the first traced frame; standing at a waypoint, `idl?` for 11 frames, then `wlk?`.
- Row: census gap, `movement` "Patrolling NPC motion: first pose after a look change, zone entry and cutscene handoff". Look change and event handoff stay unobserved.

### rvly.47 compass NPC dots (flag and height)
- Inputs: `!pos 4 -1 -20 234`, open and close the Map, capture; then `!pos -18 -3 -52 234`, capture.
- Expect: no dot for Door:House 17735847, Echo Hawk, Pavvke, Roh Latteh; pose 2 has 3 dots. Stored: `artifacts/implement-d433-w259/compass/p1_ref.png`.
  This build still cuts dots at 22 yalm, so Gelzerio (23.4) is absent; stage 46 fixes that.
- Golden: `compass-vertical` (`golden compass-vertical --require-match` at its pose checks position only).
- Rows: `hud` "Compass draws no NPC dot for an Auction Counter"; "Compass dots: Door:House entity and actors 8 yalm above the player"; "Compass draws no NPC dot 4 yalms or more above or below the player"
- The server-height row stays open until the two-town count in stage 46 L3.

### fk50.221 Rala camera
- Inputs: from 234, `!pos -267 -5 -380 258`, wait 10 s, `cam KD`; repeat for 3 visits. Then `!pos -41 -30 -19 268`, `!pos -1 -55 -637 130`, `!pos -19.867 1.551 316.915 61`, `!pos -551 -4 -7.5 7`, `!pos 20 2 152 50`.
- Expect: 258 eye within 0.2 of (-270,-5.94,-380) game axes (y down); 268 pitch 0.359; 130 pitch 0; the others look as before (note any pose under a floor).
- Stored: `artifacts/implement-d433-w259/rala/rala_ref.png`.
- Row: `camera` "Rala Waterways corridor (258 !pos -267 -5 -380): settled chase camera pitch after !pos with no input"

### zm81.27.2 case A: event volume
- Inputs: `!zone 232`, `!cs 17`, then `scripts/audio-event-log.py` on the log.
- Expect: live volume ramps to -10000 mB in 1.65 s (reference 1.73); fade step to about -38.9 dB over 1.0 s; song 159 at full about 1.2 s after; restore track at full.
- Row: none for this case. Case B (L4) decides the gap.

### zm81.27.3 Mog House song
- Inputs: enter the Mog House from 230, then leave.
- Expect: track 126 inside; town song after. Monstrosity cases are in L4.

### zdd.154 Cancel New Adventurer greys
- Inputs: `!exec player:setNewPlayer(true)`, zone once. `/helpdesk`, Config, Cancel New Adventurer Status, Left, Enter. Watch 5 s; press Enter on the row.
- Expect: the row greys on the open page within 5 s; Enter opens no question; no chat line.
- Stored: `docs/adventurer-search-mount-orb-paired-observations-survey-b64a-w72-20261227.json` (frames not on this host).
- Row: `help-desk` "Help Desk Config: the Cancel New Adventurer row greys on the open page after Yes"
- At risk: golden `menu-nov-helpdesk-config-w446`.

### fk50.226 light stick
- Inputs, open ground: `kuluu_probe... axis KD left_y -V 4` for V = 0.3, 0.6, 0.85, 0.95, 1.0.
- Expect: 0.3 no movement; 0.6 and 0.85 walk, 1.67 yalm/s; 0.95 and 1.0 run, 4.99 yalm/s; all +-10%. Clips `wlk?`/`run?`.
- Row: none. Record on the Bead.

### Matched rows at risk in L1
- `npc` "NPC Trade window: item list keeps its position after placing an item".
- `ui` "Casting bar open when a lock begins (freeze flag): the bar stays" (first capture of `castbar-lock`).
- `help-desk` "Help Desk: long support pages scroll in a fixed-height window with a scroll bar".
- Golden `camera-seat-room-arrival-w192` at the Mog House entry: `golden camera-seat-room-arrival-w192 --require-match`.

## L2: local `--why db`, Kuluu only

### 5szd9 Search Results name cut
- Inputs: rename your character with `local N sql` (table `chars`, column `charname`), then `/sea all`. Names: Surveyfoun, Surveyfounx, Iiiiiiiiiiiiiii, Wwwwwwww, Wwwwwwwwww.
- Expect: whole: Surveyfoun, 15 narrow, 8 W. Cut: `Surveyfou...`, `Wwwwwwww...`. Check narrow letters do not overlap the language letters.
- Stored: `artifacts/implement-d433-w263/sea1_ref.png`, `sea3_ref.png`, `sea4_ref.png`, `sea5_ref.png`.
- Rows: `communication` "Search Results: a character name wider than the name column ends in an ellipsis; a narrower name prints whole"

### f6s0.130 hold prompt under a freeze
- Inputs: `synthetic_provider.py inject-command roe-plaudits-0x110 roe-activelog-0x111-slots-43-62`, send the printed lines, then script `roe-freeze`. Check the Vana'Bout row is 4 Downs from the top first.
- Expect (exact): at the lock the gauge (about 40%), prompt, detail and all menus close; nothing completes; the menu key opens nothing; nothing reopens at unlock.
- Row: census gap, `ui` "Interaction pair: hold-to-confirm bar (Records of Eminence cancel) open when a lock starts or ends"

## L3: local `--why transport`, Kuluu only, night

Set the clock with `python3 scripts/vana_step.py --at HH:MM --agent AS --key-drive KD`.

### fk50.223 airship lamps
- Inputs: `!pos -40 9 -77.3 236`, airship docked at Vana 6:30. Send `{"cmd":"particle_census","id":"splt"}` on AS. Then `{"cmd":"particle_census","id":"g0"}`. Watch one departure.
- Expect: no `spl1`/`spl2` element; both door lamps unlit; hiku exhaust shows under way.
- Stored: `artifacts/implement-d433-w263/d5_ref.png`.
- Rows: `world-render` "Port Bastok docked airship hall: door-side lamps unlit at Vana 18:39 to 19:08". Also capture at 18:45 for this row's own hours.
- Also the barge: `!pos -150 -5 38 2`, `effe`/`smk1` census still 3 to 7 live.

### fk50.218 hidden body over water
- Inputs: Vana 23:28, `!pos -14 7.36 -77.3 236`, `!hide`. Then one hidden pose on plain ground. `!hide` again to clear.
- Expect: torso mean within 0.9 of about (8,8,10); the hidden shadow does not show through the legs.
- Stored: `artifacts/implement-d433-w259/hide236/h1_ref.png`.
- Rows: `world-render` "Own GM-hidden character: translucent colour"; "Own translucent body (GM hidden or Invisible) is darkened as in the reference"

### fk50.225 shadow under lamps
- Inputs: Vana 2:20, `!pos -40.6 -7.64 244.035 238` (settles at height -5). Three frames.
- Expect: short shadow behind the body, away from the camera (eye (-43.6,-8.16,244.035), pitch 0.592), as the sun or moon casts it.
- Stored: `artifacts/implement-d433-w263/s238_ref.png`.
- Row: `world-render` "Own character night shadow direction under zone lamps (Windurst Waters 238)"

### Matched rows at risk in L3
- `world-render` "Local player ground shadow shape and length in Bastok Markets at Vana 3:55 and 17:12" (`!zone 235` at 3:55, one look).
- `world-render` "Port Bastok warehouse at night (236 !pos 142 5 -2): warm lamp light pools on floor, wall and cobblestones".

## L4: same slot, pair with a LIVE reference

Why live: no stored reference half covers these.

### f6s0.129 footsteps (no reference sound ids in rain)
- Inputs: zone 100, walk 5 s dry; `!setweather 6` (rain); walk 5 s; walk on material 3 or 4.
- Expect: the same sound ids on both. Dry `fses`, rain `fser` (model set 0191: 115011, not 115001). A missing name plays id 12.
- Row: census gap, `audio` "Footsteps of a Large movement-type model, and Orc step cadence" (record on the Bead if the model used is not Large).

### zm81.27.2 case B: level after the event (event choice is open)
- Inputs: pick a `0x5C A0` or `5D` event with `scripts/event_dat_blocks.py` (zone 102 or 182), `!cs <id>`; then change Config music volume.
- Expect: the level stays for 30 s after the event, same stream; a track change starts at full; the volume change restores full.
- Row: census gap, `audio` "Event music opcodes 0xB0/0xB1 (zone 232 event 832) and the music level after an event ends"

### zm81.27.3 monstrosity songs (never observed)
- Inputs: `!monstrosity`, zone to 100, engage; then `!zone 285`.
- Expect: track 70 in slots 2 and 3, and on engage; 126 in Feretory.
- Row: census gap, `audio` "Zone-in music override to track 70 and the zone 724 track selector"

### f6s0.37.18 party-row cursor (static reading only)
- Inputs: reference leads; Kuluu joins; `headless_partner.py` third member in another zone; one pet. Macro line `/ma "Cure" <stpt>` then `/echo after`.
- Expect: start on the target's row, else the pet, else row 0; up/down step, pet between last and first; left/right nothing; confirm casts and runs `/echo`; cancel stops the macro; marker on the cursor row.
- Row: census gap, `targeting` "Party and alliance sub-target cursors <stpt> and <stal> from a macro line: candidate set, Tab order, help text and confirm"

### 16kj.2 df1 idle
- Inputs: `local N synmob --zone 100 --model 63`, `!zone 100`, `!synmob`; trace both 1200 ticks (`motion_trace.py`).
- Expect: the idle alternates `dft` and `df1` every 600-1199 ticks on both.
- Row: census gap, `world-render` "Actor model variant 2: idle, second idle, walk and run clips become dft, df1, ark and shr (witness zone 243 event 10188 actor index 9)"

## Cannot run yet

| Check | Missing |
| --- | --- |
| mwmc.12 Link List badge | no fixture or injected member entry with rank 0 or above 3 |
| wws.37 camera after s2c 0x05B mode 3 or 6 | no GM command or fixture known to send those modes; unit test only |
| fk50.226 watched mount and mount speed | a second rendering client that drives a mounted mover; `!speed` does not change the mount byte |
| wws.16.3 look change and event handoff | no reference observation |
| f6s0.130 event, charm, status 6 | no reference observation; Kuluu has no route to a prompt under these |
| fk50.223 lamp halos gap | the row "Port Bastok door-side lamp halos at night seen from (-40,-77.3): Kuluu halo against a plain lamp in the reference" closes with the L3 frames; no separate frame |

wsj6g is not here: stage 46 replaces it. 1yjl.136 is closed.

## Corrections from the run (implement-d433-w290, 2026-12-27)

Record: `docs/stage45-checks-implement-d433-w290-20261227.json`.

- Trade: after Commands > Trade, Enter on slot 1 opens the list. Down on the grid moves the grid cursor, not the list.
- Cast pane: a fixture with GM mode on casts instantly and draws no pane. Send `!godmode` first, and again after.
  A typed `/ma` takes 3 to 8 s, so send the lock and unlock lines by hand between captures.
- Zon-Fobun: the 235 zone entry is out of his range. Trace from 230, then `!zone 235`, then `!pos -241 -2 58`.
- zm81.27.2 case A: at master volume 0.001 the volume floor clips the ramp; the 1.65 s figure cannot be read.
- L3 clock: `vana_step.py` takes 3 to 5 min for half a game day. Run it in the background with `python3 -u`.
- Airship: at Vana 6:49 the berth was empty. The docked frame was taken at 19:10.
