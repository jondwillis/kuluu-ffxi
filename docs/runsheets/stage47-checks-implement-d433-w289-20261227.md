# Stage 47 on-screen checks

Author: implement-d433-w289, 2026-12-27. Nothing here was run. No Rust of this stage is compiled yet.
Build: branch `implement-d433-w284` (tip 2b09582cb), which contains stages 45 and 46. Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives `KD`, `AS`, `$BIN`, the probe, score and golden commands.
Here `OUT` is `artifacts/<actor>/s47`. Run the unit tests named in each Bead's last note before a launch.

## Launches

| L | Server | Clients | Flags | Order | Time (estimate) |
| --- | --- | --- | --- | --- | --- |
| 1 | local `--why overlay` | Kuluu only, `headless_partner.py` | `--timing` | 231, 230, 100, 102, 248, 234, 54 | 45 min |
| 2 | local `--why weather` (full) | pair, LIVE reference | `--timing` | 230, 102, 248, crowd, private search | 60 min |

To run all sheets on one build, add no launch. Put L1 in the stage 46 L2 slot (`--why overlay`, same partner; add `--timing`; zone 100 once).
Put L2 in the stage 45 L4 slot, which is already a full pair with a live reference.

Accounts: one GM character with NIN, MNK and a caster job; a partner for the level-up pair; one Galka M for fishing (the stored rod numbers are Galka M).
Pair: the reference character takes the same jobs. Night and weather: only n3hr needs `!setweather`.
No launch: `dwfc.15.1` (unit tests `colour_lock`, `routine_colour_tests`, `effect_instruction_census`) and `zm81.57` (`cargo.py test -p ffxi-audio`).

## L1: Kuluu only

### f6s0.27.15.10 event 779 walk (231)
- Inputs: overlay `rendezvous-point-talk-779-781`, `!exec` synE 779, synP7 3089, synP0 243; Talk, Up, Enter on the Call row. Repeat for 236, 50, 231, 238.
- Expect drawn root (x, north), each within 0.1: 243 (-39.39,-65.29), 236 (54.42,-242.98), 50 (-102.05,-69.45), facing the walk. Controls reach 231 (108.392,-13.292), 238 (135.305,-8.296).
- Check first: if the fellow has 0x00E bit 15, the guard disables the fix.
- Stored: `artifacts/implement-d433-w270/779/menu243_ref.png`, `menu236_ref.png`, `menu50_ref.png`; `artifacts/implement-d433-w277/779/top243_ref.png`, `menu238_ref.png`.
- Row: `content` "Rendezvous Point event 779: fellow position and facing after the camera route for Talk parameter 0 = 243, 236 and 50 (synthetic provider, not LSB-produced behaviour)"
- Golden: none. Record one from `docs/combined-build-checks-implement-d433-w277-20261227.json` with `golden event779-fellow --from-record SPEC`.
- At risk, same launch: `content` "Rendezvous Point event 779: camera route after Yes for Talk parameter 0 = 243, 231, 236, 238 and 50 (synthetic provider, not LSB-produced behaviour)".

### f6s0.37.9 pulse, hard target (230)
- Inputs: `!zone 230`, `!pos -2 -2 50 230`, `/targetnpc` on Ephauge; `capture_keydrive.py --port KD --out OUT/pulse --burst --fps 30 --seconds 4`. Once at the default 15 FPS, once at `--fps-cap 60 --fps-divisor 1` if a relaunch is free.
- Expect: one cycle 1.5 s at 15 FPS (22.5 frames), 0.75 s at 30 FPS and above, within one frame; flat top then dip; icons do not change.
- Stored: numbers in `docs/targeting-menu-zoom-paired-observations-implement-084c-w778-20261226.json` (series frames are not on this host).
- Row: `nameplate` "Target name label pulse period"
- The candidate roles are L2.

### sfv4.3 help bar freeze (230)
- Inputs: `/sea all`; watch the help bar through the Search Results download. Then open a submenu with the same hint and return.
- Expect: hint hidden and frozen while the download cover shows; a change of menu level restarts the 1 s wait. Score in L2.
- At risk: `ui` "Menu help bar title: proportional face, and an over-wide title scrolls (Customization, Search by Area)".

### rlxx8 locked camera after a placement (100)
- Inputs: `!pos -202 -50.3 195 100`, pin Wild Rabbit 17186864 at (-202.5, 201.5), engage, lock, then `!exec player:setPos(-202,-50.3,195,192)`. Wait 9 s, `cam KD`. Release the look, read again.
- Expect: eye (-0.02,-3.19) from the player, height 52.21, pitch -11.1; released -11.3. Within 0.1 yalm and 1 degree.
- Stored: `docs/unplanned-login-a-paired-observations-survey-b64a-w37-20261227.json` (A1).
- Row: `camera` "Server position set while engaged and locked: settled locked-camera eye and pitch"
- Golden: `lock-pose-ahead --require-match` first, before the `setPos` (it covers the matched row "Engaged lock with the target straight ahead, engage then lock from the reset view: settled eye and pitch").

### ptu4.33 two level-up lines (100)
- Inputs: you and the partner `!changejob MNK 6`, both 20 exp short (`!takexp 19` on a full level), one party, mob at `target:setHP(1)`, one kill. Burst from the blow for 4 s.
- Expect: party order (both orders if you re-form); the second line enters 0.33 s after the first (+-1 frame), each row slides in; no own-first order.
- Stored: the w37 record, case A2 (reference reveal gap about 0.3 s).
- Row: `combat` "Order of the own and another player's 'attains level' lines from one experience award, both party orders" (re-check). The spacing is a census gap, `combat` "Visible spacing of two 'attains level' lines from one experience award".

### wws.38 mounted camera after a placement (102)
- Inputs: `!zone 102`, `!mount 25` (adamantoise). Hold the tilt key until pitch reads about -0.6, then `!pos` to the same spot; wait 15 s, `cam KD`. Then `!mount 0`, mount again with no tilt, `!pos` again.
- Expect: tilted case eye 2.0 over the sent height (1.83 over the feet), 4.0 behind, pitch -0.067; untilted pitch 0.359. Within 0.1 yalm and 1 degree.
- Stored: numbers in the Bead (survey-b64a-w93); frames are not on this host.
- Row: none. Add one in `camera` when scored.
- At risk (`b7babf1e3` changes every placement in a zone): goldens `camera-yaw-pos-open-230-w348`, `camera-seat-room-arrival-w192` and `camera-seat-mog-door-exit-8mtd7` in 230; `camera-yaw-pos-bastok-mines-wall-w43` in 234 (one extra zone, last).

### dwfc.2.19 fishing lean (248, Galka M)
- Inputs: Selbina fishing fixture, Bamboo Fishing Rod, `/fish`; one fight. `motion_trace.py` on the own actor, or the Kuluu log for `queued fsh`.
- Expect: left arrow `queued fsh8`, rod tip x 452-462 of 640; right arrow `fsh9`, x 210-234; no arrow `fsh7`, x 320-375 (+-12 px). Switch on the arrow onset frame.
- Stored: `artifacts/implement-d433-w277/fish/summary.json` (routine per side); numbers in `docs/fishing-rod-effect-pointer-paired-observations-survey-b64a-w82-20261227.json`.
- Row: `craft` "Fishing fight: the own rod and body lean to the side while a fish direction arrow shows"
- Golden: `fish-rod-fight-pose` checks the fight state only, not the pose.
- At risk: `craft` "Fishing: idle and nudge motions fsh7-9 while the line waits"; "Fishing: wait and fight clips start once without an early restart". Watch the wait in the same cast.

### Event walks at risk, same launch
Run the list in "Matched rows at risk: event walks". Zones 234 and 54 are the extra stops; put them after 248.

## L2: pair with a LIVE reference

No stored reference half covers these. Drop a row rather than add a launch.

| Bead | Why live | Inputs | Expect on both | Row |
| --- | --- | --- | --- | --- |
| f6s0.37.9 roles | candidate pulse is a static reading | 230: hard target Ephauge, then macro `/ma "Cure" <stpc>` and `<stnpc>` | only the candidate pulses; confirm and cancel return it | `nameplate` "Target name label pulse period" |
| sfv4.3 | first long hint and hover never scored | 230: fresh process, long hint, pointer hover, `/sea all` | wait 1 s, 1 menu px per 1/60 s; frozen under the cover | `hud` census "Help caption scroll pause on the first long hint of a new process and on pointer hover" |
| zdd.99 | chart only | virtual gamepad (`pair_drive.py pad`, reference pad): Items and Magic List, Y in and out; empty spell list; Left in the Items box | Y returns to the list; empty list opens none; Left stays | `input` census "Gamepad input that moves focus into and out of the Options box in Items and Magic List" |
| wws.16.3.1.1.1.5 | no reference trace | an event that animates an NPC and gives it back (Bastok Mines event 1 is a candidate, unverified); `motion_trace.py` last 2 s and 3 s after | blend over 16/60 s, no cut to frame 0 | `movement` census "Patrolling NPC motion: hand-back of an event actor at event end, blend or cut into idle or walk" |
| n3hr | emitter sound log needs both | `!pos 383 41.718 272 102`, `!setweather` rain, then wind; reference `FFXI_SOUND_LOG=1 --silent-audio` | old emitters live through the fade (offset x 2.4 s), then stop | `world-render` census "La Theine drawn weather against the s2c 0x057 weather id on one server tick" |
| f6s0.29.4.1 | rod 12 never observed | `!additem 17013` (Goldfish Basket), equip range, `/fish`, Escape after 3 s | same motions and removal time | `craft` census "Fishing with the rod at rod index 12: character fishing motions of the second file, rod removal at the end" |
| agai.1 | close range, matched light never taken | `docs/runsheet-scripts/crowd_depth_survey_b64a_w34.py`, limit 25, Shadows Normal then High | no shadow under a hidden body | `config` census "Ground shadow under a body hidden by Character Models Displayed, at close range with matched lighting, limit 25" |
| zdd.7.4 | delayed reply never observed | private server, `fault_proxy.py` on the search TCP port, `ctl --set s2c.delay_ms=8000`; Options on a result, close; then new `/sea` | comment prints when it arrives; while pending a new search is dropped | `communication` census "Search result Options comment reply delayed until after the Options box closes or a new search replaces the results: whether and when the lines print" |

Matched rows at risk in L2:
- agai.1: `config` "Config > Misc.: Shadows High, Normal and Off change the character ground shadow"; "Config > Misc.: name plate of a body hidden by Character Models Displayed stays drawn".
- zdd.7.4: `communication` "Search result Options displays another player’s registered comment"; "Search result Options on a player with an empty comment prints no line".
- zdd.99: `menus-level-2` "Items Options box: focus, title and help per row"; "Magic Options box: frame and rows".

## Matched rows at risk: event walks (b914c0b1f)

A 0x1F walk of another actor now holds over no floor. `docs/runsheet-scripts/event_walk_scan_implement_d433_w289.py` decodes each
event's tasks for 0x1F; `event_walk_floor_implement_d433_w289.py` tests the constant goals against the zone and scene-map collision
(game 30261102_0, with a saved `event-op-widths` table). It is a static approximation: goals only, not the steps between them.
It reproduces the three floorless 779 routes and passes the two controls. 64 matched or golden events were tested.

| Rank | Event | Matched rows or golden | Why | Cheapest re-check |
| --- | --- | --- | --- | --- |
| 1 | 54 Arrapago Reef 240 | `npc` "Event MOVE2 (0x5A) height: hold-clear actors reground each step and drop to the floor after arrival, held actors walk linearly (Jugner event 31, Arrapago event 240)" | 8 of 8 goals floorless in maps 54 and 60; actors 16999003, 16999005 and 16999006 never set 0x33, so no guard applies to them. The 0x5A legs are not affected | `!zone 54`, `!cs 240`; watch each walker arrive |
| 2 | 54 Arrapago Reef 13 | `npc` "Event actor motion tag set (event opcode 0xAE subs 3 and 4): Arrapago Reef event 13" | 11 of 11 goals floorless; 16999042 only clears 0x33. The others set it, order against the walk not checked | golden `event-ae-motion-tag-zone54-cs13-idx638-w17`; it reads the tag only, so also watch the walk |
| 3 | 231 event 779 | `content` "... camera route after Yes for Talk parameter 0 = 243, 231, 236, 238 and 50 ..." | 243, 236 and 50 now hold by design, and the walk stays polled | L1 779 block |
| 4 | 230 event 823 (scene maps 100 to 106, 230) | `npc` "Chocobo raising: event 823 scene clock hold readback"; "Chocobo raising: report scene straw bed, stable backdrop and camera (event 823)"; the other raising rows | 270 goals in off-map stables. All have floor, but only if Kuluu has published the scene map's collision | golden `chocobo-report-clock-hold-h2-w453 --require-match` |
| 5 | 31 Monarch Linn `!cs 15` (maps 6, 31, 34, 540) | six `npc` and `world-render` rows, for example "Zone 31 !cs 15 scene 134 (Bahamut's hall): scene map geometry, shots and their order on the dialogue pages" | Scene maps swap under the walkers. All 5 goals have floor in one of them, not necessarily the one then loaded | `!cs 15`; no golden |

Lower risk, goals all over floor: Bastok Mines event 1 (nine rows; goldens `npc-walk-height-bastok-mines-ev1-end-w-impl-g`,
`npc-walk-bastok-mines-ev1-end-detzo-wyvern-w-impl-j`: run these two as the control), Jugner 14 and 31 and Jugner [S] 200
(golden `npc-move-jugner-s-ev200-854-arrival-w51`), Southern San d'Oria [S] 175 (golden `event-175-scene-end-pose-dwfc-5-1-3`).
No matched Port Jeuno airship or Selbina and Mhaura ferry event was flagged. Voyage zones carry no collision, so the guard commits there.
Not covered: rows that name no event id and no NPC that resolves to a zone, and 25 of 833 goals read from work slots
(70 events 210 and 427, 80 event 175, and all 7 of 245 event 70).

## Matched rows at risk: chat timing (d2f44d3a7, a0f93280a)

Lines that arrive together now enter 20/60 s apart. A single line is unchanged. No golden reads panel timing.
Cheapest first: `python3 scripts/cargo.py test -p kuluu-render-windows --lib chat_panel`.
Then golden `interaction-pairs-fulllog-open-after-lines-w371 --require-match` (an open log takes all lines at once).

Smallest on-screen set:
1. The L1 level-up kill. It covers `combat` "Interaction pair: level-up with the menu closed (own and other player attains-level lines, delay and colour)",
   "Order of the own and another player's ..." (above) and "Solo melee kill log colours: defeat (36) yellow, own experience (131) and level-up (121) white, in that order".
2. Kuluu only, 25 `/echo` lines one per second. It covers `chat` "Compact window: 25 lines one per second, 10 visible lines and per-line lifetime"
   against `docs/compact-chat-window-line-lifetime-20261223.json` and `artifacts/implement-1462-w79/`, and `hud` "Chat log: a new line slides a shown log open by one row, about 0.25 s".
3. Hold lifetimes start at entry, so single lines keep them: `config` "Chat Filters Hold line lifetime at Window Resize Time maximum: reference about 30 s OFF and 60 s Hold". Re-check only if step 2 fails.

## Matched rows at risk: nameplates (90ded632a, a0f93280a)

The change also edits the plate shader, so one broken plate means all plates. Two frames cover it.
1. Hard-target another player who has a linkshell pearl and a second icon; burst 2 s. Icons must stay steady.
   Rows: `targeting` "Nameplate with two icons (team flag plus seeking): size, placement and brightness of the second icon";
   "Linkshell pearl icon tint on another player's nameplate with a saturated linkshell colour". Numbers: `docs/nameplate-rules-paired-implement-084c-w710-20261226.json` (frames not on this host).
2. Claim a mob, keep it targeted. `combat` "Claim name colour: unclaimed mob cream, own claim red in nameplate and Target box"
   against `artifacts/parity-survey-61fc/w2/pairs/c-selfclaim-tbox.png`. Compare at the pulse's full-bright frame.

## Cannot run yet

| Check | Missing |
| --- | --- |
| f6s0.29.4.1 release timing | unknown if LSB lets `/fish` run with item 17013; if not, a 0x00E or look injection is needed |
| zdd.7.4 proxy | how each client is pointed at a proxied search port was not checked |
| wws.16.3.1.1.1.5 event | no event is verified to drive a scheduler motion and hand it back |
| f6s0.37.9 `<stpt>` | party-row sub-target has no candidate in Kuluu; the reference is unknown |
| wws.38 frames | survey-b64a-w93 frames are not on this host |
