# Sub-target range colour: static research

Game `30261102_0`, pin `4cb22de1`. Read with `scripts/reference_function.py`; no trial and no Kuluu change in this pass.
Measured input: `docs/stage50-checks-implement-d433-w337-20261228.json`.

## Correction

The 25 yalm record `f_10140a30` belongs to the ranged attack, not to spells.
Its command handler `f_1007a730` sends action `0x10`. The spell handler `f_1007b710` sends action `3` and uses `f_1022ce60`.
Kuluu's `SPELL_COMMAND_RANGE = 25.0` therefore rests on a wrong reading.

## Range colour rule

The colour test is `f_10151be0`, called through `f_10151b70`. The world arrow (`f_10151770`) and the party marker (`f_102038c0`) share it.

A command stores one or two records of four bytes (`f_10158d50`):

| Byte | Meaning |
|---|---|
| 0 | 0 unused; 1 from the caster to the target; 2 from the pet to the target (from the caster when there is no pet) |
| 1 | range in yalms |
| 2 | 0 ignores height; 1 measures in three dimensions |
| 3 | 1 subtracts the radii of both actors |

- `d` is the distance between the actors. `a` is `d`, less both radii when byte 3 is 1.
- Red when `a > range + 0.5`, or when `d >= 25` (`0x1032df58`). Red ends the test.
- Yellow when `a > range - 0.5`. Otherwise blue. The 0.5 is the constant `0x1032aa08`, so the band is 1 yalm wide.
- With a ground point set (`f_1015b250`), no radius is subtracted, and the nearer of actor and point is used.

## Range of each command

| Command | Record source | Range | Height | Radii |
|---|---|---|---|---|
| Spell, action 3 | `f_1022ce60` | table, index at spell record `+0x45` | ignored | subtracted |
| Weapon skill, action 7 | `f_10224d70` | table, index at ability record `+0x10` | ignored | subtracted |
| Ability and monster skill | `f_102249f0` | table, index at ability record `+0x10` | ignored | subtracted |
| Ranged attack, action `0x10` | `f_10140a30` | 25 | used | not subtracted |
| `/attack` | `f_10158e20`, record `0x10336388` | 30 | used | subtracted |
| Not identified | `f_10141c50` | 5 | ignored | subtracted |

`f_10141c50` is called from `f_10141070`, `f_101410e0` and `f_10141270`. It can be the item or trade prompt; that was not read.

Ability records of type 6 and 10 (`+2`) store two records. The caster's range then comes from ability `0x25b` or `0x2ac`, and the pet record takes the chosen ability's range.

Range table `0x103654a8`, index 0 to 15, stride 2:
0, 1, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 20, 25, 30, 255.

## Radius

Actor field `+0x208` holds a packet byte times 0.1 (`0x1032b378`). It starts at 0 (`f_1008a350`). Three packet handlers write it:

- `f_10099ae0`, packet byte `+0x43`.
- `f_1009b550`, packet byte `+0x25`.
- `f_1009d0f0`, packet byte `+0x59`.

From the layouts these look like s2c 0x00D, 0x00E and 0x037. The opcodes were not confirmed.

## Test against the measured distances

With Cure at range 20 and a radius sum of 0.8, the band runs from 20.3 to 21.3 yalms:

| Distance | Measured | Rule |
|---|---|---|
| 19.8, 20.0, 20.2 | blue | blue |
| 20.45, 20.7, 21.2 | yellow | yellow |
| 21.6, 22.0, 24.2 to 26.5 | red | red |

The rule fits any radius sum from 0.7 up to, but not including, 0.95.
Two inputs are assumed, not read: Cure's range index (12 gives 20), and the radius bytes of the two characters (4 each gives 0.8).
The `/attack` reading, blue at 24.9 and red at 25.1, fits the 25 yalm limit.

## Open

- **Colour latch.** Not explained. `f_10203720` calls `f_102038c0`, which computes the colour again on each call.
  The code read here holds no stored colour, but the trial saw blue kept at 26.5 yalms until a reopen.
  One candidate: `f_10151b70` returns the plain colour when the row has no actor, which a `!pos` move can cause for a time. Untested.
- **Main arrow during `<stpt>`.** The trial shows it over the targeted member. The rule was not read. Start at `f_10151660` and the two draws at the end of `f_10151770`.
- **Large monster.** The rule predicts that a larger radius moves the red distance out, up to 25 yalms. Untested.
- **Switch Target.** Its range record was not found.
- **Kuluu inputs.** No spell or ability range table and no decoded radius byte was found in the searches of this pass. They were not exhaustive.
