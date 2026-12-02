# Furniture camera collision: reference path and Kuluu comparison

Static research, 2026-12-02, survey-e1c4-yv. No live trial. No client launch.
Census gap 210, owner Bead `kuluu-next-vxne.24`.
Source: pinned reference `reference/xi-on-anything` at 4cb22de, game 30261102_0.
Code evidence comes from the generated recomp (`generated/all/funcs_*.c`) and its disassembly comments.
Constants come from `generated/FFXiMain.unpacked.dll`.
Addresses are guest virtual addresses in that build. Kuluu must implement from this description, not from recomp text.
Kuluu claims come from source reading at commit 44750d56. They are not run-time observations.

## Summary

- The setting is bit 6 of the bitfield config option `0x99`. A set bit means OFF. The default is ON.
- When ON, the camera segment test and the camera floor probe also test every `XiModelActor` mesh. `XiFurnitureActor` derives from `XiModelActor`.
- The furniture test runs only in a Mog House zone whose room is 2F, or 1F with room model `0x121`..`0x123`.
- Kuluu stores and reports the switch, but no camera code reads it.
- Kuluu's chase camera ray-casts only the zone MZB BVH. It never tests furniture, in any room, with either setting.
- The 2026-12-01 null result (`survey-485f-w29`) is therefore expected for Kuluu. For the reference it is not yet explained. The room gate passes for that room.

## 1. Config slot, default, and writers

| Claim | Evidence |
|---|---|
| Option `0x99` is a bitfield. `0x10194e60(bit)` reads bit `bit` of option `0x99`. `0x10194ec0(bit, on)` writes it. | `0x10194e60`, `0x10194e80`, `0x10194ec0`, `0x10194ee0` |
| Registration: id `0x99`, initial 0, type 4, range 0..`0x7fffffff`, default 0. All bits start clear. | `0x101963a9` in `0x101951c0` (registrar `0x10196a30`) |
| `/furcc on` clears bit 6 and prints dialog message `0x12d` (301). | `0x1007e9b0`; parser `0x10079170` returns 1 for `"on"` (`0x10358d7c`) |
| `/furcc off` sets bit 6 and prints `0x12e` (302). | `0x1007e9b0`; parser returns 2 for `"off"` (`0x10350488`) |
| `/furcc` with no argument prints `0x12f` (303) when bit 6 is clear, else `0x130` (304). | `0x1007e9c7`..`0x1007e9e7` |
| Misc. 3 button 13 (ON) clears bit 6. Button 14 (OFF) sets it. | `0x1019cf90`, jump table `0x1019d0d4` / index `0x1019d0f0`, case at `0x1019d0a2` |
| Only one other site reads bit 6: the camera collision routine. | Call search for `push 6` before `0x10194e60`/`0x10194ec0`: `0x1007e9cf`, `0x1007e9f6`, `0x1007ea17`, `0x1016d2f3`, `0x1019d0ac` |

Rule: ON is bit 6 clear. A fresh config is ON. The Misc. 3 row (`docs/config-page-observations.md`, help 948/949) and `/furcc` write the same bit.
Where option `0x99` persists (local config file or server `ConfData`) is not established here.

## 2. Collision path and response

### Where the test runs

- The camera update `f_1001ee60` calls the segment wrapper `0x10182b80` six times. Sites: `0x1001fa22`, `0x1001ff29`, `0x100206cf`, `0x1002091e`, `0x10020947`, `0x10020a96`.
- `0x10182b80` adds `0x178` to the zone object and tail-calls `0x1016a710`. That routine steps the segment and calls `0x1016c7a0`.
- The camera update also calls the floor probe `0x10182940` at `0x10020818` with reach 10.0 (`0x41200000`). The probe also calls `0x1016c7a0` (`0x10182990`, `0x10182ea2`).

### What `0x1016c7a0` tests

1. It first tests the zone collision grid (MZB). Cell scale 0.25 (`0x1032ace4`).
2. After the grid loop, at `0x1016d2f1`, it reads bit 6 of option `0x99`. If the bit is set (OFF), it returns the grid result only.
3. It then requires the housing manager `[0x1066438c]` to be non-null.
4. It requires `0x101d75b0()` to return false. That function returns true when the zone object `[0x104e0f48]` exists and bit `0x1000` of the word at `+0x40e60` is clear. So the furniture test needs bit `0x1000` set.
5. It walks the actor list from `[0x1047e728]` through `+0x54`. `0x10085240`/`0x10085270` skip `CXiDollActor` (`0x10330910`).
6. It keeps actors of kind `XiModelActor` (`0x10331684`, IsKindOf `0x1002c8f0`). `XiFurnitureActor` (`0x10331690`) has `XiModelActor` as its parent.
7. `0x100c4bc0` returns null if the actor's model `+0x5c4` is null. Otherwise it returns the mesh `[+0x5c4]+0x30`, with two vectors from `+0x734` and `+0x744`. `0x1016dba0` applies sine and cosine to the first vector, so it is a rotation.
8. `0x1016dba0` tests the segment against that transformed mesh. Any hit sets the result flag.

The test covers every `XiModelActor`, not only furniture. Other model actors in the room would also block the camera.

### Response

- On a segment hit at `0x1001ff29`, the update moves the eye to the hit point plus 0.5 (`0x1032aa08`) toward the look point (`0x1001ff74`..`0x1001ffd8`).
- Other constants on this path: final standoff 0.2 (`0x1032b39c`), floor clearance 0.17 (`0x1032b398`), trail spacing 0.1 (`0x1032b378`), probe reach 10.0.
- The segment test at `0x1001ff29` runs only when the float `[0x10457f2c]` is greater than 0.0 (`0x1032a5d8`). Its meaning is not established.
- No fade or transparency path reads bit 6. The response is a position change only.

The furniture hit uses the same response as a wall hit. The setting adds geometry. It does not change the response.

## 3. Scope and room gate

- Zone setup `0x10094190` clears bit `0x1000` at `0x10094255`.
- If bit `0x100` of the zone flags `[0x104e0f48]+0x3c40c` is set (`0x100fc2b0`, test at `0x10094261`), it sets bit `0x1000` to `0x100f9790(floor, model)` (`0x1009427f`..`0x100942a6`). It creates the housing manager in the same branch (`0x100942f0`..`0x10094322`).
- `0x100f9790` returns true when floor is non-zero, or when model is `0x121`..`0x123`.
- The 0x00A login handler fills these fields (`0x100fb03d`..`0x100fb05b`):
  - model `+0x40e30` = `MyroomMapNumber`, packet offset `0xAA`.
  - floor `+0x40e32` = (`MyroomSubMapNumber` >> 1) & 3, packet offset `0xA8`.

Interoperability note (not an authority): the trial server (`vendor/server/src/map/packets/s2c/0x00a_login.cpp`) sends model `0x121`/`0x122`/`0x123` for own-nation city rooms. It sends `0x101`/`0x102`/`0x120` for other-nation rooms, `0x100` for Jeuno, `0x124` for Adoulin, 214 for Aht Urhgan, and 745/199/219 for the region fronts. It sends `MyroomSubMapNumber` `0x02` (floor 1) on 2F.

Consequences:

- Furniture blocks the camera only in own-nation San d'Oria, Bastok, and Windurst 1F rooms, and on any 2F.
- Jeuno, other-nation, Aht Urhgan, Adoulin, and front rooms never test furniture, with either setting.
- Outside a Mog House, bit `0x1000` stays clear. Furniture never collides there.
- Bit `0x100` of `+0x3c40c` is assumed to mark a Mog House zone. This note does not prove its setter.
- First person: not established. The test sits inside the third-person update path. Whether the first-person path reaches it is open.
- Mog Garden: not established. It is a normal zone, so the gate likely stays closed.

## 4. Why the w29 trial saw no difference

Trial: `docs/moghouse-orchestrion-furcc-paired-observations-20261201.json`, block `B_furcc`.
Southern San d'Oria 1F, char 7 (nation 0), Birch tree at 4.2,2.4, owner at 4.2,0.8. Nine yaws, ON/OFF/ON each.

- The room is model `0x121`, floor 0. The predicate is true. The room gate does not explain the null result.
- At yaws 3-5 the trunk filled the reference view. The eye was inside or behind the tree, so the segment should cross the tree mesh when ON.
- Remaining explanations, in order of likelihood:
  1. The tree model has no collision mesh: `[+0x5c4]+0x30` is null, so `0x100c4bc0` skips it.
  2. Furniture actors are not in the `[0x1047e728]` list, or are not `XiModelActor` at run time.
  3. Bit `0x100` of `+0x3c40c` was clear, so bit `0x1000` stayed clear.
  4. The `[0x10457f2c] > 0` guard skipped the segment test in that camera state.
- Kuluu showed no difference because its chase camera never tests furniture (section 5).

A live memory probe can separate these explanations. See section 6.

## 5. Kuluu comparison (source reading)

| Item | Kuluu source | Difference |
|---|---|---|
| Setting | `kuluu/src/view_native/client_options.rs` `FurnishingCameraCollision`: initial true, saved key `furnishing_camera_collision`, notices 304/303 and 302/301. Writers: `config_pages.rs:418`, `slash_commands.rs:327`, `kuluu-render/src/hud/config_page/pages/misc3.rs:31`. | Default and messages agree. |
| Consumer | No reference to `FurnishingCameraCollision` in `camera_collision.rs` or `collision_bvh.rs`. | The switch has no camera effect. |
| Furniture geometry | `kuluu-render/src/mog_house.rs` loads placed furniture as MMB with `entity_id: None`. `kuluu-render/src/dat_mmb.rs:844` then marks it `CameraOccluder`. `collision_bvh.rs:327` builds a per-entity `CollisionBvh` when `camera_collides_with_mmb` is true, which is always true in a Mog House. | Geometry is prepared. |
| Chase ray-cast | `camera_collision.rs` `resolve_camera` (line 451) ray-casts only `ZoneCollisionBvh` (MZB). Only the debug gizmo `draw_camera_collision_debug` (line 1077) reads per-entity `CollisionBvh`. | Furniture never blocks the Kuluu camera, in any room, ON or OFF. |
| Room gate | `camera_collides_with_mmb(source, in_mog_house)` treats every Mog House the same (`myroom.is_some()`). | The reference limits furniture to 2F and models `0x121`..`0x123`. |
| Floor probe | `meet_terrain` and `keep_clearance` use only the zone BVH. | The reference floor probe also sees furniture tops when ON. |
| Response | Pull-in to `hit - WALL_PAD` (0.25), minimum 0.5, eased with `INWARD_LERP` 0.45 and `OUTWARD_LERP` 0.18 when `camera_spring` is on. `meet_terrain` uses `EYE_HIT_STANDOFF` 0.5. | Reference wall response is hit + 0.5 toward the look point. Easing is not established for the reference. |

The `camera_collides_with_mmb` rustdoc says the BVH build and the camera ray-cast must use the same predicate. The ray-cast does not use it, so Mog House door and furniture MMB placements also do not block the chase camera. This affects the doorway gap that the rustdoc describes. It is outside gap 210 but is a related finding.

### Suggested rows

| Scenario | Status | Reason class |
|---|---|---|
| ON/OFF with Birch tree and Orchestrion at the w29 positions, S. San d'Oria 1F | matched (existing, w29) | none |
| Large furniture on the camera boom, own-nation 1F, ON | open; static evidence predicts a reference pull-in to hit + 0.5 and none in Kuluu | needs-fix if the trial shows a reference pull-in; undecided until then |
| Same scenario, OFF | open; both clients predicted to ignore furniture | none expected |
| Same scenario on 2F, ON | open | as the 1F ON row |
| Eye over a low table from above, ON (floor probe) | open; reference predicted to hold the eye about 0.17 above the top | needs-fix if confirmed |
| Jeuno or other-nation room, ON | open; both predicted to ignore furniture | none expected; a Kuluu fix must keep this gate |
| Kuluu switch has no camera effect | different (source reading) | needs-fix, if any reference effect is confirmed |
| Persistence of the switch across relog | open | undecided |
| Pull-in shape (snap vs eased, 0.5 vs 0.25 pad) | open | undecided |

## 6. Paired trial recipe

Leases: one trial account and its Mog House. The server clock lease is not needed. Use the bead-cycle lease rules.
Reference: baseline profile, verified effective settings, third-person camera at default zoom.
Kuluu: `scripts/run-client.py`, Minimum graphics, 30 FPS. Record chase distance and eye position each step.

Rooms, in order:

1. Own-nation 1F (model `0x121`..`0x123`). Use a char whose nation matches the city.
2. The same char on 2F, if the fixture can set `mhflag` 0x40.
3. Control: a Jeuno or other-nation room.

Furniture: one tall item with a large, solid mesh (a wardrobe, bookshelf, or Orchestrion). Also one low table for the floor probe.
Prefer a solid item over the Birch tree. The tree mesh may have no collision data.

Steps per room:

1. Place the tall item near the room centre, away from walls. Record its placement x, y and rotation.
2. Stand 1.0 in front of it, facing away from it. The item is then directly behind the player.
3. Turn the camera so the eye is behind the player, inside the item. Read the eye distance from the look point.
4. Toggle `/furcc on`, `/furcc off`, `/furcc on`. Hold each state 2 s. Read the distance and capture a frame each time.
5. Repeat at two more yaws: 30° left and 30° right of step 3.
6. Floor probe: stand beside the low table. Pitch the camera down so the eye passes over the table top. Toggle as in step 4.

Expected reference result, if the static path applies:

- ON, rooms 1 and 2: eye distance ≈ (distance from look point to the item surface) − 0.5. The item no longer fills the frame.
- OFF, all rooms: full default distance. The item fills or crosses the frame.
- Room 3: no difference.
- Floor probe ON: the eye stays above the table top. OFF: the eye enters the table.

Expected Kuluu result from source: no difference in any room or state.

If the reference also shows no difference in room 1, run a memory probe before closing the row:

- `[0x104e0f48]+0x40e60` bit `0x1000`, `+0x3c40c` bit `0x100`, `+0x40e30`, `+0x40e32`.
- `[0x1066438c]` non-null.
- For each actor in the `[0x1047e728]` list: its class, `+0x5c4`, and `[+0x5c4]+0x30`.
- Camera eye at camera object `+0x44`, and the float `[0x10457f2c]`.

## Open questions

- Persistence of option `0x99`: local config file, server `ConfData`, or both.
- The setter of zone flag bit `0x100` at `+0x3c40c`.
- Whether furniture models carry a collision mesh at `[+0x5c4]+0x30`.
- The meaning of the `[0x10457f2c] > 0` guard. It is written as 0, 8.0 and 20.0 in the camera update.
- First person: whether the first-person path reaches `0x1016c7a0`.
- Mog Garden and Aht Urhgan rooms: confirm that the gate stays closed.
- Retail meaning of `MyroomSubMapNumber` bits other than bits 1-2.
- Whether reference wall pull-in is eased over frames or applied in one frame.
