# Door-type lamp light routines: static research (kuluu-next-fk50.98)

Date 2026-12-05. Actor `implement-ec11-r98`. Static research only; no client was launched.
Behaviour descriptions only. No recomp output is reproduced. Addresses are provenance, not code.

## Identities

- Reference pin `4cb22de` (`reference/xi-on-anything`), `generated/FFXiMain.unpacked.dll`, disassembly comments in `generated/all/funcs_005.c`, `funcs_010.c`, `funcs_012.c`.
- Game `build/game-installs/30261102_0`. Zone 245 (Lower Jeuno) DAT is file 345, `ROM/1/41.DAT`, sha256 `eda5020a9d10f1850dfb2493cc5ceddb9b0009cd84a18431566c309a891812e2`.
- Server image `3177d4f6`, LSB `73e01519`: lamps are door-type NPCs `_l00` to `_l11`, ids 17780881 to 17780892 (see `docs/lock-bundle-8nbt-runsheet-20261202.md` section 14).
- Earlier live observation: survey-e1c4-ya, 2026-12-01. After `setAnimation(8)` on 17780881 the reference lantern turned warm yellow with a glow over the pillar and arch. Its artifacts are not on disk now.

## Zone DAT layout of one lamp (interoperability contract)

The directory `/t_ju/door/_l00` (FourCC = the NPC name) holds two subdirectories and no routine of its own:

| Path | Kind | Content |
| --- | --- | --- |
| `_l00/ligh/evst` | scheduler | at frame 0: op 0x73 start routine `lton`; length 60 frames |
| `_l00/ligh/ints` | scheduler | same as `evst` |
| `_l00/ligh/eved` | scheduler | at frame 0: op 0x5F stop routine `lton`; length 187 frames |
| `_l00/ligh/inte` | scheduler | same as `eved`, length 159 frames |
| `_l00/lt08/lton` | scheduler | at frame 0: op 0x02 start `RR09`, op 0x02 start `sw09`; length 60 frames; no auto-start marker |
| `_l00/lt08/RR09` | generator | linked kind 0x0B, mesh `rnp2` (an MMB in the same directory) |
| `_l00/lt08/sw09` | generator | linked kind 0x0E, sprite sheet `ligh` |
| `_l00/lt08/aflt`, `gtaf` | keyframes | alpha tracks of `RR09` and `sw09` |
| `_l00/lt08/ligh`, `trrp` | images | halo texture and glass texture |
| `_l00/lt08/rnp2`, `rnp0` | MMB | lit-glass meshes (`rnp0` is used by `_l09` to `_l11`) |

The `ltNN` number does not equal the `_lNN` number. Each `_lNN` directory holds exactly one `lton`.
The zone MZB (`/t_ju/mode/jun_`, 704 placements) has keyed placement groups only for `_6t1` to `_6tj`. No placement has a `_l..` block id.
The lamp post and lantern body are ordinary unkeyed placements, always drawn.

Census: 929 `evst`/`eved`/`ints`/`inte` routines in zone DATs 0 to 299 of this install (for example zones 48, 151, 160). The pattern is not specific to Jeuno.

## Generator parameters

Both generators: additive blend, no depth write, fog on, unlit, not continuous, no auto-run bit. Element life 140 frames, variance 20 (60 frames per second).
Alpha comes from a keyframe track: 0 at birth, peak at half life, 0 at death. Draw distance fade 25 to 30 yalms, emit cull 30 yalms.

| Generator | Position (zone) | Mesh | Size | Colour (bytes) | Alpha peak |
| --- | --- | --- | --- | --- | --- |
| `RR09` | (-118.076, -6.500, -171.240), rotation (-pi, pi/3, -pi) | MMB `rnp2`, texture `trrp`, 22 vertices, 8 triangles | local box x -0.24..0.24, y 0.11..1.07, z 1.35..1.85, scale 1 | 178, 148, 88 | 0.34 |
| `sw09` | (-116.676, -5.919, -172.031) | sprite sheet `ligh` (texture `effect light2`), camera billboard | quad about 3.94 units, scale 0.8, so about 3.15 yalms | 168, 128, 68 | 0.18 |

`RR09` sits 5.3 yalms above the NPC position, at the post head. Its mesh lies 1.35 to 1.85 yalms out and 0.1 to 1.1 yalms below that point, on the lantern glass.
`sw09` is at the centre of that mesh, so the halo is centred on the lantern. The large additive halo is what lights the pillar and arch in the reference frame.
No point-light generator (linked kind 0x47) is in the lamp directory. The zone point lights `/t_ju/mode/pl/pl00` to `pl09` are separate and the lamp state does not switch them.

## Reference behaviour

1. Door actor setup (VA 0x100ACBA0) stores the FourCC and looks up a keyed placement group with that block id (VA 0x1017AD90).
   - Group present (a swinging door): the open routine is `open` and the close routine is `clos`.
   - No group (the lamps): the open routine is `evst` and the close routine is `eved`.
   Both are searched in the FourCC directory with the nearest-first widening search (VA 0x10072290), so the nested `ligh/evst` is found.
2. On arrival (VA 0x10090597): animation 8, 26 or 29 runs the arrival-open routine; 45 runs it with a flag; every other value runs the arrival-close routine.
   Arrival-open is `into` with a group and `ints` without one (VA 0x100AD060). Arrival-close is `intc` or `inte` (VA 0x100AD130).
   If the arrival routine is missing, the client runs the open or close routine instead.
3. On a change of animation for a door-type actor (switch at VA 0x1008C8B0): 8 runs the open routine (`evst`), 9 runs the close routine (`eved`), 45 runs the open routine with a flag.
4. Op 0x73 (handler VA 0x1005946D) resolves the named routine with the same nearest-first search from the running routine's directory, so `_l00/ligh/evst` finds `_l00/lt08/lton`.
   It starts that routine on the same source and target with the loop flag set (task byte +0x141).
   At its end a routine with the loop flag, or with the auto-start marker, restarts instead of finishing (VA 0x10057C20). So `lton` repeats every 60 frames until stopped.
5. Each `lton` pass starts one clone of `RR09` and one of `sw09`. They are not auto-run and the stage duration is 0, so each clone has an emission window of 1 frame and emits one element (rule 1 of `docs/routine-auto-run-generator-observations-20261129.json`).
   With a 60-frame period and 120 to 160 frames of life, two or three elements of each generator overlap. The result is a steady glow with a small shimmer.
6. Op 0x5F (handler VA 0x10059B95, `docs/reference-citation-effects-scheduler-contracts.json`) destroys every running task of the named routine resource. Each lamp has its own `lton`, so only that lamp stops.
   Live elements are attached to the actor, not the routine, so they finish their life. The lamp fades out over at most 160 frames (2.7 s).

## Observable specification

- Animation 9, or arrival with animation 9: lantern drawn dark. No glass glow, no halo.
- Animation 8 after 9: within one frame the first glass and halo elements appear at alpha 0 and rise to the peak in 60 to 80 frames (1.0 to 1.3 s). Then the glow is steady while the animation stays 8.
- Arrival with animation 8: same as the change to 8 (`ints` equals `evst`). No pre-lit snap.
- Animation 9 after 8: no new elements; the glow fades to dark in at most 160 frames (2.7 s).
- Lit presentation: warm yellow additive glass glow (colour 178, 148, 88, peak alpha 0.34 per element) and a warm additive billboard halo about 3.15 yalms wide (168, 128, 68, peak alpha 0.18) centred on the lantern. Both fade out between 25 and 30 yalms.
- No dynamic light source. Surfaces near the lamp brighten only where the additive halo covers them.

## Uncertainty

- The fade-in and fade-out durations are derived from DAT data and the static task rules. They were not measured live.
- The reference frame `ref/jod_2.png` is not on disk. That the pillar and arch glow is the halo, not a light, is an inference from the absence of any light source in the lamp directory.
- The arrival flag for animation 45 and the effect of the keyed-group toggle (VA 0x1017AC40) were not traced. They do not apply to lamps.
