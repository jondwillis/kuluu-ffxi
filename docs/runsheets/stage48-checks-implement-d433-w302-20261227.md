# Stage 48 on-screen checks

Author: implement-d433-w302, 2026-12-27. Nothing here was run or built. No Rust of this stage is compiled yet.
Build: branch `implement-d433-w291` (tip 42bcf8881), which contains stages 45 to 47. Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives `KD`, `AS`, `$BIN`, the probe, score and golden commands.
Here `OUT` is `artifacts/<actor>/s48`. Run the unit tests in each Bead's last note first; they include `view_native::camera_collision` (zsg4c).
Host: Mac mini. `artifacts/` paths are in the main checkout. Not on this host: the frames of survey-b64a-w65, w91, w92, w94, w96, w97, w101, w104 and implement-084c-w11.

## Launches

| L | Server | Clients | Flags | Order | Time (estimate) |
| --- | --- | --- | --- | --- | --- |
| 1 | shared | Kuluu only, leased GM character (BRD with songs) | `--sound --master-volume 0.001`, `RUST_LOG=info,audio::bgm=info` | camera, stick, pad, Lower Jeuno, music | 40 min |
| 2 | local `--why transport` (full) | Kuluu only | `--timing` | ship heading, then stage45 L3 | 30 min |
| 3 | local `--why weather` (full) | pair, LIVE reference | `--timing` | 291, 1811 control, final_exam, then 1712 and 1036 | 45 min |
| 4 | local `--why inject` | Kuluu only, `headless_partner.py` | `--timing` | synmob 2600 and 300, casts, 1712, 1036 | 45 min |

Seed `synmob` before the clients log in in L3 and L4: `local N synmob --zone 270 --model 3110`. Both players stand at `-180 30 -314`.

Fit into the other sheets, on the same build:
- fk50.226 is already the "light stick" block of stage 45 L1. Do not run it twice.
- L2 is stage 45 L3 plus 10 minutes. Its `!pos -40 9 -77.3 236` is the fk50.223 pose.
- L4 can share the server hold of stage 47 L1 (`--why overlay`, same partner). Do not merge the launches: that passes 60 minutes.
- L3 and stage 47 L2 use the same pair and `--why weather`. Keep two launches under one hold.
- The landed-checks sheet repeats none of these Beads.

## L1: shared server, Kuluu only

### zsg4c camera seat after !pos
- Inputs, 5 runs each, no camera input: `!zone 118`, `!pos -212.9 Y 459.4 106` for Y = 7, 9, 11.5; wait 10 s, `cam KD`. Then `!pos 20 2 152 50`.
- Expect eye minus player (x, up, z), within 0.3, in the majority: Y 7 (-4.0,2.64,0); Y 9 and 11.5 (-3.0,0.17,0); Whitegate (-3.0,0.17,0).
- Stored: `artifacts/implement-d433-w287/`; `docs/charts/camera-ceiling-collision.md` on w291. Kuluu alone decides.
- Row: `camera` "Camera after !pos into North Gustaberg !pos -212.9 11.5 459.4 from another zone: chase camera keeps its pitch"
- Optional, live only: from inside 106, Y 11.5 once from a 4.0 rest (replay -3.0,0.17) and once from a 3.0 rest (replay 0.0,0.17). No row.

### fk50.226 movement stick
- Inputs: `kuluu_probe... axis KD left_y -V 4` for V = 0.3, 0.6, 0.85, 0.95, 1.0.
- Expect: 0.3 none; 0.6 and 0.85 `wlk?` 1.67 yalm/s; 0.95 and 1.0 `run?` 4.99 yalm/s; +-10%. Kuluu alone.
- Stored: numbers in `docs/stage45-reference-readings-implement-d433-w272-20261227.json`; frames `artifacts/implement-d433-w272/`.
- Row: none. Record on the Bead.

### zdd.158 pad North in Items and Magic lists
- Inputs: `pair_drive.py --key-drive KD pad north` in the Items list, then again. Same in a non-empty Magic list, in an empty one, and on the root menu.
- Expect: North focuses the Options box and returns; empty list keeps the focus; root menu focuses the log window.
- Golden at the Songs list: `golden pad-north-opens-magic-options-box --require-match` (menu `mgcsortw`, depth 4, "Auto-sort"). Kuluu alone.
- Row: `input` "Gamepad: Y moves focus into and out of the Options box in Items and Magic List"

### hch8b Lower Jeuno Clipping Plane
- Inputs: `!zone 245`, x -76.524, z -113.286, facing the left arch as in the stored frame. Capture at `clipping_plane` 25, then 0.
- Expect: distant buildings behind the arch at 25, absent at Min. A record under 1000 culls less; 1000 culls to half.
- Stored: `artifacts/survey-f8a8/w96/ref_clip_0.png`, `ref_clip_25_16014.png`, `k_clip_min.png`, `k_clip_25.png`. Kuluu alone.
- Row: `config` "Config > Misc. 2: Clipping Plane Min versus 25 removes distant buildings in Lower Jeuno"

### zm81.59 music with no loop point
- Voyage: `!zone 221` (all four ship zones play 106; not tried by `!zone`). Watch 210 s, then `!zone 230`.
- Expect: 106 starts once, logs `loop_sample=None`, ends at about 198 s, then silence. The town track has a loop sample and keeps looping.
- KO: `!hp 0`, wait 60 s, then return home. Expect 111 once (about 40 s), then silence; the zone track returns after the revive.
- Read the log with `scripts/audio-event-log.py`.
- Stored: `docs/transport-music-paired-observations-survey-b64a-w97-20261227.json`. The voyage is Kuluu alone. The KO needs a live reference to score.
- Row: `audio` "Ferry voyage music after its track ends (a track with no loop point)". The KO has no row.

## L2: local `--why transport`, Kuluu only

### fk50.224 docked ship heading
- Inputs: airship docked over 60 s, then zone in with `!pos -40 9 -77.3 236` facing east (w91 paired at Vana 18:48). `{"cmd":"particle_census","id":"splt"}`.
- Expect: lamp fixtures near x 483 and 800 (midpoint 641, was 523/843); door centre near 641 (was 705); pillar and crossed timbers in the door.
- Census: `spl1`/`spl2` origins unchanged; first particle world z near -75.0 and -79.6 at x -32.96.
- Stored: `artifacts/implement-d433-w263/d5_ref.png` and the numbers above. Kuluu alone for the docked pose.
- Row: `world-render` "Port Bastok docked airship hall: stone pillar seen through the open door"
- At risk, same launch: "Port Bastok docked airship hall: door-side lamps unlit at Vana 18:39 to 19:08"; `!pos 20 2 152 50`, `transport` "Silver Sea ferry: docked ship drawn at the Whitegate berth".
- Watched arrival (no row): stay through one; are the lamps still symmetric about the centre? Needs a live reference.

## L3: pair with a LIVE reference

### hch8b zone 291
- Inputs: `!exec player:setPos(-250,-85,430,123,291)`, `!setweather` 1. Reference `/localsettings distance 5` (0x3e 12), Kuluu `clipping_plane=12`; then both 25.
- Expect at 12: no distant foliage or `en_ya` ridge; the dome outline and pale valley floor show. At 25 both show the ridge. Golden `z291-default-clipping` checks the setting only.
- Live: the w92 and w11 frames are not on this host, and the Bead asks for a paired frame. Restore 25 on both.
- Rows: `config` "Config > Misc. 2 Clipping Plane 12 in zone 291: whether the distant en_ya ridge below the dome is culled"; at 25 `world-render` "Zone 291 Reisenjima: distant dome hill and water west of the open-sky pose (-250 -85 430)".

### w7r7.174 control, reference only
- Inputs: `!synmob 1811`, target it, `!exec GetMobByID(id):injectActionPacket(player:getID(),11,1359,0,0,242,14,5)`.
- Expect, if the ready-state rule is right: the reference starts `main`, `cst0` and `tgt0` (census `uta0`, `tm01`, `cf02`), with no costume. Record on the Bead.
- Row (stays different): `world-render` "Monster family toad (model 1811): signature mob skill frog_song (skill 1957): ready clip, skill clip, effect and combat line (Cirdas Caverns synmob stand-in, synthetic provider, not LSB-produced behaviour)"

### w7r7.177 final_exam
- Inputs: `!synmob 3110`, `!mobskill 3740 <mob id>` from the reference side; 10 fps burst on both, 8 s.
- Expect: the body rises about 2 s after the command, stays high from 2.8 to 5.4 s, then returns. Height within 0.9 to 1.1 at three phases; orbs still circle.
- Record: `docs/signature-action-observations-survey-b64a-w94-20261227.json` (frames not on this host, so live).
- Row: `world-render` "Monster family shan (model 3110): signature mob skill final_exam (skill 3740): ready clip, skill clip, effect and combat line (Cirdas Caverns synmob stand-in, synthetic provider, not LSB-produced behaviour)"
- If time remains, the 1712 and 1036 lines of L4 on the reference, to store their frames.

## L4: local `--why inject`, Kuluu only

### w7r7.176 Howl during an auto-attack
- Inputs: `!synmob 2600`, `!exec target:updateEnmity(player)`, wait for a swing, `!mobskill 766 <mob id>`. Census `g006` to `g009`.
- Expect: `g006`-`g009` on the mob, not the player; ring width 0.9 to 1.1 of the reference; no yellow motes. Kuluu alone.
- Stored: `artifacts/implement-d433-w295/howl-pair-sheet.jpg`, `howl-census.txt`.
- Row: `world-render` "Monster family raaz (model 2600): signature mob skill howl (skill 766): ready clip, skill clip, effect and combat line (Cirdas Caverns synmob stand-in, synthetic provider, not LSB-produced behaviour)"

### 1yjl.11.7 Wild Oats
- Inputs: `!synmob 300`, `!mobskill 302 <mob id>`. Census `pou0`, `smk0`.
- Expect: `pou0` and `smk0` start with `hit1` (22 particles in the reference); a green glow about the target's size bursts for about 0.7 s.
- Stored: `artifacts/implement-d433-w295/oats-pair-sheet.jpg`, `oats-census.txt`. Kuluu alone for this file.
- The acceptance names the Monstrosity cast; its category and file are unread, and the w96 frames are not on this host.
- Row: `slash-commands` "Monstrosity Wild Oats: projectile glow and impact burst"

### w7r7.179 and w7r7.180
- Inputs: `!synmob 2178`, `!exec GetMobByID(id):injectActionPacket(player:getID(),11,1712,0,0,185,2444,5)`; `!synmob 2732`, the same with `11,1036,0,0,185,1395,5`.
- Expect only that the clip and effects start. 1036 has no leap placement yet (stage 0x7A); the mob stays in place.
- Rows: none name skill 2444 or 1395. Scoring needs a live reference (w104 frames not on this host). Record on the Beads.

### Casts for the child-link and target rows
The mob still attacks you (or you attack it). Each line casts from you on the current target, which must not be the attacker.
1. Target the partner: `!exec player:injectActionPacket(target:getID(),4,241,0,0,0,218,0)` (Meteor, file 3041, child `fir0` to `kem0`).
2. Same target: `4,174,0,0,0,174,0` (Firaga, file 2974, child `g003` to `g004`).
3. Same target: `4,1,0,0,0,1,0` (Cure). The effect must be on the partner, not the mob.
4. `!synmob` a buta: `!mobskill 494` (Big Horn) while it attacks you. Then a beetle: `!mobskill 338` (Power Attack).

## Matched rows at risk

### Child generator links (cec6e7fe1)
Casts 1 and 2 cover each matched row found on the changed skill and spell files.

| Cast | File | Matched rows | Stored |
| --- | --- | --- | --- |
| 1 | 3041 | `world-render` "Meteor cast at night: brightness of the effect"; "Meteor cast: impact time after the finish packet"; "Black magic cast finish: light column and caster pose (Meteor)" | `docs/meteor-night-recheck-observations-implement-d433-w129-20261226.json` |
| 2 | 2974 | `effects` "Area offensive spell on several mobs: effects, damage numbers and chat lines per target (Firaga, Sleepga)" | `docs/area-action-targets-paired-implement-d433-w217-20261227.json` |

- No matched row found on 2990 (Stonega II), 3018 (Impact), 3456 (Wild Oats spell), 3508 (Magic Fruit), 3109, 4961, 5080, mob skill anim 46 (also Raging Axe), or Blade: Ten (anim 158).
- Scan of the whole install (w302; names matched per file, so it can over-count): 108 files have a child generator with 0x3C. It repeats the ten files from 2800 to 5499.
- Other skill files: 10080 to 37993 (nine race-table files; 33385 to 37993 are anim 158), 49395, 49418, 50171, 50256, 50833-50836, 50901-50904, 51141, 51252, 51339, 51389, 56728, 56729, 56795, 60833, 60948, 60982, 61042, 61511, 86863, 86904, 86980, 87092, 87221, 87233, 87276, 87283, 102467.
- Also 70747-70917 and 83907-83912, and ZONE files. Zones: 1, 2, 3, 7, 12, 14, 27, 28, 46, 47, 79, 133, 153, 154, 165, 171, 175, 177, 178, 181, 189-191, 193-198, 200, 204, 208, 209, 211, 215, 251, 272, 274-277. Spot-check zones 193 and 200 by eye.

### Motion layers on one frame (97d182800, 39 files)
- Mob skill files 51017, 51018, 51113-51118, 87172, 87173, 87252, 87265, 87290-87293: the only matched-or-different skill row is final_exam. The khimaira and Promathia rows use model clips.
- Weapon skill files 61455, 61502, 61503, 61645, 61692 are result animations 260, 259, 260, 258, 257. The LSB column holds at most 255. No row.
- Item-use files 56825-56906 are animations 340 to 421. No matched item-use row uses one (checked: 37, 47, 105, 108, 110, 114, 118, 121).
- Others (3423, 3424, 49543, 61231, 67463-67569, 70329, 102475): no row found. Unit test `motion_stages_of_one_family` is the cheapest check.

### Trust branch (f05d1ca26, 24 files)
No scorecard row names a skill of 50683, 50742, 50743, 51075-51078, 60905, 60906, 60975-60978, 61222-61227 or 61230-61235.
Cheapest: `installed_skill_main_plays_one_side_of_its_trust_branch`, plus the two L4 injections.

### Target of a target stage (af2ce297c)
Any matched action row can change when the caster had a second routine running on another target. Sample, all in L4:
- Casts 1 to 3 (area spell and single spell while an auto-attack runs).
- Big Horn: `world-render` "Monster family buta: Big Horn impact burst on the player" (`artifacts/implement-b978-w39/popups/bighorn_ref.jpg`).
- Power Attack: `world-render` "Monster family beetle: Power Attack (mobskill 338) dust at the mob".
- A trigger-less flash, haze or rumble has no matched row in this sample; unit tests `routine_target` cover those readers.

### Other stage 48 changes
- Camera seat (f350cf31a): goldens `camera-seat-room-arrival-w192`, `camera-seat-mog-door-exit-8mtd7`, `camera-yaw-pos-open-230-w348` (stage 47 L1 lists them). Rows `movement` "Chase camera eye and target at the Whitegate Silver Sea berth directly after !pos 20 2 152 50" (L1); `camera` Rala row (stage 45 L1). 230 zone-in moves from 0.24 to 0.35 up, toward the reference.
- Stick (bbb9f877f): `input` "Gamepad: left stick moves the actor (four directions)"; hold each direction once at full scale in L1.
- Music (a98b2dc33): `audio` "Defeat (K.O.) sound cue presence"; "Battle end cleanup: K.O. inside the battle-end hold after a solo kill (sheathe cue, zone music and K.O. music)" (the L1 KO); "Ferry scheduled crossing music: Selbina dock, cabin at zone-in and Mhaura arrival (track ids and order)" (L1 zone-ins).
- Pad window key (c938f9bcb): `menus-level-2` "Items Options box: focus, title and help per row"; "Magic Options box: frame and rows" (seen in the L1 pad block).
- Transport (b8261ad29): covered in L2.
- Clipping (daf36bde5): only zones authoring over 500 below position 25. East Ronfaure, La Theine, West Ronfaure and Northern San d'Oria rows are unaffected.

## Cannot decide here

| Check | Missing |
| --- | --- |
| w7r7.180 acceptance | stage 0x7A is not implemented |
| w7r7.179, .180 scoring | w104 frames; no scorecard row |
| w7r7.174 | no fix yet; L3 only takes the control reading |
| zm81.59 KO | no reference run of a long KO |
| 1yjl.11.7 Monstrosity cast | category and file of the cast are unread |
| injected spell lines | the category 4 form was used once, for Meteor (w129); Firaga and Cure by this route are untried |
