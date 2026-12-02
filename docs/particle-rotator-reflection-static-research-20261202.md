# Particle velocity rotator and character reflection material: static research

Beads: `kuluu-next-fk50.42` (velocity rotator rate and Ice Spikes), `kuluu-next-fk50.41` (character reflection colour and selectors).
Author: survey-485f-h82, 2026-12-02. Static research only. No client launch, no live trial.

## Identity

- Host MacBookPro.lan. Kuluu `main` at `2c8c0e86`. The Kuluu files read are unchanged since `14de654b`.
- Reference pin `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` (clean). Game `30261102_0`.
- `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Generated tree: `build/reference-november/generated/all/`. Unpacked image `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Files read: `funcs_002.c` (actor mesh draw), `funcs_004.c` (generator element ops), `funcs_005.c`, the math object around `0x1006cb6e`, the actor draw `0x100cbde0`.
- Game data: `build/game-installs/30261102_0`, every `.DAT` scanned with throwaway scripts outside the repository.
- `reference/xi-on-anything/generated/` holds an older tree with different VAs. All VAs below match the November tree. They are locators in this build only.
- Generated C was read as evidence. No code was copied into Kuluu. Item names below come from the LSB `item_equipment.sql` model id column. They are lookup hints for fixture choice, not behavioural evidence.

## A. sec3 op 0x26 velocity rotator (fk50.42)

### Reference op and math

1. Element update `0x10044ae0` subtracts the frame delta from life (+0x110) once and calls the sec3 interpreter `0x1004a980` once per frame (call site `0x10044bf2`).
2. `0x1004a980` dispatches through `jmp [eax*4+0x1004e03c]` at `0x1004a9f3` (eax = opcode − 1). Op 0x26 goes to `0x1004c555`.
3. Handler `0x1004c555`:
   - It calls math vtable +0x58 (`0x1006dcf0`) with the op payload floats (f0 = +4, f1 = +8, f2 = +0xc) into a scratch matrix.
   - It then calls math vtable +0x50 (`0x1006d720`) on the slot `element + word[element+0x176] + ((hdr>>13)&0x3f)*4`, in place.
   - It does not read the frame delta.
4. `0x1006dcf0(out, a, b, c)` builds Rx(a), Ry(b) and Rz(c) in D3D row-vector form and multiplies `out = Rz(c)·Ry(b)·Rx(a)` with vtable +0x24 (`0x1006d270`).
5. `0x1006d720` is the row-vector transform `v·M`. So each call does `v ← v·Rz(f0)·Ry(f1)·Rx(f2)`. In column form: `v' = Rx(f2)·Ry(f1)·Rz(f0)·v`.
6. Other ops do scale by the frame delta. Example: the 0x05 spin handler near `0x1004d928` reads the delta through `0x1004e3d0` (`fld [ecx+0xeb0]`).
7. Frame delta source: `0x10069f90` writes +0xeb0 = ms × 0.001 × 60, then overwrites it with `0x10014cf0` = max(`[[0x10457aac]+0x28]`, 1.0). The unit is sixtieths of a second. At the 30 FPS baseline it is 2.0.

### Rate answer

- The reference applies the full payload angle once per element update, independent of the delta.
- At 30 FPS that is payload/2 per sixtieth. Kuluu applies `0.5 × payload × frames`, with frames in sixtieths (`kuluu-render/src/particle_sim.rs:1230`, `:3673`).
- So Kuluu's 0.5 matches the reference at 30 FPS only. At 60 FPS the reference turns twice as fast per second. Kuluu stays time-based.
- The baseline profile runs at 30 FPS, so the rate constant is correct for the baseline.

### Ice Spikes

- Spell animation fid 3050, `ROM/11/123.DAT`, generator `g001`, life 120.
- sec2: 0x02 slot 19 = (0,0,0); 0x08 slot 19 = 0.035.
- sec3 order: 0x0E, 0x02 (slot 19), 0x26 (slot 19, f0 = 0, f1 = 0.13962634 rad = 8°, f2 = 0), 0x05, 0x28 (−0.01), 0x15, 0x16, 0x17, 0x1B, 0x36.
- At 30 FPS that is 8° per frame, 240°/s about the generator Y axis.

### Survey of all 0x26 ops in the install

- 8744 sec3 0x26 ops. Payload axis pattern (x = f0, y = f1, z = f2): y only 4342, none 2951, xyz 663, xy 237, x only 232, z only 151, yz 125, xz 43.
- The 0x26 slot always equals a preceding 0x02 slot. 6884 lists also carry 0x03 on the same slot, always before 0x26.
- Spell examples with non-y payloads:
  - Barpoison: `ROM/10/81.DAT` fid 2873, generator `tm00`, f0 = 0.15708.
  - Drain: `ROM/11/118.DAT` fid 3045, `kr00`, f0 = 0.01745.
  - Virus: `ROM/12/1.DAT` fid 3056, `dis0`, f2 = 0.1222.
  - Poison IV `kn01` (xyz 0.0698 each); Huton: Ni/San `ch00` (xyz); Waterja `awa1` (xz).

### Kuluu comparison (static)

Kuluu (`particle_sim.rs:3663-3693`, `:1248-1251`) adds accel to `p.vel`, accumulates `p.vel_rot += amount × 0.5 × frames`, and steps position by `Quat::from_euler(XYZ, −x, −y, −z) · p.vel`.
Actor-local generators first swap the payload to (−f2, f1, f0). Expressed in the DAT frame, the rotation applied per update is:

| Generator | Kuluu | Reference |
|---|---|---|
| World | Rx(−f0)·Ry(f1)·Rz(f2) | Rx(f2)·Ry(f1)·Rz(f0) |
| Actor-local | Rx(f2)·Ry(−f1)·Rz(−f0) | Rx(f2)·Ry(f1)·Rz(f0) |

Consequences:

1. World y-only payloads (Ice Spikes) match in axis and sign.
2. World f0-only or f2-only payloads (Barpoison, Drain, Virus) turn about the wrong axis in Kuluu.
3. Actor-local y-only and f0-only payloads turn in the reversed sense in Kuluu.
4. Multi-axis payloads differ: Kuluu accumulates Euler angles. The reference repeats one fixed matrix per update.
5. Composition with accel differs: the reference rotates the stored velocity in place, so each accel increment is turned only by later updates. Kuluu turns the whole accumulated velocity by the total angle.
6. Order: sec3 0x02 (`0x1004d74b`) adds slot × frame delta to the element position (+0x54). 0x03 (`0x1004d788`) adds payload × frame delta to the slot.
   Both precede 0x26 in every surveyed list, so the reference steps position with the velocity before this frame's turn. Kuluu turns first, so it leads by one update.
7. The w50 paired trial matched Ice Spikes visually (`docs/effects-particle-paired-observations-20261202.json`, case `C_ice_spikes_0x26`). Swirl direction was not resolved there.

Reason class for items 2-6: `needs-fix`. Filed as a child of `kuluu-next-fk50` (see Beads below).

### Paired scenario (A)

- Baseline profile, 30 FPS, both clients. Same caster, same zone, camera fixed.
- Trial 1, Ice Spikes on self: capture from directly above the caster. Measure swirl sense (clockwise or counter-clockwise from above) and degrees per frame at ≥ 30 fps capture.
- Trial 2, Barpoison (WHM/RDM self-cast): capture from the caster's side and front. Measure which plane the particles curl in.
- Trial 3, optional: the reference at 60 FPS, to confirm the per-frame (not per-second) rate.
- Pass: same swirl sense and plane, angular rate within the 0.9 tolerance at 30 FPS.

## B. Character reflection material (fk50.41)

### Reference selection path

1. Actor draw `0x100cbde0` calls `0x100d6d30` at `0x100cca0a`. That function:
   - stores `actor+0x868` into global `0x104582a4`. That is the default "cubemap spec" texture, resolved by `0x1003af10` from the name at `[0x1036060c]`.
   - stores `actor+0x858` into `0x1045860c`. That is the actor's own `evev` texture resource, from actor vtable +0x1EC (type 0xA, tag `0x76657665`).
2. Mesh draw `0x100224d0` walks the mesh op stream. A 0x8010 block is 0x2E bytes. Offsets in Kuluu naming: t_factor +2, display +0xF, flag2 +0x10, flag3 +0x11, spec_power +0x26, spec_enabled +0x2A.
3. `[esp+0x13]` is the byte `[[0x1045781c]+0x921]`, a device or configuration gate. All reflection paths need it to be 1.
4. Per-frame stage setup (`0x1002bbe4`-`0x1002bdba`):
   - Stage 0: COLOROP MODULATE2X (TEXTURE, CURRENT); ALPHAOP MODULATE2X (TEXTURE, TFACTOR).
   - Stage 1: COLORARG1 CURRENT (`0x1002bd4e`).
   - So the stage 0 output alpha is `2 × texel alpha × TFACTOR alpha`.

Path order inside `0x100224d0`:

| Path | Condition | TFACTOR | Stage 1 | Texture coordinates | Texture |
|---|---|---|---|---|---|
| 1 custom | word `[block+0x10]` ≠ 0 and the `0x1045860c` chain is valid (`0x10022770`-`0x10022794`) | alpha = ftol(spec_power × 0.5) | COLOROP MODULATEALPHA_ADDCOLOR, ARG2 TEXTURE; ALPHAOP ADD, ARG2 TEXTURE | TEXTURE1 matrix `0x104582b8`, TTFF COUNT3, TCI CAMERASPACENORMAL (`0x10022867`) | `[[0x1045860c]]+0x30`, then its +0x40, else +0x44 (`0x100228ae`-`0x100228db`) |
| 2 default | spec_enabled ≠ 0.0 (`0x100228e9`-`0x100228f7`, compare with double 0.0 at `0x1032b108`) | same | same | TEXTURE1 matrix `0x10458348`, TCI CAMERASPACEREFLECTIONVECTOR | `[0x104582a4]` cubemap spec |
| 3 none | otherwise (`0x10022a33`-`0x10022b24`) | block t_factor × `[0x1045865c]` | COLOROP MODULATE2X, ARG2 TFACTOR; ALPHAOP 6 ARG2 TFACTOR | TTFF 0, TCI 0 | none |

- If path 1's selector is set but the actor has no `evev` chain, the draw falls through to the path 2 test.
- Twin draw functions with the same pattern: `0x100255c0`, `0x10025f70`, `0x1002dc10` (sites `0x1002e234`-`0x1002e49c`), `0x10033a70`, `0x1007b900`.

Observable result for paths 1 and 2:

- Colour = base RGB + (base alpha × spec_power / 255) × reflection RGB. The reflection strength scales with spec_power and with the base texel alpha.
- Alpha = base alpha × spec_power / 255 + reflection alpha. It saturates.
- Path 2 samples the shared cube by reflection vector. Path 1 samples the actor's `evev` texture by camera-space normal (a sphere-map style lookup).

### Correction to the prior reading

- The default-path test is `spec_enabled ≠ 0.0`, not `= 1.0`. The FPU compare `fcomp qword [0x1032b108]` / `test ah,0x44` / `jnp` sends only exact 0.0 to path 3.

### Installed data survey

All 41260 kind-0x2A skeletal meshes parsed with no errors. 0x8010 blocks by (flag2, flag3, spec_enabled):

- flag3 is 0 in every block. flag2 is 0 or 1. 702 blocks have flag2 = 1, in 352 files. 290 of those files carry an `evev` texture.
- spec_enabled is 1.0 in 19,470 blocks. Other non-zero values: 4.0 (61), 2.0 (15), 5.0 (2), 3.0 (1), 6.0 (1).
- `evev` textures are DXT3 kind-0x20 images, 32×32 to 128×128. Sampled PC textures (crown_ev, star_ev, ev, nom_ev, bell_ev2) have alpha 255 almost everywhere. ok_ev (fid 1300) has alpha 119/136.

PC equipment with flag2 = 1 (from the `FFXiMain.dll` equipment table; every race variant listed carries `evev` unless noted):

| Slot | Model ids | Example items (LSB name hint) |
|---|---|---|
| Head | 105, 155, 169, 170, 198, 202, 223, 224, 456 | Opo-opo Crown, Stars Cap, Puppetry/Foire Taj, Pantin/Pitre Taj, Egg Helm, Glory Crown, Sol Cap, Lunar Cap |
| Body | 12, 13, 41, 157, 158, 212, 225, 226, 242 (some races only) | Banded Mail, Royal Knight's Chainmail, Byrnie, Hume/Elvaan Gilet, Tarutaru Top, Twilight Cloak, Custom/Magna Gilet, Wonder Top |
| Hands | 169, 170, 210, 211, 304, 312 | Puppetry Dastanas, Pantin Dastanas, Dancer's Bangles, Etoile Bangles |
| Feet | 169, 170 | Puppetry Babouches, Pantin Babouches |
| Main/Sub | 317, 367, 419, 420, 449, 456, 558, 568; Sub 55, 56 | Kard, Sai, Tizona, Murgleis, Dream Bell, Lady Bell; Town/Nomad Moogle Shield |
| Range | 15 | (no name hint) |

PC equipment with spec_enabled not 0 or 1 (path 2 in the reference; Kuluu treats it as off):

- Main/Sub 240 (Star Rod, Raphael's Rod; HumeM and HumeF main only), 396 (Matron's Knife), 595 (Dhyana Rod), 845 (Kaja Rod, Maxentius), 856.
- Legs 289 HumeM (Bale Flanchard), Hands 371 ElvaanF (Erilaz Gauntlets).

### Kuluu comparison (static)

`kuluu-render/src/ffxi_actor_render.rs:1531-1535` turns alpha test off when `specular_highlight_enabled && flag2 == 0 && flag3 == 0`. `ffxi-dat/src/skel_mesh.rs:481` sets `specular_highlight_enabled` only for exactly 1.0.

1. Path precedence (selector before default) matches the reference.
2. Default path predicate: Kuluu needs 1.0. The reference needs ≠ 0.0. The 80 blocks with 2.0-6.0 keep alpha test in Kuluu, so transparent texels are cut where the reference covers them. `needs-fix`.
3. Custom selector path: Kuluu keeps alpha test. The reference adds `evev` alpha (mostly 255), so these blocks are opaque where the base alpha is low. This applies only when the actor has an `evev` chain. `needs-fix`.
4. Reflection RGB: Kuluu adds none on any path. The reference adds `base alpha × spec_power/255 × reflection RGB`. `needs-fix`.
5. The `[esp+0x13]` gate value under the baseline profile is not resolved statically. The paired trial confirms it.

### Paired scenario (B)

- Baseline profile, 30 FPS, saved graphics with matched settings in both clients. Same zone and time of day; indoor lighting avoids weather.
- Fixture 1, custom selector: Hume male with Opo-opo Crown (head 105, `crown_ev`) and Banded Mail (body 12). Camera at head height, front and three-quarter view, slow 360° orbit.
- Fixture 2, default cube with spec_enabled 4.0: Star Rod (main 240) on Hume male or female, weapon drawn.
- Fixture 3, default control: the Conflux spec_enabled 1.0 case from `kuluu-next-caxl.1`.
- Measure separately: alpha coverage (cut-out silhouette edges), and RGB gain over the base texture. For the custom path check that the highlight follows the camera, not the light.

## Beads

- `kuluu-next-fk50.42` stays open for the paired trial (A).
- `kuluu-next-fk50.41` stays open for the paired trial (B).
- `kuluu-next-fk50.104`: velocity rotator axis, sign, fixed-matrix composition and order (A).
- `kuluu-next-fk50.105`: reflection alpha coverage for non-zero spec_enabled and `evev` custom selectors (B).
- `kuluu-next-fk50.106`: reflection colour for both paths (B). It depends on `kuluu-next-fk50.105`.
