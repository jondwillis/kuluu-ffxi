# Zone placement LOD, placement matrix, zone stage chain and element fog bit: static research

Beads: `kuluu-next-dwfc.8.1` (LOD band and placement matrix), `kuluu-next-dwfc.8.2` (stage chain, element fog bit, cull winding).
Author: survey-485f-h77, 2026-12-02. Static research only. No client launch, no live trial.
Companion: `docs/zone-render-gap-research-20261202.md` (survey-e1c4-zz70). This file adds the stage chain, the fog bit source, the draw-distance relation and the matrix order. It does not repeat the DAT surveys there.

## Identity

- Host MacBookPro.lan. Kuluu `main` at `e8937912`.
- Reference pin `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` (clean). Game `30261102_0`.
- `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Generated tree: `build/reference-november/generated/all/` (`build.json` build `2026-11-02`, game `build/game-installs/30261102_0`).
  Unpacked image `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Files read: `funcs_026.c`, `funcs_027.c` (zone renderer), `funcs_004.c`, `funcs_005.c` (generator elements), `funcs_001.c`, `funcs_029.c` (config, draw distance).
- Constants and jump tables come from the unpacked image. Generated C was read as evidence. No code was copied into Kuluu.
- Identity note: `reference/xi-on-anything/generated/` currently holds an older tree (unpacked SHA256 `5c6c462b…`) with different VAs.
  All VAs below, in the Bead text and in the companion file match the November tree. Use that tree to check them.
- VAs are locators in this build only. Kuluu must not depend on them.

## Draw path selection

- The zone frame routine `0x1017cae0` draws every chunk through `0x1017df90` when scene +0x3949c is 0 or 1. It uses `0x1017f3f0` only when the value is 2 (`0x1017d90d`-`0x1017d92d`).
- Writers of scene +0x3949c store 0 (`0x10179493`, `0x1017989c`, `0x1017a7a4`), 1 (`0x101798d7`, device capability), or a copy of +0x394a0 (`0x1017a774`). +0x394a0 is itself a copy of +0x3949c (`0x1017a2b4`).
- So `0x1017df90` is the live path in this build. `0x1017f3f0` is a dormant twin with the same LOD and state rules. Both are cited below.

## dwfc.8.1 findings

### AC1. Band compare, threshold source and units

1. Thresholds are built at zone load in `0x1017aa00`. Placement records start at MZB +0x20 with stride 0x64. Names are XORed with 0x55 when the version is 0x1b or more (`0x1017ae46`-`0x1017ae5a`).
2. `0x1017b708`-`0x1017b741` stores squared world-unit values per instance:
   - instance +0xc8 = (record +0x38)².
   - instance +0xcc = (max(record +0x38, record +0x3c))². The compare is at `0x1017b71a`.
   - instance +0xd0 = (record +0x40)².
3. Record +0x46 bit 0 goes to instance +0xb ("uses LOD rendering"). Translation, rotation and scale go to instance +0x1c, +0x28 and +0x34 (`0x1017ae70`-`0x1017aee4`).
4. Distance per frame in `0x1017df90`:
   - Unparented: d² = |instance +0x1c..+0x24 − scene +0x390f0..+0x390f8|² (`0x1017e0ad`-`0x1017e0ec`).
   - Parented: the translation is first transformed by the parent matrix (`0x1017dfd3`-`0x1017e06a`).
5. Scene +0x390f0 is the camera eye. `0x1017d6a0`-`0x1017d6b0` copies it from camera object +0x44 each frame. Camera +0x50 = +0x44 + view direction (`0x10021430`-`0x1002145d`).
6. Band pick `0x1017e132`-`0x1017e169` (twin `0x1017f5ae`-`0x1017f5f3`):
   - d² > instance +0xcc selects slot +0x10 (low).
   - else d² > instance +0xc8 selects slot +0x14 (mid).
   - else slot +0x18 (high).
   - An empty slot skips the draw (`0x1017e16c`-`0x1017e172`).
7. Equality stays in the nearer band. There is no hysteresis and no per-frame state.

### AC1. Placement matrix build order

1. `0x1017aa00` builds the forward matrix with the 4×4 multiply `0x1016d630` (out = a × b, row vectors):
   - identity × S(scale) at `0x1017af5e`-`0x1017b010`.
   - × Rx(rotation.x) from `0x1017b01a`. × Ry(rotation.y) near `0x1017b0f0`-`0x1017b1a0`. × Rz(rotation.z) near `0x1017b240`-`0x1017b2f0`.
   - × T(translation) at `0x1017b43b`. The result goes to instance +0x40.
2. Row-vector product S·Rx·Ry·Rz·T. In column form this is T·Rz·Ry·Rx·S.
3. The inverse T(−t)·Rz(−z)·Ry(−y)·Rx(−x)·S(1/s) goes to instance +0x80 (`0x1017b4ec`-`0x1017b6f3`). A zero scale component becomes 1 in the inverse.

### AC2. Draw-distance setting and band thresholds

1. Per frame, `0x1017d4fe`-`0x1017d528` sets scene +0x39420 = `0x1018cec0(0)` (draw distance), +0x39424 = its square, +0x39428 = `0x1018a880(0)` (scale, not squared).
2. `0x1018a880` gives the world draw-distance scale:
   - s = 1.0. If the zone distance is above 500.0 (`0x10337920`) and global `0x10457c0c` is not 1.0, s = 0.5 (`0x1032aa08`).
   - s ×= global `0x10457c68`. Area +0x1d4 > 0 is a floor; < 0 is a ceiling of |value|.
3. Config switch `0x101abc20` case id 62 (Clipping Plane) at `0x101abd9c`-`0x101abdf2`:
   - v = (value + 25) × 0.02 (`0x1032df58` = 25.0, `0x1032c7b4` = 0.02).
   - `0x10457c0c` and `0x10457c1c` = 0.5 when v < 0.99 (`0x1032b3cc`), else 1.0. `0x10457c68` and `0x10457c58` = v.
   - Jump table `0x101abe80`, byte index `0x101abeb8` (id − 9). Defaults 1.0 at `0x10017905`-`0x1001793e`.
4. The setting scales only the far cull and the global draw distance:
   - Instance +0xb set: cull when d² > scene +0x39428 × instance +0xd0 (`0x1017e070`-`0x1017e084`, `0x1017e0f0`-`0x1017e102`).
   - Otherwise: cull when d² > scene +0x39424.
5. Conclusion: the draw-distance setting does not scale the band thresholds +0xc8 and +0xcc.
6. Host additions (not original): `host/host64.c` `--lod near` forces the near slot. `--draw-distance` patches the scale globals. Baseline is `--lod game`, `--draw-distance 1x1`.

### AC4. Kuluu contracts

| Contract | Kuluu | Result |
| --- | --- | --- |
| Threshold source and squaring | `ffxi-dat/src/mzb.rs` `MmbLodThresholds::from_placement`: near², max(near, mid)², far² from record +0x38/+0x3c/+0x40 | Confirmed |
| Band pick | `MmbLodThresholds::select`: d² ≤ mid² then d² ≤ near² → High, else Medium; else Low | Confirmed (equality to nearer band) |
| Distance input | `dat_mzb.rs:3276` `select_zone_mmb_lod`: LOD entity translation (placement translation via `placement_bevy_transform`) to `ZoneViewCamera` eye, squared | Confirmed |
| No setting scale on bands | `select` takes no scale | Confirmed |
| No hysteresis | Stateless per frame | Confirmed |
| Matrix order | `dat_mzb.rs:1973` `placement_bevy_transform`: scale, then `EulerRot::XYZEx` (Rx, Ry, Rz extrinsic), then translation | Confirmed |
| Far cull scale | `beyond_lod_far_cull(d², far², draw_scale)` with `draw_scale = settings × clipping` | Out of scope. Owned by `kuluu-next-1gn1.2`. Note: Kuluu has no 0.5 halving for zone distance > 500 and no area +0x1d4 clamp. |

No needs-fix Bead for `dwfc.8.1`.

### AC3. Open: paired band-switch observation

Static evidence cannot close AC3. Use the recipe in `docs/zone-render-gap-research-20261202.md` item 2, with these settings:

- Zone: West Ronfaure (zone 100). Start `!pos -433 -46 349 100`.
- Placement: `_ron_w10_m` at (-430.0, -49.8, 366.0), near/mid/far 30/50/160, siblings h/m/l. First-submesh strip counts 881 (h), 749 (m), 38 (l).
- Reference: launcher baseline profile, `--lod game`, `--draw-distance 1x1`, Config Clipping Plane at maximum (v = 1.0). Draw log on.
- Kuluu: baseline profile, `--graphics-profile saved` with matched settings, draw distance scale 1.0, clipping 1.0.
- Pose: default camera distance, camera behind the character, facing the tree. Step back in 1-yalm steps.
- Measure the eye distance, not the character distance. Expected switches at eye distance 30 (h→m) and 50 (m→l).
- Eye check: at eye distance about 31, rotate the camera 180° around the character. The band must change with rotation alone.

## dwfc.8.2 findings

### AC1. Zone stage chain colour op and gain

The frame routine `0x1017cae0` records one state block (CreateStateBlock / Begin / End, `0x1017cbc0`-`0x1017cbeb`) and applies it on later frames (`0x1017cfa1`-`0x1017cfcd`).
Values were read with ebx = 0 (`0x1017caf1`) and edi = 1 (`0x1017cb07`).

| State | Stage | Value | VA |
| --- | --- | --- | --- |
| COLOROP | 0 | 5 MODULATE2X | `0x1017cec2`-`0x1017ced2` |
| COLORARG1 | 0 | 2 TEXTURE | `0x1017cede`-`0x1017cee9` |
| COLORARG2 | 0 | 1 CURRENT (diffuse at stage 0) | `0x1017cef5`-`0x1017ceff` |
| ALPHAOP | 0 | 6 MODULATE4X | `0x1017cf0b`-`0x1017cf16` |
| ALPHAARG1 | 0 | 2 TEXTURE | `0x1017cf22`-`0x1017cf2d` |
| ALPHAARG2 | 0 | 1 CURRENT | `0x1017cf39`-`0x1017cf43` |
| ALPHAOP, COLOROP | 1, 2 | 1 DISABLE | `0x1017cf4f`-`0x1017cf9b` |
| ADDRESSU, ADDRESSV | 0, 1, 2 | 1 WRAP | `0x1017ce42`-`0x1017cebc` |
| TEXCOORDINDEX | 0-7 | stage number | `0x1017cca9`-`0x1017cd59` |
| MAGFILTER / MINFILTER | 0, 1, 2 | 2 LINEAR / 1 POINT | `0x1017cc20`-`0x1017cc9d` |
| LIGHTING | – | 1 | `0x1017cde7`-`0x1017cdf3` |
| SHADEMODE | – | 2 GOURAUD | `0x1017cdff`-`0x1017ce09` |
| FOGENABLE | – | 1 | `0x1017ce15`-`0x1017ce1e` |
| NORMALIZENORMALS | – | 0 | `0x1017ce2a`-`0x1017ce36` |
| ALPHABLENDENABLE / ALPHATESTENABLE | – | 0 / 0 | `0x1017cd65`-`0x1017cd83` |
| ALPHAFUNC / ALPHAREF | – | 5 GREATER / 0x60 | `0x1017cd8f`-`0x1017cdaf` |
| SRCBLEND / DESTBLEND | – | 5 SRCALPHA / 6 INVSRCALPHA | `0x1017cdbb`-`0x1017cddb` |
| ZBIAS | – | global `0x106331f0` | `0x1017cc00`-`0x1017cc15` |

After the block, the fog mode depends on scene +0x3949c (`0x1017cfd3`-`0x1017d068`):
mode 1 uses FOGVERTEXMODE 3 (LINEAR), FOGTABLEMODE 0, RANGEFOGENABLE from device byte +0x92f.
Mode 0 uses table fog (FOGTABLEMODE 3, RANGEFOGENABLE 0) when device byte +0x92d is set, else the mode 1 vertex fog when device byte +0x92e is set.
MIPFILTER on stages 0 and 1 is 2 (LINEAR) when global `0x10457c48` is nonzero, else 0 (`0x1017d06e`-`0x1017d113`). Filters belong to `kuluu-next-dwfc.8.4`.

Per-instance overrides in `0x1017df90` (twin offsets in `0x1017f3f0`):

- Instance word +0xd6 (name-prefix mode): 0 → ALPHATEST 0, WRAP; 1 → ALPHATEST 1, WRAP; 2 → ALPHATEST 0, CLAMP on stage 0 (`0x1017efb1`-`0x1017f03e`).
- Piece flag +0x20 nonzero: ALPHABLEND 1, ZWRITE 0, ZBIAS from `0x106330d0`. Zero: ALPHABLEND 0, ZWRITE 1, ZBIAS from `0x106331f0` (`0x1017f0a1`-`0x1017f130`).
- Piece flag +0x24 nonzero: CULLMODE 1 (none). Zero: the instance winding below (`0x1017f136`-`0x1017f176`).
- The chunk draws do not change COLOROP or ALPHAOP. The frame routine sets no stage 0 colour or alpha op between the block and the draws.
  The calls at `0x1017dd3e`-`0x1017ddce` come after the draws and disable stages 1-3.

Kuluu comparison (`ffxi_zone_material.rs:1189` test model, `zone_ffxi.wesl` fragment):

- Colour: Kuluu computes `saturate(2 × saturate(irradiance × vertex_rgb) × texel)`. The reference is MODULATE2X(TEXTURE, lit diffuse), with the lit diffuse clamped by fixed-function T&L. Confirmed.
- Gain: 2 for zone placements. The generator chain (two MODULATE2X stages) and the canopy chain are separate keys in Kuluu and are not part of this block.
- Alpha: the reference uses MODULATE4X(TEXTURE, diffuse). Kuluu uses `clamp(vertex_a / 127.5) × remapped texel alpha`. These agree for vertex alpha up to 0x80. Above it the reference saturates only the product, and Kuluu's early clamp cut 0xFF leaf edges (kuluu-next-fk50.266).
  Unresolved: for vertex alpha above 0x80 the reference keeps the product past 1 before the clamp. Kuluu clamps the vertex term first. No retail case was checked. Not filed.
- Alpha test: Kuluu `Mask(0.375)` on '_' models. Reference GREATER 0x60 (0.3765). Inside tolerance.
- '#' prefix (h63 question): the reference rule is mode 2 above. No retail placement or MMB name starts with '#' (companion item 1a, w51 scan). Not observable on retail data. No bug filed.

### AC2. Writer of instance word +0xd4

1. Writer: `0x1017aa00` at `0x1017b752`-`0x1017b78c`. It multiplies scale.x (instance +0x34) by scale.z (instance +0x3c) and compares with 0.0 (`0x1032a5d8`).
2. Product < 0 stores 1. Otherwise it stores 0 (`0x1017b772`). scale.y is not read.
3. Consumer: `0x1017ef67`-`0x1017ef94` in `0x1017df90` (twin `0x10180047`-`0x10180084`). 1 → CULLMODE 2 (CW). 0 → CULLMODE 3 (CCW). The last value is cached in scene +0x390fc.
4. Kuluu `dat_mmb.rs:787` uses `world_transform.determinant() < 0` (sx·sy·sz < 0). The rules differ when scale.y < 0.
5. Retail impact: 3 placements (companion item 1b). Only `prmsa_kusari03` in zone 251 is culled and can show.
6. Filed `kuluu-next-dwfc.8.7` (needs-fix, gated on the zone 251 trial; it becomes `intentional` / `reference-defect` if the reference link is inside-out).

### AC3. Source of the element fog-off bit (0x2000000)

1. Generator op dispatch: `0x1004e8d0` reads the op byte at stream +0, then jumps through `0x1005247c` (index op − 1). Op 0x01 goes to `0x10050d26`.
2. The op 0x01 handler builds the element, then copies the payload u32 (op record +4) into element +0x10C at `0x100513ad`.
   This answers the open writer question from h68. Kuluu reads the same word (`particle_gen.rs:1880` u16 at payload +2, bit 0x0200; `generator.rs:186` u32 at payload +0, bit 0x2000000). Confirmed.
3. Forced path: the type byte at op record +0x21 is remapped (`0x10050d2e`-`0x10050d58`, table `0x10052704`). Values 0x0B, 0x0C and 0x1F become 0x1F.
   The type switch (`0x10050d8a`-`0x10050da5`, tables `0x10052754` and `0x1005271c`) sends 0x1F to `0x10050f8e`.
   With payload bits 0x200000 and 0x100000 clear and bit 0x1000000 set (`0x10050fd8`), the element is built by `0x10041020` with vtable `0x1032bd20`.
4. That vtable's slot +0x4c is `0x10041160`. It sets bit 0x2000000 and clears bit 0x10000 (lighting) at `0x10041166`-`0x10041176`.
   The element draw `0x10046070` (slot +0x2c) calls it at `0x1004610b`, then calls `0x100467e0` at `0x1004612e`.
5. Consumer: `0x100467e0` at `0x10046faa`-`0x10046fd7`. Bit 0x2000000 set → SetRenderState FOGENABLE 0 and state 0x30 (RANGEFOGENABLE) 0.
6. Install scan (`30261102_0`, all DATs, op 0x01 in each generator creation stream): 335 702 records, 9 740 with bit 0x2000000.
   4 359 take the forced path. 4 113 of these have bit 0x2000000 clear, all with type 0x0B.
   Top files: `ROM9/0/0.DAT` 214, `ROM/280/2.DAT` 214, `ROM4/0/10.DAT` 162. Weather: generator `cry1` in `ROM/0/115.DAT`.
7. Kuluu ignores the forced path. Filed `kuluu-next-dwfc.8.8` (needs-fix).

Open: one logged draw showing FOGENABLE 0 (needs a reference client).

- Payload-bit case: an outdoor zone in clear daytime weather, for example West Ronfaure `!pos -433 -46 349 100`.
  Pitch the camera to frame the sky. Capture one draw-log frame (`FFXI_DRAWLOG`, survey-485f-w22 patch pattern).
  Expect FOGENABLE 0 on the `cld1` canopy and sun mesh draws, whose op 0x01 words have bit 0x2000000 set (DAT measurement recorded at `ffxi-dat/src/generator.rs:122`; recheck the zone weather DAT before the trial). Expect FOGENABLE 1 on zone placement draws.
- Forced case: one effect from the forced set (for example a generator in `ROM9/0/0.DAT` or `ROM/280/2.DAT`).
  Map the DAT to its in-game effect first. Then log one frame while the effect plays. Expect FOGENABLE 0 with bit 0x2000000 clear in the DAT word.

### AC4. Kuluu contracts

| Contract | Result |
| --- | --- |
| Zone stage chain MODULATE2X(TEXTURE, CURRENT), gain 2, lit term clamped first | Confirmed |
| Zone alpha MODULATE4X(TEXTURE, CURRENT) and '_' alpha test | Confirmed for vertex alpha ≤ 0x80; for 0xFF, Reisenjima leaf coverage fits saturation of the product (kuluu-next-fk50.266) |
| Element fog bit from op 0x01 payload | Confirmed |
| Forced fog off and lighting off for type 0x0B/0x0C/0x1F elements with bit 0x1000000 | Differs → `kuluu-next-dwfc.8.8` |
| Mirror winding | Differs (sx·sz vs determinant) → `kuluu-next-dwfc.8.7` |
| '#' prefix CLAMP and alpha test off | Differs in code, not observable on retail data. No bug. |

## Remaining open items

- `dwfc.8.1` AC3: paired band-switch trial (recipe above).
- `dwfc.8.2` AC3: one reference draw log with FOGENABLE 0 (recipe above).
- `dwfc.8.7`: zone 251 `prmsa_kusari03` paired still frame before any fix.
- Unverified: zone alpha for vertex alpha above 0x80.
