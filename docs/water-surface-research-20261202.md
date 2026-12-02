# Flowing water surface static research (2026-12-02)

Census gap: "Waterfalls, rivers and lava surfaces". Owner Bead: `kuluu-next-fk50.15.3`.
Worker: `survey-e1c4-yr` (survey mode, static research only).

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044.lan (Mac mini) |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes |
| Game | `build/game-installs/30261102_0` |
| FFXiMain.dll SHA-256 | `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| Code evidence | Recomp output for the unpacked DLL (image base `0x10000000`), read as evidence only |
| Data evidence | Zone effect chunks decoded from game DATs with scratch scripts (not committed) |
| Kuluu source | `main` at `ad51a701` (read only) |
| Client launch | None. The host was heavily loaded. No setting or profile applies. |

DAT files read (file id, path, zone):

| File id | Path | Zone |
| --- | --- | --- |
| 206 | `ROM/0/123.DAT` | North Gustaberg (`f_gu`) |
| 202 | `ROM/0/115.DAT` | La Theine Plateau (`f_la`) |
| 200 | `ROM/0/120.DAT` | West Ronfaure (`f_ro`) |
| 272 | `ROM/1/11.DAT` | Zeruhn Mines (`d_co`) |
| 305 | `ROM2/0/20.DAT` | Ifrit's Cauldron (`d_yu`) |
| 332 | `ROM/0/113.DAT` | Port San d'Oria |
| 223 | `ROM2/0/4.DAT` | (sprite census only) |

Prior evidence that this note reuses and does not repeat:

- `docs/port-water-draw-observations-20261129.json`: harbour sea contract, ToD tracks, fade radius, fixed-function state.
- `docs/survey-485f-w11-lava-water-paired-observations-20261201.json`: lava colours, 58.5 ticks/s, waterfall per-tick rates.
- `docs/survey-485f-w15-nyzul-waterfall-paired-observations-20261201.json`: waterfall pose comparison.
- `docs/distortion-river-paired-observations-20261202.json`: Zeruhn river period, heat haze.

Static code reading does not move a scorecard row. Every rule below still needs a paired trial.

## Rules

R1. **Flowing water is effect elements, not zone geometry animation.**
Zone MMB meshes never get a texture transform.
The only texture-transform setters outside the element draw set the flags to 0 (`0x102e93f5`, `0x102eba61`).
Water that flows is a zone effect generator (chunk kind 5) under `<zone>/effe/<dir>`.
It links a static MMB mesh (link kind `0x0B`) or a sprite sheet (link kind `0x0E`).
Unlinked river and fall geometry in the zone mesh stays still.

R2. **UV scroll is a constant per-tick offset, selected by sec3 ops `0x27` (U) and `0x28` (V).**
Handlers `0x1004c590` (U) and `0x1004c5bd` (V) in the sec3 interpreter `f_1004a980` (jump table `0x1004e03c`).
Each tick adds `step × rate` to the element's U offset (`elem+0x120`) or V offset (`elem+0x124`).
Each op also sets a bit in `elem+0x17B` (bit 0 for U, bit 1 for V). Neither op wraps the offset.
The payload is one little-endian f32 rate in texture units per tick.

R3. **The tick step is `max(60 / measured_fps, 1)`.**
The step lives at `[0x1047d158]+0xeb0`. The writer at `0x10069f90..0x1006a005` stores `f_10014cf0`.
That function returns `max([0x10457aac]+0x28, 1.0)`. The source field is written as `60 / fps` at `0x10012bae`.
At 30 FPS the step is 2. At 60 FPS or more it is 1, so animation speeds up in real time above 60 FPS.
Live data agrees: w11 measured ta02 at −0.0244 per tick against a DAT rate of −0.025.

R4. **The draw applies the offset as a texture-matrix translation with WRAP addressing.**
When `elem+0x17B & 3` is set, the element draw sets these states on its texture stage (`elem+0x1bc`):
ADDRESSU and ADDRESSV = WRAP, TEXCOORDINDEX = 0, TEXTURETRANSFORMFLAGS = COUNT2.
Matrix `_31`/`_32` take the U and V offsets, so `uv' = uv + offset`.
TEXTURETRANSFORMFLAGS returns to 0 after the draw (`0x10041986`).
The same test and loads occur in six element draw paths: `0x1003f79e`, `0x100403c6`, `0x10040853`, `0x10040c23`, `0x100416b0`, `0x100431b3`.
The offset belongs to each element, not to the generator.

R5. **Track-driven UV ops exist but no scanned zone uses them.**
sec3 `0x1c`/`0x1d` set U/V from a keyframe track. sec3 `0x54`/`0x55` take the U/V rate from a track, times the step.
All four wrap the offset with `fmod(offset, 2.0)` (constant at `0x1032bbc8`).
They sample at life progress, which op `0x0e` sets (0 for a life-0 element).
None occurs in files 206, 202, 200, 272, 305, 332 or 223.

R6. **Sprite-sheet frames advance only when sec2 `0x1d` and sec3 `0x0d` are both present.**
sec2 `0x1d` (ElemGenerate `0x1005237e`) sets a period of `life / frame_count`. The frame count is resource word +2.
sec3 `0x0d` (`0x1004df8b`) subtracts the step from a countdown. At or below 0 it adds the period and increments the frame index.
A period of 0 or less never advances. So a life-0 sheet stays on frame 0.
The draw (`0x1003e910`) wraps an index past the last frame back to 0. The flipbook loops; it does not clamp.

R7. **Alpha and blend come from sec2 ops `0x16` and `0x1e`.**
`0x16` is the colour. Payload byte 0 is red and byte 3 is alpha (0x80 = 1.0).
`0x1e` byte selects the blend. `0x44` = SRCALPHA / INVSRCALPHA. `0x48` = SRCALPHA / ONE (additive).
A generator with no `0x1e` op draws with `0x48`.
Texture alpha applies unless setup render state bit `0x1000` is set. No water generator sets that bit.

R8. **Time of day scales water alpha through a track.**
sec2 `0x60`–`0x63` bind a ToD track to a colour channel (track name at payload +4). `0x63` binds alpha.
sec3 `0x3f` multiplies the element alpha by that track's value at the Vana'diel day fraction.
Track keys are (day fraction, factor) float pairs with linear steps.
North Gustaberg `ttta` (falls): 0.5625 at midnight, 0.52 at 0.192, 1.0 from 0.347 to 0.700, 0.682 at 0.780.
North Gustaberg `ttka` (mist): 0.4375 at midnight, 1.02 at 0.419, 0.8 at 0.735, 0.4375 at 0.824.
West Ronfaure pond `tika` uses the same op pair. River tiles in North Gustaberg and Zeruhn carry no ToD track.

R9. **Over-life alpha makes cross-fading pulses.**
sec3 `0x1b` (`0x1004bd50`) sets the alpha byte to `track(life_progress) × 255`.
Non-persistent MMB elements with `fpe ≈ life` and a `0x1b` track replace each other in a loop.
Examples: North Gustaberg `miy1`–`miy5` (life 200–500) and Zeruhn `sui2` `sim1`–`sim3`, `yod1`, `yod4` (life 452, fpe 450).

R10. **No specular or environment map applies to water.**
No water generator sets setup render state `0x0100` (specular element) or `0x0010` (distortion).
Water render states seen: `0x0000`, `0x0001` (lit), `0x0040` (pinned draw), `0x0041`, `0x0205` (rainbow).
The textured MMB stage table is MODULATE(TEXTURE, TFACTOR), then MODULATE4X with diffuse (7nw4 evidence).

R11. **Mist and spray are flipbook sprites, not a particle physics system.**
They use link kind `0x0E`, sec2 `0x1d` with sec3 `0x0d`, an over-life alpha track `0x1b`, and scale tracks `0x15`/`0x16`.
La Theine `wata` adds sin/cos drift ops `0x29`/`0x2b`.

R12. **Weather does not select water generators.**
No water generator carries sec3 `0x50` (weather transition weight). Water sees weather only through fog colour and density.
Rain generators live under `weat/rain`. La Theine `weat/rain` holds `~1h1`–`~1h5` splash generators (link `asi1`, kind `0x0B`, life 20) near the ponds.
They suggest rain rings on pond water during rain only. That is unverified.

R13. **The fade band is sec3 `0x2e` `[near, far, flag]`.**
The distance is camera distance plus the scaled bounding radius (7nw4 and fk50.71).
Waterfall sheets use 300..400. River tiles use 60..100 or 80..100. Ponds use 60..200.

## DAT field table

Offsets are relative to the generator body (after the 16-byte chunk header) or to an op payload.
Each op is `cfg u32`: opcode = `cfg & 0xFF`, size in words = `(cfg >> 8) & 0x1F`. Opcode 0 or size 0 ends a section.

| Field | Location | Meaning for water |
| --- | --- | --- |
| Auto-run | body+0x68 bit `0x1000` | Zone-static generator starts with the zone |
| Count | body+0x68 bits 0–8 | Elements per emission (0 means one) |
| Continuous | body+0x68 bit `0x400` | Emits every frame window |
| Batched | body+0x68 bit `0x20000000` | Batched sheet |
| Unknown | body+0x68 bit `0x40000000` | Set on La Theine `awa1`; meaning unknown |
| Frames per emission | body+0x66 u16, plus 1 | Pulse interval; `≈ life` gives cross-fades |
| Emission variance | body+0x64 u16 | Random interval spread |
| Section offsets | body+0x70/0x74/0x78/0x7c, minus 0x10 | sec1, sec2 (initializers), sec3 (per tick), sec4 (die) |
| Billboard flags | sec2 `0x01` payload+0 u16 | `0x1000` = depth write |
| Render state | sec2 `0x01` payload+2 u16 | `0x0001` lit, `0x0040` pinned draw, `0x0200` fog off, `0x0100` specular, `0x0010` distortion, `0x1000` ignore texture alpha |
| Link name | sec2 `0x01` payload+8..12 | Mesh or sheet name |
| Base position | sec2 `0x01` payload+16/20/24 f32 | Zone position |
| Link kind | sec2 `0x01` payload+29 byte | `0x0B` MMB, `0x0E` sheet, `0x22` distortion, `0x3d` sound |
| Life | sec2 `0x01` payload+30 u16 | 0 = persistent |
| Colour | sec2 `0x16` payload u32 | Byte 0 R, 1 G, 2 B, 3 A; 0x80 = 1.0 |
| Blend | sec2 `0x1e` payload byte | `0x44` alpha, `0x48` additive (default when absent) |
| Sort offset | sec2 `0x30` payload f32 | Draw-order depth bias; falls use 1000–1200 |
| Sheet period | sec2 `0x1d` | Enables frame period `life / frames` |
| ToD channel track | sec2 `0x60`–`0x63` payload+4 name | `0x63` alpha track (`ttta`, `ttka`, `tika`) |
| U scroll | sec3 `0x27` payload f32 | Texture units per tick, no wrap |
| V scroll | sec3 `0x28` payload f32 | Texture units per tick, no wrap |
| Track UV | sec3 `0x1c`/`0x1d`/`0x54`/`0x55` | Track-driven, fmod 2.0; unused in water |
| Frame advance | sec3 `0x0d` | Advances the sheet frame on its period |
| Over-life alpha | sec3 `0x1b` payload+4 track | Alpha = track(progress) |
| ToD alpha | sec3 `0x3f` | Alpha × ToD track |
| Scale over life | sec3 `0x15`/`0x16`/`0x17` | Mist growth |
| Oscillation | sec3 `0x29`/`0x2b` | Spray drift |
| Fade band | sec3 `0x2e` payload f32, f32, u32 | Near, far, flag |
| Weather weight | sec3 `0x50` | Absent on all water |

### Water generators found

| Zone | Dir | Generators | Kind | Key values |
| --- | --- | --- | --- | --- |
| N Gustaberg | `effe/taki` | `ta01`–`ta06` | Fall sheets, MMB `tak1`–`tak4`, rs `0x40`, life 0 | dv −0.01 to −0.025; blend 44 or 48; sort 1200; fade 300..400; ToD `ttta` |
| N Gustaberg | `effe/taki` | `tk01`–`tk03` | Upper river, lit | du −0.002, dv −0.007, colour `26444444` |
| N Gustaberg | `effe/taki` | `mizh`, `miy6`, `miy1`–`miy5` | Fall lip and pulses | `miy1`–`5` life 200–500, `0x1b` track `mya1` |
| N Gustaberg | `effe/taki` | `kem1`–`kem3`, `takm` | Mist sheets `kem1` | Flipbook, scale tracks, ToD `ttka`; `kem3` at (−205.6, 4.5, 459.9) |
| N Gustaberg | `effe/kawa` | `kw*`, `kwh*` (50 total) | River tiles on a 40-unit grid | `kw` blend 44 dv ±0.005; `kwh` blend 48 (default) dv ±0.01; fade 60..100 |
| N Gustaberg | `effe/kawa` | `kh01`–`kh07`, `kt01`–`kt13` | River runs | `kt` at y 101.2, x −220 to −700, dv −0.0035 |
| N Gustaberg | `effe/kawa` | `kwft`, `kwf2`–`kwf7` | Falls base | rs `0x40`, sort ≈1020, fade 160..200 |
| La Theine | `effe/wata` | 51 `wta*`/`wtc*` | Spray sheet `wat1` | Flipbook, oscillation, over-life alpha; life 400–1000 |
| La Theine | `effe/izum` | `iza1`, `izu1`–`3`, `izm1`–`3` | Ponds, lit | du/dv ±0.0002 to 0.001; fade 100..200 |
| La Theine | `effe/awa1` | `aww*`, `awb*`, `was*`, `gyz1` | Foam and bubble sheets | Flipbook; fade 40..50 |
| La Theine | `effe/niji` | `nij1`–`nij3` | Rainbow MMB | rs `0x0205` (fog off), additive, life 3000 |
| Zeruhn | `effe/kaw1` | `kw00`–`kw09`, `kwh0`–`kwh9` | River tiles at x −100 | `kw` dv −0.008 (one +0.008); `kwh` du/dv ±0.002; fade 80..100 |
| Zeruhn | `effe/kaw1` | `miz1`–`miz3` | Pool at (−98, 9.1, −340) | fade 40..70 |
| Zeruhn | `effe/sui2` | `sim1`–`3`, `yod1`–`4`, `sut*`, `sib1` | Small fall at (−111, 3, 55) | dv −0.005 to −0.028; pulses life 452; `sib1` ToD `sba1` |
| W Ronfaure | `effe/miz1` | `ike1`–`3`, `ikm1`–`2` | Pond at (−360, −8.7, −440) | ToD `tika`; dv ±0.0007 to −0.0014 |

Correction to older notes: `mode/taki` in North Gustaberg is bonfires, not waterfalls.
Those dirs hold fire sprites, smoke, distortion (`0x22`) and sound (`0x3d`). `effe/taki` is the waterfall.

## Open questions

Q1. Is the element U/V offset zero at element creation? No generate-time writer was found in `0x1003e000`–`0x10056000`.
Allocation probably clears it. A live check at a pulse rebirth answers this.
Q2. What does body+0x68 bit `0x40000000` do? It is set on La Theine foam and bubble generators.
Q3. Do the La Theine `weat/rain` `~1h*` generators draw rain rings on pond water? Collect a live rain capture.
Q4. What causes the dark square tile grid in Kuluu's Nyzul waterfall pose (fk50.15.6)? The DAT gives no tile field.
Candidates: the sort offset 1200 with pinned draw, the ToD alpha factor, or overlap of `kw`/`kwh` tiles.
Q5. What are the sheet frame counts of `kem1`, `wat1` and `aww1`? This note did not decode the sheet resources.
Q6. Does the measured 58.5 ticks/s come from the recomp host frame cap or from the step clamp? It does not change the baseline.

## Kuluu comparison

Kuluu sources read: `ffxi-dat/src/particle_gen.rs`, `kuluu-render/src/particle_sim.rs`, `kuluu-render/src/ffxi_zone_material.rs`, `ffxi-dat/src/mmb.rs`.

| # | Topic | Reference | Kuluu | Suggested status | Reason class |
| --- | --- | --- | --- | --- | --- |
| K1 | Scroll source | sec3 `0x27`/`0x28` per-tick rate | Parses both into `uv_scroll` | matched (statically) | — |
| K2 | Scroll owner | Offset per element (`elem+0x120/0x124`) | One `tex_translate` per generator, shared by all its particles | different | undecided |
| K3 | Tick step | `max(60/fps, 1)` per frame | `delta_secs × 60`, no clamp | matched at 30 FPS baseline; different above 60 FPS | `intentional`, `reference-defect` (above 60 FPS only) |
| K4 | Offset wrap | No wrap; WRAP addressing | CPU adds offset to UVs, no wrap; zone textures use Repeat | matched (statically) | — |
| K5 | Track UV ops | sec3 `0x1c`/`0x1d`/`0x54`/`0x55`, fmod 2.0 | Not decoded | different (not used by water) | undecided; belongs to the spell-effect census |
| K6 | Flipbook | Period counter; loops past the last frame | `floor(progress × n)`, clamped to the last frame | matched for every scanned sheet | — |
| K7 | Zone mesh UV | Never animated | `uv_offset` uniform used only by cloud layers | matched | — |
| K8 | ToD alpha | sec2 `0x63` + sec3 `0x3f` | Decoded (`tod_color_driven`) | needs a day/night paired trial | — |
| K9 | Fade band | sec3 `0x2e` plus scaled radius | Radius added (fk50.71) | open on fk50.15.3 | — |
| K10 | Weather | No `0x50` on water | `weather_weighted` only from `0x50` | matched (statically) | — |
| K11 | Specular | None on water | None on water path | matched (statically) | — |

Notes on the differences:

- **K2.** It affects only non-persistent scrolling elements, such as `miy1`–`miy5` and Zeruhn `sui2` pulses.
  In the reference each new pulse restarts its scroll (if Q1 holds). In Kuluu it continues the shared offset.
  The over-life alpha track hides most of the jump. File a row only after a live check at the North Gustaberg fall lip.
- **K3.** At 30 FPS both use 2 ticks per frame. Above 60 FPS the reference speeds up in real time.
  Kuluu keeps real-time speed. This is outside the baseline profile.
- **K6.** The sheet census of files 206, 202, 272, 305, 332, 200 and 223 found 1088 sheets with life > 0. All carry both `0x1d` and `0x0d`.
  35 life-0 sheets carry both; 15 carry neither. All show frame 0 in both clients. Kuluu gives a life-0 particle infinite life, so progress stays 0.
  The loop-versus-clamp case occurs only at the final tick of a life.
- **K5.** Kuluu's sec3 match has no `0x1c`, `0x1d`, `0x54` or `0x55` arm.
- **Existing rows.** `fk50.15.6` (waterfall arrival pose, needs-fix) and `kuluu-next-vdua` (running ripple, needs-fix) stay open.
  This note finds no DAT field that explains the tile grid (Q4).

Kuluu comments in `particle_sim.rs` and `particle_gen.rs` cite `research/xim`, a community implementation.
Those citations are not authority. The rules above give executable addresses for the same behaviours.

## Paired scenarios for a later live trial

Use the baseline profile. Kuluu at Minimum graphics and 30 FPS for UI checks; `--graphics-profile saved` with matched settings for 3D and timing.
Set the Vana'diel hour with the leased server clock. Record weather for each capture.

| # | Zone | Position (`!pos x y z zone`) | Camera | Hour | Checks |
| --- | --- | --- | --- | --- | --- |
| S1 | North Gustaberg | `!pos -200 5.7 459.3 106` | Face east to the falls, level, default distance | 12:00 | Fall sheets `ta01`–`ta06`, mist `kem3`/`takm`, scroll rate per tick |
| S2 | North Gustaberg | same as S1 | same as S1 | 22:00 | ToD alpha: falls about 0.56× and mist about 0.44× of noon |
| S3 | North Gustaberg | `!pos -260 101 463 106` | Look down the upper river toward the lip | 12:00 | `tk01`–`tk03`, `mizh`, `miy*` pulses (K2, Q1) |
| S4 | North Gustaberg | `!pos -460 101.2 380 106` | Look along the river, 20° down | 12:00 | `kt` tiles, dv −0.0035 |
| S5 | North Gustaberg | `!pos -60 0 500 106` (tiles span x −180 to 100, z 460 to 540) | Look across the `kw`/`kwh` tiles, 30° down | 12:00 | Tile overlap, blend 44 over default 48, fade 60..100 by walking back |
| S6 | La Theine Plateau | `!pos 369.8 51.4 296.8 102` | Face the `wata` spray | 12:00 | Flipbook loop, drift, over-life alpha |
| S7 | La Theine Plateau | `!pos 13.1 20.8 104.6 102` | Look down at the pond | 12:00, fine weather | Pond scroll, foam sheets |
| S8 | La Theine Plateau | same as S7 | same as S7 | 12:00, rain | Rain rings `~1h*` (Q3) |
| S9 | Zeruhn Mines | `!pos -107.3 -1.32 18.3 172` | Face east along the river | any | River period (repeat of the distortion-river trial on a merged Kuluu build) |
| S10 | Zeruhn Mines | `!pos -111 1 50 172` | Face the small fall at z 58 | any | `sui2` sheets and pulses |
| S11 | West Ronfaure | `!pos -360 -8 -430 100` | Look down at the pond | 12:00 and 22:00 | Pond ToD alpha `tika` |
| S12 | Ifrit's Cauldron | `!pos 60 -8 -300 205` | Existing lava pit pose | any | Lava stays matched (regression check) |
| S13 | Port San d'Oria | Existing harbour pose from 7nw4 | as recorded | as recorded | Harbour stays matched (regression check) |

Check each position for floor height before capture. The S3, S5, S10 and S11 positions come from generator coordinates and are not walked.
