# Sun disc and lens flare: static reference research

Census gap: "Sun disk and lens flare: elements, visibility and occlusion by scenery".

## Provenance

| Field | Value |
|---|---|
| Date | 2026-12-02 |
| Actor | survey-e1c4-yi (survey mode) |
| Method | Static reading of the recompiled guest code. No client launch. |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` |
| Game | `30261102_0` (image base `0x10000000`) |
| Kuluu commit read | `7744e2d0` (`kuluu-render/src/lens_flare.rs`, `lens_flare.wesl`, `celestial_particles.rs`, `particle_sim.rs`) |
| Owner Bead | `kuluu-next-67jg` (scope unchanged; this doc is linked from a comment) |
| Related evidence | `docs/sun-direction-observations-20261129.json`, `docs/reference-camera-focal-research-20261201.md`, closed Beads `kuluu-next-dczc`, `dczc.1`, `dczc.2`, `nbvt`, `esh.2` |

All rules below are stated in our own words from the guest code. No generated C is copied.
Addresses are guest virtual addresses in this build only.

### Functions read

| Address | Role |
|---|---|
| `0x10188CF0` | Celestial update. Sets the sun and moon directions (already matched, `kuluu-next-fk50.60`). |
| `0x1003BE10` | Places the Sun and Moon attached generators. Calls getters `0x10188460` (env+0xB4) and `0x10188480` (env+0xD4). |
| `0x100548D0` | Lens-flare generator draw (vtable slot `0x1032C564`). Projects the sun, runs the occlusion query, builds the flare and the glare. |
| `0x1003E330` | Scales the TFACTOR alpha by the generator fade. |
| `0x1006C300` | Occlusion query entry: box clip and grid mapping. |
| `0x1006C530` | Draws the occlusion box into an offscreen target that shares the scene depth. |
| `0x1006C8B0` | Reads back the 16x16 result and counts visible samples. |
| `0x1003EBF0` | Builds and draws the flare quads in screen space. |
| `0x10014F70`, `0x10014F90` | Add a colour with saturation into the camera overlay at camera+0x324. |
| `0x100132B0` | Draws the camera overlay as one full-viewport additive quad. |
| `0x10011A00` | Resets the overlay each frame from camera+0x328. |
| `0x1004A980` | Generator init. Sets the fade multiplier at +0x138 to 1.0. |
| `0x10044800`, `0x10188330` | Write the generator fade at +0x134 as byte/255. Owner object at `0x106330DC`. |
| `0x1004ABD3` | Generator opcode `0x60` handler (generic distance glare into the same overlay). |

### Constants read

| Address | Value | Use |
|---|---|---|
| `0x1032C088` | 0.03125 | Box half-size per screen dimension (1/32). |
| `0x1032B9F0` | 0.0625 | Flare mesh unit per screen dimension (1/16). |
| `0x1032C6D4` | 0.6667 | Glare radial falloff. |
| `0x1032AA08` | 0.5 | Glare gain. |
| `0x1032B778` | 1/128 | Glare visibility normalise. |
| `0x1032AE94` | 1/255 | Fade byte normalise. |
| depth word | `0x3F7FFFFE` (0.99999988) | Occlusion box depth. |

## Reference rules

### 1. Sun disc

- The disc and glow are DAT weather generators, not built-in art. Each weather folder `weat/<weather>` can hold `sun1`, `sun2` and `sun3`.
- `sun1` is a large additive glow dome. Its billboard type is Camera.
- `sun2` is a small disc in some zones, for example file 104 `fine/sun2` with init scale 2.0.
- The generators sit at camera eye + 1000 x sun direction. The direction formula is in `docs/sun-direction-observations-20261129.json`.
- Colour by hour comes from DAT keyframe tracks on these generators (`esh.6`: sec2 0x65/0x66, sec3 0x41/0x42).
- Generator opcode `0x69` can also tint a generator with the environment light colours (env+0x64 or env+0x74, plus env+0x84).
- Weather affects the disc only through which weather folder is active. No weather code path changes the disc in the draw.
- The disc has no visibility test of its own. It draws like other generators, with depth test.

### 2. Lens flare

- Each weather has its own `lf0x` flare sheet. Selbina `suny/lf01` has 17 meshes and 18 quads; 7 quads are visible.
- The draw runs each frame in `0x100548D0`. Nothing is smoothed or delayed between frames.
- The sun anchor is projected with the scene projection and viewport.
- When the projected depth is behind the camera, the flare and the glare are both skipped.
- The flare line runs from the sun to its reflection through the screen centre. Call the reflection the opposite point.
- Each mesh has one offset value. Its anchor is sun + (opposite - sun) x offset. Offset 0 is the sun; offset 1 is the opposite point.
- Each vertex is placed at anchor + mesh vertex x (W/16, H/16). W and H are the viewport width and height.
- So the flare stretches with the aspect ratio. Mesh units are 1/16 of each screen dimension.
- Vertices are pre-transformed (z = 0, rhw = 1). Depth test is off. Blend is SRCALPHA + ONE.
- Vertex colour keeps the authored RGB. Vertex alpha is the authored alpha x visible count / 256, capped at 255.
- Texture stage 0 is MODULATE2X for colour and alpha. Stage 1 keeps colour and multiplies alpha by TFACTOR with 2x gain.
- TFACTOR is the generator colour (+0xF8). When the generator fade is below 1, the TFACTOR alpha is multiplied by it.
- The generator fade is +0x134 x +0x138. Init sets +0x138 to 1.0. +0x134 is written as byte/255 by `0x10044800`.
- The fade rule is therefore: flare alpha = authored alpha x visibility, then the stage chain, then the generator fade on TFACTOR alpha.

### 3. Visibility and occlusion

- The test is a depth-buffer read. There is no ray test against scenery.
- The box is centred on the projected sun. Its half-size is W/32 by H/32, so the box is W/16 by H/16.
- At 1280x720 the box is 80x45 pixels. It scales with both width and height.
- The box is clipped to the viewport first. An empty rectangle returns zero visibility.
- The on-screen part maps to a 16x16 grid by integer division. Off-screen area counts as hidden.
- The box is drawn at depth 0.99999988 into an offscreen target that shares the scene depth buffer.
- A first pass without depth test clears the region. A second pass with depth test writes a marker colour.
- Only geometry drawn earlier in the frame with depth writes can hide the box. Clouds and particles without depth writes do not occlude.
- The result is copied down to 16x16. Every other pixel of every other row is read, which gives 64 samples.
- Each visible sample adds 4. The count runs 0 to 256 in steps of 4.
- A count of 0 skips the flare and the glare. A missing flare sheet also skips both.
- Fade timing: none in the occlusion path. The count changes in the same frame as the scenery.

### 4. Full-screen glare

- The flare draw also adds a glare tint to the whole screen. Kuluu has no equivalent.
- Let r be the sun's distance from the screen centre, with each axis normalised by its half-size.
- Glare gain g = max(0, 1 - (2/3) r) x 0.5 x (count / 8) / 128.
- At the screen centre with full visibility, g is 0.125. It falls to 0 at r = 1.5.
- The glare colour is generator field +0x19C. When it is zero, the colour is 0x80808080.
- Each RGB byte and the alpha are multiplied by g. The result is added, with saturation, into the camera overlay at camera+0x324.
- The overlay draws later as one full-viewport quad with depth off and SRCALPHA + ONE. Its alpha is doubled and capped at 255.
- The overlay draw is skipped when its RGB is zero.
- With the default colour and a full count of 256, the add at the screen centre is 16 levels. With a full 0xFF colour it is 31 levels. (The earlier estimate of 2 to 8 levels assumed a smaller count; the live level below corrects it.)
- The overlay is reset each frame from camera+0x328 by `0x10011A00`, which also applies a brightness term.
- Writers of +0x19C include `0x1004E8D0` (generator data load), `0x10053080` (setter), `0x1005E6A0` and `0x10188BD0` (environment update).
- Generator opcode `0x60` adds a separate distance-based glare into the same overlay. It is not specific to the sun.

### 5. Off-screen glow

- The flare and glare need part of the box on screen. Neither can draw when the sun is fully off-screen.
- The 2026-12-01 live check saw a glow at the frame top with the disc off-screen. That glow must come from the `sun1` dome.
- `sun1` is large and additive, so its edge can reach the frame while its centre is off-screen.

### 6. Disable conditions

- The flare path has no explicit night, indoor or rain test.
- The flare draws only when all of these hold:
  - the active weather ships a flare generator and sheet;
  - the sun projects in front of the camera;
  - the visible count is above 0.
- At night the sun is below the horizon. Terrain or sea depth then hides the box in most views.
- DAT keyframes on the weather generators can also fade the disc and glow by hour.
- The indoor bit (bit 0 of the environment record) was not seen in the flare path.

## Open questions

1. Does the weather crossfade drive the generator fade at +0x134? The writer chain through `0x10188330` and `0x106330DC` is not traced to the weather switch. This matters for `kuluu-next-67jg`.
2. Which weathers ship an `lf0x` sheet? Rain, cloud and fog folders need a DAT census.
3. What does the environment update (`0x10188BD0`) write to +0x19C? It may tint the glare by hour.
4. What is the effective glare colour at Selbina suny? A live readback of camera+0x324 would settle the level.
5. Why does Kuluu lack the off-screen top glow? Compare `sun1` scale, billboard size and alpha against the reference.
6. When the sun is above the horizon but a water plane writes depth, does the sea hide the box near sunset?
7. What is the source of the dusk vertex-alpha change noted in `lens_flare.rs`? `kuluu-next-dczc.1` traced it to occlusion. The generator fade is a second candidate.
8. Sprite #430 has an unresolved projection (`kuluu-next-nbvt`). It may be part of the `sun1` glow.

## Kuluu comparison

| # | Topic | Reference | Kuluu (`7744e2d0`) | Suggested status | Reason class |
|---|---|---|---|---|---|
| a | Full-screen glare | Radial glare into camera overlay, 16 levels at centre with the default colour; 11 measured at r 0.48 (2026-12-21) | None | different | `needs-fix` |
| b | Box size | W/16 by H/16, scales on both axes | 80x45 scaled by height/720 only (`SUN_BOX_HALF_PX`, `lens_flare.wesl:122`) | matched at 16:9; different at other aspects | `needs-fix` (low) |
| c | Sample grid | 16x16 grid with integer clip mapping, 8x8 subsample, steps of 4/256 | 16x9 cell-centre taps | different in quantisation only | likely matched within tolerance; confirm in trial |
| d | Where visibility applies | Scales vertex alpha before the stage clamps | Scales the summed output after the stage clamps (`lens_flare.wesl:181`) | different in saturated texels only | likely matched within tolerance; confirm in trial |
| e | Horizon gate | No horizon test. Behind-camera test plus depth occlusion | `sky.sun_altitude > 0.0` (`lens_flare.rs:136`) | different near the horizon | `undecided` |
| f | Generator fade | TFACTOR alpha scaled by generator fade | Static TFACTOR from the generator colour; no fade | different during fades | `needs-fix` under `kuluu-next-67jg`, pending open question 1 |
| g | Off-screen top glow | `sun1` dome edge visible with disc off-screen | Not drawn | different | `needs-fix` once open question 5 is answered; `undecided` now |
| h | Doc comment | Dusk change is occlusion (`dczc.1`) or generator fade | `lens_flare.rs:47-50` says the source is unresolved | doc defect | not a parity row; fix with `67jg` |
| i | Zone tilt and clock override | Zones 291/292 tilt; 288/289/293 override the clock | Absent | different | `needs-fix` (already recorded in `docs/sun-direction-observations-20261129.json`) |
| j | Flare layout | Anchor on sun-to-opposite line; mesh units W/16, H/16 | Same rule (`lens_flare.wesl:153-160`, `LENS_FLARE_SCREEN_UNITS`) | matched by code; already paired in `dczc` | none |
| k | Behind-camera skip | Skips when projected depth is behind the eye | Covered by the horizon gate and off-screen taps | likely matched | none |
| l | Occluders | Depth-writing geometry only | Scene depth taps; sky depth threshold | likely matched; check non-z-writing particles | confirm in trial |
| m | Weather crossfade of flare | Possibly via generator fade | Flare switches sheet at once; celestial sets crossfade | different | owned by `kuluu-next-67jg` |

## Paired scenarios for a later live trial

Use the baseline profile, 1280x720 unless stated, and the same Vana time in both clients.
Record camera+0x324 and the flare vertex alpha in the reference at each step.

| # | Zone and position | Weather | Vana hour | Camera aim | Checks |
|---|---|---|---|---|---|
| 1 | Selbina dock (46, 1.04, -47.5) | suny | 11:00-13:00 | Sun at screen centre | Glare level (row a), flare brightness |
| 2 | Same | suny | 11:00-13:00 | Sun near a screen edge | Ring positions on the opposite line, glare falloff |
| 3 | Same | suny | 11:00-13:00 | Building edge or ship rigging over 25/50/100% of the box | Visible fraction steps (rows c, d, l) |
| 4 | Same | suny | 11:00-13:00 | Sun half clipped at the top edge | Off-screen box share counts as hidden |
| 5 | Selbina, open shore | suny | 16:25 | Due west, camera level, disc above the frame | Top glow with disc off-screen (row g) |
| 6 | Selbina, open shore | suny | 17:30-18:30 | Sun on the sea horizon | Horizon gate and sea occlusion (row e, question 6) |
| 7 | Selbina or a zone with cloud or rain | clouds, rain | 12:00 | Sun area | Whether a flare sheet exists (question 2) |
| 8 | Selbina | suny | 00:00 | Camera aimed down toward the sun anchor | Nothing draws at night |
| 9 | Selbina dock | suny | 12:00 | Sun at centre, window 1024x768 | Box scaling on both axes (row b) |
| 10 | Zone 291 | fine | 12:00 | Sun area | Tilted sun placement (row i) |
| 11 | Selbina dock | suny to clouds via `!setweather` | 12:00 | Sun at centre | Flare fade frames at matched delays (row m, `67jg`) |

## Sun screen readback contract (2026-12-05)

Static reading by survey-67d9-w22, same pin and game. No client launch. Owner Bead `kuluu-next-fk50.101.4`.
Implemented as `scripts/reference_readback.py --sun` and the `sun_screen` section of `scripts/pair_state.py`.
The projection path is unchecked live. The environment and camera fields were read live in `docs/sun-direction-observations-20261129.json`.

### Projection rule of the flare draw

- The draw at `0x100548D0` projects one point through a math helper (vtable slot `+0x80` of the object at `[0x1047E12C]`).
- Its inputs are the frame view, the frame projection, and the viewport half-sizes.
- View: the matrix at `[0x1047CD64] + 0x10`. `0x100441C0` copies the device view transform there at frame start.
- The same holder keeps the projection at `+0x50` and a view copy without translation at `+0x90`.
- Projection: `[0x1047D158] + 0xB10`. `0x1006A180` sets it as the device projection each frame.
- Half-sizes: `[0x1047D158] + 0xDC0` and `+0xDC4`, written each frame as viewport width / 2 and height / 2.
- Viewport: the device at `[0x1047D158] + 0xDC8`. Record index = byte `+0x158`, record = device + `0x98` + 24 x index. Width is i32 `+8`, height i32 `+0xC`.
- The point goes through the view as a row vector (affine part). Only clip x, clip y and clip w are kept.
- In front means clip w >= 0. When w < 0 the flare and glare are skipped. A w of exactly 0 counts as 1.
- Screen x = (x / |w| + 1) x width / 2. Screen y = (1 - y / |w|) x height / 2. Pixels are viewport pixels, y down. No viewport origin is added.

### Input point

- The flare takes one of two inputs. An attached generator uses the direction from the camera eye to the attached object, scaled by the camera far distance (`[0x10457AAC] + 0x2E0`). Other generators use the generator field `+0x54`.
- Which path the weather flare generator takes was not traced. The readback does not depend on it.
- The disc anchor is the camera eye + 1000 S, where S is the unit direction to the sun. In view space the eye cancels (draw-log check in `docs/sun-direction-observations-20261129.json`).
- Root environment `[0x1065DCBC]`: travel direction D = -S at `+0x24`, world anchor at `+0x34`, clock override i32 `+0x1C8`, tilt i16 `+0x1CC`.
- Main camera `[[0x10457AAC] + 0x50]`, eye at `+0x44`.

### Readback output

- Primary: project 1000 S through the view rotation (no translation). This is the disc centre and is the rule Kuluu's `sun_screen` query uses.
- Cross-check `anchor_px`: project the stored world anchor through the full view. It must agree with the primary reading when the camera is still.
- Fields: `x`, `y`, `screen_px`, `u` and `v` (fractions of the viewport), `in_front`, `on_screen`, `target_size_px`, `sun_direction` (Bevy axes), `sun_direction_ffxi`, `sun_above_horizon`, `tilt_deg`, `clock_override_ticks`, `eye`.
- 17 code words guard the read (`PINS[...]["sun"]["signature"]`). `scripts/test_reference_readback.py` checks them against the pinned unpacked image.

### Remaining uncertainty

- The live reading is not yet checked against a frame where the disc is visible.
- If the weather flare uses the attached path, its anchor ignores the eye translation. The angular error is about |eye| / far radians and was not measured. The disc reading is not affected.
- Kuluu reports physical pixels and the reference reports viewport pixels. Compare `u` and `v` when the sizes differ.

## Sun box readback contract (2026-12-05)

Static reading by survey-67d9-w23, same pin and game. No client launch. Owner Bead `kuluu-next-fk50.101.3`.
Implemented as `scripts/reference_readback.py --sun-box` and `scripts/sun_glare_box.py`. Unchecked live.

### Why a state read

- The box is never drawn to the frame. It is drawn into an offscreen target for the occlusion test only.
- So no pixel measure of a captured frame finds it. Blob extents of the sun follow the disc, the glow and occluders.
- The flare quads also use W/16 and H/16 units (row j), but they are a different rule from the box (row b).

### Where the reference keeps the box

- The flare draw builds the rectangle from the viewport record width and height, each times 1/32 (`0x1032C088`).
- The query (`0x1006C300`) truncates each edge toward zero (`0x1031326C`) and sorts the edges.
- It clamps left and top to no less than -256, and right and bottom to less than size + 256.
- The box writer (`0x1006C530`) stores that rectangle, not clipped to the viewport, in a static vertex buffer.
- Corners, 20 bytes apart, with f32 x and y at +0 and +4: `0x10355068` (left, top), `0x1035507C` (right, top), `0x10355090` (left, bottom), `0x103550A4` (right, bottom).
- The writer runs only when part of the box is on screen. The values stay until the next query.
- Five other callers use the same query (`0x1004A960`, `0x1004E6FF`, `0x100AC894`, `0x100CC688`, `0x100CD011`). They were not traced.
- So a reading is the sun box only when its centre lies on the projected sun of the same read.

### Readback output

- Each reading holds the `--sun` fields and the box: edges, `width`, `height`, `centre`, `centre_error_px`.
- `consistent` is false for a torn read. `clamped` is true when an edge sits on a clamp.
- `matches_sun` needs a consistent, unclamped box with its centre within 4 px of the sun on both axes.
- 11 code and data words guard the read (`PINS[...]["sun"]["box"]["signature"]`), checked against the pinned image by `scripts/test_reference_readback.py`.
- Kuluu reports the box of its pass as `box_px` in the `sun_screen` key-drive query, in physical pixels.

### Expected values

- Static rule: 80 x 45 at 1280x720 and 64 x 48 at 1024x768. Ratio 0.8 by 1.067.
- Truncation can change a size by 1 px when an edge is negative (about 2 percent of 45).
- Kuluu by its code: 80 x 45 and 85.3 x 48. Ratio 1.067 by 1.067.

### Procedure

1. Pose the pair with the sun on screen in front of open sky, at one window size.
2. Capture frames with `pair_drive.py capture --out DIR`, then run `sun_glare_box.py read --out DIR --ref-port P --key-drive K`.
3. Repeat at the other window size into a second directory.
4. Run `sun_glare_box.py report DIR_1280 DIR_1024`. It prints width x height per side and the ratios.
5. Exit 0 means every side has at least two readings on the sun that agree within 5 percent.

## Live glare level (2026-12-21, implement-3471-w169, kuluu-next-fk50.160)

Evidence: the w164 single-frame drawlog (frame 27450) and the same-frame control capture `c_pair_ref.png`.
Zone 291 Reisenjima, weather 1, pose -250 -85 430, look-rot 122.9, 1280x720, baseline profile, scene effects off.
The frame is at Vana 16.84 (16:50), not at the recorded HUD 16:27. See the section on the frame clock below.
Files: `.claude/worktrees/implement-3471-w164/build/implement-3471-w164/` (`draws.txt`, `draws.txt.513.bin`, `cap/c_pair_ref.png`). Not committed.

### Frame order at the end of the world pass

- The world draws into an offscreen 1280x720 A8R8G8B8 target, not the back buffer.
- Draw #515 is the overlay quad from section 4: FVF 0x44, full viewport, depth off, SRCALPHA + ONE, colour SELECTARG1(DIFFUSE). Its colour is not in the log.
- Draw #516 copies the offscreen target to the back buffer: MODULATE2X with vertex colour 0x80808080, blend off. This is a gain of 256/255.
- The interface draws onto the back buffer after #516. Present then shows the back buffer.
- The control capture reads the same back buffer that Present shows. The pinned platform layer applies no transfer at Present or at capture.
- `IDirect3DDevice8_SetGammaRamp` in `runtime/portable/d3d8.c` returns without an effect. The baseline log reports scene effects off, so no back-end grade or tonemap runs.

### Measured transfer

- Same-frame comparison: final = min(255, (raw + 11) x 256/255), where raw is bin 513 (before #515).
- 95.7 percent of all pixels agree within 1 level. In scene pixels between 20 and 200, the per-channel mode of final - raw is +11, with 97 to 99 percent within 1 level.
- The add is neutral grey: R, G and B take the same value.
- Sky rows 0 to 60: raw 252.6/254.4/254.3 become 255/255/255. The saturation is the glare, not a display curve.

### Agreement with the static rule

- The sun's screen point was (589.2, 188.3) (row fk50.160). Then r = 0.484 and max(0, 1 - 2r/3) = 0.677.
- With a full count (256) and the default colour (128), g x 128 = 10.8. The game truncates, so the rule predicts 10.
- The measured add is 11. A colour of 131 or more, or a slightly smaller r at the flare's projection point, gives 11. This one-level gap is not resolved.
- The level does not depend on Config > Gameplay Gamma. That slider acts through the #516 copy colour (a multiply), not through the overlay.
- It depends on the sun's screen position, the occlusion count and the generator colour +0x19C. It is zero when the sun is off screen or fully hidden.

### Kuluu

- Kuluu has no full-screen glare. Its lens flare draws only the textured flare chain.
- Kuluu's additive screen colour (`screen_add.wesl`, stage 0x72) adds in display encoding, as the reference does (implement-b978-w24).
- Over dark pixels a linear add of 11/255 lifts the display value by much more than 11 levels. The glare must add in display encoding.
- Since implement-3471-w170, the lens flare pass (`lens_flare.rs`, `lens_flare.wesl`) adds the glare with the flare chain.
  It uses the section 4 rule with the default colour 0x80 and the pass's visible count.
  It adds whole levels to the display value, and the sum saturates at 255.
  The stage 0x72 `ScreenAdd` pass is separate; see docs/event-screen-add-encoding-paired-implement-b978-w24-20261222.json.
  Kuluu does not apply the 256/255 copy gain. Kuluu's Gamma pass runs before the glare, and the reference copy colour acts after it.

## Frame clock and terrain light of the w164 frame (2026-12-21, implement-3471-w170, kuluu-next-fk50.168)

### Clock

- The w164 draw log gives the frame's Vana time without the HUD clock. Two values in the log agree.
- Draw #30 light 0 travels (0.9546, 0.2411, 0.1752). The tilted sun formula with tilt 36 gives this at hour 16.844.
- The sun0 anchor in draw #464 gives hour 16.842 and elevation 13.98 degrees.
- The "HUD 16:27" label came from a clock read before the capture. `c_pair_ref.png` and `draws.txt` were both written at 01:16:31.
- The disc and the terrain light share one direction in the reference.
- Kuluu's dir0 equals the same formula at Vana 7.61, 12.63, 16.45 and 16.92, within 0.001.
- The w163 camera tune (look-rot 122.9) put Kuluu's disc on the reference disc at 16.448. This hid the clock gap.

### Kuluu at the matched hour

- Kuluu at Vana 16.844, look-rot 124.71, pitch readback 0.100. Sun (590.1, 197.1) against the reference (589.2, 188.3).
- Final frame with the glare, Kuluu against reference:

| Measure | Kuluu | Reference |
| --- | --- | --- |
| 254+ share, rows 0-60, full width | 0.726 | 0.780 |
| 254+ share, rows 60-100, full width | 0.489 | 0.550 |
| 254+ share, rows 60-230, full width | 0.279 | 0.322 |
| 254+ share, rows 0-60, x 300-1000 | 1.000 | 1.000 |
| Median, rows 60-230 | 255/250/235 | 255/253/239 |
| Median, rows 300-450 | 101/110/89 | 99/109/81 |
| Median, rows 450-620 | 100/104/67 | 102/103/64 |
| Sun area, 80 px box mean | 253.2/252.9/252.0 | 255/255/255 |
| Frame mean | 151.4/153.7/135.5 | 153.2/154.6/133.6 |

- At 16.448 the Kuluu medians were 112/119/95 and 111/111/67 for the terrain bands. Most of the earlier 5 to 8 level gap was the clock.

### Terrain light colour

| Value at 16:50 | Kuluu | Reference draw #30 |
| --- | --- | --- |
| Ambient | 0.340/0.360/0.432 | 0x56 0x5C 0x6E = 0.337/0.361/0.431 |
| Light 0 colour | 1.000/0.924/0.733 | 1.098/0.933/0.635 |
| Light 1 colour | 0.306/0.310/0.251 | 0.306/0.309/0.251 |
| Light 1 direction (game axes) | (-0.955, -0.298, 0.0) | (-0.9545, -0.2412, -0.1752) |
| Fog | 19.7-123.8 | 19.7-123.8, 0xA3A4A9 |

- Zone 291 `suny` has sun keyframes at 16:30 (1.216, 0.933, 0.518) and 18:00 (0.698, 0.910, 1.035).
- The reference red and blue are the 16:30 to 18:00 blend at weight 0.227 = (16:50.5 - 16:30) / 90 min.
- Kuluu's `sample_weather` (`ffxi-dat/src/weather.rs`) keys each record by its whole hour. It blends 16:00 to 18:00 at weight 0.417.
  It also returns the 16:30 record from 16:00.
- This gives Kuluu 0.098 more blue and 0.098 less red in light 0. That is the terrain blue +5 and the red -2 to -3.
- Green is within 0.01. The draw #30 green does not follow the blend weight.
- Kuluu's light 1 direction has no zone tilt. In the reference, light 1 is the exact negative of light 0. This is a second, smaller difference.

## Moon chain (2026-12-22, implement-b978-w27, kuluu-next-rq2o)

Evidence: `docs/selbina-moon-flare-paired-implement-b978-w27-20261222.json`.

- Selbina `weat/fine`, `suny`, `rain` and `dryw` each ship `kas1`, a Moon-attached 0x39 generator with sheet `molf` (two 640x360 quads at 1280x720).
- The reference draws it through the flare path of sections 2 to 4: the W/16 by H/16 box, the halo quads and the full-screen glare overlay, all at the moon.
- `kas1` carries a sec3 0x4E weekday table, a 0x4F moon-phase table and a sec2 0x63 alpha track (`k000`) that sec3 0x3F arms.
- The 0x4F alpha is zero except in frames 5, 6 and 7 (around full). The reference showed no halo at about half moon and a halo at full.
- The glare did not fade with phase. It added about 11 levels at about half moon.
- Kuluu applies the two tables and the alpha track to the chain's TEXTUREFACTOR, and draws the glare at the default colour.
  The captured draw log does not record TFACTOR, so this modulation is inferred from the generator data and the paired frames.


## Weather transition (2026-12-22, implement-b978-w34, kuluu-next-67jg)

Evidence: `docs/weather-flare-transition-paired-implement-b978-w34-20261222.json`.

- During a weather fade the reference draws the chain of each live weather set.
- Each chain's TFACTOR alpha is its weather share, linear in time. The two shares sum to full alpha.
- A zone without the new weather reads `suny` for it. The reference then ramps the `suny` chain up from zero.
- Open question 1 (what drives the generator fade) has this observed answer for a weather change. The code path is not traced.
