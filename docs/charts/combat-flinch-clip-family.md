# Flinch clip family

Game 30261102_0 (`build/reference-november` translation and that game's DAT files), reference pin 4cb22de1.
The selector, its inputs and the fallback are static reading. A short reference run on 2027-01-02 confirmed the cases marked "seen".
It ran with `--timing` on the shared server, in East Ronfaure. Traces: `artifacts/implement-ae58-w6/`.

## Flinch clip by movement and authored side

Question: what picks `dfm?`, `dbm?`, `dfi?` or `dbi?` for a flinch, and what happens when the model lacks the picked clip?

### Inputs

- Moving: whether the victim's own position changed by more than 0.02 yalm (3D) in its last actor update.
  The actor update writes this byte (`+0xF8`) each time, so it holds no memory and no smoothing.
  It does not depend on the actor kind. Players, NPCs and monsters use the same test.
- Authored side: the u32 at `+0x1C` of the damage stage (routine opcodes `0x21` and `0x25`).
  0 means "use the source side", 1 means front, and 2 means back.
- Source side: front when the other actor of the stage is ahead of the victim's heading (dot product above 0), else back.
  Exactly level with the victim counts as back. A source at the victim's own position counts as back.

### Rule

| Victim | Authored 0, source ahead | Authored 0, source behind | Authored 1 | Authored 2 |
| --- | --- | --- | --- | --- |
| Still | `dfi?` | `dbi?` | `dfi?` | `dbi?` |
| Moving | `dfm?` | `dfm?` | `dfm?` | `dbm?` |

- A moving victim that is hit from behind by an authored-0 stage plays the front clip `dfm?`. The source side is not read.
- Casting, swinging and being engaged are not inputs.
- All four families go to motion slot 5, with the same level strength, loops and blend times. The final digit of the clip does not set the slot.
- Admission is unchanged: level above 0, not defeated, not on a chocobo or mount, and no animation lock.

### Fallback

There is none between families. The request names one family, and a family that the search does not find plays nothing.
The search order is the attached motion files (battle and weapon), then the base model file. The first match fills slot 5.
The base file search has one more gate. A player-race actor that is not mounted and has no attached motion file does not search its base file.
That actor plays no flinch, although its base file holds `dfm1` and `dbm1`.

### When the moving byte is set

| Victim | Seen |
| --- | --- |
| Own player | Set on each update while it walks or runs; clear when it stands. |
| Monster that chases | Set on each update of the run (54 in a row); clear in `btl?` and `at??`. |
| Other player | Set for the 4 updates after each position report, then clear until the next report. Most updates of a run read as still. |

The last row follows from the four-update ramp of a reported position (`docs/remote-pc-motion-observations.json`).
The drawn body keeps moving between the ramps, so the drawn motion is the wrong input for another player.

### Seen in the reference

Trigger: s2c `0x038` with routine `damg` on the victim, source equal to the victim, so the source side is back.

| Victim | State | Clip |
| --- | --- | --- |
| Own player | still, `idl?` | `dbi6`, 2 of 2 |
| Own player | running, `run?` | `dfm1`, 3 of 3 |
| Forest Hare, model 268 | still, `btl?` | `dbi0`, 4 of 4 |
| Forest Hare, model 268 | running, `run?` | `dfm0`, 1 of 1 |

A paired run of 2027-01-02 added these cases, with a synthetic s2c `0x028` hit of distortion 3. Traces: `artifacts/implement-ae58-w39/`.

| Victim | State | Clip |
| --- | --- | --- |
| Other player, source behind | running, `run?`, report position moving | `dfm1`, 17 hits |
| Other player, source behind | running, `run?`, report position resting | `dbi6`, 12 hits |
| Model 1106 (no `dfi?`), source ahead | still | no clip, 3 of 3 |
| Model 1106, source behind | still | `dbi0`, 3 of 3 |

Earlier records give `dfi6` and `dfi0` for a still victim with the source ahead
(`docs/reaction-motion-observable-rule-implement-5f9d-w16-20261228.json`).

### Which files hold the clips

Player races. The offset is from the race base file (7072, 10248, 13424, 16600, 19776, 23176, 26352).

| File | Clips |
| --- | --- |
| Base, +0 | `dfm1`, `dbm1` |
| Battle, +3 and +4 | `dfi6`, `dbi6`; Tarutaru also `dfm2`, `dbm2` |
| Weapon motions, +2600 to +2610 | `dfm?`, `dbm?` |
| Weapon motions, +2728 to +2738 and +2856 to +2866 | `dfi?`, `dbi?` |

So every player race holds all four families, in different files. This is why a player needs no fallback.

NPC and monster models with at least one family, 1327 files:

| Families | Models |
| --- | --- |
| All four | 1277 |
| `dfi?`, `dbi?` only | 38: 258, 259, 262, 267, 279, 282, 283, 452, 1123, 1124, 1126, 1127, 1128, 1134, 1135, 1137, 1138, 1139, 1142, 1144, 1182, 1314, 1812, 1869, 1870, 1932, 2098, 2099, 2184, 2239, 2330, 2331, 2666, 2951, 2952, 2953, 3012, 3097 |
| `dbi?`, `dfm?`, `dbm?`, no `dfi?` | 12: 1106, 1107, 1108, 1110, 1111, 1867, 3572, 3614, 3615, 3616, 3617, 3618 |

The 38 play nothing while they move. The 12 play nothing when they stand and the pick is `dfi?`.

Authored side. Every damage stage in the game's files is nine words long, and the value is always 0, 1 or 2.

| Opcode | 0 | 1 | 2 |
| --- | --- | --- | --- |
| `0x21`, on the routine's actor | 3769 | 5 | 2 |
| `0x25`, on its target | 5375 | 1066 | 927 |

The common `damg` and `ldam` routines author 0. Spells that author only 1 include Stone III, Bio III and Raiton: Ichi.
Spells that author only 2 include Aspir, Poisonga and Stonega IV.

### Where it was read

- Selector `0x100CDD60`. Its caller `0x1005A734` passes stage `+0x1C` first and the result of the side test `0x100CE180` second.
- Moving byte `0x100A57F0` (write at `0x100A5BB8`), threshold `0x1032C7B4`. Constructor `0x100A89E0` clears it.
- Motion request `0x100CD920`, name search `0x100CD540`, mounted ranges `0x100827A0` to `0x100829C0`.

### Unknowns

- No authored 1 or 2 stage was run.
- Whether a player-race NPC with the default motion files counts as having an attached motion file while it walks.
- A single update that moves an actor by 0.02 yalm or less reads as still. At a high frame rate, a slow walk could do that.

## Guard and parry clip by movement

Question: what picks `gdm?` or `gdi?` for a guard, and `pym?` or `pyi?` for a parry?

### Rule

- The moving byte alone decides: a moving actor plays `gdm?` or `pym?`, and a still actor plays `gdi?` or `pyi?`.
- There is no side test and no other-family fallback.
- A moving actor's clip goes to motion slot 5. A still actor's clip goes to the slot of its final digit, which is 6 in the player files.

### Inputs

- The moving byte of the first section.

### Where it was read

- Guard `0x100CDE70`, parry `0x100CDF00`.

### Unknowns

- No moving guard or parry was seen.
