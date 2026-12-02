# Screen-space distortion: static research (census gap 508)

Worker survey-e1c4-zq, 2026-12-02. Static research only: no client launch, no lease, no trial.
Owner Bead `kuluu-next-fk50.31`. Census gap 508 "Screen-space distortion drawn by visual effects" (family world-render).
Related: `kuluu-next-fk50.99` (zone-static 0x22 dispatch), `kuluu-next-fk50.9` (hides bit-0x00100000 elements).

## Sources

- Reference pin `reference/xi-on-anything` 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2, clean.
- Recomp: `generated/all/funcs_000.c`, `funcs_004.c`, `funcs_005.c` at that pin. Cited by guest address and file:line.
- Original image `generated/FFXiMain.unpacked.dll` (base 0x10000000). Constants and state tables read from `.rdata`.
- Host D3D8 layer `runtime/portable/d3d8.c` at that pin.
- Game 30261102_0 at `build/game-installs/30261102_0`. Generator fields read by a scratch Python walker with the `ffxi-dat/src/particle_gen.rs` layout (sec2 at body[0x74]; op 0x01 kind byte at payload+29, render-state u16 at payload+2, life at payload+30; op 0x32 second float; op 0x0F scale; op 0x2D alpha track).
- Earlier evidence reused: `docs/distortion-river-paired-observations-20261202.json` (w34 trials, MacBookPro host); Bead comments on `kuluu-next-fk50.31` by survey-503c-w4a, survey-503c-w6, survey-485f-h26, survey-485f-w34.
- The recomp is evidence only. No generated C is copied into this document or into Kuluu.

## Findings

### F1. Element factory: four distortion classes

The generator element factory switches at 0x10050D92 (`funcs_005.c:18454`) on a resource kind (switch value minus 1, jump table 0x1005271C).

| Resource kind | Setup-dword test | Constructor, vtable | Draw (vtable +0x48) | Kind tag (vtable +0x30) |
|---|---|---|---|---|
| 0x22 Distortion (`dist` placeholder) | none | 0x10052D40, vtable 0x1032C298 (`funcs_005.c:19625`, `:29779`) | 0x100426F0 | 1 |
| 0x22 with generator flag 0x20000000 (0x1004E470) | none | 0x10052DA0, vtable 0x1032C2F8 | 0x10043110: per-item positions, then tail-calls 0x100426F0 | - |
| 0x1F mesh (link kinds 0x0B and 0x1D) | 0x00200000 first, then 0x00100000 (`funcs_005.c:19305`, `:19385`) | 0x10052F20, vtable 0x1032C418 (`:30551`) | 0x10043320 | 4 |
| 0x24 ring | 0x00100000 (`funcs_005.c:19835`) | 0x10052FD0, vtable 0x1032C4D8 (`:30883`) | 0x10043720 | - |
| 0x25 | 0x00100000 (`funcs_005.c:19169`) | 0x10052E20, vtable 0x1032C358 (`:30167`) | 0x10043590 | - |

- The 0x22 case does not test 0x00100000. Hasso's `dis0` has render state 0x0090 (bit set) and still takes the 0x22 class.
- The w6 data scan found no shipped 0x25 generator with the bit. The 0x25 class has no known user.

### F2. Shared resources

- Scene render target: field +0x194 of the object at [0x1045781C]. It is created at 0x100115A8 and stored at 0x100115E9 (`funcs_000.c:121948`, `:122082`), with screen width and height. Its depth surface is field +0x1A4.
- Every distortion draw reads this texture. The 0x22 draw skips everything when the field is null (0x1004289E, `funcs_004.c:57711`).
- Offscreen copy target: a 256x256 render-target texture at [0x1047CD38], created at 0x100442F0..0x10044309 (`funcs_004.c:68583`, `:68609`).
- Copy-quad vertex buffer [0x1047CD58] (4 pre-transformed vertices). Fan vertex buffer [0x1047CD5C] (6 vertices).

### F3. 0x22 draw (0x100426F0, `funcs_004.c:57190`)

1. Project the five unit fan points to screen through the element matrix (call at 0x10042816, `:57491`). The points are the centre (0,0,0) and four rim points (±1,0,0), (0,±1,0) (static data 0x1047CCB4).
2. Take the screen bounding box of the five points. Convert it to texture coordinates of the scene target (divide by its width and height).
3. Set the 256x256 target. Bind the scene target as texture 0. Draw one triangle strip of two triangles (0x10042AF7, `:58640`; return 0x10042AFC). This copies the covered screen rectangle into the 256x256 target.
4. Copy-pass states (table 0x103540D0): alpha blend off, alpha test off, Z off, fog off, texture factor 0x80808080. Stage states (0x10354028): mirror addressing, linear min and mag filter, no mip, colour = texture.
5. Restore the scene target (0x10042B1A). Build the fan: centre colour = the element's current colour [0x1047CDBC] (0x10042B4B, `:58760`), rim colour 0x00808080 (alpha 0). Fan texture coordinates are the bounding-box coordinates times 1/255.
6. Copy the element world matrix (element +0xA0). Add element +0x194 to its translation x and y (0x10042C17..0x10042C2C, `:59056`).
7. Bind the 256x256 target. Draw a triangle fan of four triangles (0x10042CA7, `:59258`; return 0x10042CAC).
8. Fan-pass states (0x10354178): alpha blend on (SRCALPHA, INVSRCALPHA), Z test on, lighting off, specular off, fog off. Stage states (0x10354108): colour = texture x vertex x 2 (0x80 vertex colour is neutral); alpha from vertex alpha.

The sampled image stays at its screen place; the fan that shows it is drawn shifted. That shift is the visible displacement.

### F4. Distortion parameters and their DAT source

- Haze offset: sec2 op 0x32. The reference handler (switch at 0x1004E924, case at 0x10051B4B, `funcs_005.c:24102`) passes the op's second float to vtable +0x34, which stores it in element +0x194 (0x10052D70).
- Strength: the element colour [0x1047CDBC] is set at 0x100548FB (`funcs_005.c:42154`) from the colour state and alpha x fade (element +0x138 x +0x134). The DAT alpha track is sec2 op 0x2D. w34 measured centre colour 0x40808064 at the West Ronfaure bonfire.
- Size: the element matrix scale, from sec2 op 0x0F (init scale) and scale tracks.
- Life: op 0x01 life frames. Placement and attachment: the standard generator header and op 0x01 base position.

### F5. Bit-0x00100000 model classes

- Mesh class draw 0x10043320 (`funcs_004.c:61496`) calls the shared copy routine 0x10042D00 (`:59367`) at 0x1004348E (`:62147`). The copy draw is at 0x10043022 (`:60463`; return 0x10043027).
- It then draws the linked mesh twice with the 256x256 copy as texture (0x10043509, 0x1004351A, `:62369`, `:62407`; returns 0x1004350E, 0x1004351F).
- Ring class draw 0x10043720 (`:63123`) calls 0x10042D00 at 0x100438EA (`:64027`). The 0x25 class draw 0x10043590 calls it at 0x10043609 (`:62761`).
- For these classes element +0x194 is a sub-object passed to the copy routine. Its first field is the same op-0x32 offset.

### F6. Draw order

- The copy reads the scene target at the moment the element draws. Scene pixels drawn before the element are displaced. Effects drawn later in the frame are not.
- The interface is drawn into a separate menu target (host note, `d3d8.c:1339-1345`). The copy never samples the interface.
- Nameplates and floating text go into the scene target after the effects (host note, `d3d8.c:3471-3476`). Static order inference: they are not displaced.
- The element sort order among effects (by depth or by list) is not resolved statically. See Open questions.

### F7. Candidate effects (game 30261102_0)

Spell effect file = 0xAF0 + spell animation; ability file = 0x113C + animation (w6 mapping, directory names confirm). Values from this worker's scan.

| Effect | File, path | Generator | Class | Life (frames) | Haze offset | Scale | Target |
|---|---|---|---|---|---|---|---|
| Aquaveil 55 | 2855, ROM/10/63.DAT | g002 | 0x22 | 45 | 0.04 | 0.4 | self |
| Slow 56 | 2856, ROM/10/64.DAT | dis0 | 0x22 | 40 | 0.08 | 0.3 | enemy |
| Silence 59 | 2859, ROM/10/67.DAT | dis0, ds00 | 0x22 | 24, 32 | 0.30, 0.10 | 0.24, 0.46 | enemy |
| Meditate (SAM) | 4437, ROM/15/114.DAT | g002, g003 | 0x22 | 60 | 0.04 | 0.5 | self |
| Chainspell (RDM) | 4449, ROM/15/126.DAT | g002 | 0x22 | 60 | 0.04 | 0.5 | self |
| Hasso (SAM) | 4575, ROM/170/80.DAT | dis0 | 0x22 | 60 | 0.02 | 0.8 | self |
| Barfire 60 | 2860, ROM/10/68.DAT | dis0 (0x1D `mor1`) | mesh bit | 40 | 0.15 | 0.1 | self |
| Barblizzard 61 | 2861, ROM/10/69.DAT | dis0 (0x1D `dis1`) | mesh bit | 40 | 0.10 | 0.04 | self |
| Paralyze 58 | 2858, ROM/10/66.DAT | rs01, dis0 (0x0B) | mesh bit | 90, 50 | 0.06, 0.12 | 0.4, 1.2 | enemy |
| Bind 258 | 3058, ROM/12/3.DAT | ds20 (0x0B), mp00 (0x1D) | mesh bit | 100, 36 | 0.12, 0.08 | 0.5, 0.3 | enemy |
| Chakra (MNK) | 4418, ROM/15/95.DAT | g003 (0x24 `ring`) | ring bit | 40 | 0.12 | 0 (track) | self |
| West Ronfaure bonfire | DAT 200, ROM/0/120.DAT | mode/ligh/taki dis1..8 | 0x22 zone-static | 20 | - | 1.7 | night only |
| Heat Wave weather | zones 103/110/119/151/248 | weat/dryw ka01 (0x0B `dryw`) | mesh bit | 0 | - | - | weather |

- Cheapest triggers are self-targeted: Aquaveil, Barfire, Barblizzard (WHM), Chakra (MNK), Meditate and Hasso (SAM). They avoid the mob-placement failure that stopped w34 scenario D3.
- Aquaveil is already observed (w34 D1-control): the reference draws the 0x22 class on the baseline host.
- The Heat Wave mesh draws nothing in the reference (e7c3689c). That is a weather gate, not proof that the mesh class never draws.

### F8. Recomp host and the baseline profile

- The path never calls CopyRects. The host skip for scaled targets (`d3d8.c:1535-1551`) does not apply. h26 reached the same result.
- The host enlarges only render targets smaller than the back buffer and of its shape (`native_size`, `d3d8.c:1358-1378`). The 256x256 target is square and stays 256x256 in any non-square window.
- When the window is larger than the game resolution, the host enlarges the scene target. The copy samples it by normalised coordinates, so the path still works, at a higher source resolution.
- With host scene effects on, the host ends the world scene at the first blended unfogged effect draw (`d3d8.c:3486-3496`). The copy then samples a frame that already has host fog and shadows. The copy quad itself does not end the scene: its target is not large (`d3d8.c:3471-3479`).
- No host code names or patches the distortion functions (grep of `host/` and `runtime/portable/` for the addresses and "distort").
- Baseline: w34 read back fx=0, scene=0, water=0 and all 36 FX getters equal to the baseline (`artifacts/survey-485f/w34/effective-settings.json`, other host). Under that profile the observed 0x22 draws are original behaviour.

## Kuluu today

- 0x22 fan: `kuluu-render/src/distortion_pass.rs` (`DistortionPassPlugin`, registered at `kuluu-render/src/lib.rs:587`). It copies the frame, projects a five-point fan, sets centre alpha from the alpha track, rim alpha 0, vertex RGB 128/255 with a doubled modulate, and limits the capture to 255 texels per axis (`distortion_pass.rs:52-63`, `:254-260`, `:327-397`).
- Spell and ability stage events arm `ActiveDistortion` (`kuluu-render/src/particle_sim.rs:1821-1826`, `:2034`, `:3221`).
- Zone-static 0x22 is not dispatched: `kuluu-render/src/zone_particles.rs:60` uses `ParticleGeneratorDef::parse`, which declines kind 0x22 (`kuluu-next-fk50.99`).
- Bit-0x00100000 mesh, weighted-mesh and ring elements simulate but never draw (`particle_sim.rs:4455-4459`; test at `:6248`). No screen-copy mesh or ring draw exists.
- The batched 0x22 variant (generator flag 0x20000000) has no explicit handling in Kuluu. Not checked whether any shipped generator selects it.
- Draw order: Kuluu draws all fans after Bevy post-processing (`ProcessedFramePass::Distortion`, `kuluu-render/src/processed_frame_order.rs:22-43`). Every effect drawn earlier in the frame is displaced. The reference displaces only what precedes the element (F6).
- Haze offset scale: Kuluu multiplies the offset by the footprint half-extent along camera right and up (`distortion_pass.rs:282-294`, `:338-340`). The reference adds it to the element matrix translation (F3 step 6), which a row-vector S·R·T matrix does not scale. Static inference: for Slow (scale 0.3, offset 0.08), the reference shift is about 3.3 times the Kuluu shift. The fan axes may also differ (element axes or camera axes). Needs a paired trial.
- The file's retail citation `.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md` is not in the repository (w4a). This document gives canonical reference evidence for the 0x22 mechanism.

## Trial recipe (proposal; xi-trial, leased characters only)

Identity: reference pin 4cb22de, `build/reference-november`, game 30261102_0, `scripts/run-reference.py --reference-profile baseline`, 1280x720, `FFXI_DRAWLOG` on. Verify effective settings first. Kuluu: `scripts/run-client.py --graphics-profile saved` with the Reference Minimum knobs (as w34). Lease the pool pair, the reference control port and the Kuluu key-drive port. Dump the character rows before the fixture and restore them after.

Common pose: Zeruhn Mines bridge (`!pos -107.3 -1.32 18.3 172`), or any flat pose with textured ground behind the character. Camera behind the character, fixed yaw. Note the Kuluu camera distance difference (w34: about 1.4x).

| Step | GM fixture | Input | Reference capture | Kuluu capture | Decides |
|---|---|---|---|---|---|
| T1 | `!changejob WHM 99`, `!addspell 55`, `!addspell 60`, `!addspell 61` | `/ma "Aquaveil" <me>` | draw log at about 0.5 s after the effect starts (returns 0x10042AFC, 0x10042CAC; 'rt off 256x256'); frames before, peak, after | frames at the same offsets | 0x22 fan size and offset (rows R1, R2) |
| T2 | as T1 | `/ma "Barfire" <me>`, then `/ma "Barblizzard" <me>` | draw log at peak; look for return 0x10043027 then 0x1004350E or 0x1004351F | frames | whether the mesh class draws (row R3) |
| T3 | `!changejob MNK 99` | `/ja "Chakra" <me>` | draw log at peak; return 0x10043027 then a draw from inside 0x10043720 | frames | ring class (row R4) |
| T4 | `!changejob SAM 99` | `/ja "Meditate" <me>`, `/ja "Hasso" <me>` | draw log at peak | frames | 0x22 on abilities, second sample for R1, R2 |
| T5 | `!changejob RDM 99`, `!addspell 56`, `!addspell 58`, `!addspell 59`, `!addspell 258` | cast Slow, Silence, Paralyze, Bind on a natural West Ronfaure mob that renders (no `setPos`) | draw log at peak each | frames | enemy-target cases (R1, R3) |
| T6 | none | cast Aquaveil, then cast a second self effect while it is live | draw log; order of fan draw versus later effect draws | frames | draw-order row R5 |

- Take each draw log with `.go` touched repeatedly from the cast start. The 0x22 copy appears only while the element lives (24 to 60 frames at 60 Hz).
- In each draw log record the copy-quad pixel size, the fan vertex colour and the draw index relative to the other effect draws.
- For Kuluu, measure the displaced patch in frame differences. Kuluu has no draw log.
- Restore: `char_jobs`, `char_spells`, `char_stats`, `char_effects`, `char_recast`, and position columns, as w34 did.

## Proposed rows (family world-render; proposals only, not written to the scorecard)

| Id | Scenario | Mechanism | Proposed status | Reason class |
|---|---|---|---|---|
| R1 | Self-cast Aquaveil (spell 55) haze: 0x22 fan patch present for the element life at the caster | 0x22 fan draw (F3) | not-run; Kuluu draws a fan | undecided until T1 |
| R2 | 0x22 haze displacement magnitude and axes: Slow 56 or Aquaveil 55 patch shift versus reference | op-0x32 offset on element translation (F3 step 6, F4) | not-run; static inference predicts different | undecided (likely needs-fix) |
| R3 | Barfire 60 (self) and Paralyze 58 (enemy) bit-0x00100000 mesh: screen-copy mesh refraction drawn | mesh class 0x10043320 (F5) | not-run; Kuluu hides | undecided until T2/T5 |
| R4 | Chakra (MNK, self) bit-0x00100000 ring refraction drawn | ring class 0x10043720 (F5) | not-run; Kuluu hides | undecided until T3 |
| R5 | Effects drawn after a distortion element in the same frame are not displaced | sampling at element draw time (F6) | not-run | undecided |

Existing rows stay as recorded: gate brazier by day (matched), night bonfire (different, needs-fix `kuluu-next-fk50.99`), Heat Wave (matched).

## Open questions

1. Does the reference element list draw distortion elements in depth order with other effects, or in a fixed late slot? The +0x30 tags (1 for 0x22, 4 for the mesh class) are kind tags, not pass numbers (0x10051B1A uses tag 9 the same way). The draw loop that calls vtable +0x48 through 0x10046070 was not traced.
2. Is the element matrix at +0xA0 camera-facing for 0x22 elements, or in the element's own axes? This decides the fan axes and whether the offset follows the camera.
3. Does any shipped generator set flag 0x20000000 with a 0x22 link (batched variant 0x10043110)? A data scan of the generator header flags can answer it.
4. Why does the gate brazier `fid1` draw no 0x22 by day (w34 D1)? A time track, distance cull or emission gate is not identified.
5. The mesh class draws its mesh twice (0x10043509, 0x1004351A). The two passes' states are not decoded.
6. The ability file mapping (0x113C + animation) is inference-grade. Confirm Chakra, Meditate and Hasso by the observed draw log in T3/T4.
