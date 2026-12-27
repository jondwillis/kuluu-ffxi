# Particle camera ring, velocity rotation, rotation shift, draw alpha and billboard orientation

Beads: kuluu-next-dwfc.4.9 and kuluu-next-dwfc.4.10 (implement-3471-w39, 2026-12-20).

## Evidence identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (`build/game-installs/30261102_0`).
- Static read of the instruction comments in `reference/xi-on-anything/generated/all/funcs_005.c` and `funcs_007.c`, and of tables in `generated/FFXiMain.unpacked.dll`.
  Tooling: `build/implement-3471-w31/asm.py` (address-range reader) and the op tables `cr_table.txt` (creation, table 0x1005247C) and `pf_table.txt` (per-frame, table 0x1004E03C).
- Shipped-data census over every generator chunk of the install (335703 chunks).
  Scripts and output: `build/implement-3471-w39/census49.py`, `census49.json`, `census3b.py`, `census3b.json`, `find_gen.py`.
- Kuluu read at `97c20cc3c`: `kuluu-render-effects/src/particle_sim.rs` and `ffxi-dat/src/particle_gen.rs`.
- No client was launched. Paired rows that already exist are cited where they bear on a rule.

## Conventions

- Op word: opcode = low byte; record size = ((word >> 8) & 0x1F) dwords; slot = (word >> 13) & 0x3F. Payload offsets below start after the op word.
- Matrices are row-major and act on row vectors, as the math object at [0x1047E12C] does (base vtable 0x1032D368).
  Its entries used here: +0x24 multiply (out = A x B), +0x50 transform point, +0x18 invert in place, +0x58 Euler, +0x6C Euler (other order), +0x60/+0x64/+0x68 rotation about X/Y/Z, +0x3C cross product, +0x9C normalize, +0x94 length, +0xB4 transpose.
- Euler +0x58 (x, y, z) builds Rz(z) x Ry(y) x Rx(x). In column-vector terms this is Rx(x)·Ry(y)·Rz(z) with standard right-handed matrices, which is glam `EulerRot::XYZ` at positive angles.
- Euler +0x6C builds Rx x Ry x Rz, which is glam `EulerRot::ZYX` at positive angles.
- Camera matrices are refreshed by 0x1006A180 from the D3D view transform. Offsets from [0x1047D158]:
  - +0xB50 view V; +0xB90 V with translation cleared (the view rotation).
  - +0xD10: V with row 1 and column 1 replaced by the Y axis. It keeps the camera heading part.
  - +0xD50: V with rows 0 and 2 replaced by the X and Z axes. It keeps only the view image of world Y.
  - +0xC10 = D10 x D50. +0xBD0, +0xC50, +0xC90, +0xCD0 are transposes.
- Element fields: +0x54 local position, +0x60 local matrix, +0xA0 draw matrix, +0xE0..+0xE8 Euler angles, +0xEC..+0xF4 scale, +0xF8 RGBA colour dword, +0x10C setup dword, +0x134 and +0x138 alpha factors, +0x188 view-space position.
- Generator fields: +0x9C element counter, +0xA4 frame matrix pointer, +0x78 position scale, +0x90 attach scale.

## Setup dword (element +0x10C) and the billboard field

- Creation op 0x01 (handler 0x10050D26) copies payload dword 0 into element +0x10C at 0x100513AD.
- Width: one u32. The low u16 holds the billboard and draw-basis bits; the high u16 holds render-state bits. Kuluu reads the same u16 at payload +0 (`ffxi-dat/src/particle_gen.rs`, op 0x01 arm).
- BillBoardType = (dword >> 6) & 7, read by the billboard builder 0x10045190. Only 1, 2 and 3 have a rule; 0 and 4..7 add no basis. Shipped: t0 300352, t3 30379, t1 4913, t2 58; t4..t7 none.

Other bits in the low u16, by their consumer:

| Bit | Consumer | Rule |
| --- | --- | --- |
| 0x0001 | draw 0x10045D40, builder 0x10045190 | With no type bits (0x1C0) and not 0x0C: screen basis. With type 1 or 2: streak basis. |
| 0x0002 | local matrix 0x10044D40 | Scale after rotation (R x S) instead of S x R. |
| 0x0004 + 0x0008 | view position 0x10044F10, draw 0x10045D40 | Camera-space element: view position = local position; draw = local matrix x diag(1, -1, 1). |
| 0x0004 alone | draw 0x10045D40 | Draw translation = local position; basis = local matrix x selected view basis. |
| 0x0008 alone | basis select 0x10045C50 | Selected view basis = identity. |
| 0x0200 | local matrix 0x10044D40 | Euler order +0x6C (glam ZYX) instead of +0x58 (glam XYZ). |
| 0x2000, 0x4000 | basis select 0x10045C50 | 0x2000 picks +0xD10; 0x4000 picks +0xD50; both pick +0xC10. |
| dword 0x20000 | draw 0x10045D40 | When none of 0x04, 0x2000, 0x4000 is set: draw = local matrix at the view position, no view basis. |

## Element matrices per update

The element tick wrappers 0x10045A40 and 0x10045BB0 run in this order:

1. Save the local position.
2. Age and run section 3 (0x10044AE0).
3. Refresh the view position (0x10044F10).
4. If +0x138 is 0: set it to 1.0 and stop (no matrix this update).
5. Else build the local matrix (0x10044D40), then the billboard basis (0x10045190) with the saved position.

Local matrix (0x10044D40):

- S = element scale, times the generator size scale when the owner generator has an attach selector.
- R = Euler(+0xE0..+0xE8), order chosen by bit 0x200.
- Local matrix = S x R, or R x S with bit 0x02. In column terms: scale, then rotate; or rotate, then scale.

Billboard builder (0x10045190). The basis B multiplies the local matrix on the right, so the element's own scale and Euler apply first:

- Type 3, aim (0x1004520B..0x10045302):
  1. Eye = camera position (object from 0x10015250, +0x44) moved into frame-local space by the inverse of the full frame matrix (scale included).
  2. d = eye - element local position (not multiplied by position scale).
  3. B = Rz(atan2(d.y, |d.xz|)) x Ry(-atan2(d.z, d.x)). This maps local +X onto d.
- Types 1 and 2, movement. m = this update's displacement:
  - Generator attach kinds 3 and 6: both positions go through position scale and frame. The world difference is rotated back by the inverse frame rotation (0x10045307..0x10045528).
  - Other kinds: current local position - saved local position (0x100456E0).
- Types 1 and 2 without bit 0x01: B = Rz(atan2(m.y, |m.xz|)) x Ry(-atan2(m.z, m.x)). Type 2 skips the Rz factor. Local +X maps onto m (onto its horizontal part for type 2); zero movement gives identity.
- Types 1 and 2 with bit 0x01, streak (0x10045534..0x100455F7):
  - Row 0 = normalize(m); row 1 = normalize(m x c); row 2 = (0, 0, 1) x row 0.
  - c is the point (0, 0, -1) transformed by a matrix that depends on the generator attach kind:
    - Kinds 1..13 and 16 and up, except 20: inverse(frame rotation x view rotation +0xB90). There is no translation, so c is the toward-camera view axis in frame-local space.
    - Kinds 3 and 6: inverse(V +0xB50 x frame rotation). V's translation is included.
    - Kinds 0, 14, 15 and 20: +0xC10, whose translation row comes from V.
  - On the first path the quad's X runs along the motion, and its Y is perpendicular to both the motion and the view axis. The translated paths make c depend on the camera position; that is read as written and not yet observed.
  - Row 2 does not affect a flat XY quad.

Draw matrix (0x10045D40, called from the draw method 0x10046070):

- Bit 0x01 with no type bits, or 0x04 + 0x08: view-space draw at the view position. Screen: local matrix x Rx(pi). Camera-space: local matrix x diag(1, -1, 1).
- Otherwise the basis D comes from 0x10045C50 (bits 0x08, 0x2000, 0x4000; default +0xB90):
  - Bit 0x04: local matrix x D, translation = local position.
  - Else dword bit 0x20000: local matrix at the view position.
  - Else with 0x2000 or 0x4000, or with no frame: local matrix x D at the view position.
  - Else: local matrix x frame rotation x D at the view position. This is a world-fixed orientation.

Shipped draw classes (census49 `draw_class`, one generator per class shown):

- Screen: 176831 (`ROM/0/0.DAT syst/effe/hit1/g010`).
- World-fixed: 105463.
- Type 3 aim: 30379 (`ROM9/0/9.DAT f_en/weat/suny/sun0`).
- Basis 0x4000: 11944 (`ROM9/0/12.DAT f_mo/effe/otak/sbb2`).
- Type 1 movement: 2726 (`ROM9/0/8.DAT f_ke/weat/clod/fis1/b001`).
- Type 1 streak: 2112 (`ROM9/0/20.DAT d_pi/effe/iccl/tps1`; crit flash `ROM/0/0.DAT syst/effe/hit1/g140`, dword 0x800041).
- Camera-space: 2383. Basis 0x2000: 41 (`ROM/160/44.DAT m_ty/g001`).
- Type 2 movement: 20 (`ROM9/0/13.DAT f_ma/effe/sakn/lg11`). Type 2 streak: 29 (`ROM/272/92.DAT snd_/eki1`).
- Identity basis 0x08: 2 (`ROM/267/96.DAT jk2_/sit1`). Dword 0x20000: 4 (`ROM/16/1.DAT sizi/g010`).

## Orientation by setup word

Static read of the 2026-11-02 build (`30261102_0`), checked against recorded draw-log matrices, 2026-12-26.
"Type" is the BillBoardType field (0x01C0). The first row that applies decides. The element's own scale and rotation apply first.

| Word | Orientation | Shipped (all link kinds) |
| --- | --- | --- |
| 0x0004 and 0x0008 both set | camera-space: the element's axes are the screen's | see "Shipped draw classes" |
| 0x0001 without a type, any 0x2000/0x4000/0x0008 | turned to the camera in full | 0x4001: 20 batched sheets, 905 single sheets, 416 static meshes |
| dword 0x20000 without 0x0004 | the element's axes are the screen's; no generator frame | see "Shipped draw classes" |
| 0x0008 | the element's axes are the screen's, after the generator frame | 2 static meshes |
| 0x4000 | X on camera right, Z back at the viewer, Y stays world vertical: turned about the vertical only, sheared under pitch | 0x4000: 1 batched sheet, 4623 single sheets, 7092 static meshes |
| 0x2000 | world X and Z as the camera heading sees them, Y on screen vertical | 36 static meshes, 5 sheets |
| 0x6000 | the 0x2000 rule for X and Z, world vertical for Y | none in the scan |
| none of these | fixed in the world, turned by the generator frame | most static meshes, 50 batched sheets |

A type of 1, 2 or 3 adds its own basis before the row's basis, and 0x0001 then no longer selects the screen.

Batching (generator flag 0x20000000) does not change the rule. The common draw step sets the element's draw matrix as the world transform for every class.
The batched draw reads that transform back and turns each sub-quad's corners by its 3x3 part. Only the translation comes from the sub-particle.
It then draws the finished vertices with an identity world transform. `docs/weather-flake-drift-observations-20261129.json` traced the same steps live.

Recorded matrices in view space (x right, y up, z back at the viewer; DAT Y points down).
The recorded projection has -1 in its w term, so the view looks along its negative z:

| Generator | Word | Camera pitch | Rows X, Y, Z of the draw matrix |
| --- | --- | --- | --- |
| Xarcabard [S] `fir1`, single | 0x4001 | 17.9 degrees | (0.287, 0, 0), (0, -0.546, 0), (0, 0, -0.404) |
| Xarcabard [S] `fir1`, single | 0x4001 | level | (0.133, 0, 0), (0, -0.331, 0), (0, 0, -0.24) |
| Western Altepa `in10`, single | 0x4000 | 17.9 degrees | (0.924, 0, 0), (0, -1.142, 0.369), (0, 0, 0.4) |
| Home point crystal `nak0`, authored turn y +30 degrees | 0x4000 | 26.6 degrees down | (0.866, 0, -0.5), (0, -0.894, -0.447), (0.5, 0, 0.866) |
| Home point crystal `nak1`, authored turn y +150 degrees | 0x4000 | 26.6 degrees down | (-0.866, 0, -0.5), (0, -0.894, -0.447), (0.5, 0, -0.866) |
| Cloud band `wsm7`, authored turn x +90 degrees, scale (80, 20, 60) | 0x4000 | 20.6 degrees down | (80, 0, 0), (0, 0, 20), (0, 56.2, 21.1) |
| Planar Rift `sin0`, first of four elements | 0x4000 | 20.6 degrees down | (0.074, 0, 0), (0, -0.2, -0.075), (0, 0, 0.074) |

`fir1` has no tilt at either pitch. The `in10` Y row is 1.2 times the view image of world Y (0, -0.951, 0.308), and X and Z stay on the view axes.

Sign of local Z for word 0x4000, checked again on 2026-12-26. Every stored draw log was searched for draws with this sheared basis.
26 different draws from 6 effects were found. All of them mirror the element, which only local Z back at the viewer gives with positive scales.
The generators of 21 of them were identified by mesh, scale and colour, and hold word 0x4000.
The other 5 were not traced to a generator: 4 of a flat Barfire sheet, and 1 drawn at the `in10` position.
`nak0`, `nak1` and `wsm7` also fix the sign without the mirror test: the opposite sign needs the opposite authored turn.
No log holds a draw with word 0x0008 or dword 0x20000. For these two the rule is a static read.
Word 0x0008 multiplies the element by a constant identity matrix, and dword 0x20000 copies the element matrix unchanged.
Both write the matrix that the 0x4000 draws above were recorded from, and the common draw step reads it as a view-space matrix.

Under these three bases local Z moves a vertex in depth only, so its sign shows only through perspective and depth order.
Of the 7092 static meshes with 0x4000, 4197 are flat in depth, 978 are symmetric, 1581 are not, and 336 have no mesh in their own file.
The count for 676 of them uses the bounding box of the mesh.
The clearest stored pair is the Leviathan arrival swirl (`lev_/ras0`, `lev_/ras1`, mesh `hyun`, a three-band helix).
Its near bands fall from upper left to lower right in the reference, and rose to the upper right in Kuluu while local Z ran away from the viewer.

Corrections to earlier readings of the same logs:

- `fir1` to `fir9` in zone 137 are not batched (generator flags 0x00001000).
- The unrotated matrix once given for `in10` belongs to actor ground shadows: another position, scale, colour and draw path.

Quad edges of batched sheets, Jugner Forest in forced rain, 2026-12-26 (reference build with draw logging, pin 4cb22de1, 30 FPS).
The finished corners were turned back to DAT world axes. The camera yaw also changed between captures.

| Generator | Word | Camera 60 degrees down | 44 degrees up | Level |
| --- | --- | --- | --- | --- |
| rain curtain `~1ra`, 150 quads | 0x0004 | (2.38, 0, 0), (0, 7.87, 0) | (2.38, 0, 0), (0, 7.88, 0) | (2.38, 0, 0), (0, 7.87, 0) |
| rain splash `~1h0` to `~1h5`, 100 quads | 0x0000 | (0.33, 0, 0), (0, 0, 0.33) | (0.24, 0, 0), (0, 0, 0.24) | (0.24, 0, 0), (0, 0, 0.24) |

Both stay fixed in the world: the curtain upright along world X, the splash flat on the ground. The corners of a quad do not share one view depth.
Off-axis parts are at most 0.01. A pitch of 18 degrees was not reached.
The batch is identified by its quad count, scale and rotation; the log holds no generator name. The six splash generators are alike.
A third batch of 10 quads in the same frames faces the screen at each pitch. Its word was not read.

No draw log holds a batched 0x4001 element. All 20 are the Torch Stand glows of Castle Oztroja (`hi`, `hi2`), which run only from a routine.
An entity animation packet started routine `eva1` of Torch Stand 17396183. `kem`, `hs` and `fg` then had live elements.
`hi` ran with no live element in about 24 census samples, and 4 draw logs hold no batched draw. The cause is not known.

## Creation 0x1F camera ring (handler 0x10052081)

Record: 12 dwords in all 66760 shipped records. Payload layout:

| Offset | Type | Field |
| --- | --- | --- |
| +0x00 | f32 | radius variance, unsigned draw in [0, v) (0x1006BF80) |
| +0x04 | f32 | radius base |
| +0x08..+0x10 | f32 x3 | ring scale x, y, z |
| +0x14 | f32 | outer turn about Z |
| +0x18 | f32 | outer turn about Y |
| +0x1C | f32 | tilt base |
| +0x20 | f32 | tilt variance, signed draw in (-v, v) (0x1006BFD0) |
| +0x24 | u32 | flags; bit 0 = camera |
| +0x28 | i16 | step count k; 0 = random azimuth |

Rule:

1. Tilt A = base + signed draw, wrapped once into [-pi, pi].
2. Azimuth B: with k != 0, B = 2pi x (c mod (k+1)) / (k+1) - pi. Here c is generator +0x9C. With k = 0, B = a signed draw of pi.
   - Op 0x01 increments the counter for each element before later ops run (0x10051506..0x1005150F). It is reset to 0 when the generator starts (for example 0x10053247).
   - So element N (counting from 0) uses c = N + 1. The 0x3B multiplier uses the same value. Shipped: op 0x01 precedes 0x1F in all records.
3. Ring = Rz(A) x Ry(B) x diag(scale) x Rz(outer Z) x Ry(outer Y).
4. Camera, only when flag bit 0 is set and the element has a frame from 0x100473F0:
   - Ring = Ring x inverse(frame matrix with translation cleared x view rotation +0xB90).
   - The ring is thus authored in view axes and lands in frame-local axes. The frame's scale is kept in the inverse.
   - With the flag but no frame, the ring stays in local axes.
5. If generator +0x90 is nonzero, ring element m00 is divided by it.
   - +0x90 is the attach scale that the frame refresh 0x10053E60 also copies into position scale x.
   - So the ring's x offset is pre-divided by that scale.
6. Offset = (base + unsigned draw, 0, 0) x Ring, added to element local position.

Shipped: 8229 camera, 58531 not; 29278 stepped, 37482 random.

Examples:
- Camera, stepped: `ROM9/0/59.DAT seka/jyuq/sm01` (r 0.33 + 0.03, 5 steps).
- Camera, random: `ROM9/0/14.DAT f_ka/effe/hyou/hpp2`.
- Stepped, no camera: `ROM9/0/9.DAT f_en/door/has0/nm04` (r 3.1, 3 steps).

## Section 3 0x2F velocity rotation (handler 0x1004C48F)

- Reads its own slot (3 floats), takes the length L (+0x94), builds Euler +0x58 from element +0xE0..+0xE8, and writes (L, 0, 0) x Euler into slot words 0..2.
- The Euler order is always the default; bit 0x200 is not consulted. So, without 0x200 and 0x02, the velocity points along the element's drawn local +X.
- It writes nothing else. In particular the element rotation is unchanged: 0x2F has no rotation side effect.
- Shipped: 234 generators.
  - The slot always equals the sec3 0x02 slot, and 0x2F always comes after sec3 0x02. So an update integrates the direction set by the previous update; the first update uses the authored velocity.
  - 66 of the 234 are type 1 movement billboards (`ROM9/0/8.DAT f_ke/weat/clod/fis1/d000`).
  - 48 have nonzero x and y/z rotation (`ROM/0/0.DAT syst/effe/hit6/g062`).
- Creation 0x08 adds its relative velocity into the slot its own op word names (0x10052334..0x1005237A). When that equals the 0x02 slot, L is the length of the vector sum.

## Creation 0x3B rotation shift (handler 0x1005035B)

- For each axis: angle = fmod(angle + c x increment, 2pi) - pi, with c = generator +0x9C as above. fmod keeps the dividend's sign.
- The handler always runs the minus-pi shift, also for a zero payload.
- Equivalence: shifting all three Euler angles by pi gives the same matrix as negating the middle angle (y), for both Euler orders. So the shift equals a y flip of every matrix built from the angles: local matrix, 0x2F, and child clone frames.
- The equivalence fails when a later op replaces one axis outright:
  - sec3 0x12, 0x13, 0x14 (rotation tracks, 0x1004BA98..0x1004BB0B): angle = track sample.
  - sec3 0x59 (0x1004AF85): z = fmod(depth key x a + b, 2pi) - pi.
  - Additive writers such as sec3 0x56 keep the shift.
  - A child that copies its anchor's angles (0x47) copies the shifted values.
- Shipped: 61128 generators. With a later replacing writer: 0x14 178, 0x12 84, 0x13 46, 0x59 4. With 0x47: 51.
- Examples: `ROM9/0/59.DAT seka/jyuq/sm01`; with a track: `ROM/95/71.DAT stop/pal0` (0x14), `ROM8/0/41.DAT shn_/el02` (0x12).

## Element draw alpha (draw method 0x10046070)

- Draw colour = 0x1003E330(colour dword +0xF8, f), with f = +0x138 x +0x134.
  - If f >= 1.0 the dword is unchanged.
  - Else alpha byte = truncate(alpha x f), and 0 when the product is negative. RGB is unchanged.
- +0x138:
  - The section 3 interpreter resets it to 1.0 every update (0x1004A9B3).
  - Fade ops multiply it: sec3 0x2E distance fade via 0x1004E410, and the band and track fades at 0x1004B01A, 0x1004B0C7, 0x1004B109. Some ops set it to 0.
  - At 0 the tick wrapper skips the matrices and restores 1.0.
- +0x134 is 1.0 from element construction (0x10044932).
  - Its only writer is 0x10044800, which stores byte / 255. It is reached through 0x10188330 from 0x100ACD30 with byte 0 or 255.
  - So it is a show/hide switch for one effect resolved by name, not a fade.
- No life-based fade exists. The alpha changes only through the colour dword (0x16 setup and colour ops) and the factors above.

## Kuluu comparison (97c20cc3c)

| Contract | Kuluu | Class |
| --- | --- | --- |
| 0x1F payload layout, radius, tilt, outer turn, scale | `SphericalPositionVarianceFull` parse and `offset` (`ffxi-dat/src/particle_gen.rs`) | matches |
| 0x1F stepped azimuth uses c = N + 1 (shared with 0x3B) | `emit` uses `elements_emitted` before the increment (N) | needs-fix, kuluu-next-dwfc.4.29 |
| 0x1F camera chain inverse(frame x view rotation) | `emit` camera branch (`dat_frame_rotation`, `actor_rot`, `cam_view`) | matches for rotation; frame scale in the inverse not modelled; undecided |
| 0x1F camera only with a frame | applied whenever the flag is set | undecided: frame presence of unattached zone generators not traced |
| 0x1F m00 / attach scale | not modelled (`position_fit` link to +0x90 untraced) | undecided |
| 0x1F camera one sync behind | `sync_particle_meshes` sets `cam_view` after tick | undecided: order of camera task 0x1006B480 against generator updates not traced |
| 0x2F no rotation side effect | `advance_generator` sets `vel_rot`, leaves `rotation` | matches |
| 0x2F direction = Euler(+angles) x (L, 0, 0), from the next update | `velocity_rotation` negated angles, same update; L = sum of magnitudes | needs-fix, kuluu-next-dwfc.4.30 |
| 0x2F on movement billboards | `rebuild_mesh` reads unrotated `p.vel` | needs-fix, kuluu-next-dwfc.4.30 |
| 0x3B counter multiplier c = N + 1 | `emit` multiplier | matches |
| 0x3B minus-pi shift as a y flip | `negate_rotation_y` render flag | matches without replacing writers; needs-fix with them, kuluu-next-dwfc.4.31 |
| 0x0A wrap to [-pi, pi] | omitted | matches visibly: angles feed only trigonometric use |
| Draw alpha: colour alpha x min(1, +0x138 x +0x134), no life fade | `particle_draw` alpha, distance fade in `rebuild_mesh` | matches; Kuluu's comment that +0x134 is never written is inaccurate (show/hide switch) |
| Billboard field: u16 at op 0x01 payload +0 | `ParticleBillboard::from_flags` | matches |
| Type 3 aim: local +X onto eye - position, applied after own Euler | `axial_camera_rotation` (numerically equal basis) | matches; frame-local eye uses the entity frame, not the attach frame; undecided |
| Basis 0x4000 (+0xD50), no frame rotation | `xz_billboard_basis` | X and Y match (kuluu-next-fk50.22); local Z pointed away from the viewer, now corrected in code; the stored Leviathan pair shows the old sign was wrong; no paired check of the corrected build yet |
| 0x4001 draws as screen, batched or not | `ParticleBillboard::from_flags` tests 0x0001 before 0x4000 | code follows the rule; no paired check of a batched one yet |
| Batched sheet with neither 0x0001 nor a type nor a basis bit: world-fixed quads | `particle_orientation` | code follows the rule; no paired check yet |
| Screen: local matrix x Rx(pi) in view space | `rebuild_mesh` screen branch | matches in the paired hit1 g010 row; sign of x and z angles under the basis flip not pinned; undecided |
| Euler order bit 0x200 | not read; always XYZ | needs-fix, kuluu-next-dwfc.4.32 |
| Scale order bit 0x02 | not read; always S then R | needs-fix, kuluu-next-dwfc.4.32 |
| Movement basis maps +X onto m | `movement_orientation` applies yaw and pitch in the reverse order; +X misses m when m has both a vertical and a non-X horizontal part | needs-fix, kuluu-next-dwfc.4.33 |
| Movement source = displacement over the update | velocity (`frame_rot * p.vel`) | needs-fix, kuluu-next-dwfc.4.33 |
| Streak basis for type 1/2 with 0x01 | treated as plain movement | needs-fix, kuluu-next-dwfc.4.33 |
| Type 2 = yaw only | `MovementHorizontal` zeroes y | matches |
| Basis 0x2000 (+0xD10), 0x08 identity, dword 0x20000, 0x4000 with type 1/2/3 | not read | needs-fix, kuluu-next-dwfc.4.34 |
| Camera-space 0x0C | element projection path (docs/camera-space-distortion-observations-20261220.json) | not reviewed here |

Paired rows that already exist: `combat` "Player normal melee hit spark (hit1 g010)" matched (screen class). `combat` "Melee critical hit flash on the target (hi14 g140)" is different/needs-fix; its generator `syst/effe/hit1/g140` is a type 1 streak, so kuluu-next-dwfc.4.33 applies to it.
