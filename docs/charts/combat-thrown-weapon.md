# Thrown weapon ranged attack

Static chart, game 30261102_0 (`build/reference-november` translation and that game's DAT files). No trial.

## Thrown chakram routines, gun case and idle weapon

Question: for a thrown weapon, which routines and sounds play, when does the held model hide and return,
where does the idle weapon hang, and which condition draws a gun's case?

### Which routines run

- s2c 0x028 category 12 (start) and category 2 (finish) start the routine named by the command argument.
  LSB sends `calg` and `shlg`. Both are in the race base file (Hume male `ROM/27/82.DAT`).
- `calg` runs common `hwso`, then starts `lcNN`. `shlg` runs `hwso`, then starts `lsNN`, then `wash` (a 60-tick actor lock).
- `NN` is byte 0x0E of the `info` chunk of the equipped models; the first value that is not negative wins.
  Every Hume male main weapon model holds 0xFF, so the ranged model decides.
  Values read: bow 6, gun and crossbow 3, chakram and boomerang 4.
- `hwso`: show part slot 2 (`wep2`, the ranged mesh); for an engaged actor, hide slots 1 and 0 (sub and main).

### Chakram (NN = 04)

Chakram (LSB item 17284, model 27) is file 9443 (`ROM/31/86.DAT`) for Hume male. Sound ids are from that file.

| Routine | Tick | Command |
| --- | --- | --- |
| `lc04` | 0 | body motion `na0` |
| `lc04` | 14 | weapon routine `lgin` (sound 6111) |
| `lc04` | 56 | loop motion `na1` |
| `ls04` | 0 | stop `lc04`; `hwso` |
| `ls04` | 30 | body motion `na2`, duration 160; weapon routine `kalg` (sound 6113) |
| `ls04` | 66 | common `ldad` (damage on the target) |
| `ls04` | 100 | weapon routine `chlg` (sound 6094) |
| `ls04` | 144 | weapon routine `lgot` (sound 6112) |

No `ls04` command hides slot 2. The clips hide the held chakram by scaling its joint (Hume male joint 89) to 0:

| Clip | Frames | Joint 89 scale |
| --- | --- | --- |
| `na0` (wind-up) | 15 | 0 in frames 0-5, grows, 1 in frames 8-14 |
| `na1` (hold) | 16 | 1 |
| `na2` (throw) | 81 | 1 in frames 0-15, 0 in 16-45, 1 in 46-66, 0 in 68-80 |

- So the chakram leaves the hand at `na2` frame 16, is in the hand again from frame 46, and is gone from frame 68.
- `ls04` holds no particle generator command.

Hit effect. Race routine `lhit` and common `hitl` run the weapon's `eflg`, then its `selg` (sound 6114).
The chain to `lhit`: `ls??` runs common `ldad` (`atpr`, `daml`, damage callback, `crtl`). For a hit,
`daml` runs `ldam` on the target. The race file's `ldam`, and the `ldam` of the model files that hold
one with `lhit` (506 files of ROM 0-39), runs `lhit` back on the attacker. So a miss plays no `eflg`.
The chakram's `eflg` runs common `sho1`, which starts generators `gs11`, `gs10` and `gs12`.
The bow and gun use the same chain with their own sounds: longbow 6095-6098, matchlock gun 6099-6102.

### Gun

- Gun `ls03`: stop `lc03`, `hwso`, motion `gu2`, `kalg`, `ldad`, `lgot`.
- Gun models hold one `wep2` mesh on joint 89 and no case mesh (24 of the LSB gun-class models for Hume male).
  No condition that draws a separate gun case was found.
  Bows and most crossbows hold a second `wep2` mesh (joint 91 for the quiver, joint 90 for the bolt case).
  Every `wep2` mesh shows and hides together with slot 2.

### Idle weapon

- The actor update's default weapon set shows slots 0 and 1 and hides slot 2. It runs for actor byte `+0xEE` of 0 or 6,
  whether or not the actor is engaged. So an idle actor draws no ranged weapon, quiver or bolt case at the hip or elsewhere.

### Inputs

Category and command argument of s2c 0x028, the ranged model's `info` byte, engaged status, actor byte `+0xEE`.

### Where it was read

- Handler `0x1009e400`; finish `0x100cf030`, start `0x100cee40`, lookup `0x100ce480`.
- Interpreter `0x10057fb0` (jump table `0x1005dc1c`): 0x75 at `0x1005be14`, 0x76 and 0x77 at `0x1005adb5`.
- Weapon info assembly `0x100cf210` (chunk type 0x45, data `+0x0E` to actor `+0x886`), getter `0x100d04b0`.
- Model file table `0x10360378` (race), 0x30 bytes per slot, slot 8 ranged; lookup in `0x100d2f60`.
- Show `0x100d5f10`, hide `0x100d60e0`, actor update `0x100c83c0` (default set at `0x100c87c7`).

### Unknowns

- Ticks of the `na2` scale changes. At 2 ticks for each frame they are about 62, 122 and 166; the clip rate was not read.
- Whether the client draws a flying chakram. `ldad` runs `atpr`, which was not followed.
- What runs `hitl`. No routine in common or the Hume male race file links it.
- The meaning of opcodes 0x56 and 0x89 in `ls04`, and that 0x5F stops and 0x57 runs a weapon routine (inferred from names).
- The meaning of actor byte `+0xEE`, and whether the update runs before the first change after a model load.
- The `info` byte when the ranged slot is empty and only ammunition is thrown.
- Other races' clips and joints.
