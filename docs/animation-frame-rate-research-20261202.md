# Animation Frame Rate: static research (census gap 211)

Worker survey-e1c4-ze, 2026-12-02. Owner Bead `kuluu-next-vxne.6.3`.
Static research only. No client was launched; the host was overloaded.
Guest addresses below are findings. They are not paired evidence.

## Sources

- Reference pin `reference/xi-on-anything` at
  `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`
  (FFXiMain SHA-256 `d809ebe3...7d48fb`), build key `2026-11-02` in
  `meta/builds.json:1577`.
- Generated recomp disassembly comments in `generated/all/funcs_*.c`, and
  tables read from `generated/FFXiMain.unpacked.dll`. Read as evidence only.
- Host layer: `host/frame.c`, `host/modern.c`, `scripts/run-reference.py`.
- Prior work: `kuluu-next-vxne.6.3` notes (survey-503c-w4b, 2026-11-29) and
  comment (survey-485f-w27, 2026-12-01);
  `docs/config-macro-anim-paired-observations-20261201.json` case A;
  `docs/config-page-observations.md:193` (help entry 209).
- Kuluu source at `5ebd379d`.
- No web or community source was needed. None is used as authority.

## Findings

### 1. Config slot, choices, default, page write

- The field is FsConfig option 64 (`0x40`). The option table entry is
  registered at `0x101958af`..`0x101958bb` (`funcs_028.c:17391`) through
  `0x10196a30`. The entry stores range 0..3 and initial value 3.
- There are four positions: 0 = Min, 1, 2, 3 = Max. The page opens on Max.
  The w27 reference trial confirmed four Left/Right steps.
- Page handler `0x1019c7d0` (`funcs_028.c:67703`) owns the Misc. 2 slider.
  While the slider is grabbed, Left decrements the value with a floor of 0
  (`0x1019ca3d`..`0x1019ca4b`, `funcs_028.c:69002`). Right increments it with
  a cap of 3 (`0x1019ca5e`..`0x1019ca6d`, `funcs_028.c:69083`).
  Each step calls config_set `0x10194e00` at once, so each step applies live.
  Confirm calls config_set again and releases the grab
  (`0x1019ca15`..`0x1019ca20`, `funcs_028.c:68897`).
- The config observer `0x101abc20` (`funcs_029.c:85827`) dispatches option
  `0x40` through its jump table to `0x101abe04` (`funcs_029.c:86779`).
  That case stores throttle `t = 3 - value` through setter `0x10002e40` into
  global `0x10457db0` (`funcs_000.c:15061`).
- Startup init `0x100178b0` sets `0x10457db0 = 1` (`0x10017963`,
  `funcs_001.c:19194`). The applier replaces it when the saved option loads.
- The w27 trial restored `USER/9` to reset the value. The option is
  therefore saved in the character's USER folder.

### 2. Reader and effect

- The only reader of `0x10457db0` is the actor update `0x100cbde0`
  (`funcs_013.c:93716`), at site `0x100cc9b4` (`funcs_013.c:98573`).
- The frame counter is game-object field `+0x34` (game object at
  `[0x10457aac]`), read by `0x10014d50` (`funcs_001.c:1120`). The frame
  pacer adds 1 once per rendered frame and wraps to 1
  (`0x10012cac`..`0x10012cb5`, `funcs_000.c:130666`). The count is per
  frame, not per sixtieth of a second.
- Each actor has an update phase 0..3 at `+0x9fc`. Actor init
  `0x100c6300` gives each new actor the least-used phase of four buckets
  (counts at `0x1048b518`; `0x100c63a9`, `funcs_013.c:57716`). Actors are
  spread evenly over the four phases.
- Rules per throttle value, with `m` = frame counter mod 4:
  - `t = 0` (Max): full update every frame.
  - `t = 1` (position 2): skip candidate when `m` equals the phase
    (`0x100cca86`, `funcs_013.c:98933`). Nominal 3 of 4 frames.
  - `t = 2` (position 1): skip candidate when the parity of `m` differs
    from the parity of the phase (`0x100cca63`, `funcs_013.c:98844`).
    Nominal 1 of 2 frames.
  - `t = 3` (Min): skip candidate when `m` differs from the phase
    (`0x100cc9ca`, `funcs_013.c:98617`). Nominal 1 of 4 frames.
- No two skips in a row. Field `+0xa00` is 1 after a full update and 0
  after a skip (`0x100cc9f7`, `0x100ccab8`). A skip candidate frame with
  `+0xa00 == 0` gets a full update (`0x100ccaa5`, `funcs_013.c:99008`).
  So Min gives one update every two frames, not one in four.
- This rule explains the w27 reference fractions (1.00, 0.74, 0.51, 0.49).
  The predicted values are 1.00, 0.75, 0.50 and 0.50. The earlier static note
  predicted 0.25 at Min; that note missed the no-consecutive-skip rule.
- What a skip does: the skip path clears global `0x10458610` and then runs
  the same per-actor calls as a full update (`0x100ccab1`, `0x100cca01`).
  Model code reads that flag at `0x10022535`, `0x1002b765`, `0x1002bb15`
  and `0x1002dcb2` (`funcs_002.c:34898`, `funcs_003.c:10299`, `11482`,
  `28178`). With the flag clear and a cached state (`+0xb8 == 1`), the model
  keeps its previous skeleton result. Visible effect: the pose holds for
  one frame. Whether motion time still advances on a skip is unresolved
  (see Open questions).
- Exempt actors get a full update every frame:
  - The local player. Vfunc `+0x304` is `0x100a4640` (`funcs_011.c:38649`).
    It compares the actor with the actor of entity reference `0x1047e7b0`.
    The w27 trial saw the local player at every frame at Min.
  - An actor whose class `+0xa4` is 1..4 (vfunc `+0x34c`, `0x100827a0`,
    `funcs_009.c:2491`) when its linked actor `+0x768` passes the
    local-player test (`0x100cc96d`, `funcs_013.c:98412`).
  - An actor of class `0x54` (vfunc `+0x358`, `0x100827f0`,
    `funcs_009.c:2651`).
  - An actor whose entity field `+0x170` is `0x55`
    (`0x10084390`, `0x10084370`, `0x100956a0`; `funcs_009.c:15774`,
    `funcs_010.c:94022`).
  - An actor with entity flag `+0x120` bit 7 or bit 8 set
    (`0x100cbe82`, `funcs_013.c:94062`).
  - An actor with `+0xa04` set. Actor init sets it, and method `0x100a4b40`
    sets it (`funcs_011.c:40260`). It forces one full update.
- The three actor vtables `0x1032e710`, `0x10331f40` and `0x103323e8` all
  use the same three vfuncs. The class meaning of `+0xa4` values is
  unresolved.
- Off-screen actors take another path. A visibility test (`0x1006c280`,
  result `+0x9f4`, `funcs_013.c:97193`) sends them to a cheap update. That
  path has its own phase `+0x9f0` and does not read the setting.
- Effects: `0x10457db0` has one reader, so particle and spell effects do
  not read the setting. Cutscene actors use the same actor update. No
  cutscene test was found at the throttle site.
- The skip schedule counts frames, so its real-time cadence scales with the
  game frame rate. At 30 FPS, Min gives 15 pose updates per second. At
  60 FPS it gives 30.

### Host frame-rate interaction (non-baseline)

- The host wraps `0x10014d50` (`meta/builds.json:1683`;
  `host/frame.c:236`). With the host Uncapped frame rate active, it returns
  `g_ticks`, the count of whole sixtieths (`host/frame.c:65`). Then the mod-4
  test follows wall-clock sixtieths, not frames.
- Host Frame Rate 120/144 and Uncapped are Config > Advanced options. They
  are not the retail baseline.
- The launcher baseline passes `--fps-divisor 2` (30 FPS) and sets
  `FFXI_FPS_LIMIT=0` (`scripts/run-reference.py:188`..`190`). Then the
  original counter is used.

## Kuluu today

- The field is `animation_frame_rate` in
  `kuluu-render/src/hud/config_page/pages/misc2.rs:21`..`25`. It uses the
  shared `slider(209, LEVELS)` helper, so it has 101 positions (0..100) and
  opens on 100 (`kuluu-render/src/hud/config_page/pages/mod.rs:10`,
  `:30`). The reference has four positions.
- No system reads the key. `ConfigFieldValues` readers in `kuluu/` and
  `kuluu-render/` do not include it. Compare the Clipping Plane consumer in
  `kuluu/src/view_native/config_pages/clipping_plane.rs`.
- `ActorMotionClockPlugin` (`kuluu-render/src/actor_motion.rs:98`) publishes
  one shared clock. `PreparedActorMotion::prepare` samples the pose every
  frame for every actor. There is no per-actor phase, skip or exemption.
- Result: every actor changes pose on every frame at all four reference
  levels. The local player and effects are not throttled, which agrees with
  the reference by default.

## Trial recipe

Fixture `config-client-local`, group F. Reuse the w27 staging.

1. Settings. Reference: launcher baseline from `scripts/run-reference.py`,
   1280x720, 30 FPS (`--fps-divisor 2`). Kuluu: `scripts/run-client.py
   --graphics-profile saved` at 30 FPS, baseline profile. Record hashes,
   commits and effective settings.
2. Fixture. West Ronfaure (`!pos -433 -46 349 100`). Idle NPC Aaveleon at
   about 7 yalms. Fixed camera. Add one walking mob or NPC in view, and
   one actor off-screen if possible.
3. Inputs. Open Config > Misc. 2. Grab Animation Frame Rate with Enter.
   Step to Max, position 2, position 1 and Min. Confirm each level.
4. Measure per level: 120 consecutive 30 Hz frames. Count frames where a
   crop of each actor changes (w27 `fd.py`/`frac.py`, Kuluu `kfd.py`).
   Measure the local player crop separately.
5. Reference direct probe (live, optional). Through client Lua memory
   reads, sample the game counter `[0x10457aac]+0x34`, the throttle
   `0x10457db0`, and actor fields `+0x9fc` and `+0xa00`. Find the actor
   through the entity table `0x10481ca0` and entity `+0xa0`. This gives the
   skip pattern and phase without pixel noise. Keep these addresses in the
   reference adapter. Check first that the probe does not change the
   baseline settings.
6. Motion time (live). At Max and Min, time one walk cycle of the walking
   actor, for example 4 s at 30 Hz. Equal periods mean motion time advances
   on skipped frames.
7. Frame rate (live). Repeat Min and Max at the game's 60 FPS
   (`--fps-divisor 1`). Expected pose updates: 60/s at Max and 30/s at Min.
8. Kuluu. Capture Min and Max with the same tool. Kuluu Max is already
   1.00 (w27). Kuluu Min is expected to be 1.00 until a consumer exists.
9. Cleanup. Restore the reference `USER/<id>` folder and Kuluu
   `ConfigStore` from copies taken before the trial. Verify with hashes.

Static only: items 1 to 4 for the reference are already done (w27). Items
5, 6, 7 and the Kuluu Min capture need a live trial.

## Proposed rows

These are proposals. The owner Bead decides. The two existing rows stay as
they are: Max is matched, and lower levels are different with `needs-fix`.

| Scenario (family `config`) | Expected status | Reason class |
| --- | --- | --- |
| Config > Misc. 2: Animation Frame Rate slider has four positions and opens on Max | different | needs-fix (Kuluu has 101 positions) |
| Config > Misc. 2: Animation Frame Rate Min keeps the local player at a pose change every frame | matched after a paired capture (Kuluu does not throttle any actor) | none |
| Config > Misc. 2: Animation Frame Rate Min never skips two frames in a row (other actors update on alternate frames) | different | needs-fix |
| Config > Misc. 2: Animation Frame Rate cadence counts frames: Min at 60 FPS gives 30 pose updates per second | different | needs-fix |
| Config > Misc. 2: Animation Frame Rate Min keeps an animation cycle period unchanged | undecided until the reference is timed | undecided |
| Config > Misc. 2: Animation Frame Rate does not throttle spell or particle effects | matched after a paired capture | none |

Implementation notes for the Bead design (not code):

- Keep cadence in `ActorMotionClockPlugin`. Give each actor a phase 0..3,
  assigned to the least-used bucket. Count rendered frames, not time.
- Skip only pose evaluation. Never skip two frames in a row. Exempt the
  local player and the other exempt classes once they are mapped.
- Reset phase and skip state on actor removal, zone change and config
  reload. Change the slider to four positions with initial 3.

## Open questions

- Does motion time advance on a skipped frame? The skip path still runs
  `0x100d5b10` and `0x100d6d30`. Their roles are not mapped.
- Which actor classes are `+0xa4` 1..4 and `0x54`? What does entity field `+0x170` value
  `0x55` mean? Which entity flags are `+0x120` bits 7 and 8? A live
  `game_entities` readback can map them.
- Is `0x1047e7b0` always the local player, or can it be another controlled
  actor? The w27 result agrees with the local player.
- Who calls `0x100a4b40` (forced full update)? Likely motion changes; not
  traced.
- Do event or cutscene actors set an exempt flag? No cutscene test was found
  at the throttle site. A cutscene capture at Min would settle this.
- Kuluu slider persistence: values saved under the 101-position range need
  a migration rule when the slider becomes four positions (Clipping Plane
  uses a clamp).
