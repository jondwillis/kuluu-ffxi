# Particle mesh and sprite-sheet texture link name resolution

Bead: kuluu-next-dwfc.4.11 (implement-3471-w40, 2026-12-20).

## Evidence identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (`build/game-installs/30261102_0`).
- Static read of the instruction comments in `reference/xi-on-anything/generated/all/funcs_*.c` and of tables in `generated/FFXiMain.unpacked.dll`.
  Tooling: `build/implement-3471-w31/asm.py` (address-range reader).
- Shipped-data census over every D3m (0x1F), sprite sheet (0x21) and weighted mesh (0x25) chunk of the install: 83858 texture names.
  Script and output: `build/implement-3471-w40/texlink_census.py`, `texlink_census.json`.
- Kuluu read at `1e05e0297`: `kuluu-render-effects/src/particle_sim.rs`, `kuluu-render-gfx/src/mesh_link.rs`, `kuluu-render-gfx/src/action_assets.rs`, `ffxi-dat/src/d3m.rs`, `ffxi-dat/src/texture.rs`.
- No client was launched. The zone-load set (tier 2b below) is inferred from a static read and is not probed.

## When the link resolves

- A DAT load links its chunks in three passes over the whole chunk chain, in file order (walker near 0x10073650, per-node step 0x10073A60).
  - Pass 1 initialises kinds 0x58, 0x3D, 0x20, 0x5D, 0x1B and 0x18. Kind 0x20 (Img) registers its texture entry here.
  - Pass 2 calls node vtable slot +0x20 for kinds 0x0A, 0x2E, 0x36, 0x2A, 0x29, 0x2B, 0x1F, 0x21, 0x25, 0x39, 0x31, 0x30, 0x13, 0x49, 0x44, 0x3E.
  - Pass 3 calls the same slot for every node not yet linked. Node byte +0x1A bit 0x08 marks a linked node.
- So every Img of the same DAT is registered before any mesh or sheet of that DAT resolves its texture.
- The link is resolved once, at DAT load. It is not resolved again when a generator starts.
- The 16-byte name in the chunk payload is overwritten in place: its first dword becomes the texture entry handle, or 0 on a miss.

## Which names are resolved

The node factory (dispatch at 0x100712D5, byte table 0x10071914, jump table 0x1007189C) gives each kind its class.

| Kind | Vtable | Slot +0x20 | Name location (chunk payload) | Names |
| --- | --- | --- | --- | --- |
| 0x1F D3m | 0x1032D74C | 0x1003FEE0 | marker 5 or 6: material table (count-table end); marker below 5: payload +0x10 | payload byte +4 (material count), 16 bytes each |
| 0x21 sprite sheet | 0x1032D720 | 0x1003E6B0 -> 0x1003E6C0 | payload +0x08 | one |
| 0x25 weighted mesh | 0x1032D6F4 | 0x1003F420 | payload +0x10 | one |

- The D3m loop is at 0x10040058..0x1004007A. It resolves every material name, not only the first.
- A sheet with payload byte +4 set (the lens-flare flag) also keeps a 16-byte copy of the name at node +0x44 (0x1003E6E3..0x1003E705). Its use is not traced here.
- All three call one resolver, 0x10075520 (name, owning node).

## The resolver (0x10075520)

### Tier 1: exact name in the enclosing folder (0x1003AF10)

1. Scope: the owning chunk's enclosing folder. The folder's whole subtree is searched, nested folders at any depth included (iterator 0x10072430).
2. Order: DAT file order. The first match wins.
3. Candidates: Img chunks (kind 0x20) only.
4. Match: the 16 bytes at Img payload +1 equal the 16 name bytes. Padding is compared as stored. Case is significant.
5. The matched Img must also own an entry in the texture registry (list head at [0x1047CB20]+8, link +0x38, Img node at entry +8). Same-DAT Imgs always do after pass 1.
6. Quirk: the name byte is sign-extended and the Img byte zero-extended (0x1003AF62..0x1003AF6A). A name with any byte 0x80 or above never matches in tier 1.

Tier 1 does not widen to parent folders, the DAT root or DAT 0. This differs from the mesh-link rule (docs/particle-mesh-lookup-order-observations-20261129.json).

### Tier 2: local half in the global registry (0x1007553D..0x1007557B)

1. Scope: every entry in the texture registry, in registration order. Entries are appended at the tail (0x1003AB80 -> 0x1003AB40) and removed when their Img unloads (0x10039970).
2. An entry takes part only if one of these holds:
   - a. Entry flags +0x2C bit 0x100. 0x1001D8E0 sets it when the Img's parent folder is `effe` and that folder's parent is `syst`. This is the DAT 0 global effect folder, direct children only.
   - b. Entry +0x34 == 1. The constructor 0x10039920 copies global [0x1047CB18]. The zone setup 0x1018CB48..0x1018CB71 sets that global to 1 around the zone load (0x1017A3C0 with the zone id). So textures registered while the zone loads take part.
3. Match: bytes 8..15 of the name (the local half, 8 bytes, padding included) equal bytes 8..15 of the entry name. The namespace half is ignored. The compare is a plain byte compare, so high bytes can match here.
4. The first match wins. DAT 0 `syst/effe` entries come first, because DAT 0 loads at startup.

### Miss

- No match in either tier stores 0. The chunk keeps no texture. Nothing falls back to the Img chunk's 4-character id. No truncated-name tier exists.

## Shipped data (census, 83858 names)

Classes: R1 = tier 1. R2 = tier 2a (`syst/effe`). R2z = no tier 1 or 2a hit, but the local half matches an Img in the same DAT. That Img takes part only when the DAT loads during the zone load (tier 2b). R- = no candidate. K = the Kuluu tier that binds (K1 qualified, K2 local-only, K3 truncated chunk id). `samebytes` = a different Img with identical bytes.

| Class | 0x1F | 0x21 | 0x25 | Total |
| --- | --- | --- | --- | --- |
| R1, Kuluu same Img | 70046 | 11797 | 565 | 82408 |
| R1, Kuluu other Img, same bytes | 478 | 601 | 95 | 1174 |
| R1, Kuluu other Img, different bytes | 18 | 154 | 0 | 172 |
| R1, Kuluu only through K3 (name has bytes >= 0x80) | 2 | 0 | 0 | 2 |
| R2 (`syst/effe`), Kuluu binds a same-DAT Img by K2 | 1 | 0 | 0 | 1 |
| R2z, zone-style top folder | 14 | 12 | 0 | 26 |
| R2z, other top folder | 11 | 5 | 0 | 16 |
| R-, Kuluu binds by K3 | 3 | 0 | 0 | 3 |
| R-, Kuluu binds nothing | 28 | 8 | 20 | 56 |

- Blank names (16 spaces): 17, all weighted meshes. Both clients leave them untextured.
- Names with a byte >= 0x80: 2. Names with a NUL byte: 2.
- D3m material counts: 633 D3m chunks carry two or more materials (up to 13). Kuluu reads only the first.

### Examples

- Tier 1 nearest-folder: `ROM/259/100.DAT mt_e/war0/fir2` names `eff     aur1    `. Reference binds `mt_e/war0/aur1`. Kuluu binds `mt_e/mnk0/aur1` (last insert in the flat map; different bytes).
- Tier 1 sheet: `ROM/0/101.DAT f_me/weat/dust/lf01/lf01` names `lf01    lf01    `. Reference binds `weat/dust/lf01/lf01`. Kuluu binds `weat/suny/lf01/lf01`.
- Tier 2a (`syst/effe` local-only): `ROM/350/34.DAT eis_/rifu` names `eisyou3 ei31    `. The same-DAT Img `eis_/ei31` is named `eis_mteoei31    `, so tier 1 misses.
  Reference binds DAT 0 `syst/effe/ei31` (`eisyou3 ei31    `). Kuluu binds the same-DAT `eis_/ei31` through its local-only tier (different bytes).
- Tier 2b (zone load, local-only): `ROM4/0/29.DAT d_at/weat/clod/cld1` (and `cld2`, `cld3`) names `clo1    kumori  `. No Img in `weat/clod` matches.
  The first same-DAT Img with local `kumori  ` is `weat/thdr/kumo` (`thdr    kumori  `). Kuluu binds `weat/thdr/kmi2/kumo` (`kaminarikumori  `, last insert, different bytes).
- No reference tier: `ROM4/0/26.DAT d_at/weat/clod/cld1..cld3` name `clo1    kumori  `. No Img in the DAT has that local half; `weat/suny/kumo` is `suny    kumotes1`.
  Reference binds nothing, unless another zone-load texture carries `kumori  `. Kuluu binds `weat/suny/kumo` through the truncated chunk id `kumo`.
- High-byte name: `ROM/159/115.DAT bh_s/kn` and `ROM/164/72.DAT at_i/rh` name a Shift-JIS local half. Tier 1 cannot match them. Tier 2 can only if the DAT loads during the zone load.
  Kuluu binds them through K3.

## Kuluu comparison

Kuluu paths:
- Action and effect generators: `kuluu-render-effects/src/particle_sim.rs` `resolve_mesh` (StaticMesh, WeightedMesh and SpriteSheet arms).
- Zone generators: `kuluu-render-gfx/src/mesh_link.rs` `link_d3m`, `link_sprite_sheet`, `link_weighted_mesh` and `TextureTiers::find`.
- Maps: `kuluu-render-gfx/src/action_assets.rs` Img arm of the chunk walk (`images_by_qualified_name`, `images_by_name`, `images`).
  Each map is flat per DAT, and a later chunk overwrites an earlier one.
- Names: `ffxi-dat/src/texture.rs` `split_qualified_name` and `token`. Tokens stop at the first byte outside 0x20..0x7E and are trimmed.

| Rule | Reference | Kuluu | Class |
| --- | --- | --- | --- |
| Resolution time | DAT load, pass 2 | generator start or zone link build | matches (same outcome while tiers agree) |
| Tier 1 scope | enclosing folder subtree | whole DAT (flat map), then DAT 0 | fixed in Kuluu: kuluu-next-dwfc.4.35 |
| Tier 1 tie-break | first in file order | last inserted | fixed in Kuluu: kuluu-next-dwfc.4.35 |
| Tier 1 compare | raw 16 bytes, case-sensitive | trimmed ASCII tokens, case-sensitive | matches for printable space-padded names; the high-byte case is below |
| Tier 2 candidates | DAT 0 `syst/effe` direct Imgs, and zone-load textures | own DAT by local, then DAT 0 by pair and by local | fixed in Kuluu: kuluu-next-dwfc.4.36 |
| Tier 2 compare | 8 local bytes, first registered | trimmed local token, last inserted | fixed in Kuluu: kuluu-next-dwfc.4.36 |
| Truncated chunk-id tier | none | D3m only, last tier | fixed in Kuluu: kuluu-next-dwfc.4.36 |
| Miss | no texture; the stage table stays the textured one and the texel is white | the same (docs/missing-texture-stage-tables-implement-084c-w801-20261227.json) | matches |
| Blank name | compared, never matches in shipped data | skipped | matches |
| High-byte names in tier 1 | never match (sign quirk) | never match, the quirk is matched (coordinator decision, kuluu-next-dwfc.4.35) | matches |
| D3m materials 2..n | each resolved | ignored | undecided: the per-material draw contract is not recorded |

## Uncertain

- The exact DAT set registered inside the zone-load window (tier 2b) is not probed. The census treats it as the zone DAT only, by top-folder shape.
  A live probe can read entry +0x34 over the registry list at [0x1047CB20]+8.
- The 16 R2z links in non-zone-style DATs (for example `ROM/185/5.DAT dm2_/pp`, `ROM/224/27.DAT ybm_/km`) bind in the reference only if their DAT loads during the zone load.
- The use of the lens-flare sheet name copy at node +0x44 is not traced.

## Kuluu implementation

- `ffxi-dat/src/texture.rs` `img_raw_name`, `link_name_matches_img` and `local_half` hold the compares.
- Zone links: `kuluu-render-gfx/src/mesh_link.rs` `link_texture`. It treats the zone DAT as the only zone-load DAT.
- Action DATs: `kuluu-render-gfx/src/action_assets/texture_links.rs`. Tier 1 resolves at parse time. `ActionAssets::mesh_texture` applies tier 2.
