# Open small-group gaps on the shared server

Author: survey-b64a-w16, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519`. Every "Expect" line is a prediction from the named source.
"Unchecked" marks a fact that only a live step can confirm.
Solo-town and private-server gaps are in the other two `survey-b64a-w16` sheets.

## Common steps

- Lease a pair, claim the owner Bead, snapshot the `chars`, inventory, skills and vars rows. `pair_drive.py preflight` first.
- GM lines 2 s apart. `!pos` takes `x y z zone`. `pair_drive.py` has no `burst`; use `scripts/burst_capture.py`.
- Mog House rows use the character's own house. Restore the placed furnishings and storage afterwards.

## A. Menus, maps and inventory (any town)

### A1. Map floors, partial region, pan marker, marker relog (`kuluu-next-rvly.7`, `.24`, `.25`)
- Floors: `!addkeyitem` the San d'Oria-area and Windurst-area maps (385, 386 Bastok is confirmed; 385 and 387 unchecked), or `!addallmaps`.
  Map > Change Map > Current Area in Windurst Waters (`!zone 238`). Compare floor page rows and selection. Golden `map-floors`, path `menu`.
- Partial region: grant one map of a region only; Map > Change Map region list: rows, counts, order, names of ids 34 to 41.
- Pan then mark: `/map`, pan away with D, Markers > empty slot > Markers, move with each key. Compare recentre and cursor position.
- Relog: two named markers, rename one, delete one, log out and in; compare slots and labels. Golden `map-markers-relog`.
- Expect: the 2026-11-29 reference trial saw no recentre and D moving the cursor.
- Restore: delete markers; `!delkeyitem` granted maps.

### A2. Keyboard zoom on the Full layout (`kuluu-next-n2df.11`)
No trial. `implement-084c-w778` paired it (commit `6bc703a0d`, record `docs/targeting-menu-zoom-paired-observations-implement-084c-w778-20261226.json`).
The row and record are not in `main` yet. After that merge, link the gap to the row.

### A3. Signed item card (`kuluu-next-zy7y`)
- Start: `!additem` two copies of one equippable item (Lauan Shield). Log out; set `char_inventory.signature` on one own row (`varchar(20)`).
  Unchecked: that the server encodes a plain SQL string as a real signature. A crafted signed item is the fallback.
- Inputs: Items and Equipment, cursor on each copy. Compare line text, alignment and height (`ink_metrics.py`).
- Expect: the old reference showed a right-aligned bracketed line; Kuluu has no signature row.

### A4. Nomad Moogle rows (`kuluu-next-f6s0.24.17`)
- Start: `!pos 17 -15.7 58 249`; Nomad Moogle 17797252 at (16.950, -15.680, 60.086) (`mhaura/npcs.yaml`).
- Inputs: talk; Change Jobs, Escape; Delivery Box, Escape; change support job once; read it back.
- Compare: windows, `menu`, `cursor.row`, job fields. Golden `nomad-changejobs`, `nomad-delivery`. The root rows are already matched.
- Restore: support job.

## B. Job lists (any field)

### B1. Charge and Next rows (`kuluu-next-zdd.29.65.1`)
- SCH: `!changejob SCH 40`, then 75; open the recast box before and after a stratagem. SCH99 rows are matched.
- COR and BST: `!changejob COR 75`, `!additem 2974` (Trump Card) and Light Card 2182; `!changejob BST 75` with a jug pet (unchecked jug item). Open each submenu, use one charge.
- Compare: rows and times. Golden `charge-sch40`, `charge-cor`, path `menu`.
- Expect: Kuluu draws no charge row for Quick Draw or Ready; it has a profile for SCH99 only.

### B2. Sort inside a group child list (same Bead)
- Start: SCH 99. Job Abilities > Stratagems > Options > Auto, then Manual, on both. Compare order and the Option box. Golden `childlist-sort`.

### B3. Light Shot gun timing (`kuluu-next-dwfc.4.40`)
- Start: two Hume male COR 99 (race 1, `!racechange`), gun and Light Card 2182, La Theine (102) as in `docs/combat-weapon-hide-paired-observations-20261203.json`.
- Inputs: engage an awake mob, `/ja "Light Shot" <t>`; 30 FPS `burst_capture.py` from the back, `--timing`; 3 casts each.
- Compare: time the gun is hidden. Expect: reference Hume male 0.35 to 0.45 s. Kuluu Mithra was 0.65 to 0.75 s.

## C. Interaction pairs

### C1. Held target during a shop window (`kuluu-next-p9lu`)
- Start: hold a mob (`pair_drive.py hold-mob`) in a field, target it; `!exec xi.shop.general(player, {4096, 0})` (unchecked argument form).
- Compare: target during and after the window. Golden `shop-held-target`, path `target.id`.
- Expect: the reference keeps the target; Kuluu clears it (w56).

### C2. Timer window at lock end, menu at other lock triggers (`kuluu-next-f6s0.72.34`)
- Both need the reference element identified first: read `docs/census/interaction-pairs.json` `pair.ref.lock-end.timer-windows`.
  Raise `casttime` with a spell during an event lock and `holdtime` with a hold window.
- Lock triggers: open the main menu, then `!exec player:setAnimation(n)` for 38 to 43 and 50 to 53 and 6 (unchecked that this sends the status), and inject `0x037` flags with `synthetic` fixtures on a private server if `!exec` does not.
- Compare: which windows close.

## D. Mog House (own house)

| Gap (Bead) | Start and inputs | Compare | Expect |
| --- | --- | --- | --- |
| Remodel list residual (`f6s0.24.35`) | house flag 0x27 (`f6s0.24.6` fixture); no changes; No at "Make changes?"; row while house open; cursor on reopen | `menu`, `cursor.row`, c2s `0x0CB` Param1 (tap) | Kuluu behaviour chosen without observation |
| Layout wall rotation chords (`f6s0.107`) | wall furnishing, Layout; one chord per frame pair (v, shift, ctrl, alt arrows, brackets, comma, period) | slot index before and after | implement-1462-w92: one of 11 probes moved Kuluu 0 to 2; reference none |
| Event 3636 menu Escape and Remove All (`f6s0.107`) | seeded furnishings, open the event 3636 menu; Escape; confirm Remove All | menu state, placed items | Kuluu kept the menu and removed nothing |
| Mannequin two gear changes within 1 s (`17wcy`) | dressed mannequin (item 256 to 263), Equip view; change one slot twice within 1 s | menu, model, stored item, c2s `0x03B` times | the server drops the second packet; Kuluu draws it worn |
| Event 3535 pompom (`f6s0.24.41`) | 2F event 3535 in both, `--timing`; matched frames while the head tilts back | captured pompom | reference shows it in sampled frames |
| Missing track in Orchestrion and Spinet (`zm81.57`) | isolated install copy without `music112.bgw` outside Git, both `--game` on it; place both, commit Selbina | what plays, logs | unknown. Needs sound logs (below) |
| Typed commands in Layout, residual words (`1yjl.15`) | Layout menu open; `/heal`, `/party`, `/checkname` and the other sweep words that `docs/stage6-kuluu-check-...w471` did not type | `chat` lines, whether it runs | reference: `/heal` while sitting and bare `/party` print their own lines |

## E. Frame rate and event scenes

### E1. Low frame rate durations (`kuluu-next-dwfc.5.42`, three gaps)
- Reference `--fps-divisor 4`, Kuluu `--fps-cap 15`; then both at normal (`--timing`). Time with `scripts/reference_routine_trace.py --wall`.
- Knock-back: take a knock-back mobskill; rotation drive: an actor turn. Particles: one spell with an afterimage and long particles. Mount: dismount, and one timed cutscene program.
- Compare: span at low rate divided by span at normal rate, per client. Expect: the reference clock is frame based for routines (w47); Kuluu uses host time.

### E2. Southern San d'Oria event 503 map sequence (`kuluu-next-rvly.30`)
- Start: zone 230. `ROM/21/39.DAT` holds event 503 in the zone block and in guard blocks, for example Endracion 17719393 at (-112.817, 0.999, -37.190)
  and Ceraule 17719297 (-86.077, 1.999, -34.793) (`event_dat_blocks.py`, `npcs.yaml`). Ailevia is 17719422 at (-10.264, 2.101, -0.363).
- Inputs: target Endracion, `!cs 503` (unchecked that the client binds the actor); press Escape at each step; open the map afterwards.
- Compare: Escape locked, marker, coupon line, marker kept. Golden `sandoria-503`.

### E3. Ceizak run frames per yalm (`kuluu-next-f6s0.67.85`)
- Zone 261, `!cs 36`; Kuluu `--fps-cap 60`, then one run under host load; `motion_trace.py`, no screenshot during the walk. Reference value 3.75 (stored); no reference launch needed for the 60 FPS part.

### E4. Model variant 2 clips (`kuluu-next-16kj`)
- Zone 243, `!cs 10188`, actor index 9 (model 62); capture both; compare idle and walk clips.
- Note: `kuluu-next-16kj.1` is the data step for a related rewrite; read the Bead first.

## F. Fishing on the shared server

- Unknown bait (`kuluu-next-f6s0.29.12`): `!zone 248`, `!additem 17389`, then baits 17395, 17400, 17405, 17392, 16995 (recipe `docs/trial-staging-recipes-20261201.json`) until one is refused; `/fish`. Compare chat line, channel, pose, bait count. Golden `fish-unknown-bait`, path `chat`.
- Weapon Effect with a rod (`kuluu-next-vxne.6.12`): Config > Misc. 3 Weapon Effect ON, `/fish` with rod and bait; repeat OFF. Compare rod visuals.
- Restore: `!delitem`, skill.

## G. Audio with logs (`kuluu-next-zm81.27`, three gaps)

Needs the reference silent-sound build (see below). Trial recipe: `docs/event-music-research-20261202.md` "Trial recipe".
- Battle return: zone 230, engage a mob, disengage; record ramp and restart or continue.
- Event 0xB0/0xB1: zone 232 actor 0x010E80C8 (index 200), `!cs 832`; also repeat 232 `!cs 17` and read the level after the event.
- Zone-in override: the doc's zone 724 and track 70 cases; compare requested track ids. Unchecked: whether a character can enter 724.
- Kuluu: `run-client.py --sound --master-volume 0.001`, `scripts/audio-event-log.py`.

## Needs more than the two clients

| Gap (Bead) | Missing input | Tool or patch |
| --- | --- | --- |
| Music gaps `zm81.27`, Orchestrion fallback `zm81.57`, Vana'Bout sounds | reference sound requests | `scripts/reference-patches/silent-sound-diagnostics.patch` and `silent-sound-volume-log.patch`; `run-reference.py --silent-audio`, `FFXI_SOUND_LOG=1` |
| ATRAC3 loudness and spectrum (`zm81.47`) | recorded decoded audio | real reference output capture at the same volume setting, or a decoder dump patch; `pair_audio.py` for the pair. Kuluu decode can be dumped by a unit test |
| Fishing pointer clicks (`dwfc.2.17`) | a real click on the reference window | focused window plus `cmux-cua` click; `pointer_window.py` moves but does not click |
| Macro lock and timer element (`f6s0.72.34`) | identity of `casttime` and `holdtime` drawn element | draw log patch (`drawlog-*.patch`) if frames do not show it |

## Desk step first

- Event opcode 0xB2 mode 1 with a menu open (`kuluu-next-f6s0.18.11.17`): the data names zone 9 (Pso'Xja), actor index 446 (Avatar Gate `_i95`, 16814526 at (-360, 46.353, -220)), event 7, off its default path.
  `!cs` takes up to eight event parameters, so the path may be reachable without a new tool.
  Walk the branch condition of that event first (`event_dat_blocks.py` finds the block), then `!zone 9`, target that gate, `!cs 7 <params>`.
  Open a menu before the step and close it after; compare whether the event waits.
  Unchecked: the parameters and that the client binds the gate. Kuluu reads both facts as clear (Bead).
