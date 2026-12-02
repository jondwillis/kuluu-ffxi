# Convex wall contact: static research (census gap 355)

Census gap 355: "Convex wall contact: follow the curved tangent without visible facing reversal".
Owner Bead: `kuluu-next-0cy.11` (parent `kuluu-next-0cy`). Family: movement.
Author: survey-e1c4-zn, 2026-12-02. Static research only. No client launch, no live trial.
All findings are source-derived and unobserved on a convex wall unless a trace is cited.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game `30261102_0`.
- Unpacked image `generated/FFXiMain.unpacked.dll`, SHA256 `9ffe724c...` (identity from the `kuluu-next-0cy.9` comments).
- Generated C `generated/all/funcs_011.c`, `funcs_026.c`, `funcs_027.c`. Read as evidence only. No code was copied.
- Float constants read from `.rdata` of the unpacked image (offsets below).
- Kuluu `main` at `3dc73074`.
- Prior evidence: Beads `kuluu-next-0cy.1.1`, `0cy.1.2`, `0cy.3`, `0cy.9`, `0cy.11`.
- `docs/collision-obstacle-sites-20261202.md` (candidate convex sites).
- Scorecard rows (movement): "Port San d'Oria flat wall: sustained head-on contact and rendered facing" (matched).
  Also "Run obliquely into a wall: slide and turn", "Run into a concave corner", and "Mog House flat wall: head-on contact" (all different, needs-fix).
- Fitted facing traces: `kuluu-render/src/testdata/motion_facing_wall_contact.json`. Both traces are flat walls.
- The `artifacts/0cy9-*` trace directories cited in `0cy.9` are not present in this checkout (host JonathaMini8044).

## Findings

### 1. Collision response (reference)

The November image places the contact query at different addresses from the September `0x10181a10` in `0cy.1.1`.
The behaviour is the same contract that `0cy.1.1` and `0cy.3` record.

Call chain for one actor frame:

| Stage | Address | Provenance |
| --- | --- | --- |
| Actor frame: horizontal query, fall step, vertical query | `0x100a4ed0` | `funcs_011.c:41530`; queries at `0x100a5112` (`:42574`) and `0x100a52a1` (`:43144`); fall step `* 0.040833335` at `0x100a5199` (`:42819`) |
| Query wrapper (actor +0x178) | `0x10182fe0` | `funcs_027.c:9` |
| Segment subdivision: count = 1 - ftol(len * -0.25) | `0x1016fdb0` | `funcs_026.c:77400`; constant `0x10337788` = -0.25 at `0x1016fde4` (`:77506`) |
| One segment: movement basis, candidate faces, solve | `0x1016ff00` | `funcs_026.c:77968` |
| March and correction passes | `0x101706b0` | `funcs_026.c:81164` |
| Per-face correction | `0x101708f0` | `funcs_026.c:82099` |

Observable rules:

- The solver is a position push-out. It does not project the move vector onto a slide plane.
  It keeps no velocity, so a slide has no momentum.
- March: the sphere centre steps along the requested segment in increments of 0.3 * radius = 0.15.
  Constant `0x1032c15c` = 0.3 at `0x101706c7`. The march stops at the first sample that sets the wall flag +0x34125 (`0x101707ff`, `funcs_026.c:81636`).
  Travel beyond that sample is discarded in that frame.
- Correction passes: after the march, up to 4 passes repeat the face test from the corrected point (`0x101708af`, `funcs_026.c:81930`).
  If a pass still corrects after the fourth, the query fails and the caller keeps the start position.
- Per face (`0x101708f0`): project the centre onto the face plane.
  The squared plane distance d must be below r^2 - 0.001 = 0.249 (`0x10170a6f`, `funcs_026.c:82773`).
  The face is skipped if the away vector (centre minus projection) points against the face normal.
  The exact inside-triangle and edge tests were not decoded in this pass.
- Wall versus floor: |n.y| <= 0.708 is a wall (`0x10337784` = 0.708, `0x10337780` = -0.708; `0x10170a8a`, `funcs_026.c:82808`).
- Wall correction: in one pass, only the face with the smallest d wins (best distance at actor +0x34130).
  A face is skipped if all its vertices are below centre + 0.002 (`0x10337790`).
  The push is along (centre - plane projection), normalised, which is the face normal.
  Its length is sqrt(r^2 - d), with the vertical component scaled by 0.2 (`0x1032b39c`; `0x10170b8d`-`0x10170bb1`, `funcs_026.c:83213-83260`).
- Constants: radius^2 0.25 written to +0x3412c at `0x1017070b` (`funcs_026.c:81305`).
  The floor branch outputs y = projection - 0.5, so the sphere centre is 0.5 above the feet.
- The push sqrt(r^2 - d) is the half chord, not r - sqrt(d). From plane distance D it moves the centre to D + sqrt(0.25 - D^2).
  That is above 0.5 for any 0 < D < 0.5. So the next frame starts outside contact, marches freely, and contacts again.
  This is the cause of the two-phase zigzag observed head-on and in the oblique slide (`0cy.9`, implement-a40b 16:22).
- Facing (heading) source: the image writes a target yaw at actor +0xe8 as -atan2(z, x) of the frame movement vector (`0x100a705b`, `0x100a709d`; `funcs_011.c:54956`, `:55049`).
  `0x100a5c44` (`funcs_011.c:47021`) copies the +0xe4..+0xf0 rotation into the actor rotation +0x44..+0x50.
  The published Heading equals actor +0x48 (`0cy.9` research-menu-53b 16:54).
  The low-pass that the traces show is not located. The factors 0.765625 and 0.234375 are not stored as f32 or f64 in the image.
- Facing contract in use (trace fit, `0cy.9` implement-c9e1-wall, 2026-11-17):
  f = 0.765625 f + 0.234375 d, with d the 30 Hz frame displacement and v the frame's requested step.
  If dot(f, v) < 0, aim = v. If |f| < 0.01 or max(|fx|, |fy|) <= 0.01, hold. Otherwise aim = f.
  Heading += wrap(angle(aim) - heading) * 0.234375.
  Facing follows the filtered resolved displacement, not the input direction. The request only overrides it when the filtered step opposes the request.
- Step constants: march 0.15; run step about 0.167-0.170 per 30 Hz frame (observed zigzag amplitude 0.170); two queries per frame.

### 2. Convex corners and curved walls (reference, static inference)

- One normal per pass. The solver never blends normals. A second face can act only in a later correction pass, from the already pushed point.
- A curved wall is a set of planar facets. The active facet is the one with the smallest plane distance that passes the face tests.
  At a facet seam the active normal changes in one step, by the facet angle.
- Edge hits use the plane distance, not the edge distance (inference: the push length uses d, and the edge test is not decoded).
  Near an outer corner the sphere can touch a face only by its edge while its plane distance is small.
  The push is then nearly the full radius along that face normal, which is a lateral kick.
  For shallow facet angles (a round basin), the kick stays small. For sharp corners (square pillar), it can approach 0.5.
- No corner rounding and no anti-jitter rule exist in the solver. The only margin is the 0.001 cutoff (d < 0.249).
  The facing low-pass is the only smoothing that the traces show.
- Expected reference path on a convex curve: the zigzag continues, and the centre advances along the tangent by the tangential part of a 0.15 march sample per free frame.
  As the tangent turns away from a fixed request, the tangential part shrinks. The path leaves the curve when the request no longer points into the wall.
- Expected facing (flat-wall fit, extrapolated): facing turns toward the filtered displacement, which turns with the tangent.
  When the tangent passes 90 degrees from the request, dot(f, v) changes sign, and aim switches to v. This rule is unverified on a convex wall.

### 3. Kuluu today

- Solver: `kuluu/src/view_native/walker/reference_contact.rs:100-159` (`correct`), `:227-298` (`segment`), `:301-329` (`resolve_contact`).
  It matches the reference rules above. `0cy.3` verified 336 executable queries with zero position error.
- Frame cadence: `walker/reference_motion.rs:59-125`. The 30 Hz terrain frame accumulates 60 Hz input (`Time::<Fixed>::from_hz(60.0)`, `kuluu/src/view_native/mod.rs:483`).
- Policy selection: `walker/terrain_policy.rs:26-37`, `:63-200`.
- Facing owner: `kuluu-render/src/scene.rs:1028-1104` (`self_visual_yaw_system`) runs `MotionFacing::step` (`kuluu-render/src/motion_facing.rs:28-50`).
- Requested travel: `kuluu/src/view_native/input.rs:2215` (`SelfMoveIntent.travel` = this 60 Hz tick's pre-resolution step).
- Published heading: `input.rs:2140` sets the 0x015 heading from the input motion yaw. `input.rs:2251` sends it. It is not the visible facing.

Why a facing reversal can appear on a convex wall (candidates, not confirmed):

1. Sampling. `MotionFacing` consumes the interpolated render position (`scene.rs:1039`; interpolation `scene.rs:1142-1160`) at render dt.
   The reference filters the 30 Hz frame displacement. Interpolation spreads each ejection across render frames.
   Near dot(f, v) = 0 the branch can change per render frame instead of per 30 Hz frame.
2. Branch flip. On a convex wall the tangent turns away from the request. The zigzag makes dot(f, v) change sign on alternate frames.
   Aim then alternates between v and f, which can be 90 degrees or more apart. The flat-wall fit never exercised this case.
3. Half-turn tie. When the error is exactly pi, `rem_euclid` picks a sign from float rounding (`motion_facing.rs:47-48`). `0cy.11` recorded -1.75 against the reference +1.73.
4. Request direction. A pure W run keeps the yaw latched at key press (`input.rs:2116-2135`).
   If the reference re-aims W with a camera that follows the facing, its request turns with the curve. Kuluu's request would then cross 90 degrees from the tangent sooner.
5. Seam kick. A lateral kick at a facet seam gives a filtered step that opposes the request. Aim then jumps to v (case 2).
   The solver matches the reference here, so the kick itself is baseline. Its visible facing effect depends on items 1-3.

Kuluu has no per-frame trace of the contact normal or tangent. The `kuluu_render::self_facing` trace (`scene.rs:1092-1103`) records x, z, rendered yaw, travel, published heading and flags.

## Trial recipe

Fixture group `movement-wall`. Client-local behaviour; no server staging beyond `!pos`.
Lease one trial account per client, the control port and the build directory with `scripts/lease.py` before any launch.

Site (unverified coordinates, from `docs/collision-obstacle-sites-20261202.md`):

- Primary: Port San d'Oria (zone 232), convex obstacle centre (51.83, -107.82), radius 8.48, fit rms 1.04.
  Stand at (55.58, -12.0, -93.84), rotation 57 (24.2 degrees off normal).
- Alternate: zone 232 round pillars, radius 2.5-3.2, at (-46.39, -66.07), (-38.05, 2.02) or (-13.28, 22.0).
  Choose a stand point 6 yalms out at 30-45 degrees off the normal.
- The doc assumes collision coordinates equal `!pos` coordinates and rotation 0 = +x. Neither is verified.
  Walk the pose once in Kuluu and confirm a wall at least 1 yalm tall (the low-wall guard ignores faces below centre + 0.002).
- The original fountain (`wall-fountain-20261117.mov`) is still unidentified. Do not label the site as the fountain.

Settings: reference launcher baseline profile with effective settings read back, 1280x720, 30 FPS.
Kuluu baseline profile, `scripts/run-client.py --graphics-profile saved` at 30 FPS for timing.
Use the same camera mode and start camera yaw in both clients.

Inputs (per client, same order):

1. `!pos` to the stand point and rotation. Wait 2 s.
2. Hold forward (W) 4 s so the run meets the obstacle and slides along it. Release.
3. Repeat with W plus a held turn key, and with forward plus strafe, three runs each.
4. Repeat each case three times. Record wall coordinates and key-hold durations.

Measurements, per 30 Hz frame:

- Reference: Lua frame observer on the control port, as in `0cy.9` (`obs.lua` / `yaw-observer.lua` pattern).
  Record frame, time, player position X/Y/Z, Heading, actor +0xe8, actor +0x5b4/+0x5bc, and camera yaw if readable.
  Offset reads are diagnostic; an unmapped read returns zero.
- Kuluu: `RUST_LOG=kuluu_render::self_facing=trace` for rendered yaw, position and travel.
  Also record the published 0x015 heading and the 30 Hz terrain-frame position.
  A per-frame contact normal needs a diagnostic trace; add it as harness work, not as a behaviour change.
- Derived: distance to the obstacle centre, tangent angle at the contact point, and angle between facing and tangent.
  Count facing reversals (sign change of the yaw step over 1.0 rad within 3 frames).
  Also record the frame where the path leaves the curve, and release facing.

## Proposed rows (family "movement")

These are proposals. They do not change `docs/parity-scorecard.json`. One mechanism per row.

| Scenario | Status | Reason class | Mechanism |
| --- | --- | --- | --- |
| Convex wall: per-frame slide path along a curved wall | different | undecided | Solver push-out along the nearest facet normal, 0.15 march, 4 passes. Kuluu matches the oracle; there is no convex pair. |
| Convex wall: rendered facing follows the tangent without a reversal | different | needs-fix | Facing filter input: the 30 Hz frame displacement, not the interpolated render position. The Kuluu reversal comes from the 2026-11-17 user recording. |
| Convex wall: facing when the tangent turns more than 90 degrees from the request | different | undecided | Requested-travel branch of the facing rule (dot(f, v) < 0). Fitted on flat walls only. |
| Convex wall: held-W request direction while sliding around a curve | different | undecided | Request source: latched run yaw against camera-following yaw. |
| Convex corner: lateral kick at a sharp outer corner or facet seam | different | undecided | Edge hit pushes by plane distance along the face normal. |

The published 0x015 heading during the slide is the same mechanism as "Run obliquely into a wall: slide and turn". Do not add a separate row.

## Open questions

1. Where does the reference apply the facing low-pass? The +0xe8 target-yaw writers and the +0x44 copy are known. The filter and its constants are not located.
2. Does the requested-travel branch hold on a convex wall, or does the reference use another rule when the tangent passes 90 degrees?
3. Does a held W in the reference re-aim with the camera during a slide, or stay latched like Kuluu?
4. Which zone and coordinates belong to the fountain in the user recording?
5. Are the obstacle-site coordinates equal to `!pos` coordinates, and is rotation 0 = +x?
6. Is the half-turn tie sign in the reference deterministic, and from which quantity?
