# Stages 53 to 55: open on-screen checks

Author: implement-2d89 (worker w31), 2026-12-28. Nothing here was run.
The last "Next check" note of each Bead holds the full inputs. Ids below drop the `kuluu-next-` prefix.
Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.

## Builds

| Mark | What | State when written |
| --- | --- | --- |
| 53 | `build/implement-2d89/kuluu-stage53` (commit 177e491ab, holds stage 52) | built |
| 54 | branch `implement-2d89-s54` (fb542443e) | not compiled |
| 55 | worker commits outside 54 (w13, w21 clock, w22 near plane, w25 to w30) | not assembled, not compiled |

The mark is the oldest build that holds the change. A 55 build holds 54 and 53, so one 55 build serves every block.
`fk50.240` and `dwfc.5.42` change the particle clock or near plane. Check them on their own build, as their notes say (rows in C4 and C7).

## Tools and shorthand

`D=/Volumes/Kuluu/src/kuluu/build/implement-2d89`. The scripts hold actor `implement-2d89` and local slot 0.

| Name | Use |
| --- | --- |
| `$D/up.sh BINARY` | launch the pair on local slot 0 (Kuluu Shadenative, reference Shadecheck, both `--timing`) |
| `$D/p.sh`, `$D/r.sh` | `pair_drive.py` for Kuluu (`p`) and for the reference (`r`) |
| `$D/cap.sh NAME` | joined frame of both clients, reference left |
| `$D/evcap.py CS OUT PAGES` | `!cs` on both, one joined frame for each event page |
| `$D/skill.sh MODEL SKILL SECONDS OUT` | spawn, then one video run and one particle census run |
| `scripts/motion_trace.py`, `reference_particle_census.py --elements`, `reference_light_slots.py`, `ink_metrics.py`, `burst_capture.py` | as named in a block |

Tags: **LR** live reference, **SND** sound, **Q** 30 FPS on a quiet host (`host_capacity.py quiet`), **P2** second player or extra client, **MR** map restart.
GM lines are sent in the game chat, 2 s apart. Replace `<id>`, `<SID>` and `<mob>` with the live id.
"Matched" means fresh Kuluu values or frames are within the 0.9 tolerance of the stated expectation. Anything else is "different".

## Session plan

1. Shared server, Kuluu only: A1 to A8. Then lobby: A9. No restart.
2. Shared server, pair, 55 build: B1 to B6, with no relog between blocks.
3. One local slot (`--why overlay`), pair: C and D blocks that need `!exec` or `--why time`, then E with `local 0 synmob`.
4. Quiet host: all **Q** rows and block C6. Run them last or when `host_capacity.py quiet` passes.
5. Separate holds: B7 (`--why weather`), C8 (`--why transport`).

## Stored goldens

`event-36-ceizak-keys` (C2), `mog-house-layout-typed-commands` (A4), `fish-pointer-wait-click` and `fish-pointer-fight-click` (A6), `symbol-ef29-ef2a` (A2).
No other check here has a golden.

## A. Kuluu only, any frame rate

### A1. Zone 230, leased character, default job: menus and target rings (`run-client.py`, `$D/p.sh`)

Setup: `!zone 230`.

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `f6s0.37.20` (53) | `!pos 31 2 -33 230`, target Blendare, `/wave <stnpc>`, Tab x7; then plain Tab from the same pose | Blendare, Authere, Home Point #2, Enigmatic Footprints #1, Mandragora Assistant, Phamelise, Blendare. Frames `artifacts/survey-b64a-w115/tab/` are not on this host: use the list | Cahaurme or Pourette appears, or the plain Tab ring changes |
| `zqlo.31.182` (54) | Target an NPC, Trade by quick command, note row 2 cell 3, close. Park the OS pointer there. Open Trade with Enter only; move 1 px; move to another cell; move to Cancel, left release | Focus on the first cell until the pointer moves, then follows it; Cancel closes | Focus starts on the rested cell |
| `zqlo.31.167` (54) | Menu > Key Items > category, examine one; `/emotelist`; linkshell item > Link List; Search > Area; then Wide Scan | Upright labels, same order and pitch, search tags oblique. `artifacts/implement-084c-w749/{rkeyitems_ref,remote_ref,rsearcharea_ref}.png`, `artifacts/implement-084c-w785/ui/ref-lsitem_ref.png` | Any oblique label, or Wide Scan changes |
| `mwmc.13` (54) | `!givels Shadetrial`, equip the pearl, Menu > Linkshell > item > Link List, Escape once | Item list with cursor on the item, no submenu. `docs/survey-b64a-w129-observations-20261228.json` (frames not on this host) | The Link List/Unequip/Create Pearl submenu shows |
| `scfv7` (53) | Menu > Map > Wide Scan here (NPC dots) and in zone 100 (mob dots); lossless control-port screenshot, pixel (1,1) of a dot and its ground | NPC green (78,164,84) over (90,82,49), (85,173,95) over (117,109,89); mob red (178,80,55) over (106,89,51). `artifacts/implement-084c-w749/{rwidescan_ref,ref_top}.png` | Any channel off by more than 10 percent |
| `rvly.56` (53) | `run-client.py --keyboard Compact2`. Map > Markers > empty slot 1 > Markers > Enter. Hold d, s, numpad6/8/4/2; press arrows; hold d 3 s; Esc, pan with D, restart placement; name it | Cursor starts near (507,367); d 0.5 s about +120 px; s stops about 70 px below start; arrows do nothing; stops at x 905, then the map scrolls. `artifacts/survey-b64a-w115/marker/compact2_keys.png` is not on this host: use the numbers | Cursor does not move, or the map pans instead |

### A2. Zone 289 then 230 event rows (`$D/p.sh`)

| Bead (build) | Setup and inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `yxn4.146` (54) | `!zone 289`, `!additem 9148`, `!exec` adds the 15 portal bits (recipe `docs/droplet-armour-compass-paired-observations-survey-b64a-w59-20261227.json`), examine Portal #2 | The "eschan droplets." row ends inside the right border of "What do you do?" | A glyph crosses the border |
| `f6s0.28.17.4` (54) | Lazy local `--why inject`, settings `harvest-festival-2005-settings`, zone 230, fixture `erudite-moogle-talk-3637-3638`: synS 7, Talk 17719720, view/purchase prizes. At 1280x720 and 2560x1440 | No glyph of list rows 2 to 4 crosses the border or scrollbar. `docs/fellow-erudite-harvest-monsterskill-paired-observations-survey-b64a-w83-20261227.json` case Q1 (frames not on this host) | A glyph crosses |
| `nvjp6` (55) **golden `symbol-ef29-ef2a`** | `!zone 50`, `!exec player:startEvent(278,1,0,0,0)`, "Vending box explanation." > "Set preferences." > "Low-grade items."; repeat with `!exec player:startEvent(278,1,0,0,0,-1,-1,-1,-1)` | OFF then ON marks: pointer, green item name, white colon, disc size, OFF width 23 px. `artifacts/survey-b64a-w78/nvjp6/{ef_list_ref,ref_on_off_x10}.png` | Width or disc differs, or the code draws as text |

### A3. Greyed rows, RoE, help text (monster form and job changes)

| Bead (build) | Setup and inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `zqlo.31.185` (53) | Root menu > Quests > Objective List; then Trust Ascension | Unselected category rows white. `artifacts/survey-b64a-w138/{q6_ref,q8_ref}.png` | Light cyan rows |
| `zqlo.31.184` (53) | Character with no RoE completion: Objective List > Other | "Other" heading, centred "No objectives are available at this time.". `artifacts/survey-b64a-w138/q3_ref.png` | Line absent or not centred |
| `zqlo.31.183` (53) | `!changejob RDM 99`, `!changesjob BLM 37`, Magic > White Magic | Dim Cure V, Cure VI, Curaga letter cores. `artifacts/survey-b64a-w138/wm01_ref.png` | A channel off by more than 10 percent |
| `zqlo.31.183`, `zdd.125` (53) | Monster form (MON): press minus, Status row, then move to the greyed Synthesis row; one frame of the help bar | Greyed Synthesis and Party match `artifacts/survey-b64a-w136/root_ref.png`; help "View the list of synthesis-related options." as `.../synth_ref.png` | Neutral grey, or other help text |

### A4. Own Mog House (`!zone` to the leased character's home nation, enter the house)

Order: layout first, then delivery, then pots, so no re-entry is needed.

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `1yjl.133` (53) **golden `mog-house-layout-typed-commands`** | Layout view; type each word of the w95 and w28 sweeps with `p.sh chat`. LR for one word: `/sitchair` in the reference, read player status | Same line and mode per word, emotes play, toggles flip. `docs/layout-typed-commands-paired-observations-survey-b64a-w95-20261227.json` | Any ungated word answers "You cannot use that command at this time." Status 63 moves sitchair to Runs |
| `f6s0.28.39` (53) | Moogle > Delivery Box > Send, send one parcel, cancel it, leave the item, close, open Send again | Label "Recipient". `docs/delivery-event3535-paired-observations-survey-b64a-w95-20261227.json` | "(canceled)" stays |
| `f6s0.24.50` (54) | Remodel > style > Enter; then Gardening > safe > empty pot > Plant Seeds > seed; No on each | "Make changes?" and "Sow seeds?" left edge near x=128, list partly hidden; No restores the list. `artifacts/survey-b64a-w28/rm6.jpg`, `11_confirm.png` | Edge near x=256 (20 percent) |
| `f6s0.24.47` (53) | Placed bed and planted Brass Flowerpot 217: Layout > Escape > Remove All > Yes; then Yes again; then Remove All | "Dispose of what is currently growing?" with No selected; one c2s 0x0FB; bed stays; second run asks only the first question. `artifacts/survey-b64a-w36/{mh-plantq,mh-plant-yes}.jpg`. No parity row | Plant removed with no question |

### A5. Signed and augmented items (shared, leased character, one relog for the signature column)

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `zy7y` (53) | `!additem 12289` twice; set `char_inventory.signature='Shadecrafter'` on one (recipe in `docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json`); relog. Items and Equipment > Sub | "[Shadecrafter]" right-aligned on its own line under the job list, card one line taller; none for the unsigned copy. `artifacts/survey-b64a-w36/{a5,a8,a9}.jpg` | No line, or wrong row |
| `f6s0.133` (54), LR | Augmented item-level piece and a charged or enchanted item with item_level 0 (`!additem <id> 1 <aug> <val>`); Items page 1, numpad minus page 2; Equipment list; same items in the reference | Augment summary directly above `<Item Level:N>`, arrow on that row; arrow on the usage line with no own row | Order or arrow row differs |

### A6. Fishing and combat echo

| Bead (build) | Setup and inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `dwfc.2.17` (53) **golden `fish-pointer-wait-click`, `fish-pointer-fight-click`** | `!pos 44.5 1.04142 -44.5 248` facing east, rod 17389, lure 17395, `/fish`; 5 s after status 56 click on water (key-drive cursor, 3 left, 3 right); click the chat log; click 2 s after status 57 | Status 62, "You give up.", 0x110 mode 3 para 201; log click and fight click do nothing. `docs/fishing-rod-effect-pointer-paired-observations-survey-b64a-w82-20261227.json` | No give up, or give up from the log |
| `2j8rv` (55) | `!zone 190`, `!pos 242 7.2 340 190`, camera up, `!hp 100`, `/ma "Cure" <me>`, `capture_burst`; same Cure on grass; one monster hit on dark ground | Echo median within 30 per channel: (37,64,147) over (16,14,18); (103,149,255) over (82,98,66); (170,80,72) over (43,48,44) | Outside 30 |

### A7. Zone 190 glyphs, zone 100 K.O. name, Blade: Ten

| Bead (build) | Setup and inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `fk50.242` (53), Q not needed, `--timing` | `!pos -260 7 -144 190`; `p.sh face -260 7 -145 -260.01 -142.05`; `/targetnpc`, finish event 11; `!cs 13 0 0 1474 0 0 0 0 0`; Enter once, wait 10 s | Monitor and ji glyph strokes, alpha, no mirroring (move the camera closer). `artifacts/survey-1bba-w10/ji/run1_ref.png`; log has no "has no drawable mesh" for mt_d | Glyphs absent or mirrored |
| `f6s0.114` (53), `--timing`, local | Zone 100, Elvaan female, camera level on own name; `motion_trace.py kuluu ... start --ids <SID>`; `p.sh chat "$(python3 scripts/ko_revive_fixture.py --delay-ms 3000)"`, Enter; `burst_capture.py` 6 s. P2 part: an observer watches name, Target header, radar dot | Grey until 3.4 to 3.8 s after `std0` starts. `artifacts/survey-b64a-w109/raise/{nm_ref.jpg,raise-r.json}`. Then run `zm81.60` (D3) on the same K.O. | Blue at 1.84 s or earlier than 3.4 s |
| `dwfc.4.47` (54), `--timing` | Elvaan female NIN, shinobi-gatana, Blade: Ten on a held hare, weaponskill trace on | Census of 1081 shows g009: 5 elements, scale 2.21, colour 80444444, window of g008; trace "particle stage g00z [1081] RUMBLE armed". `docs/particle-death-burst-child-paired-survey-b64a-w121-20261227.json` | g009 or g00z absent |

### A8. Session, tools and unrowed Beads

| Bead (build) | Inputs | Decides |
| --- | --- | --- |
| `23ikd` (54) | Log in, zone once, wait 3 min | Entities, chat, inventory load; no "no server packets" |
| `7m8.44` (54) | Space, type `hello`, check line, caret, tab; Enter; Up recalls | Same as before. The Japanese IME part is in F |
| `2jj0.24` (55, server script) | `!synmob hold 268`, and `p.sh hold-mob <id>`; entities query 60 s, shared and local | Position within 0.1 yalm |
| `dqhu` (55) | Doc only on w30: `FFXI_WINDOW_SIZE` is logical, captures are physical | No screen check left |
| `98c6` (53) | `sh scripts/trial-staging/dump.sh before.sql C A`, `gen_restore.py before.sql C A \| sh scripts/trial-staging/sql.sh`, dump again | Dumps equal. No client |
| `ptu4.14` | Engage hand-to-hand, `!zone 102` while engaged | No combat pose stays |
| `kva4.23` | Enhanced profile, virtual pad, Compact 2: Blue Magic, emote list, macro grid, storage, Synthesis, launcher; then baseline | Hints name the bound button, Y moves focus; baseline shows "+" |
| `zdd.155` (54) | Virtual pad (recipe `docs/stage46-checks-implement-d433-w312-20261227.json`); `/primer`, open a page; right stick down 1 s, right 2 s; Escape twice | Page zooms on vertical, not horizontal; camera heading unchanged after close |
| `zl4cv` | One dirty build and one `KULUU_BUILD_SOURCE` release build; read the launcher footer | Commit shown only on the development build |
| `zdd.151` (54) | `RUST_LOG=info,chat_log=debug`; wait 140 s in zone 100; park the pointer on the top row of a full log; `!zone 234`; wait 3 min. LR: hover the reference log 60 s after a line | `log hold` shows `pointer=true`. If the reference shrinks under the pointer, Kuluu is different |

### A9. Lobby (lease `proxy-port`; `lobby_provider.py run --fixture ...`)

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `f6s0.32.1.22` (53) | Multi-character fixture, Delete Character, pick one: Left, Right on the Ask box; hold D with Delete to the gate and countdown boxes | One highlight and pointer move together; box matches "Log in with". `artifacts/survey-b64a-w112/case1/u-ref-left-kuluu-right.png` (not on this host: use the Bead text) | Highlight stays on No |
| `f6s0.32.1.21` (53) | Same run: delete a middle-slot character | Notice over the list without the name, count one less; the slot stays empty in place, cursor on it; arrows move. `.../z-ref-*`, `z2-ref-*` (same) | List compacts or cursor jumps |
| `f6s0.32.6` (55), LR for the confirm box | `--fixture scripts/lobby-provider/rename-required.json`: `Ab`, `Takenname` twice, `Worlddown`, then an accepted name | FFXI-3110, 3313, same box with no 0x28, 3305, then connect with no prompt or roster refresh | Any other code, or 0x28 sent for a repeat |

## B. Paired, any frame rate

Launch once: `$D/up.sh <55 binary>` (or `run-client.py` plus `run-reference.py` on the shared server). Both **LR**.

### B1. Zone 179, `!zone 179` fresh, then `!cs 17`: `$D/evcap.py 17 artifacts/<actor>/ev17 50`

| Bead (build) | Also capture | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `fk50.233` (53) | First event 17 line (Kam'lanaut glow) | Core rings and fortress pods blue. `docs/stellar-fulcrum-beam-sky-paired-implement-2d89-20261228.json` | Rings unlit, or a bright figure where the reference is dim |
| `fk50.245` (55) | At line 1, at "It... It cannot be!" to "Gate of the Gods...", at "Verena!": Kuluu `{"query":"point_lights"}`, `reference_light_slots.py --id p_e4`. Then a second `!cs 17` | Line 1 p_e4 dark and room blue; room orange (p_e2, then p_e4 theta 70 to 80); blue again. Second play: p_e4 theta 0 at line 1. `artifacts/implement-2d89/s53/ev17m/` | Room stays dark blue |
| `fk50.246` (55) | "To open the gate" crystal; then one Home Point crystal | Faces as reference; `artifacts/implement-2d89/s53/ev17/20.png` | Blue crystal where the reference is pink |

### B2. Zone 112 then 102, events (`!zone 112`)

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `f6s0.18.118` (53) | `evcap.py 68 ...`, painting pages 1 to 5 | Character group on the right half over plain black: no terrain, sky or nameplate; painting stays lit while they fade. Live reference frames | Terrain shows, or no models |
| `f6s0.18.118` (53) | `!pos 0 0 0 102`, `!cs 225`; then one 0x89 id -100 to -124 event (zones 210, 256, 257, 261, 263, 267, 277, 282, 284) | No world at any edge before, during or after the picture. `docs/event-picture-exit-paired-implement-2d89-20261228.json`. Timing of the exit is C1 | World visible at an edge |

### B3. Light and particle poses

| Bead (build) | Setup | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `fk50.243` (53), `--timing` | `!pos 306 0 -2 18`, both face +X; 100 s at 1 frame per 2 s; census both | Green orb beside se25, same size, colour, two swell periods; kod1 to kod4 under khu1, khu3, kdnr, kso1, kso2 (reference kdnr kod2 72, kso1 kod1 22); no "child generator" mesh warning; frame time against stage 52 | Orb or ids missing. Stored: `artifacts/implement-2d89/s53/orb/` |
| `fk50.235` (53) | `!pos 123.5 16 -288 9`, stay after zone-in, 12 s of the same wall patch | Room lit, flickers over 11.7 s, red of the wall pool changes. `docs/zone-light-life-track-paired-implement-2d89-20261228.json` (pl01 already matched) | No flicker or colour change |
| `fk50.235` (53) | `!zone 26`, `!setweather 1`, then a weather with no light set, then back | One light set lit at a time | Two sets lit |
| `fk50.239` (55), shared | Elvaan F: `!zone 103`, `!pos 61 -2.75 -150 103`, `!mount 29` in both; `artifacts/survey-b64a-w127/match.py`, `ray.py`; then `!mount 3`; then level ground | Name and rider head within 0.1 yalm (ref name (503,675) and (383,62); mount 3 rows 111 to 127); level ground unchanged | Offset over 0.1 yalm: read the floor normal in both |
| `fk50.231` (53; the fmrk mark needs 54) | `!pos 250 4 -158 103`, Footstep Effects ON, run 4.5 s in shallow water; census both; matched-camera frame | Kuluu has 0800, a801 to a804, splash and dark mark (w800 is a known reference-only gap) | An id missing |
| `uv3r` (54), local, night | (a) snow or sand, run 4.5 s, `--elements` census; (b) same Valkurm pose; (c) shoes and bare feet; (d) camera fully out | At most 9 live, none past 180 sixtieths, counts and ages agree; dark fmrk marks in shallows; splash on every step | Counts differ |

`fk50.231` and `uv3r` share the Valkurm pose: run them together.

### B4. Menus and map with both clients

| Bead (build) | Setup and inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `rvly.60` (54) | Zone 237, `!zone 237`, stand in box `@6l0` (x -56, z -12) with its deck on the other floor; `/map`, then menu > Map; step out; `/map` | Line 97 "You cannot view maps while riding on elevators.", no window, both; opens outside | A window opens inside |
| `rvly.58` (54) | `!zone 100`, Map > Change Map > Windurst > Windurst Waters, Return | No title on region, area or floor boxes; Map command box and Markers keep theirs. `artifacts/implement-084c-w816/c/{r2_ref,floor_ref}.png` | "Change Map" title. Kuluu only is enough |
| `rvly.61` (54), `focus:<host>` | Markers > empty slot; move the OS pointer middle-left; numpad6 1 s; move past x 906; Escape; same in the reference | Cursor jumps to the pointer, keys do not snap back, edge scroll while moving only | Any difference. The double-speed modifier stays open |
| `8k3` (55) | `!pos 17.4 1.7 -29.4 230` (Vaquelage), open send box: `Bo`; `Zzqxnobody`; with `s2c.delay_ms=6000` two names; blackhole s2c 30 with one item, valid name (local slot) | Error sound, nothing sent (`KULUU_TRACE_OUT_IDS=0x04D`); error and reopen; one Query; congested line after 5 s, item returns, box closes | Any differs. SND for the error sound |

### B5. Tool checks with the reference in zone

| Bead | Command | Decides |
| --- | --- | --- |
| `su9s` | `python3 scripts/camera_view.py reference --port <p> --pitch 0 --look-rot 64 --start-rot 64` twice, the first right after zone-in | First `start_pitch` near -0.359 from "view matrix", second near 0 |
| `veym` | `python3 scripts/pair_drive.py --ref-port <p> --side ref state --scene` | JSON with recast lists, no traceback |

### B6. Sky and indoor zones (needs a local server, **MR** holds)

| Bead (build) | Setup | Expected | Different when |
| --- | --- | --- | --- |
| `dwfc.8.12` (54), `--why weather` | Zone 155, `!setweather 3` (mist tag: confirm in the log), both at Vana 09:00 and 17:00 with open sky | Gradient at 09:00, none at 17:00 in the reference; Kuluu the same. Look 1 (zone 32) is already scored | Kuluu differs at either hour |

### B7. Reference-first observations

| Bead | Work | Note |
| --- | --- | --- |
| `1yjl.85` (no code), P2 | 13th blacklist add, offline name, login list, 0x041 byte 244, party and trade with a listed player, `/blist add <name>` with a window open | Observation run, not a Kuluu check. Code follows |
| `fk50.157` (55) | `!pos 682 -24 363 61`, third person, eye over another collision object; compare Kuluu `zone_lod` with the draw log of `/Volumes/Kuluu/src/xi-ref-fog` | Needs that draw-log build of the reference. Run the unit test first |

## C. Paired, timing or motion (quiet host; `--timing`, both)

### C1. Zone 102

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `dwfc.3.21` (54) LR Q | `reference_event_trace.py --port P install --ids tasks`; `!pos -559 0 680 102`; `!cs 225`, Enter each 8 s; read dwell at 0x021C, 0x0629, 0x062E. Kuluu `--fps-cap 30`, 25 fps capture | About 1.6 s of full black at the close; no picture frame after black, no whole-picture frame at entry. `docs/event-picture-exit-paired-implement-2d89-20261228.json` | Fade releases at once. If stage 54 holds no close wait, take the trace first |

### C2. Zone 261 Ceizak, `!zone 261`, `!hp 9999`, walk 2 s, `!cs 36` (one play serves three Beads)

Start `motion_trace.py` on 17846780, 17846781, 17846782 and 17846786 in both. Replay keys with
`scripts/replay-keys.py docs/trial-goldens/event-36-ceizak-keys.json --side both --anchor mark --no-setup`. **golden `event-36-ceizak-keys`**

| Bead (build) | Expected, evidence | Different when |
| --- | --- | --- |
| `f6s0.67.133` (53) Q | `idl0` starts: 17846781 123.36 s; 17846780 and 17846782 338.24; 17846782 adx0 end 381.82; view idle near 415, 156.6 and 297 s. Then zone 243 event 1 of the Bead note | Over 0.25 s off (before 142.6, 385.2) |
| `f6s0.67.85` (54) Q | 17846786 and 17846782 `speed_base`; 3.375 to 4.125 frames per yalm (ref 3.75), `run0` rate 1.0. `docs/event36-run-rate-60cap-stall-check-implement-d433-w165-20261227.json` | Fixed 5.0 base. The 60 FPS half is a second launch at `--fps-cap 60` |
| `f6s0.67.93` (53) Q | `btl0` end of 17846786 agrees | Kuluu ends 0.08 s early or more |
| `dwfc.3.19` (53) SND | See D1: `!cs 29` in the same zone | |

### C3. Zone 123 and 230 talk

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `dwfc.3.18` (53) | `!zone 123`, `!cs 105`, Hume performer, `motion_trace` | After `dig0` about 2.5 s idle, then `rx00`, `rs00`, `rx20`. `artifacts/survey-b64a-w110/dwfc33-event105-clips.txt` | Second emote dropped, or wait off by 0.5 s |
| `f6s0.67.131` (53) | Both characters with intro 4000 done; `!pos 107.2 4 56 230`; `motion_trace` 17719641; talk, cold-feet default, one Enter about every 6 s | `tlk0` 0.7 to 6.5 s, `idl0` to 17.5, `tlk0` to 28.7, `idl0`; csid 4001 | Start or end over 0.5 s off |
| `f6s0.27.102` (53) | Zone 230 Namonutice waited talk; hold the last line 30 s, Enter; capture each 1 s; repeat with 6 s. Kuluu only | Last line leaves 4.6 to 5.7 s after Enter; older lines as before. `docs/event-log-hold-motion-and-defeat-music-paired-observations-survey-b64a-w139-20261228.json` | Leaves at once or stays |
| `f6s0.29.27` | `motion_trace` of Amarefice 17723429 (zone 231), fps 28 or more. Kuluu only | `g110` 4.57 s, `g100` starts at once. `artifacts/implement-d433-w225/r_motion.json` | A held pose |

### C4. Zone 100 and East Sarutabaruta: state and input timing

| Bead (build) | Inputs | Expected | Different when |
| --- | --- | --- | --- |
| `f6s0.134` (54) LR | Engage a mob, `/heal` 0.3 s after the start of the killing swing; self Cure then `/heal` at the finish; idle `/heal`, `/sit`, engage. Observer on each | 0x037 to kneel start within 0.2 s of the reference; idle cases start at once | Kuluu kneels during the busy routine |
| `f6s0.30.31` (55) Q, Kuluu only, shared | Airship Jeuno to Port San d'Oria; read `sent 0x05A`, `arrival streaming ended`, `event_id=702` | `replied=true` and the event under 30 s after zone-in; first ship frame within 10 percent | `replied=false`, `streamed_secs=45` |
| `fk50.240` (55, own build) | Selbina pier lamp at two distances; two halo rows and one water draw-order row | Collar lit as the reference; the other rows unchanged | A regression in any row |

### C5. Mouse (needs `focus:<host>`)

| Bead (build) | Inputs | Expected | Different when |
| --- | --- | --- | --- |
| `jupb6` (55) | Mouse Control Type 2; 3x `scripts/pointer_window.py drag --pid <P> --locked --from x,y --to x+100,y --out f.png`; still right-press again; end a drag off the window | OS pointer and sprite within 2 px; camera turns from the drag end; arrow on the window edge | Over 2 px |
| `znnrh` (55) LR, 30 FPS | Type 2: first person, still right press 300 px right and 200 px below centre; Compact 2 still left press; Type 1 hold right, move 100 px, press left; Full keyboard first-person left drag 150 px up | Same turn angle; no walk; turn rate keeps the first point (see `bd recall reference-mouse-frame-metrics`) | Angle or walk differs |

### C6. Quiet-host performance rows (Kuluu only)

| Bead | Inputs | Decides |
| --- | --- | --- |
| `2jj0.35` | `FFXI_PERF_TRACE=1`, `artifacts/implement-084c-w720/abab.py <kd> <dir>`, `ft3.py` on the log, two `capture_keydrive.py` runs | No screenshot stall |
| `llgea` | Three cold-cache launches, first Protect V and Fire IV (Surveyfivn, effect 285) | No 0.2 s stall; the coordinator decides the merge |
| `vqm01` (54) | See E1 | |

### C7. Own build

| Bead | Inputs | Expected |
| --- | --- | --- |
| `dwfc.5.42` (55, held commit dccea005a) | After the shared clock uses the four-frame mean of `uv3r`: afterimage trail; `!zone 230` Femitte talk from behind; a brazier and a cast effect at 15 and 30 FPS | Trail frames and seconds, turn seconds as reference; no stutter. Score three gaps |

## D. Needs sound (`--sound --master-volume 0.001`; reference `FFXI_SOUND_LOG=1`)

### D1. Event mix, zones 261 and 54

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `dwfc.3.19` (53) | `!zone 261`, `!cs 29`; poll key-drive `event_state` at 10 Hz | `ambient_bed.volume` muted/unmuted 0.0718 (-22.9 dB within 0.5), zone loop index 12. `docs/event-zone-mute-paired-survey-b64a-w137-20261228.json` | -20 dB |
| `dwfc.3.20` (53) | `!zone 54`, `!cs 12`; then `!zone 261`, `!cs 29` | `groups.zone.gain` to 0 and back to 0.999 in one sample each; Ceizak still ramps. Same record | Ramp in zone 54 |

### D2. Zone 100: casts, ranged shots, packet sounds

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `zm81.61` (54) LR | Casting mob fixture of `kuluu-next-xxef`; one completed, one interrupted cast; one own cast | `sfx requested` 5015 or 5032, `sfx stopped` with the same id; no hum for 20 s. Reference sound log for voice end | No stop line |
| `zm81.62` (54) LR | Kill the mob mid-cast; despawn mid-cast; zone mid-cast; kill a mob normally | `sfx stopped` for gn1s/gn2s in the first three; death sound plays to the end | Sound continues |
| `f6s0.22.22` (54) LR | `!changejob RNG 99`; bow, gun, chakram at Forest Hare 17186880 from 10 yalms; `/ra`, both censuses 4 s; a miss; move during aim; kill with a shot | gs10 to gs12 in both; se006095-098 bow, 099-102 gun, 6111 6113 6094 6112 6114 chakram; weapon shown in aim only; one flinch; no late aim sound | Missing effect or sound |
| `f6s0.66.27` (53), local | `!exec player:entityAnimationPacket('lc01')`, then the same with `'lc02'` | se 21001 then 21002. `artifacts/survey-b64a-w97/lc-*.txt`. Score audio row | Silent |

### D3. Music

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `zm81.60` (53) | On the `f6s0.114` K.O. (A7): accept Raise before the K.O. track starts; log `+0x16c`, `+0x170`, `+0x11c` in the reference | Name 3.40 s after `std0` (measured 3.52 to 3.77); track stops at 6.6 s (6.68). `docs/charts/audio-battle-music-return.md`, "Defeat slot" | Music cut at once |
| `zm81.45`, Q | `FFXI_PERF_TRACE=1`; `!exec player:changeMusic(0,143)` | Frame times in budget; `audio: bgm 143 started` | A stall |

## E. Test monster (`!synmob`, `MR`) or an extra player

Seed once: `synthetic_provider.py local 0 synmob --zone 100 --model 268`, then relog. A model number after `!synmob` needs no new restart.
A held mob has no battle target: use `!synmob skill <id>` (55 server script) or `!exec GetMobByID(<id>):engage(player:getTargID())`, then `!mobskill <id> <mob>`.

### E1. Zone 100 monster skills (`$D/skill.sh MODEL SKILL SECONDS OUT`; all LR, `--timing`)

| Bead (build) | Run | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `w7r7.171` (53) | `skill.sh 3007 34 8 rlb` | Core visible at the damage number; max `g011` factor alpha 0.50. Also three matched smoke rows (Sacred Caper 2979, Quake 210, Dragon Breath 3438). `docs/effect-brightness-paired-implement-d433-w331-20261228.json` | Core hidden |
| `vqm01` (54) | Same spawn and skill at 30, 15, 7 FPS caps | Elements of `usa_`, uk00, uk01, rs00, rs01 per update and run | Kuluu loses more than the reference. Equal loss is matched behaviour |
| `w7r7.177` (53) | `skill.sh 3110 3740 10 fe` (unit tests of the Bead first) | htz1, ppz1, ppz2 at y 30.03 in both; repeat the bfe and bfek luma | Height or luma differs |
| `w7r7.173` (53, no fix) | `skill.sh 344 265 8 rage` | Read screen place and texel UV range of each cloud element. Frame `artifacts/implement-d433-w283/rage/ref_peak.png` (index `effects/mobskill-rage`) | Row stays different until the cause is found |
| `w7r7.175` (53, no fix) | `skill.sh 1057 1110 8 seis` | Read `ElementLight` ambient and directions against `FFXI_DRAWLOG` (xi-ref-fog), then pm alpha/UV wrap | Kuluu smoke dark with hard edges |
| `w7r7.174` (53, no fix) | `skill.sh 1811 1957 8 frog`; control `!exec GetMobByID(<id>):injectActionPacket(player:getID(),11,1359,0,0,242,14,5)` | Reference only: entity +0x120 bit 9 and model byte +0x8A4 until `hen0`. See F | |
| `w7r7.178` (53, no fix) | Model 1177: `!exec GetMobByID(<id>):entityAnimationPacket('long')` | Both censuses at the flash; reference +0x5fc and +0x678 | Flash behind the body in Kuluu |
| `w7r7.187` (53, no fix) | `!synmob hold 2477` | Reference frame of slot-0 hide (0x100D60E0) against the locomotion show (0x100C87CD). `artifacts/implement-d433-w339/model2477-*` | Orbs absent in Kuluu |

### E2. Zone 100 combat numbers (`artifacts/survey-1bba-w1/fx.py`)

Staging for all: `!pos 103.7 -50 115.4 100`, `!synmob hold` three times, then per mob:
`!exec GetMobByID(17188864):setPos(108,-50,120.5,128)`, the same for 17188865 (z 117.3) and 17188866 (z 111.5), and
`!exec GetMobByID(17188864):setMod(xi.mod.HP,9000)`. Both: `!changejob RDM 99`, `!changesjob BLM 49`, `!addallspells`, `!capallskills`.

| Bead (build) | Inputs | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `u1a63` (53) LR, 25 fps or more | Swords 16534/16535: Reverberation then Circle Blade on two mobs x3; Sleepga or Firaga on three; one Stone; one melee round | One number per target in turn, gap within one frame; every target gets one | All numbers at the first |
| `haqjw` (53) Q | `!exec player:setMod(xi.mod.COUNTER,100)`, mob ACC 3000, unkillable, updateEnmity; then COUNTER 0 and `addStatusEffect` RETALIATION; one Blaze Spikes hit | Number 1.13 to 1.16 s after 0x028; retaliation 1.11 to 1.12; spikes about 1.4. `docs/combat-counter-popup-paired-survey-1bba-w7-20261228.json`, `artifacts/survey-1bba-w7/`. Kuluu only | Outside the range |
| `fk50.241` (53) LR | `player:setPos(103.4,-50,113.5,0)`, camera of the record (eye 99.40, 52.866, 113.5, pitch 0.359, focal 350): Stone at 5 and 12 yalms on mob 268, Forest Hare 17186877, model 296; then hit, miss, Cure on self; off-axis Stone | 62.5 and 38 px above the feet, within 10 percent; off-axis about +49 px | Number close to the name |

### E3. Hit reactions, local overlay, zone 100

| Bead (build) | Inputs | Expected | Different when |
| --- | --- | --- | --- |
| `dwfc.7.14` (53) LR | Elvaan female WHM recasts Cure IV while a Forest Hare hits (`setDamage(480,0)`) | `dfi6` at each hit during `mw00` and `mw20`, cast pose continues; none mounted or dead; guard and parry as reference | No flinch |
| `dwfc.7.17` (53) LR | Same launch: `!changejob WAR 99`, Bronze Sword, held hare, 98 s of swings | `dfi6` after the swing lock lapses, also while `at??` is unfinished | No flinch in the tail |
| `dwfc.7.15` (53) LR | Skill 2893 overridden to knockback level 1 (map restart), held hare; then stock level 0 | Victim moves 1.40 yalm over 0.82 to 0.89 s, about 3 s after start; level 0 moves neither. Heavy Strike 1035 unchanged | No shove |
| `dwfc.7.16` (54) Q, P2 or `!raise 3` | `FFXI_ANIM_TRACE`; `!hp 0`, `!raise 3`, accept; then `!raise 1` | `std0` to `idl0` about 4.4 s (Raise III), 4.0 (Raise); no pose pop, moving after 2.9 s is clean | About 3.3 s |

### E4. Extra players

| Bead (build) | Setup | Expected, evidence | Different when |
| --- | --- | --- | --- |
| `hzud1`, `f6s0.37.22` (53) LR | Zone 100, partner non-Taru non-Galka: (a) `/ma "Cure" <st>`, partner at 20.2, 20.45, 21.2, 21.6 yalms; (b) `<stpt>`, walk 20.1 to 22.8; (c) `/ws "Fast Blade" <st>` 3.0 to 5.0; (d) `/attack <st>` at 24.9 and 25.1 | Blue, yellow, yellow, red; same on the row marker; same switch points; blue then red | A colour or switch point differs |
| `f6s0.27.23.23` (53) LR, third client | Walker Kuluu as Rabbit, watchers Kuluu and reference: walk 20 yalms and back; then normal form with numpad `/` | One `wlk0` at rate 1.5, no `run0`; normal form toggles. Read reference +0x120 to +0x170 | Flicker |
| `fk50.85` (54) two Kuluu, shared | `KULUU_TRACE_IN_IDS=0x00D` on watcher; departer `!zone` out and back, then a zoneline; a third player present; watcher zones too | Departer drawn with body, name and look within 2 s; others keep moving | Missing or partial actor |
| `0v2r.11` (55) | `/tell Shadecheck x`, `/tell Shadenative x`, party of two, target a player: `/t Sh` + Tab, Shift+Tab, wrap, Enter; a word with no match | Same candidates and order in both | Differs |
| `zdd.160` (53) | Party of two, second sets auto party and `/away on`; `/sea all` | Pale blue away mark. `artifacts/survey-b64a-w131/sea-away-and-autoparty.png` (not on this host) | Auto-party orb |
| `f6s0.37.21` (53), third member | Party > Rearrange rows 2, 3; `/echo <p0> <p1> <p2>`; `/ma Shantotto`; `/returnfaith all`; a member leaves and rejoins | Self, Triallk, Surveythrn as the rows; Faith 4th; rows return; rejoin last. `artifacts/survey-b64a-w131/` (not on this host) | Order lost |
| `k8q7x` (54) **MR** | Lazy slot: walk 5 min, then stop the map server with Kuluu logged in | No "older than the last accepted" warning; notice after 90 s; log "ending the map session ... no server packets for 90s" | Ends early or late |

## F. Cannot run on this host, or not as written

| Bead | Reason |
| --- | --- |
| `7m8.44` (IME part) | No Japanese input source on either Mac |
| `kva4.25` (54) | `build/reference-vpad-4cb22de1` is absent here. The Kuluu half runs: zone 116 `!pos -85 -4.07 -523 116`, stick sequences of the Bead |
| `kva4.8` | Needs the Steam Deck and a user press of L4, R4, L5, R5 |
| `2jj0.22` | Needs the MacBook with a locked and a covered screen |
| `f6s0.27.23.20` | `artifacts/implement-084c-w620` (`w493run.py` and the reference series) is not on this host or in the shared index |
| `dwfc.15.2`, `dwfc.15.3`, `x5qwo` (54, 55) | No shipped action that runs these stages is named. A static scan comes first; unit tests stand until then |
| `99p4a` (54) | No model with `hsr` and variant 2 is identified. Name one of the 36 files first |
| `w7r7.174` | The next step is a reference memory read at five offsets; no script for it is named |
| `wws.39`, `dwfc.5.7.1` | No client: a 30 FPS camera unit test, and one unit test that must not skip |
| `f6s0.28.34` (55) | Scored from stored frames by w29. No screen step left |

## Evidence that is missing on this host

`artifact_store.py locate` finds none of these: survey-b64a w59, w83, w95, w112, w115, w121, w129, w131, w134, w137, w139, and implement-084c-w620.
Score those rows from the committed `docs/*.json` record, or capture the reference half live.
