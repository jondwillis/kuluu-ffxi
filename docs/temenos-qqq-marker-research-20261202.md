# Temenos ??? marker colour: static research (census gap 497)

Worker survey-e1c4-zz50, 2026-12-02. Owner Bead `kuluu-next-fk50.46`.
Static research only. No client was launched and no lease was taken.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de1a999`.
  `reference/baseline.json` game `30261102_0` (build 2026-11-02),
  install `build/game-installs/30261102_0`.
  - `FFXiMain.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
  - `FFXi.dll` sha256 `4174a494067c058d9190b73a0212deb934625838f625ac360b5784c43bd8ffd7`.
  - `generated/FFXiMain.retail.dll` has the same sha256, and
    `generated/build.json` names build 2026-11-02. The local generated C
    is therefore for the November baseline, not the Sep 3 build that the
    Bead text assumes.
- DAT files resolved through `ROMn/VTABLEn.DAT` and `ROMn/FTABLEn.DAT`
  (highest claiming ROM wins; `dir = w >> 7`, `file = w & 0x7F`).
  Method "DAT". Chunk headers parsed as name[4] plus kind/size word.

  | Role | File id | Path | Size | sha256 |
  |---|---|---|---|---|
  | Temenos NPC names (6720 + 37) | 6757 | `ROM3/3/19.DAT` | 17600 | `1029a60b53afb60d337110bc89c30709365b6f5cb1af66a48f576a8e2b1064c2` |
  | Temenos dialog (6420 + 37) | 6457 | `ROM3/2/47.DAT` | 828452 | `21dda16c50203694d1da94aab68c0db6e0bb02f3c93f76c3dfeb7121ff132bcc` |
  | Temenos zone model (37 + 100) | 137 | `ROM3/3/82.DAT` | 6646656 | `7b29bd7bfd29783c90d72296053804c2d2e0f5c6a4251cc690be5d5485c69065` |
  | NPC model 2423 (Logging Point sparkle) | 52718 | `ROM/317/118.DAT` | 25760 | `5901f8a7d076dfabc302163382f52c221de68cc85fee57f3e7f7201251965ee9` |
  | NPC model 2424 (Mining Point sparkle) | 52719 | `ROM/317/119.DAT` | 25760 | `14c3a3b31994365af22bdedcf35ae3291cce383fedd9374cacfcef95b1682cd6` |
  | NPC model 2422 (Harvesting Point sparkle) | 52717 | `ROM/317/117.DAT` | 25760 | `939ed616b408e87693e19f8a98819378b5d91d39ca39d2bac31054310ac5d094` |
  | NPC model 1336 (older sparkle) | 2636 | `ROM/158/9.DAT` | 17472 | `02ed38024c37efd7a87b4220d473425afee2843f37fd3d4287ba696e672e3937` |
  | NPC model 1382 (older sparkle) | 2682 | `ROM/222/24.DAT` | 17760 | `18c6b87ee54943fe7d3eef29eb485e5529175dfc38ddc9f5dbc90ca598892f8e` |
  | NPC model 52 (invisible "toum") | 1352 | `ROM/3/26.DAT` | 5264 | `07f3fcc0994a429409e9b8fce09e62be668281601815fa57213534677df8d1ee` |
  | NPC model 50 (invisible "toum") | 1350 | `ROM/3/24.DAT` | 5376 | `ac3225dc0b487aeada7bc3fe478eb74d2aa4806d79b12ace2bbbcdf890f9207e` |

  Model id to file id follows `npc_dat_id` in
  `kuluu-render/src/look_resolver.rs:67` (2423 + 50295 = 52718).
- Decoded textures: scratch PNGs on the survey host only, not in Git.
  Format `0xB1`: 64x64, 8-bit palette of 256 BGRA entries at offset
  `0x3D`, pixels after the palette, rows bottom-up, alpha doubled.
  Re-decode from the DAT files above to reproduce them.
- Server staging data (not a correctness authority):
  `vendor/server/data/zones/temenos/npcs.yaml` (last commit `2021d91d`,
  2026-10-27). Deployed lock-server image LSB `73e01519` per
  `docs/aman-trove-research-20261202.md`.
- Recomp generated C, `reference/xi-on-anything/generated/all/funcs_010.c`.
  Read as evidence. Only function addresses appear here.

## 1. Entity and model identity

- The Temenos name DAT (6757) has exactly one `???` record: entity
  `16929269` (`0x010251F5`, index 501). Its neighbours are Ultima's
  Zisurru (490-493), the Temenos Echoes and Mithra's Avatar (494-499),
  Achieve Master (503), Unity Master (505), Matter Diffusion Module
  (510), Temenos Operator (511) and Temenos Furnace (512).
- The client gets the look from 0x00E. No client DAT binds an entity to
  a model, so the model id is server data. The only local source is LSB:
  `npcs.yaml` gives 16929269 script `qm1`, display `???`, standard look
  model `2423`, `name_vis 112`, `name_prefix 2`, no position.
  `vendor/server/scripts/zones/Temenos/IDs.lua` has empty npc tables.
- Model 2423 is not a dedicated Temenos model. LSB uses it for 61
  "Logging Point" NPCs. Its textures are `act_loggpous`, `act_loggkr` and
  `act_loggpk`, so the model is authored as the logging-point sparkle.
- Most other `???` NPCs in LSB use model 52 (667 NPCs) or 50 (53). Those
  DATs hold only a skeleton, a black texture and an idle motion. They
  draw nothing.

## 2. Does the pinned data hold an "updated colour"?

### Model 2423 contents

Chunks in 52718: `kira` directory; schedulers `dead`, `init`, `pop0`,
`shwh`, `efon`, `efof`, `str0`, `kill`; `blac` texture; `toum` skeleton;
`hf_t` mesh; `idl0` motion; generators `kr00`, `pk00`, `glw0`; keyframes
`g0ca`, `krx0`, `pkx0`, `kra0`, `pka0`; D3m meshes `pous`, `kr`, `pk`;
textures `pous`, `kr`, `pk`.

- `glw0` draws mesh `pous` with keyframe `g0ca` (a soft glow).
- `kr00` draws mesh `kr` with `krx0`/`kra0` (the twinkle).
- `pk00` draws mesh `pk` with `pkx0`/`pka0` (the tinted spark).

### Sibling models

2422 and 2424 have the same chunk layout and size. They differ only in
generator colours, the `g0ca` key value, texture-name tokens (`harv`,
`mine`) and the `pk` texture pixels. Other byte differences in the
generators are authoring residue.

Generator initial colour (sec2 opcode `0x16`, stored bytes, read as RGBA
by `ffxi-dat/src/particle_gen.rs:2132`):

| Model | `kr00` | `pk00` | `glw0` | Reads as |
|---|---|---|---|---|
| 1336 / 1382 | `80 80 5d 26` | `80 80 80 26` | none | pale warm white |
| 2422 Harvesting | `6c 94 30 26` | `80 9e 58 26` | `18 24 10 00` | green |
| 2423 Logging / Temenos ??? | `80 76 3a 26` | `80 80 80 26` | `28 1e 0e 00` | amber |
| 2424 Mining | `3a 80 80 26` | `76 9e 9e 26` | `0e 18 32 00` | cyan-blue |

Decoded `pk` textures (alpha-weighted mean RGB from the BGRA palette):
52718 warm `(12,10,6)`, 52719 cool `(7,11,12)`, 52717 green `(11,15,9)`.
`kr` and `pous` are identical across the three (`pous` is white, mean
alpha 52.7). The texture tints agree with the RGBA reading. Scorecard
rows 821 and 1182 record the reference Mining Point as a small blue
sparkle, which also supports it.

### Scan for a Temenos-specific model

- A scan of NPC model ids 0-4600 found sparkle or `act_` content only in
  1336, 1382, 2422, 2423 and 2424. No other model is a recoloured
  `???` sparkle.
- The Temenos zone model DAT (137) has 414 generators. They are doors,
  teleports and `tens`/`tenj` effects. It has no `kira`, `act_` or
  sparkle content. No zone-placed `???` effect exists.
- The Temenos dialog DAT (6457) has no text about a marker colour.
  Entries 7240-7331 cover Temenos Units, Central Tower B1 opening, NM
  phases 1-3 and "unique data" that unlocks a Temenos Coffer. These are
  candidate conditions only.

### Conclusion

The pinned data holds no Temenos-only colour variant. The colours that
exist are amber (2423), blue (2424), green (2422) and pale (1336/1382).
An "updated colour" on this build can only be one of those models, or a
change in the server-sent model id.

## 3. What client state changes the colour

### Scheduler routines of model 2423

| Routine | Effect |
|---|---|
| `init` | calls `str0` |
| `efon` | calls `str0` after a short delay |
| `efof` | calls `kill` after a short delay |
| `dead` | calls `kill` |
| `pop0` | fades, calls `init` at frame `0x26`, then restores full colour |
| `str0` | stops then starts `glw0`, `pk00`, `kr00` |
| `kill` | stops `glw0`, `pk00`, `kr00` |

No routine has a condition opcode or a colour opcode. The routines only
switch the effect on, switch it off, or pop it in. The colour is fixed
per model file.

### Recomp evidence (behavior described in own words)

- `0x10098180` is a predicate on the entity model id (`entity+0xFC`).
  It is true for marker-class ranges 50-59, 814-817, 960-969,
  1847-1862, 2420-2429, 2490-2499.
- Its only caller is in the test that starts at `0x10098210`. That test
  reads the entity state at `entity+0xEE`. For state 2 or 7 and a
  marker-class model, the test returns false. The test looks like a
  visibility or targetability gate.
- The 0x00E model-update path (around `0x1009ca3c`-`0x1009caff`) stores
  the new model id at `entity+0xFC` and sets a flag bit in
  `entity+0x128` for the same ranges.
- Neither path has a zone 37 or model 2423 branch.
- Correction 2026-12-28 (`kuluu-next-rvly.47`, static): `entity+0xEE` is
  the look kind that the 0x00E handler (`0x1009b550`) writes, not the
  status. 2 is a standard look and 7 is look size 6. So the test rejects
  a standard-look marker-class model at any status. The Compass draw
  (`0x102219c0`) calls it, and the reference draws no dot for models 51,
  52 and 2421 in Port Bastok. The "status 2 or 7" claims in this file
  are wrong.
- Second reading 2026-12-28 (`kuluu-next-rvly.66`, static). The 0x00E status
  byte bits 1 and 2 become `entity+0x120` bits `0x4000` and `0x40000`. The
  per-actor update (`0x1008e4d0`) hides the actor on either bit, and the test
  `0x10098210` rejects it, whatever the model. So status 7 hides any model.
  The callers of `0x10098210` are the Compass draw (`0x102219c0`), the
  `/follow` command (`0x1007e190`) and two loops of the own-actor movement update
  (`0x100a6240`). It is no draw, name or targeting gate.
- Status 4 and 5 set only `0x40000` of the two. With an actor present,
  `0x1008e4d0` then does not call the actor's hide function (`0x10085a50`),
  as it does at status 7. It sets hide bit 23 of `entity+0x120` at its end,
  through the `0x44000` test. Live reading 2026-12-28 (injected 0x00E): no
  target at status 4, 5 or 7. Hide bit 23 frees the model of a body
  (`docs/charts/npc-event-opcodes-stepped-over.md`, "The server status of an actor").
- LSB sends an NPC to a client only at status Normal or Update
  (`CZoneEntities::SpawnNPCs`), so no NPC of that server changes.

### Observable specification (source-derived, unobserved)

1. The Temenos `???` (16929269) shows the sparkle of whatever model id
   0x00E sends. With model 2423 it is an amber sparkle with a soft glow.
2. A colour change needs a 0x00E with a new model id (for example 2424
   blue or 2422 green). The client then reloads the model and runs
   `init`.
3. The animation and status bytes do not change the colour. Status 3
   hides the entity. Status 2 or 7 fails the marker-class gate.
4. `efon`, `efof`, `pop0` and `dead` switch the sparkle on, off or pop
   it. What triggers them in the reference is not yet traced.

## 4. Kuluu state (read-only)

- `kuluu-render/src/look_resolver.rs:76` `resolve_npc_appearance` turns
  a standard look into an NPC subject with file id `npc_dat_id(model)`.
- `kuluu-render/src/ffxi_actor_render/npc.rs:3` `load_npc` loads the
  skeleton, meshes, textures and D3m effect meshes, parses generators
  and routines, and removes generator-owned meshes from static children.
- `ffxi-actor/src/actor_state.rs:37` `LOAD_ROUTINE` is `init`.
  `SPECIAL_ROUTINE_TABLE` (line 46) maps `animationsub` to
  `init`/`ini1`/`ini2`/`ini3`. `next_special_pose` (line 134) runs
  `init` when status leaves `INVISIBLE_STATUS` (3, line 98).
- `kuluu-render/src/ffxi_actor_render.rs:6715` `take_ready_routines` and
  `:6758` `tick_live_ffxi_actors` queue routines and run them through
  `ActiveScheduler::effects_only` (line 7038) once the model loads.
- `kuluu-render/src/scheduler_runtime.rs:774` `tick_active_schedulers`
  runs the routines. `ModelRoutineContext` (line 47) holds the mode
  fields.
- `kuluu-render/src/particle_sim.rs:4194` uses `init_color` RGB with
  variance, brightness and environment light.
- No Kuluu source names `efon`, `efof` or `pop0`. Nothing maps a state
  to those routines.
- No Kuluu source implements the marker-class model predicate. Status 2
  or 7 on a marker-class model is not handled as a special case.
- Known defect: Bead `kuluu-next-f6s0.29.1` (rows 555, 821, 1182). Kuluu
  draws a large pale dome or disc where the reference draws a small
  sparkle. The `glw0` generator on mesh `pous` is the likely cause.
  The same defect will hide the colour of the Temenos `???`.

## Staging recipe for a paired trial (not run)

Hold leases per the bead-cycle skill (lock server account, port, server
clock) before any fixture edit or launch.

1. Server: isolated lock server, LSB `73e01519`. Use a GM trial
   character in Temenos (zone 37). Place or move NPC 16929269 to a flat
   spot near the entrance, with model 2423 and status 0.
   Alternative: inject 0x00E for 16929269 through
   `scripts/synthetic-provider/synthetic_provider.py` in zone 37.
2. Settings: launcher baseline profile on the reference.
   `scripts/run-client.py --graphics-profile saved` on Kuluu with
   matched settings. Fix camera distance, heading and game time.
3. Matrix, one capture per cell on both clients:
   - model 2423, 2424, 2422, 1336 at status 0;
   - model 2423 at status 2, 3 and 7 (visibility and `/targetnpc`);
   - model 2423 to 2424 in place by a second 0x00E (reload and
     `init` replay).
4. Record per cell: still frame, short clip for twinkle timing,
   `/targetnpc` result and name plate. Record host, game hash,
   reference commit, settings and scenario with the evidence.
5. Restore the NPC fixture after the trial.

## Proposed needs-fix Bead (not created)

Title: Temenos ??? sparkle follows the server model id and colour

Description: The Temenos `???` (16929269) is a sparkle NPC. The pinned
data has no Temenos-only model. Its colour comes from the model id in
0x00E (2423 amber, 2424 blue, 2422 green, 1336 pale). Kuluu must draw
each sparkle at the reference size and colour. It must replay `init`
on a model change. Evidence:
`docs/temenos-qqq-marker-research-20261202.md`.

Design:
- Current owner: generic NPC actor path (`look_resolver`,
  `ffxi_actor_render/npc.rs`, `scheduler_runtime`, `particle_sim`). No
  boundary change is needed for colour. Colour is model data.
- Depends on `kuluu-next-f6s0.29.1` for the `glw0` dome defect.
- Semantic contract: NPC look change (model id) causes a model reload
  and an `init` run, in the existing actor update set, before scheduler
  tick.
- Marker-class gate: add a `MarkerModelClass` query in the actor or
  targeting plugin that owns status-based visibility. Keep the model
  ranges as data in one table with provenance.
- Lifecycle: the old model's generators stop on model change and on
  despawn.
- Profile: baseline. No enhancement.
- Acceptance: unit test for model 2423 generator colours from DAT;
  composition test that a model change reruns `init`; Kuluu capture
  against the staged reference matrix above.

## Proposed scorecard rows (not added)

| Row | Status | Reason class |
|---|---|---|
| Temenos ??? (16929269) sparkle, model 2423: size and colour | undecided until trial | `needs-fix` (via f6s0.29.1) |
| Sparkle NPC model change by 0x00E: recolour and `init` replay | undecided until trial | `undecided` |
| Marker-class model at status 2/7: hidden or untargetable | undecided until trial | `undecided` |
| Sparkle `efon`/`efof`/`pop0` triggers | undecided until trial | `undecided` |

## New gaps

- Kuluu has no trigger mapping for model routines `efon`, `efof`,
  `pop0` and `dead` on sparkle models. The reference trigger is
  untraced.
- Kuluu does not implement the marker-class model gate for entity state
  2 or 7 (recomp `0x10098180`, caller in `0x10098210`).
- The flag bit that the 0x00E path sets in `entity+0x128` for
  marker-class models has no known meaning.

## Open questions

1. Which model id does retail send for 16929269 before and after the
   update? LSB's 2423 has no capture date. Only a retail 0x00E capture
   or the update note can settle it. If the update changed the colour
   by server data, the pinned client already supports it.
2. Does retail send a model change, or a different status, when the
   `???` condition is met (for example after unique data drops)?
3. What client state triggers `efon` and `efof` on sparkle models?
   `docs/model-routine-condition-observations.json` and
   `docs/waypoint-device-observations-20261129.json` cover similar
   routines on other models.
4. Is the `0x10098210` test a visibility gate or a targetability gate?
   The staging matrix at status 2 and 7 answers it.
5. The Bead says the generated C is the Sep 3 build. The local
   generated DLL hash matches the November baseline. Confirm which
   build the Bead meant.
