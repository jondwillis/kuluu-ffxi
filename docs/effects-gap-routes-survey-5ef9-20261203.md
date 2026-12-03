# Effects-particle gap routes (survey-5ef9-w3, 2026-12-03)

This is static research only. No client was launched.
It makes three effects-particle census gaps in `docs/feature-census-gaps.json` trialable.
Each section gives the trigger chain, the trial route, and the expected reference result.

## Identity

| Item | Value |
| --- | --- |
| Host | MacBookPro.lan |
| Game | `build/game-installs/30261102_0` |
| Reference pin | `reference/xi-on-anything` 4cb22de (generated C and `generated/FFXiMain.unpacked.dll`, read as evidence only) |
| LSB route source | `vendor/server` 73e0151926 (sparse checkout; read with `git show HEAD:`) |
| Kuluu source | `main` at b259730e (read only; no client change) |
| Scratch tools | `artifacts/survey-5ef9/w3/` (git-ignored): `datlib.py`, `gendump.py`, `rnd.py` and `rnd.json`, `killscan.py` and `killscan.txt`, `posfx.py` and `posfx.json` |

DAT conventions used below:

- Chunk header: name (4 bytes), then u32. Kind = `& 0x7f`. Size = `((v >> 7) & 0x7ffff) * 16`.
- Generator (kind 5): section offsets at body+0x70..0x80, minus 0x10. Period - 1 at body+0x66. Flags at body+0x68.
- Sec2 op 0x01: link id at payload+8, base position at +16, kind at +29, life s16 at +30, life rand at +32.
- Scheduler (kind 7) stages: delay s16 at +4, duration at +6, id at +8. One unit is 1/60 s.
- A stage's delay gates the stages after it (`ffxi-dat/src/scheduler.rs` line 1273).

## Gap A: position-track spawn offset

Scenario: "Position-track effects with a nonzero base or spread offset the spawn position (ROM9/0/9.DAT 4bl1, 3os1)". Owner kuluu-next-dwfc.5.13.

Verdict: route found. A player-usable item is the primary route. The Hennetiel routines also have a route, but Kuluu cannot receive their trigger.

### Contract under test

- Reference (FM-C3, `docs/reference-citation-formats-particle-gen2-contracts.json`):
  - Sec2 0x21/0x22/0x23 handlers 0x100504C1, 0x10050707 and 0x10050740 store the spawn position in slot+8.
  - Sec3 updaters 0x0F/0x10/0x11 (0x1004B975, 0x1004B9E8, 0x1004BA40) push 0 as the key-0 override, sample the track and add slot+8.
  - Result: position = spawn + track(progress).
- Kuluu: `kuluu-render/src/particle_sim.rs` `track_position` (line 4747): `local[axis] = basis * t.sample_from(progress, Some(p.spawn_pos[axis] * basis))`.
  - Key 0 becomes the spawn value. Later keys are absolute.
- Visible difference after the first key: the element is offset by minus the spawn value on that axis.

### Primary route: Falling Star (item 5883)

Trigger chain:

1. LSB `sql/item_usable.sql`: item 5883 `falling_star`, validTargets 1 (self), animation 109.
2. Kuluu `kuluu-render/src/scheduler_runtime.rs` `item_file_id` (line 3538): animation 109 is 100 or more, so file = 0xDCA5 + 109 = 56590.
   Our scratch resolver maps it to `ROM/263/44.DAT`. It is the file after Marine Bliss (`ROM/263/43.DAT`, animation 108).
3. Routine `shoo main` (chunk 0x2180): `01`; `3c shit` d2; `03 cst0` d28; `03 tgt0`.
   `tgt0` (0x2220): `0b 2045` d2; `02 kir2` d31; `03 tgt1` d5.
   `tgt1` (0x1EC0): `02 pou2` d0; `02 iwa0` d20 du20.
4. Generator `shoo/iwa0` (chunk 0x130), flags 0, period 60:
   - Sec2 0x01: link mesh `hiwa`, base (-1.700, -2.700, 0.000), kind 0x0B, life 48 + rand(0).
   - Sec2 0x21: x track `i0px`, flags 0 (linear). Keys (t, v): (0, 0), (0.388, 1.43), (0.47, 1.43), (0.644, 1.446), (1.0, 1.624).
   - Sec2 0x22: y track `i0py`, flags 0. Keys: (0, 0), (0.38, 1.63), (0.471, 1.61), (1.0, 1.6).
   - Sec3 has updaters 0x0F and 0x10, so both tracks apply.

Expected positions of the `hiwa` rock in effect space (DAT y is negative up):

| Progress | Reference x | Reference y | Kuluu x | Kuluu y |
| --- | --- | --- | --- | --- |
| 0 | -1.70 | -2.70 (2.7 up) | -1.70 | -2.70 (2.7 up) |
| 0.38 (18 ticks, 0.30 s) | -0.29 | -1.07 (1.07 up) | 1.40 | +1.63 (1.63 down) |
| 1.0 (48 ticks, 0.80 s) | -0.08 | -1.10 (1.10 up) | 1.62 | +1.60 (1.60 down) |

Expected reference result: the rock drops from 2.7 to about 1.1 yalms above the effect origin and slides 1.4 yalms on local x. It stays visible until it expires at 0.8 s.
Expected Kuluu result (static): the rock moves 3.1 yalms on local x and goes about 1.6 yalms below the origin. It is mostly hidden by the floor after 0.3 s.

Trial route:

- Fixture: the w102 Marine Bliss fixture (`docs/particle-scheduler-paired-w102-20261203.json`). Use RDM 99 characters and `!additem 5883 3` for each character.
- Place: `!pos 147 -49.7 116 100`. Keep the two characters at least 30 yalms apart. Each client must see only its own rock.
- Camera: side view. Run `scripts/camera_view.py` with pitch about -0.1, so that the floor line and 3 yalms above the avatar are in frame.
- Action: `/item "Falling Star" <me>`.
- Capture: `scripts/capture_windows.py --fps 60` by pid for 6 s from the send, for each client. Kuluu uses `--graphics-profile saved` at 60 FPS with matched settings.
- Repeat 3 times. Score the rock height above the floor at its last visible frame.

Other player routes with the same contract (same scan, tracked-axis base 0.3 yalms or more, sec3 updater present):

| Route | File | Generator | Tracked-axis base |
| --- | --- | --- | --- |
| Corsair's Roll (COR 5, ability 114) and every other Phantom Roll | ROM/164/59.DAT `cor_` | `pjbu` 0x1670 | y -2.0 |
| Crackler (item 4250) | ROM/136/79.DAT `hana` | `tex5` 0x20 | y -2.0 |
| Popper (item 5769) | ROM/226/39.DAT `hana` | `oya1` 0x240 | y -2.0 |
| Holy II (spell 22) | ROM/10/30.DAT `holl` | `nr01` 0x1DF0 | x 2.5 |
| Quake (spell 210) | ROM/11/83.DAT `pkue` | `g004` 0x470 | y 1.5 |
| Head Butt (BLU spell 623) | ROM/161/78.DAT `kam_` | `op00` 0x1110 | x -2.6 |
| Meteor (spell 218) | ROM/266/65.DAT `come` | `iwa1` 0x21A0 | y -5.0 |

The scan found 17 spells, 46 abilities and 8 item animations with this contract (`artifacts/survey-5ef9/w3/posfx.py`).
This corrects h80 (`docs/effects-cutscene-trigger-map-static-research-20261202.md`): "No reachable spell carries a position track" is false.

### Secondary route: Hennetiel nam3/nam4 (the census examples)

Trigger chain (static, recomp pin 4cb22de):

1. s2c 0x039 MAPSCHEDULOR. `f_10094190` registers handler 0x1009DD20 for 0x39 (at 0x100944F6).
2. `f_1009DD20`: when word +0x10, word +0x12, dword +4 and dword +8 are all 0, it calls `[0x1065CB04]->vtbl[+0x18](fourcc at +0xC, 0, 0)` (0x1009DD48..0x1009DD58).
   Otherwise it validates both actors, like 0x038.
3. The 0x1065CB04 object has vtable 0x10336838 (built in `f_1018B130`/`f_1018B170`). Slot +0x18 is `f_1018B770`.
4. `f_1018B770` reads the root at this+0x1AC. It calls 0x10072290(&out, 7, fourcc), a kind-7 search. If found, it starts the routine through 0x10072FB0 and 0x10056C70.
5. this+0x1AC is set by `f_1018B6A0`, called at 0x1018B58E from `f_1018B500(map number)`. That root is the current map's resource root.
6. Zone 262 Foret de Hennetiel, zone model file 83897 = `ROM9/0/9.DAT`, group `f_en/effe/sea0`:
   - `nam3` (0xAEE340) starts `3os1` at tick 0. `nam4` (0xAEE410) starts `4os1` at tick 0 and `4bl1` at tick 30.
   - `kil3` (0xAEE4E0) and `kil4` (0xAEE5E0) each hold one stage 0x5F that stops `nam3` or `nam4`.
7. `4bl1` (0xAE7A30): period 650, link mesh `namw`, base (-480.000, -0.100, -380.000), life 1000. Sec2 0x21 x track `b4px` flags 0x1 (eased). Sec3 0x0F.
   `3os1` (0xAE82E0): period 301, link `nama`, base (60.000, -0.100, -470.114), life 900, spread op 0x02. Sec2 0x23 z track `b4px`. Sec3 0x11.
   Track `b4px` keys: (0, 0), (0.428, 30.88), (1.0, 28.0).

No retail trigger source for `nam*` is known. Zone 262 event DAT `ROM9/5/59.DAT` has no `nam` or `kil` tag. LSB Foret de Hennetiel scripts send nothing.
The route below uses an LSB GM command. LSB is a route, not an authority.

Pattern check: LSB's own zone scripts send nil-actor 0x039 for routines that live in the zone model file.
Full Moon Fountain `kilk`/`izum` are in `ROM2/0/12.DAT` `d_wi/effe/kriz`. Whitegate `1pb1` is in `ROM4/0/3.DAT` `t_gu/effe/1pba`.

Trial route:

- LSB `scripts/commands/entityvisual.lua` (permission 1, the same as `!pos`) calls `player:entityVisualPacket(str)`. It sends 0x039 with a nil actor to the issuing player only.
- 4bl1: `!pos -487.0 2.04 -367.88 262`, look rotation 43 (w102 pose). Send `!entityvisual nam4`. Capture 30 fps for 20 s. Stop with `!entityvisual kil4`.
- 3os1: `!pos 73.52 2.07 -466.49 262`, look rotation 117. Send `!entityvisual nam3`. Stop with `!entityvisual kil3`.
- Each character sends its own command.

Expected reference: the 4bl1 wave mesh moves from x -480 to about -449.1 by 42.8 % of life (428 ticks, 7.1 s), then settles at -452. 3os1 moves on z from -470.1 to about -439.2.
Expected Kuluu: nothing. Kuluu does not decode s2c 0x039 (kuluu-next-fk50.103 covers only 0x038). With a decoder, the static prediction is x toward absolute +30.88, about 510 yalms away.
The missing 0x039 decoder is a separate missing feature. See proposed Bead P1.

## Gap B: distance fade kill flag re-entry

Scenario: "Particle distance fade (op 0x2E) kill flag re-entry: a finite-life flag-set emitter, back inside far within about 2 s of leaving it, shows the old elements or none". Owner kuluu-next-dwfc.5.5.

Verdict: route found. Zone 283 is usable by teleport. It does not need a walk.

### Why the earlier routes fail

Scan of all 103 flag-set 0x2E records (`killscan.txt`; near, far and the kill flag at payload+8 bit 0):

- Finite life exists only in map 593, zone 283, zone 173 (Korroloka) and zone 181. Zones 291, 250, 202 and 77 have life 0, so the kill is a no-op there.
- Korroloka `d_co/effe/smks` sk01..sk39 and yug1..yug3 link mesh `hi10` or `hit8`. Neither id is in `ROM2/0/13.DAT`.
  This explains why sk06 drew nothing in either client (w93). sk11, the only record with particle count 1, also links `hi10`. All Korroloka smoke is out.
- The gap rejected zone 283 because a walk cannot reach 40 yalms from the lamps. w48 (`docs/world-render-planCD-paired-observations-w48-20261202.json`) shows that `!pos` can stand in void outside that room (z 50 and z 56). Both clients render from there.

### Emitter

Zone 283 The Silver Knife, zone model file 83918 = `ROM/374/94.DAT`, group `t_ad/effe/sd03`:

- 18 generators: sb01, sb02 and sg01..sg18. Flags 0x1000 (auto-run), period 120 ticks (2 s), emission variance 0.
- Link billboard `lgw0`. Life 300 + rand(100) ticks (5.0 to 6.7 s). Sec3 0x2E: near 10, far 40, flag bit 0 set.
- Positions: sg11..sg18 and sb02 around (-40, -4.36, 31.9). sb01 and sg01..sg08 around (-40, -5.6, 42.1).
- Reference rule (static research `docs/distance-fade-kill-flag-static-research-20261203.md`): beyond far, the kill sets remaining life to 1.0 (0x1004B15E), so the element expires on the next frame. Sec1 0x0A stops emission beyond far. The fade uses camera distance plus resource radius.
- Kuluu drops the kill bit (FM-C2). Old elements live out their 5.0 to 6.7 s.

### Trial route

- Zone: `!pos -40 -4.4 38 283` (w48 pose, 6 yalms from the near lamps). Confirm the floor with a bare `!pos`.
- Camera: `scripts/camera_view.py` toward the chandelier (bearing to -z), pitch at the upper clamp as in w48. Record the camera eye.
- Wait 15 s, so that each generator has about three live elements.
- Leave: `!pos -40 -4.4 100`. Use no zone argument: same-zone `setPos` (`scripts/commands/pos.lua`). The camera is then 57 to 69 yalms from every lamp, which is beyond far plus any small radius.
- Hold 1.0 s. That is at least two reference frames beyond far.
- Return: `!pos -40 -4.4 38`, then run `camera_view.py` again. Same-zone `!pos` sets rotation 0, so the view must be restored.
- Drive both lines from a script: reference control-port chat, and Kuluu key-drive `{"text":"..."}` then `{"key":"Enter"}`.
  Key-drive types one character per frame, so one `!pos` line takes about 0.3 s at 60 FPS. Keep return within 3 s of leaving.
- Capture 30 fps by pid from 2 s before leaving to 6 s after return. Measure mean luminance in the chandelier region against the pre-leave level.
- Repeat 3 times per client. Run each client alone in the zone or 60 yalms apart.

Expected reference: on return the `lgw0` glow is absent. Because emission variance is 0 and the lamps share one period, all 18 lamps should come back together at the next emission, within 2 s. Each new element then follows its own alpha track.
Expected Kuluu (static, needs-fix on dwfc.5.5): the old elements are still alive, so the glow shows at once at the pre-leave level, with no dip.

Risk to check first: if Kuluu culls zone generators by distance, its glow could also drop. Then both clients show a dip, and the row is decided by the dip length.

## Gap C: 0x3D opener delay timing

Scenario: "Scheduler timing after a 0x3D random block whose opening delay is nonzero". Owner kuluu-next-dwfc.5.9.

Verdict: measurement recipe written. No missing input. The predicted difference is 1 tick (16.7 ms). That is shorter than one 30 Hz reference frame.

### Rule

- Reference handler 0x1005D7D9 (`docs/reference-citation-formats-scheduler-contracts.json` `native_contracts.random_block`): it removes the opener delay, moves the cursor to the closer, adds the closer delay, and dispatches one member.
  So the member fires at the opener's own time, and the next stage after 0x3E fires a closer delay later.
- Kuluu `ffxi-dat/src/scheduler.rs` lines 1279..1320: the opener delay advances `running_frame` before the members. Members carry `random_group` and do not advance the clock. The closer delay is then added.
  So the member and every later stage fire one opener delay later than in the reference.

### Data bound (`artifacts/survey-5ef9/w3/rnd.py`, all DATs in the game install)

- 8017 0x3D blocks. Opener delay 1 in 7796 blocks and 0 in 221. No block has an opener delay above 1.
- No direct member opens another block (0 cases). 7939 routines hold one block. The 38 routines with 2 or 3 blocks are `@scd` routines with opener delay 0.
- So the Kuluu shift is at most 1 tick per routine in shipped data.

### Effect: Marine Bliss (item 5882, `ROM/263/43.DAT`)

Routine `wate main` (chunk 0x1F70): `01` d0; `03 cst0` d59; `3d` d1; members `03 tgt1` d0, `03 tgt0` d0, `03 tgt0` d2; `3e` d18; `02 2067` d0; `02 2066` d574; `1e 2067`; `1e 2066`.
`main` has no 0x3C, so the dwfc.5.14 blocking difference does not enter this chain. (`cst0` starts with `3c shit`, but `cst0` does not gate `main`.)
`tgt0` (0x2070) and `tgt1` (0x21E0) both fire `02 oct0` at their tick 0 (du490), then `nam0` at tick 10.

| Event (ticks after `main` starts) | Reference | Kuluu |
| --- | --- | --- |
| `cst0` called | 0 | 0 |
| 0x3D opener | 59 | 59 |
| Chosen `tgt*` member, first element `oct0` | 59 (0.983 s) | 60 (1.000 s) |
| `nam0` | 69 | 70 |
| `2067` generator after the closer | 77 (1.283 s) | 78 (1.300 s) |

Frame view: fx5 records 30 Hz game frames in the reference. If its scheduler advances 2 ticks per frame, tick 59 is first seen on the frame at tick 60, the same frame as Kuluu's tick 60.
Check this assumption with the tap's frame counter against its clock.

### Recipe

1. Fixture: w102 (RDM 99, `!additem 5882 10`). Put the characters in different zones, or 60 yalms or more apart. Each client must then receive only its own 0x028.
2. Reference anchor: `python3 scripts/reference_packet_tap.py --port <ref-port> install --ids 0x028`.
   After each use, run `read --clear --out tapN.json`. The second 0x028 after the send is the item finish (category 5); the first is the start.
   The tap stamps `t` in the `time.monotonic()` clock that `capture_windows.py` writes as `t_mono`, with a measured error bound.
3. Kuluu anchor: launch with `KULUU_COMBAT_LOG=1 RUST_LOG=info,combat=debug`.
   `kuluu-session/src/session/mod.rs` `battle2_debug_dump` (line 7701) logs `COMBAT_B2 ... kind=Some(5) actid=Some(5882)` when the finish arrives. The default `tracing_subscriber::fmt` stamp is UTC wall time (`kuluu/src/main.rs` line 186).
   Convert the stamp to `t_mono` with `time.time() - time.monotonic()`, sampled by the driver before and after each use.
4. Capture: `scripts/capture_windows.py --fps 60` by pid, from the send to 4 s after it. Kuluu uses `--graphics-profile saved` at 60 FPS with matched settings.
5. Onset: the first frame where the `tgt` effect (the blue `oct0`/`nam0` body around the avatar) shows. Record onset minus the client's own finish anchor.
6. Repeat 10 uses per client. Compare medians.

Expected reference onset: about 1.8 s after its finish packet (fx5). That is `main` start plus 0.983 s, so `main` starts about 0.8 s after the finish in the reference.
The `main` start offset is not in the DAT bytes; it comes from the item-use path. Measure it, do not assume it.
Expected Kuluu minus reference, from the 0x3D rule alone: +16.7 ms, 0 or 1 frame at 30 Hz.
A residual over 33 ms after anchoring has a different cause. It is not this gap. The w102 lead of 0.1 to 0.25 s from the send was such a cause.

Scoring note: 16.7 ms on a 1.8 s onset is about 1 %. A difference inside the 0.9 tolerance is matched, not intentional. The dwfc.5.9 code fix remains a separate implementation decision.

## Proposed Beads

### P1: decode s2c 0x039 and start nil-actor zone routines

- Title: "Session: decode s2c 0x039 MAPSCHEDULOR and start the named kind-7 routine from the current map root when both actors are 0".
- Design:
  - Current owner: none. Kuluu ignores s2c 0x039. kuluu-next-fk50.103 covers 0x038 only.
  - Reference: `f_1009DD20` takes the nil-actor branch to `f_1018B770`, which looks up the fourcc in the current map root. With actors set, it validates both actors as 0x038 does.
  - Wire: LSB `src/map/packets/s2c/0x039_mapschedulor.h`: UniqueNoCas +4, UniqueNoTar +8, fourcc +0xC, ActIndexCast +0x10, ActIndexTar +0x12.
  - Target boundary: the session decodes the packet into a semantic event. The zone-scheduler runtime starts the routine through the existing `CutsceneCue::ZoneScheduler` path (`kuluu-render/src/scheduler_runtime.rs`, about line 4077). Keep it in the baseline profile.
  - Ordering: start the routine in the same system set as event-VM zone cues. Clean up on zone change.
- Acceptance:
  - A unit test decodes a nil-actor packet with fourcc `nam4` into one start event.
  - On xi-trial, `!entityvisual nam4` in zone 262 starts `4os1` and `4bl1` in Kuluu, and `!entityvisual kil4` stops them.
  - A paired check with the reference on the w102 4bl1 pose.
  - Plugin composition check: omitting the plugin leaves 0x038 behavior unchanged.

Gaps B and C need no new Bead. Their routes use existing tools.

## Open questions

- Whether `hi10`/`hit8` resolve from a global resource in retail. The reference drew nothing at sk06, so the trial result already answers it for the baseline profile.
- Whether the reference scheduler advances 2 ticks per 30 Hz frame. The Gap C recipe records it.
- The retail trigger for Hennetiel `nam1`..`nam4`. The census example stays unexplained in retail terms, but the Falling Star route covers its contract.
