# Zone rendering gaps: static research (solo-field group)

Beads: `kuluu-next-dwfc.8.2` (name-prefix material modes and mirror winding), `kuluu-next-dwfc.8.1` (placement LOD switch), `kuluu-next-dwfc.8.4` (distant texture shimmer).
Author: survey-e1c4-zz70, 2026-12-02. Static research only. No client launch, no live trial.
All rules below come from the recomp and the DATs. None is observed on screen yet.

## Sources and identities

- Host JonathaMini8044. Kuluu `main` at `80472147`.
- Reference pin `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` (clean). Game `30261102_0`.
- `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`. Unpacked image `generated/FFXiMain.unpacked.dll`.
- Generated C under `reference/xi-on-anything/generated/all/`. Read as evidence only. No code was copied.
- Float constants come from `.rdata` of the unpacked image.
- Host code read: `host/host64.c` (LOD hooks, registry branches), `runtime/portable/d3d8.c` (draw log), `gfx_metal.m` (sampler mapping).
- DAT scan: retail install registered as `retail` in the Kuluu install registry. Zone file id = zone + 100 below 256, else zone + 83635.
  The scan covered 316 zone MZBs (1 062 560 placements) and Mog House files 83806-83809, 83935, 83936.
  It used a throwaway read-only scratch script that follows `ffxi-dat` `mzb.rs` and `mmb.rs`. Nothing was written to the install.
- Prior evidence: `docs/texture-alpha-upload-observations-20261129.json` (`kuluu-next-fk50.64`). It already records the zone alpha state and the '_' / '#' table.
- Guest addresses below are locators in this build only. Kuluu must not depend on them.

## Background: zone draw state

- The zone renderer sets a default state block once per frame. Locator `0x1017cae0`.
- Alpha function GREATER with reference 0x60 is part of that block (`0x1017cd65`-`0x1017ce36`, from `fk50.64`).
- Each placed instance then sets cull mode, alpha test and address mode before its draw. Locator `0x1017ef67`-`0x1017f03c`.
- The renderer caches the last cull mode (scene +0x390fc) and the last name mode (scene +0x39110). It skips a state call when the value repeats.

## Item 1a. Name prefix '#' and '_' (`dwfc.8.2`)

### Rule

1. At zone load, the client reads byte 0 of the placement record name (record +0x00, 16 bytes). It is the name after the 0x55 XOR.
   It is the placement name that selects the MMB. It is not a texture name.
2. It stores a mode in instance word +0xd6. Locator `0x1017c6a5`-`0x1017c6c5` in the model lookup at `0x1017c5b0`.
   - '_' gives mode 1.
   - '#' gives mode 2.
   - Any other byte gives mode 0.
3. At draw time the instance mode sets stage 0 state. Locator `0x1017efa4`-`0x1017f03c`.

   | Mode | Name byte 0 | ALPHATESTENABLE | ADDRESSU / ADDRESSV (stage 0) |
   | --- | --- | --- | --- |
   | 0 | other | 0 (off) | WRAP |
   | 1 | `_` | 1 (on, GREATER 0x60) | WRAP |
   | 2 | `#` | 0 (off) | CLAMP |

4. The mode applies to every submesh of the instance. The submesh blend word does not change it.

Confidence: high (static, two independent reads of the same code).

### DAT survey

- No placement name starts with '#' in any scanned zone or Mog House MZB. No MMB model name starts with '#' either.
- So mode 2 is dormant for retail data. It can only matter for custom DATs (for example a private-server zone).
- 531 139 placements (50 %) start with '_'. They are in 250 zones.
- First-byte distribution: '_', then lower-case letters, then digits. No other punctuation occurs.

### Kuluu status

- '_' alpha test: matches. `kuluu-render/src/dat_mmb.rs` `submesh_alpha_mode` returns `AlphaMode::Mask(0.375)` for textured submeshes when the name starts with '_'. 0x60 / 255 = 0.376.
- Key: Kuluu tests the loaded MMB name (`zone_mesh_name`), not the placement name. The placement name selects the MMB, and LOD siblings share byte 0.
  So the two keys agree for all scanned data. Status: matches in practice.
- Side difference (not a gap row yet): for '_' models, Kuluu picks Mask instead of Blend for submeshes with blend bit 0x8000.
  The reference keeps alpha test on and also blends. Example: `_hata_r01` in West Ronfaure (zone 100) has one 0x8000 submesh.
- '#' mode: differs. Kuluu has no branch. Its zone sampler always uses Repeat (`zone_texture.rs` `sampler_descriptor`).
  The difference is not observable with retail DATs.

### Trial recipe

- No retail location exists. A paired trial cannot exercise '#' without modified DATs. Do not modify the install for this.
- Close the '#' row on static evidence plus a Kuluu unit test, or classify it. A paired trial is not possible.
- The '_' rule is already covered by `fk50.64` draw logs. Re-trial it with item 1b and item 3 if a draw log is captured anyway (see the common setup).

## Item 1b. Mirrored placement winding (`dwfc.8.2`)

### Rule

1. At zone load, the client computes `scaleX * scaleZ` from record +0x28 and +0x30. It compares the product with 0.0 (constant `0x1032a5d8`).
2. It sets instance word +0xd4 to 1 when the product is below 0.0, else 0. Locator `0x1017b752`-`0x1017b783`.
3. scaleY (record +0x2c) does not take part.
4. At draw time, +0xd4 = 1 sets CULLMODE 2 (CW). +0xd4 = 0 sets CULLMODE 3 (CCW). Locator `0x1017ef67`-`0x1017ef94`.
5. Consequence: a placement with negative scaleY and positive `scaleX * scaleZ` is drawn without the winding flip. Its culled faces are the front faces.

Confidence: high for the rule. Medium for the visible result on culled meshes, because a submesh with cull disabled may override the mode later. That override path was not traced.

### DAT survey

- 78 505 placements have a negative determinant (`sx * sy * sz < 0`). 78 502 have `sx * sz < 0`.
- Only 3 placements disagree between the two rules:

  | Zone | Placement | Position (x, y, z) | Rotation (rad) | Scale | Submesh blend words |
  | --- | --- | --- | --- | --- | --- |
  | 267 Kamihr Drifts | `wreckage08` | (-227.0, 10.57, 70.0) | (0, 1.571, 0) | (1, -1, 1) | `0x2000` (cull off) |
  | 267 Kamihr Drifts | `wreckage08` | (-227.0, 10.57, 50.0) | (0, 0, 0) | (1, -1, 1) | `0x2000` (cull off) |
  | 251 Hall of the Gods | `prmsa_kusari03` | (-3.82, -32.16, -47.61) | (2.072, 5.544, 4.016) | (-1.1, -1.1, -1.1) | `0x0000` (cull on) |

- `wreckage08` has one submesh (texture `me1_wal5`, 1223 strip triangles) with culling disabled. The winding choice cannot show.
- `prmsa_kusari03` has one culled submesh (texture `prom_b`, 106 strip triangles). Its mirror twin is at (3.82, -32.16, -47.61) with scale (1.1, 1.1, 1.1).
  Expected reference result: the left chain link shows its back faces (inside-out shading). Kuluu flips the winding and shows the front faces.
- Mog House files have no disagreeing placement.

### Kuluu status

- Differs in rule. `dat_mmb.rs` sets `mirrored` from `world_transform.determinant() < 0.0`.
  `placement_bevy_transform` uses an axis change with determinant +1, so this is `sx * sy * sz < 0`.
  `ffxi_zone_material.rs` then uses `FrontFace::Ccw` for mirrored keys.
- Visible effect is limited to one small culled chain link in Hall of the Gods. If the reference shows it inside-out, the reference result is a candidate `reference-defect`.

### Trial recipe

1. Common setup (below). Zone: `!zone 251` (Hall of the Gods). The chain links hang about 30 yalms above the floor near x = 0, z = -48.
2. Find the floor height near x 0, z -40. Move with `!pos 0 <floor y> -40 251`. Turn toward the chains (toward -z) and confirm the facing on arrival.
3. Pitch the camera up to frame both `prmsa_kusari03` links at y = -32.16, x = -3.82 and x = +3.82. Use maximum zoom-in on the link.
4. Capture a still frame on both clients. Keep the draw log on in the reference for one frame. Find the two draws with world translation (±3.82, -32.16, -47.61) and count 106.
5. Compare the left link shading with the right link. Record whether the reference shows the inner faces.
6. Skip `wreckage08`. It is double-sided, so neither rule changes it.

## Item 2. Placement LOD switch distance (`dwfc.8.1`)

### Rule

1. Thresholds: at zone load the client stores squared values per instance. Locator `0x1017b708`-`0x1017b741`.
   - near² = (record +0x38)².
   - mid² = (max(record +0x38, record +0x3c))².
   - far² = (record +0x40)².
2. Slots: the model lookup at `0x1017c5b0` fills three slots from name siblings. Locator `0x1017c61b`-`0x1017c6a2`.
   - It trims trailing bytes up to 0x20. If the last byte is 'h', 'm' or 'l', it looks up the other suffixes.
   - Slot order after lookup: an 'm' sibling fills all three slots. Then 'h' sets the near slot, and 'l' sets the far slot.
3. Band pick per instance per frame. Locator `0x1017e132`-`0x1017e169` in `0x1017df90`, twin at `0x1017f5ae`-`0x1017f5ce`.
   - d² > mid² gives the far slot ('l').
   - else d² > near² gives the mid slot ('m').
   - else the near slot ('h').
   - An empty slot skips the draw.
4. Distance metric: squared 3D distance from the placement translation (instance +0x1c..+0x24) to a camera point.
   - The point is copied each frame at `0x1017d6a0`-`0x1017d6b0` from camera object +0x44.
   - Camera object +0x44 is the eye and +0x50 is the target. Evidence: at `0x1001edad` the eye is set to target plus an offset.
   - With a parent matrix, the translation is first transformed by scene +0x38e1c.
5. No hysteresis. The pick uses strict greater-than on squared values each frame.
6. No Config value scales the band thresholds.
7. Far cull (owned by `kuluu-next-1gn1.2`, listed for completeness):
   - Instances with record +0x46 bit 0 set compare d² with scene +0x39428 × far².
   - Others compare d² with scene +0x39424 (draw distance squared, computed at `0x1017d4fe`-`0x1017d528`).
   - The draw-distance floats at `0x10457c0c` / `0x10457c1c` are what the host option `--draw-distance` patches. Baseline uses 1×1.
8. Host: `host64.c` `lod_pick` / `lod_pick2` replace the pick only under `--lod near`. The baseline launcher passes `--lod game`, so the game rule applies.

Confidence: high for thresholds, slots, band pick and no hysteresis. Medium-high for "eye" as the camera point.

### Kuluu status

- Matches statically.
  - `ffxi-dat/src/mzb.rs` `MmbLodThresholds::from_placement` uses the same near², max rule for mid², and far².
  - `select` gives the same band boundaries (equality stays in the nearer band).
  - `resolve_mmb_lod_set_with` uses the same slot order.
  - `kuluu-render/src/dat_mzb.rs` `select_zone_mmb_lod` uses the squared distance from the LOD entity translation to the `ZoneViewCamera` eye. It has no hysteresis.
- Open: confirm that the LOD entity translation equals the placement translation. Confirm that the reference camera point is the eye and not the target.

### Location

West Ronfaure (zone 100), near the existing fixture point `!pos -433 -46 349 100`.

| Placement | Translation | near / mid / far | Flag +0x46 bit 0 | Strip triangle counts per submesh |
| --- | --- | --- | --- | --- |
| `_ron_w10_m` (siblings h, m, l) | (-430.0, -49.8, 366.0) | 30 / 50 / 160 | set | h: 881 + 332; m: 749 + 332; l: 38 + 493 |
| `_ron_w04_m` (siblings h, m) | (-430.0, -46.3, 346.7) | 30 / 50 / 160 | set | h: 329 + 116; m: 28 + 203 |

- All four submeshes use texture `ron_w01c`. The second submesh of each has blend word `0x2000` (cull off).
- The first-submesh count identifies the band in the draw log: 881 = near, 749 = mid, 38 = far for `_ron_w10_m`.
- `_ron_w04_m` has no 'l' sibling, so it shows 'm' at every distance beyond 30.
- 42 family placements of `_ron_w01/04/05/10` are within 60 yalms of the fixture. Filter the draw log by world translation.

### Trial recipe

1. Common setup. `!pos -433 -46 349 100`. This point is 17.3 yalms from `_ron_w10_m` and 3.8 yalms from `_ron_w04_m`.
2. Face the `_ron_w10_m` tree (bearing from the fixture toward x -430, z 366). Keep the default camera distance. Record the eye from the draw log `view t`.
3. Band sweep: walk straight back from the tree in small steps. At each step, capture one draw-log frame and one still frame on both clients.
   Continue until the eye distance passes 55.
4. In the reference log, find the frames where the `_ron_w10_m` first-submesh count changes 881 → 749 and 749 → 38. Compute the eye distance at each change.
   Expected: 30 and 50, within one step.
5. Eye-versus-target test: stand where the eye distance is about 31 with the camera behind the character. Rotate the camera 180° around the character without moving.
   If the band changes with camera rotation alone, the metric is eye-based. Repeat on Kuluu and compare the silhouette.
6. Hysteresis test: step back and forth across 30 by one step. The band must follow the position with no lag in either direction.
7. Optional reference cross-check: `FFXI_LODLOG=1` prints picks per second and changed counts. It does not name the placement, so the draw log stays primary.

## Item 3. Distant zone texture shimmer (`dwfc.8.4`)

### Rule

1. Registry key `0000` (table at `0x103517d8`, 12-byte entries, key format `%04d`) loads into global `0x10457c48`. The default is 0 (`0x100178b0`).
2. At startup the low byte of that global is copied into config byte `[0x10457aac]+0x0B` (`0x100107c1`, `0x10010812`). The constructor default 1 at `0x1001077d` is overwritten.
3. Zone texture level count (`0x10039850`-`0x10039864`): 2 levels when that byte is 1, else 1 level. A texture narrower or shorter than 32 always gets 1 level.
   When 2 levels exist, level 1 is a box filter of level 0 (`fk50.64`).
4. Zone sampler state from the per-frame default block `0x1017cae0`:
   - MINFILTER = POINT and MAGFILTER = LINEAR on stages 0, 1 and 2 (`0x1017cc20`-`0x1017cc9d`).
   - MIPFILTER = LINEAR on stages 0 and 1 when global `0x10457c48` is non-zero, else NONE (`0x1017d06e`-`0x1017d0f4`).
   - Stage 2 MIPFILTER is set only when scene +0x3949c is 1.
5. The game sets no MIPMAPLODBIAS. MAXMIPLEVEL is set only at `0x1000bb43`-`0x1000bb76`, outside the zone path.
6. Baseline value: the baseline launch uses `--user`. In that branch `host64.c` does not load the bundled `ffxi.reg` (it loads only in the sign-in branch near line 1413).
   `windowed.reg` sets only keys 0001-0004, 0034, 0037 and 0038. So key 0000 is absent and the game default 0 applies.
7. Baseline result: one level, MIPFILTER NONE, MINFILTER POINT, MAGFILTER LINEAR, no anisotropy, LOD bias 0.
   Minification is point-sampled from the full-size texture. This gives strong distant shimmer and sparkle.
8. Other values, for reference: bundled `ffxi.reg` has `0000` = 6. That gives one level with MIPFILTER LINEAR, which samples the same as NONE.
   Only `0000` = 1 gives two levels. The effect of values 2-6 elsewhere was not traced.

Confidence: high for the state calls and the level rule. Medium-high for the baseline value (registry branch read statically, not printed at run time).

### Recomp host enhancements that change this

All are off in the baseline profile. Record them so a trial can prove they are off.

- `fx` mode (`g_fxs.fx != 0`): forces trilinear and anisotropic sampling on world textures with full chains. Baseline sets fx 0 and aniso 1.
- Mipmap addon patch: forces 6 levels. Baseline loads no addons.
- Texture packs: disabled in baseline (`FFXI_BUNDLED_TEXTURES=0`, empty overrides).
- `gfx_metal.m` sampler mapping (lines 1615-1625): min/mag ≥ 2 map to linear, 1 to nearest; mip 0/1/2 map to none/nearest/linear. Point stays point.
- The host ignores MIPMAPLODBIAS (stage state 19). The game does not set it, so this changes nothing.

### Kuluu status

- Level count: matches. Minimum and Low presets use `TextureFiltering::Vanilla`, so `TextureQuality.mipmaps` is false and one level is built.
- Min filter: differs. `zone_texture.rs` `sampler_descriptor` sets `min_filter: Linear` (and mag Linear, mipmap Linear with one level).
  The reference uses POINT for minification. Kuluu bilinear minification is softer, so Kuluu shows less sparkle than the reference.
- Comments: `zone_texture.rs` `TextureQuality` and `graphics/settings.rs` describe Vanilla as "pixel-faithful to XIM" and "bilinear". The reference baseline is point-min / linear-mag.
- Aniso presets (Medium and above) add mips and anisotropy. They are enhancements, not the baseline.

### Location

La Theine Plateau (zone 102), at the existing pond fixture `!pos 13.1 20.8 104.6 102`.

- Ground meshes near the point: `pl_la_st1_m`, `pl_la_coo1_m`, `pl_la_coi1_m`, `lat_sta_st1_m`.
- Their textures: `lat_wf` (512×1024) and `lat_riv` (512×256). Both are 32 or larger, so only the registry value controls their level count.
- West Ronfaure (zone 100) at `!pos -433 -46 349 100` is an alternative. Its tree texture is `ron_w01c`.

### Trial recipe

1. Common setup. `!pos 13.1 20.8 104.6 102`. Set the server time to 12:00 with fine weather, under the `server:lock` lease.
2. Face the longest open slope. Pitch the camera about 10° down so the distant ground fills the upper half of the frame.
3. In the reference, capture one draw-log frame. Check that `lat_wf` draws show `filt 2/1` (MAG LINEAR / MIN POINT) and that texture dims are 512×1024.
4. Capture still frames on both clients at the same pose. Then capture a slow camera yaw (about 5° per second for 4 s) on both.
5. Measure shimmer as the mean absolute frame-to-frame difference over the distant-ground region. Compare the reference with Kuluu Minimum.
6. Optional Kuluu-only run: repeat with `--graphics-profile saved` and Aniso 4x. Label it an enhancement, not a baseline comparison.

## Common setup for one paired trial

1. `python3 scripts/hub_push.py --sync`. Take `python3 scripts/lease.py acquire --pool pair --note kuluu-next-dwfc.8`. Stop if a lease is held.
2. Lease the reference control port and the Kuluu key-drive port. Lease `server:lock` only for the time change in item 3.
3. Reference: `python3 scripts/run-reference.py --reference-profile baseline --character <leased reference character>` with `FFXI_DRAWLOG=1` in the environment.
   Verify the effective settings first: `--lod game`, draw distance 1×1, fx 0, aniso 1, no addons, no texture pack, key 0000 absent.
4. Kuluu: `python3 scripts/run-client.py --character <leased Kuluu character> --graphics-profile minimal-ui` for UI-free stills at Minimum.
   Use `--graphics-profile saved` with Minimum-matched settings (Texture Filtering = Bilinear) for the motion capture in item 3.
5. Dump the character rows before the first `!pos` and restore them after. Record the host, game hash, reference commit and local changes with the captures.
6. Order: item 2 and item 3 (field zones, close together), then item 1b (`!zone 251`). Item 1a needs no trial.

## Proposed mechanism Beads (not created)

1. "Zone placement mirror winding uses sign of scaleX × scaleZ".
   - Design owner: `kuluu-render/src/dat_mmb.rs` (mirror flag) feeding `FfxiZoneMaterialKey` in `ffxi_zone_material.rs`.
   - Acceptance: unit test for scales (1,-1,1) → not mirrored and (-1,1,1) → mirrored; Hall of the Gods chain pair matches the reference frame.
   - Gate: implement only after the item 1b trial confirms the visible result. If the reference shows an inside-out link, decide `reference-defect` versus parity first.
2. "Reference-profile zone sampler: point minification, linear magnification, one level".
   - Design owner: `kuluu-render/src/zone_texture.rs` `sampler_descriptor` and `graphics/settings.rs` `TextureFiltering::Vanilla`.
   - Acceptance: Vanilla sampler has min Nearest, mag Linear, one level; Aniso presets unchanged; comments corrected; item 3 shimmer metric within tolerance.
3. "Zone placement '#' name prefix: clamp addressing, alpha test off".
   - Design owner: `kuluu-render/src/dat_mmb.rs` `submesh_alpha_mode` plus a clamp sampler variant in `zone_texture.rs`.
   - Acceptance: unit test on a synthetic '#' placement; no change to any retail zone (the DAT scan finds no '#' placement).
   - Priority: low. It only serves custom DATs.

## Unresolved questions

- Whether a cull-disabled submesh (blend bit 0x2000) overrides the instance cull mode later in the draw. This decides whether a mirrored culled mesh is truly inside-out.
- Whether the reference LOD camera point is the eye (+0x44) and not the target (+0x50). The item 2 rotation test answers this.
- Whether Kuluu's LOD entity translation equals the placement translation.
- What registry `0000` values 2-6 change outside the level-count rule.
- Whether any zone draw path overrides MINFILTER after the default block. The draw-log `filt` field answers this.
