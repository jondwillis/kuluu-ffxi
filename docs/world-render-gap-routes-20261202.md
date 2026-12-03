# World-render gap trial routes (survey-f8a8-w26)

Identity: survey-f8a8-w26, 2026-12-02, static research only. No client, build or server:lock was used.
Game 30261102_0. Reference pin as recorded in the cited paired-observation files.
Sources: effect DATs and zone DATs read with the repo DAT tools; spell, ability and item ids from the trial
DB (read-only, `scripts/trial-staging/sql.sh`); earlier routes in
`docs/effects-cutscene-trigger-map-static-research-20261202.md` (h80) and
`docs/party-scheduler-timing-trigger-map-static-research-20261202.md` (h81).
These routes are staging plans, not observations. No gap is closed by this file.

## Conventions

- Fixture: West Ronfaure `!pos 147 -49.7 116 100`. The height argument must match the ground.
- File ids: spell effect `0xAF0 + animation`; ability `0x113C + animation`; item `0x1330 + animation`
  (animation under 100) or `0xDCA5 + animation`; zone model `zone + 100` (zone under 256) or `zone + 83635`.
- Spell job blob index `i` is job id `i+1`. Self-target spells have `validtargets` bit 1.
- `!addtime` needs permission 5. `!setweather` is shared state: lock server only.
- Capture: the fast route kuluu-next-zq0p is blocked. Default is about 3 fps reference, 1.5 to 2 fps Kuluu.
  Phase-sample (repeat the effect, offset the capture start) or use scripts/motion_pair.py (kuluu-next-jabk,
  untested on real data). Kuluu window capture can be white (kuluu-next-qjb7).
- Lock-server gaps attach to a bundle with `bd dep add <bundle> <owner> -t tracks`.
- Waiting on rpig means a target mob or a locked target is needed (Kuluu has no /lockon).

## Summary

| Gap (census feature) | Owner | Run plan | Waits on |
|---|---|---|---|
| La Theine spray sway | dwfc.4.4 | F | lock sgqb, pscc, xjqd |
| Distance fade 0x2E flag | dwfc.5.5 | F, C | lock sgqb, xjqd |
| Negative-life generators | dwfc.5.3 | C | none |
| Kinds 0x23 0x2C 0x5A 0x5C | dwfc.5.6 | C, F | lock sgqb (0x2C Dangruf) |
| Eased keyframe tracks | dwfc.5.12 | A | jabk |
| Position-track spawn offset | dwfc.5.13 | A, C | none |
| Batched 0x56 cloud (mos1) | dwfc.5.7 | C, E | lock 8nbt |
| 0x3D random block delay | dwfc.5.9 | B | qjb7 |
| Negative stage delay | dwfc.5.8 | C | trigger untraced |
| Motion loop count | dwfc.5.10 | B | none |
| Parent-death child burst | dwfc.4.5 | G | rpig |
| UV scroll multi-element | dwfc.4.6 | A | jabk |
| 0x1A colour spread | dwfc.4.7 | A, B | rpig (enemy spells) |
| Normal melee spark | dwfc.4.9 | G | rpig, 1uho |
| Effect stop 0x2D | dwfc.4.9 | G | trigger untraced |
| Spawn spread 0x06 | dwfc.5.4 | A, G | rpig (Foe Requiem) |
| 0x15/0x16/0x23 proxy | dwfc.5.11 | A, B | rpig (0x15 Fira) |
| Gathering sparkle | fk50.46.3 | E | lock ak76 |
| Sun eased colour | dwfc.5.12 | E | lock 8nbt |
| Scheduler timing x4 | dwfc.4 | H | none |
| Sun lens flare | 67jg | E | lock 8nbt (fk50.101) |
| Cloud UV scroll | dwfc.8.6 | E | lock 8nbt |
| Screen distortion | fk50.31 | A, E, G | lock 8nbt; rpig (spells) |
| Ships and lifts | 7ox.2 | D | none |
| Rivers, lava, falls | fk50.15.3 | D | none |
| River far-tile fade | fk50.15.3 | D | camera yaw |
| Monster families | w7r7 | G | rpig |
| Clock NPCs and props | fk50.15.1 | E | lock 8nbt |
| Day/night sky hours | fk50.15.2 | E | lock 8nbt |
| Lamp switching | 45l.1 | E | lock 8nbt |
| 06:00 light swap | fk50.15.5 | E | lock 8nbt |
| Moon tint by weekday | fk50.15.5 | E | lock 8nbt |
| Fog under cld2 | fk50.95 | E | lock 8nbt |
| LOD switch distance | dwfc.8.1 | D | camera pitch |
| Indoor lighting bit | fk50.53 | C | none |
| Weather table 2 | 7m8.22 | E | lock 8nbt |
| Temenos marker colour | fk50.46 | E | lock ak76 |
| Skirt selector table 2 | dwfc.5.2 | B | none |

Gaps `fk50.44` (Al Zahbi crowd) and `vxne.6.5` (weapon glow) are excluded and have no route.
Gaps already routed by w24 (door event, weather opcode 0x77, camera attach, title loop) are not repeated.

## Run plans

Plans group routes by one fixture so one paired launch closes several gaps.

### Plan A: WHM 99 or RDM 99 self-cast battery, West Ronfaure (xi-trial, no lock)

Staging: `!changejob RDM 99` (or WHM), `!addspell` for self-target spells, `!pos 147 -49.7 116 100`.
Spell ids (self-target): Cure 1, Curaga 7, Protect 43, Shell 48, Blink 53, Stoneskin 54, Aquaveil 55,
Regen 108, Refresh 109, Sneak 137, Enblizzard 101, Ice Spikes 250, Blaze Spikes 249, Cura 93, Esuna 95,
Warp 261, Bar-thunder 64, Hunter's Prelude 401, Archer's Prelude 402, Wild Carrot 578.
Check each id against `spell_list` before `!addspell`; w9 and w10 used 296 to 300, 43, 53, 54, 101.
Gaps: Eased tracks (Protect, Shell), UV scroll (Blink, Stoneskin), 0x1A colour (Cura 93, Esuna 95, Cura II 474,
Cura III 475, avatar summons), 0x15/0x16 proxy (Curaga 7 carries 0x16 and op 0x44), position-track offset
(Bar-thunder 64, Preludes 401 and 402, Blaze Spikes 249, Wild Carrot 578), spread 0x06 (Enblizzard base 0.2).
Target: none. Time and weather: any daytime.
Capture: repeat each cast five times with a 0.2 s capture offset. UV scroll and easing need jabk.

### Plan B: item and level fixture, one character (xi-trial, no lock)

Items: Marine Bliss 5882 and Shisai Kaboku 5881 (0x3D, `!additem`), Instant Warp scroll 4181 (motion loop),
Konron Hassen 4183 (0x2E near 15, far 20, flag 0; 0x23), Goshikitenge 5725, Wing Gorget 13144 (0x23),
Spriggan Spark 6190, Komanezumi 6268, Flarelet 6457 (0x1A). `!givexp` for the level-up file 3310 (0x22).
Avatar summons (Carbuncle, Fenrir, Ifrit, Leviathan) from the SMN 99 character in plan A.
Skirt selector table 2: equip a dress model for the matching race and sex; the Hume male refused MId 332,
so use a female Hume or Elvaan character. Target: none.

### Plan C: zone sites on xi-trial (no lock, daytime)

| Site | Gap | Pose |
|---|---|---|
| 106 North Gustaberg | negative-life dis1 | `!pos 500 -2 618 106` |
| 142 Yughott Grotto | kind 0x2C, mist | `!pos 435 -38 -24 142`; Throne Room `!cs 32004 1`; Heavens Tower `!cs 10001` |
| 101 East Ronfaure | position-track 4bl1 and 3os1 | `!pos 381 -38 45 101` |
| 126 Qufim Island | mos1-type batched cloud hub1 to hub4 | `!pos -116 -2 428 126` |
| 260 Yahse Hunting Grounds | mos1 | `!pos -449 -2 363 260`; needs clouds or sunshine (plan E) |
| 283 Silver Knife | 0x2E kill flag 1 (near 10, far 40) | emitters near (-39.4, -4.4, 32.5), (-40, -5.6, 42) |
| 291 Reisenjima | 0x2E kill flag 1 (near 29.9, far 129.9) | emitter rp01 near (-583.1, -38.2, -101.1) |

Static finding: zones 283 and 291 carry a nonzero 0x2E kill flag, so the "flag is 0 in every shipped DAT"
note is wrong for those zones. Walk away from the emitter along a straight line and read when it disappears.
Negative-stage zones for the door and ship routine (dwfc.5.8): 47 `into`, 9 `pkid`, 54 `llll`, 79 `s004`,
133, 189 and 275 `d1s1`, 267 `e1cl`, ship file 56779 `s001`. The trigger is untraced; walk the zone and log.
Indoor bit (fk50.53): compare an indoor zone with the bit set against an outdoor one at the same Vana hour.
Mog House is already paired; read the environment record bit statically before the next pair.

### Plan D: water, ship and LOD sites (xi-trial, no lock, daytime)

- Zeruhn Mines 172, `!pos -107.3 -1.32 18.3`: river flow matched. Next, far-tile fade (near 80, far 100): stand
  at the same pose with matched yaw (read the d3d8 view matrix, or set the DB heading before login) and
  walk back along the river in 10 yalm steps, noting the step where tiles vanish.
- North Gustaberg 106, `!pos -200 5.7 459.3 106`: waterfall (known different, fk50.15.6).
- La Theine 102, `!pos 369.8 51.4 296.8 102`: waterfall base and pond.
- Palborough lift and Selbina ferry (7ox.2): ride the lift up and down with `!pos` at the platform; for the
  ferry use zone 248 Selbina and the dock schedule. Compare rider height on the deck each second.
- LOD switch distance (dwfc.8.1): walk a straight line toward one placement, 62 to 18 yalms, in 4 yalm steps.
  Needs matched camera pitch; the reference cannot set pitch until xjqd lands.

### Plan E: lock-server time and weather (bundle 8nbt)

Take server:lock only through the lease. Use `!setweather` and `!addtime` (permission 5), restore both.
Attach with `bd dep add kuluu-next-8nbt <owner> -t tracks` for owners not yet tracked: dwfc.5.7 and fk50.46.3's
bundle is ak76. Gaps and gates:

| Gap | Time | Weather |
|---|---|---|
| 06:00 light swap (fk50.15.5) | Vana 05:50 to 06:10 | clear |
| Moon tint (fk50.15.5) | night, each weekday | clear, fixed moon phase |
| Sky hours (fk50.15.2) | odd hours open | clear |
| Sun eased colour (dwfc.5.12) | dawn and dusk | clear |
| Sun lens flare (67jg) | midday | clear (fk50.101) |
| Cloud UV scroll (dwfc.8.6) | day | cloudy, then clear |
| Fog cld2 (fk50.95) | day | overcast then clear |
| Weather table 2 (7m8.22) | day | one weather per run |
| mos1 (dwfc.5.7) at Yahse 260 | day | clouds or sunshine |
| Clock props (fk50.15.1) | Lower Jeuno lamp hours | any |
| Lamps (45l.1) | dusk and dawn | any |
| Distortion night lamps (fk50.31) | night | any |

Capture at 1 fps is enough for steps of an hour. The 06:00 swap needs one frame per 5 game seconds
(about 0.2 s real): use jabk with in-app screenshots.
Gathering sparkle (fk50.46.3) and Temenos marker colour (fk50.46) need packet injection: bundle ak76.

### Plan F: lock bundle sgqb (emitter-pose camera)

La Theine wata spray, Dangruf Wadi geyser (kind 0x2C) and the 0x2E fade need the emitter position parsed from
the DAT (pscc) and a pitchable reference camera (xjqd). Add `bd dep add kuluu-next-sgqb kuluu-next-dwfc.5.5 -t tracks`
and the same for dwfc.5.6. No clock gate exists at these poses (w15).

### Plan G: waits on rpig

Targets needed: Foe Requiem 368, Sleepga II 274, Breakga 365, Aera 832 (enemy-only, Geomancer),
Fira 828 (0x15 cas0), Blizzara 830, Thundara 836, normal melee hit (1uho), Slow, Silence, Paralyze, Bind
(distortion spell cases), monster family sampling (`!mobhere <mobId>`). Effect stop 0x2D appears in no spell,
ability or item effect file; it exists only in zone DATs: zone 115 (com1, com2), 192 (sekl), 223 to 225 (tobi,
tob1, tob2), 278 (cyl0, rng0, kir0), 293 (3th0 to 3th2), 299 (dis0, tub0, tub1, uzu3 to uzu5). The starter
is untraced, so that gap stays "trigger unidentified". The 0x22 haze class: Reactor Cool 613, Triumphant Roar
655, Orcish Counterstance 696 are self-target and need no rpig; Aquaveil is the baseline control (w34).

### Plan H: scheduler timing (xi-trial, h81)

Swing at00 (1.633 s), Cure gauge (closes near 75 percent), FFXI_FPS_LIMIT=24 with FFXI_FRAMELOG=1 on the
reference arm. Needs no lock and no target beyond one dummy swing. The 120 FPS arm is a proposed exclusion.

## Gap sections

Each section: Route, Expected, Restore, Gate.

### La Theine spray sway
Route: plan F. Pose at the wta2 ledge in zone 102 and wat7. Expected: both clients draw the spray with matched sway
period. Gate: lock bundle sgqb; no time or weather gate. Capture: 1.5 fps with phase-sample.

### Distance fade 0x2E flag
Route: plan C zones 283 and 291, walk-away line; plan F camera. Expected: the emitter vanishes at the far
distance in both clients when the flag is set; fades between near and far when clear. Restore: none.

### Negative-life generators
Route: `!pos 500 -2 618 106` (dis1). Expected: the generator ends on its first update in both clients, no
residue. Gate: none, daytime.

### Kinds 0x23 0x2C 0x5A 0x5C
Route: Yughott mist `!pos 435 -38 -24 142`; Cure on self for 0x5C (damv, curv, misv); `!cs 32004 1`
Throne Room; `!cs 10001` Heavens Tower; items with 0x23 (Konron Hassen 4183). 0x5A lives in files 5036 and 5069
to 5071; 0x23 in file 5024. Dangruf geyser (zone 191) goes to sgqb. Expected: same wave or glow shape
and period in both clients.

### Eased keyframe tracks
Route: plan A Protect and Shell on self. Expected: the same eased fade in and out; measure with jabk.

### Position-track spawn offset
Route: plan A Bar-thunder 64 and Preludes; East Ronfaure `!pos 381 -38 45 101` (4bl1, 3os1). Earlier
substitute sakn gyj2 differed (fish missing in Kuluu). Expected: spawn offset matches by eye.

### Batched 0x56 cloud
Route: Qufim `!pos -116 -2 428 126` (hub3, hub4); Yahse 260 `!pos -449 -2 363 260` (mos1) with clouds or
sunshine from plan E. Expected: clouds drift in both clients at the sec3 0x2C factor.

### 0x3D random block delay
Route: plan B Marine Bliss 5882 and Shisai Kaboku 5881. Expected: the first effect starts after the opening
delay. Blocked on a Kuluu frame-stamped capture (qjb7) and a packet-arrival anchor.

### Negative stage delay
Route: plan C negative-stage zones. Trigger untraced; walk each zone and log scheduler starts.

### Motion loop count
Route: plan B Instant Warp scroll 4181 (held-scroll for 12 s; no loop visible in w1). Needs ROM9/1 turn-in-place
or loop-byte trigger; try a second item or ability with the same motion file before closing.

### Parent-death child burst
Route: plan G Foe Requiem (ROM/12/43.DAT g003, children g006, g005). Waits on rpig.

### UV scroll multi-element
Route: plan A Blink 53 and Stoneskin 54. Stage order matched in w10; direction and rate need jabk.

### 0x1A colour spread
Route: plan A Cura 93, Esuna 95, Cura II 474, Cura III 475; plan B Spriggan Spark 6190, Komanezumi 6268,
Flarelet 6457, abilities 332, 333, 335, 337. The avatar arrival burst is already needs-fix (dwfc.4.14, ptu4.29).
Sleepga II, Breakga and Aera wait on rpig.

### Normal melee spark
Route: plan G. Needs a mob; one hit1 g010 sample. Waits on rpig and 1uho.

### Effect stop 0x2D
Route: plan G zone list. Trigger untraced.

### Spawn spread 0x06
Route: plan A Enblizzard (done, stage order). Foe Requiem base 0.5 waits on rpig.

### 0x15/0x16/0x23 proxy
Route: plan A Curaga 7 (0x16), plan B items with 0x23. Fira cas0 (0x15) needs a mob (enemy-only Geomancer
spell): rpig. The 0x15 caster cannot move while casting; use a moving target for 0x16 and 0x23.

### Gathering sparkle
Route: plan E ak76. Replay efon, efof, pop0 and dead; walk 30 yalms away; wait one game hour.

### Sun eased colour, Sun lens flare, Cloud UV scroll
Route: plan E. Capture at 1 fps across dawn and dusk (sun2, ROM4/0/14.DAT).

### Screen distortion
Route: plan A and B self cases (Aquaveil, Reactor Cool 613, Triumphant Roar 655, Orcish Counterstance 696);
night bonfire in West Ronfaure and night lamps under plan E. Slow, Silence, Paralyze, Bind wait on rpig.

### Scheduler timing
Route: plan H.

### Ships and lifts
Route: plan D. Expected: rider stays grounded on the deck during passage.

### Rivers, lava and falls; river far-tile fade
Route: plan D.

### Monster families
Route: plan G `!mobhere <mobId>` for one sampled family per run. Waits on rpig for facing.

### Clock NPCs, sky hours, lamps, 06:00 swap, moon tint, fog, weather table 2
Route: plan E. Restore weather and time at the end of each run.

### LOD switch distance, Indoor bit
Route: plan D and plan C respectively.

### Temenos marker colour
Route: plan E ak76; packet injection of the model id (2423 amber).

### Skirt selector table 2
Route: plan B with a race and sex that accepts the dress model.

## Restore

Return `!pos`, job, level, spells, items and added experience to the pre-run values from the lease fixture
record. Return weather and server time on the lock server.

## Corrections and staging recipes (survey-f8a8-w34)

Plans A and B are now executable recipes in `docs/trial-staging-recipes-20261202-w34.json`. Each recipe lists the
lease pair, the GM command list, the expected effect, the dump tables and the restore. Corrections to this file:

- Plan A needs four job passes. Curaga 7, Cura 93, Esuna 95 and Sneak 137 are WHM only. Bar-thunder 64, Enblizzard 101,
  Blaze Spikes 249 and Ice Spikes 250 are RDM only. Preludes 401 and 402 are BRD (31, 71). Wild Carrot 578, Reactor Cool 613,
  Triumphant Roar 655 and Orcish Counterstance 696 are BLU and need the Blue Magic set menu.
- Warp 261 and Regen 108 and Refresh 109 are dropped (no gap). Cura II 474 and Cura III 475 share Cura's animation 298 and file.
- Spell animation is not the spell id for 93 (298), 95 (300), 137 (499), 401 (400), 402 (401), 578 (640), 613 (742),
  655 (789), 696 (851). The effect file is 0xAF0 + animation.
- Position tracks (dwfc.5.13) are reachable: Bar-thunder, Blaze Spikes, Preludes, Wild Carrot (h80 said none).
- Wing Gorget 13144 has no item_usable row and plays no effect. Konron Hassen 4183 and Goshikitenge 5725 carry stage 0x15
  and position tracks, not kind or stage 0x23. Stage 0x23 in plan B is Instant Warp 4181 only. These 0x15 items are
  self-use, so the 0x15 proxy does not wait on rpig except for Fira and Aera.
- Distortion generators are in Aquaveil, Sneak, Preludes, Orcish Counterstance, Marine Bliss and Mikage. Reactor Cool 613
  and Triumphant Roar 655 carry the 0x22 stage, not a distortion generator.
- File 3310 (level-up) is a file id, not an item id. Item 3310 is Barrier Module II. Use `!changejob NIN 98` then `!givexp`.
- Decennial Dress 10252 race mask is 0xD4: Hume F, Elvaan F, Tarutaru F, Mithra. Use Mithra pair 44/45 (or 48/49, 50/51).
- Chars 44 and 45 have a full inventory (30 rows, cap 30). The recipe frees slots 18 to 29 by SQL first.
- Instant Warp glyph items 4187 to 4190 share file 4992, so they are not a second motion-loop sample.
