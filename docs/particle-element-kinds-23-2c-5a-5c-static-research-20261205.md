# Particle generator kinds 0x23, 0x2C, 0x5A and 0x5C: static research

Beads: `kuluu-next-dwfc.5.20` (draw half), `kuluu-next-dwfc.5.6` (element classes).
Author: impl-ptcl-w73, 2026-12-05. Static research only. No client launch, no live trial.

## Identity

- Kuluu `main` at `cf7cdae8`. Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Game `30261102_0`.
- `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Generated tree `build/reference-november/generated/all/` (`funcs_004.c`, `funcs_005.c`).
  Unpacked image SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Game data: `build/game-installs/30261102_0`, every `.DAT` scanned with throwaway scripts that are not committed.
- VAs are locators in this build only. Generated C was read as evidence. No code was copied into Kuluu.

## Result

| Kind | Shipped generators | Linked name | Reference outcome |
| --- | --- | --- | --- |
| 0x23 | 1: `ROM/16/86.DAT` `uran/g012` | `vlin` | No element. Nothing draws. |
| 0x2C | 8: `ROM/0/28.DAT` `selp/wat1`, `ROM/0/32.DAT` `dun_/wat1`, `ROM/0/33.DAT` `town/wat1` (link `wate`); `ROM/0/52.DAT` `h_gu/effe/ekn1..ekn3/wave`, `ROM/1/6.DAT` and `ROM/1/8.DAT` `d_gh/effe/miz1/wave` (link `wave`) | `wate`, `wave` | No element. Nothing draws. |
| 0x5A | 7: `ROM/128/76.DAT` `eld_/g001`, `ROM/155/39.DAT` `pro_/g001`, `ROM/16/98.DAT` `yam_/mt00`, `ROM2/23/93.DAT` `kam_/g001`, `ROM2/23/94.DAT` `jir_/g001`, `ROM2/23/95.DAT` `jir_/g001` and `jir_/gp01` | `disg` | No element. Nothing draws. |
| 0x5C | 7: `ROM/0/27.DAT` `damv/dam0`, `dam1`, `cur0`, `cur1`, `mis0`, `mis1`; `ROM/171/90.DAT` `evte/fire` | `damv` | One combat-text element per emission. |

The generator itself still starts, runs its timers and can be stopped for every kind. Only element creation differs.

## Evidence

### Resource link at load

1. The generator loader (`0x10049570`) runs before the first emission (`0x1004822a`). It reads the op 0x01 kind byte at record +0x21.
2. It remaps only 0x0B and 0x0C to 0x1F, 0x0E and 0x39 to 0x21, and 0x1D to 0x25 (index table `0x100496b4`, jump table `0x100496a4`, kinds 0x0B..0x39).
   Other kinds keep their own value as the resource kind.
3. Kinds 0x57, 0x47, 0x22, 0x24 and 0x5C store the marker 1 in the record's resource slot (record +0x08). No lookup happens.
4. Every other kind searches the resource tree for a chunk whose kind equals the resource kind and whose name equals the linked name (`0x10072290`, `0x100722c0`).
   Only kind 0x1F has the MMB fallback.

### Element creation

1. The creation op (`0x10050d26`) copies the resource slot (`0x10050d5c`, `0x10052870`).
2. A slot of 0 ends the op with no element (`0x10050d7c` to `0x10052427`). A slot of 1 continues with no resource. A real pointer continues with that resource.
3. Then the class switch runs: 0x23 to `0x100510fc`, 0x5A to `0x10050f0a`, 0x5C to `0x10051082` (constructor `0x10041f40`). 0x2C takes the generic element `0x1005117a`.

### Shipped data

- A strict scan walks every chunk DAT whose chunk chain covers the whole file (49145 files).
  No file holds a chunk of kind 0x23, 0x2C, 0x5A or 0x5C under any name.
- So the lookup for `vlin`, `wate`, `wave` and `disg` finds nothing, the slot stays 0, and those generators never create an element.
- The Yughott Grotto pairing (docs/effects-cutscene-paired-observations-20261202.json) is consistent with this result.
  Both clients drew the same mist while Kuluu did not create the 0x2C element.

### Kind 0x5C: combat text

- The constructor reads the owning effect routine. A routine named `misv` selects the Miss glyph. Otherwise the text is the routine's integer value printed in decimal.
  It also copies one more routine word into the element. Its meaning was not traced.
- `ROM/0/27.DAT` holds the routines `damv`, `misv` and `curv` and generator pairs per routine.
  The 0x5C generators carry the text. Each one has a 0x0B `hit8` partner (`dam2`, `cur2`, `mis2`) with the same keyframe set.
- Authored setup, from the DAT:

| Generator | Life (frames) | Base colour (RGB) | Keyframes |
| --- | --- | --- | --- |
| `dam0` | 48 | 0x80 0x80 0x80 | `c0py` position Y, `d0sx`/`d0sy` scale, `c0ca` alpha |
| `dam1` | 48 | 0x96 0x26 0x26 | `c0py`, `k001`/`k002` scale, `c1ca` alpha |
| `cur0` | 48 | 0x80 0x80 0x80 | `c0py`, `c0sx`/`c0sy`, `c0ca` |
| `cur1` | 48 | 0x26 0x3C 0xAA | `c0py`, `c1sx`/`c1sy`, `c1ca` |
| `mis0` | 46 | 0x7A 0x8C 0x7A | `m0py` position Y, `m1rz` rotation Z, `d0sx`/`d0sy`, `c0ca` |
| `mis1` | 48 | 0x46 0x0F 0x64 | `m0py`, `m1rz`, `m1sx`/`m1sy`, `c1ca` |

- `ROM/171/90.DAT` `evte/fire` has no combat routine as its owner, so its text stays empty. Inferred; not observed.
- Kuluu already draws this information from the 0x028 result in `kuluu-render/src/combat_popup.rs` (docs/combat-popup-observations.md).
  The observed colours agree: near white on another actor, salmon red on the local player, light green Miss.

## Kuluu contract

- `ffxi-dat` parses the four kinds into `ElementGeneratorDef` and states the outcome per kind (`ElementOutcome`).
- The particle simulator creates no element for 0x23, 0x2C and 0x5A, because Kuluu has no resource of those kinds and the install carries none.
- The particle simulator draws no 0x5C element. `CombatPopupPlugin` owns combat text, so a second drawing would duplicate it.

## Open questions

- Cure values (`curv`, `cur0`/`cur1`) have no Kuluu owner. `CombatPopupText` has only damage and Miss. A paired Cure observation decides whether the reference shows them.
- Which routine picks `dam0` or `dam1`, and `mis0` or `mis1`, was not traced. Kuluu's combat popup colours come from observation.
- Kuluu has no s2c 0x038 handler, so the Dangruf Wadi `kan1`..`kan3` routines never start in Kuluu. Their steam and splash generators are missing even though `wave` draws nothing in either client.
- A live census at Dangruf Wadi after `kan1` should show the `wave` generator with zero elements in the reference. This confirms the static result.
