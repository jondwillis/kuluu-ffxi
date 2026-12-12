# Synmob corpse removal: `dead` routines that fade the body

Bead: `kuluu-next-w7r7.67`. Actor: `implement-6da8-w10`. Game `30261102_0`. Recorded 2026-12-11.
Method: static DAT reading with `ffxi-dat` (`Scheduler::parse`, `parse_mo2`) through a scratch dump tool outside the repository.
The opcode handlers were located in the pinned reference (`reference/xi-on-anything` 4cb22de) by reading the stage jump table at `0x1005dc1c` (index = opcode - 2) from the recomp's unpacked image of FFXiMain.dll `d809ebe3...` (`build/reference-november/generated/FFXiMain.unpacked.dll`, sha256 `9ffe724c...`).
The recomp C was read as evidence only.
Model to file id: `kuluu-render/src/look_resolver.rs` `npc_dat_id`.
Frames are 60 per second. A stage fires at the sum of the delays of the stages before it, as in `docs/garuda-dead-routine-spell-effect-research-20261206.md`.

## Rule

A mob's body leaves at death in 1 to 3 s only when its `dead` routine, a subroutine it calls, or a spell effect it starts contains a caster colour stage (opcode `0x29`) to alpha 0.
The colour task outlives the routine: the body stays invisible after the routine ends, until the entity ends.
The entity itself (and its server despawn) follows the normal corpse sequence of `kuluu-render/src/corpse_fade.rs`.
Models without such a stage keep the body through the normal hold (Alexander 1834 and model 2824 here).

Opcode `0x29` (handler `0x1005bd1c`) and `0x2A` (`0x1005bd7a`) build a 0x88-byte colour interpolation task on the caster or the target.
The RGBA payload is the destination. 128 per channel is the neutral colour. The duration is in frames, and 0 means at once.
Opcode `0x78` (handler `0x1005bf72`) plays a sound whose four-character id ("0a" plus two characters) comes from a per-actor field. It does not hide the actor; the name `DisplayDead` in `ffxi-dat` is a lead that this build does not support.
`0x3D` (`0x1005d7d9`) opens a random block that `0x3E` closes. `vded` uses it to pick one of three death voices.

## Model timelines

| Model | File id | Path | SHA-256 prefix | Body removal |
| --- | --- | --- | --- | --- |
| 11 earth_elemental | 1311 | `ROM/97/61.DAT` | `9bd612f179ba5d28` | `ele_/dead`: fade starts at frame 120 (2.00 s), alpha 0 at frame 170 (2.83 s) |
| 2782 rocks | 53077 | `ROM9/2/54.DAT` | `8b3cb425d0903707` | `obj_/dead` calls `obj_/liwa/efde` (opcode `0x57`): alpha 0 at once at frame 68 (1.13 s) |
| 27 alexander | 1327 | `ROM/238/47.DAT` | `bb91fdee353aac42` | `alex/dead` starts spell effect 624, file 3424 `ROM/238/51.DAT` (`f296f6464ccfa51e`), `alex/main`: fade starts at frame 120 (2.00 s), alpha 0 at frame 191 (3.18 s) |
| 1865 medusa | 52160 | `ROM4/13/4.DAT` | `a6ebe813bb5ca205` | none: `lami/dead` has no colour stage |

### 11 `ele_/dead` (also run by `ele_/sdep`)

| Frame | s | Stage |
| --- | --- | --- |
| 0 | 0.00 | Motion `ded?` (clips `ded0`, 1 bone, and `ded1`, 14 bones: 27 keyframes, speed 0.4) for 120 frames |
| 10 | 0.17 | Subroutine `vded` (one of three death sounds `ded1`..`ded3`) |
| 18 | 0.30 | Particle `nag0`, 6 frames |
| 98 | 1.63 | Particle `pou0`, 10 frames |
| 100 | 1.67 | Generator hand-off `ele0` to `ele1`; particle `san0`, 8 frames |
| 110 | 1.83 | Particle `kir0`, 70 frames |
| 120 | 2.00 | Motion `cor?` (2 frames); caster colour to (128,128,128,0) over 50 frames |
| 130 | 2.17 | Generator hand-off `tub0` to `tub1` |
| 180 | 3.00 | Routine end |

`ele_/corp` (a body that loads already dead) plays only `cor?`; it has no fade.

### 2782 `obj_/dead` and `obj_/liwa/efde`

`dead` calls `efde` at frame 0, plays `cor?` for 2 frames, and ends at frame 2.
`efde` keeps running: sound `4127` at 0; dust and rock particles `lsm4`, `roc3`, `lhs1`, `lsm2`, `roc1`, `lsm1`, `lsm3`, `roc2` from frame 0 to frame 48 (the longest, `lsm3`, lasts 76 frames from 46); caster colour to alpha 0 at once at frame 68 (1.13 s); end at frame 310 (5.17 s).
`efde` lives in the nested directory `liwa`. `liwa/a128` sets the colour to opaque at once. `corp` has no stages.

### 27 `alex/dead` and effect 3424 `alex/main`

`alex/dead` and `alex/sdep` start spell effect 624. `alex/corp` and `alex/scop` set alpha 0 at frame 0 (a body that loads dead is invisible).
Effect `main`: locks for 270 frames; motions `wz30`, then `wz31` at 72; sound `2002` at 72; at 76 opcodes `0x46` (mode-1 colour to alpha 18 over 35), `0x40` (object `un  ` for 95), `0x43` (scalar 0.6 over 65); subroutine `sub0` at 87 (particles `in00` 70 frames, the light column, and `pp00` 120 frames, both at 87; `ds00` at 98); caster colour to (128,128,128,0) from frame 120 over 71 frames; particle `kn00` at 125; more `0x46` and `0x43` to zero at 134 and 191; motions `wz41` and `wz40` at 192; end at 317 (5.28 s).
The pattern matches the Garuda effect 3413. The meaning of `0x46`, `0x40` and `0x43` is not established.

### 1865 `lami/dead`

Motion `ded?` (`ded0`, 60 keyframes, speed 0.65) for 203 frames; subroutine `vded` at 0 (opcode `0x03`); opcode `0x78` at 128; motion `cor0` at 203; end at 205.
No routine in the DAT fades the actor to alpha 0 (only `pop0` fades in from black). The `cor0` pose does not scale the body to zero.
The reference removes the body in about 3 s (survey-67d9-p137). That removal is not explained by the model DAT. It needs a live reference trace.

## Supporting models (same rule)

| Model | Routine | Alpha 0 | Reference observation |
| --- | --- | --- | --- |
| 1829 odin | `odin/dead` calls `od_k/kie0` | frame 115 (1.92 s) | gone at about 1.5 s (survey-131d-w273) |
| 2780 sere_stump | `obj_/dead` calls `stmp/efde` | at once, frame 10 | gone by 16 s (survey-67d9-p153) |
| 2777 erupting_geyser | `obj_/dead` calls `iwa_/efde` | at once, frame 47 | gone by 16 s (survey-67d9-p153) |
| 1834 alexander | `alex/dead` calls `kie0`, absent from this DAT | none | body kept in both clients (survey-67d9-p144) |
| 2824 | `obj_/dead` calls `mtra/efof` | none | Kuluu keeps it about 16 s; reference not checked |
