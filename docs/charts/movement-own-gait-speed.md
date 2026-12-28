# Own character gait speed chart

Read from game 30261102_0 (`build/reference-november/generated`).
[The player gait chart](movement-player-gait-speed.md#own-run-and-walk-clip-rate-under-gravity) holds an earlier short reading.
The clip table and the clip advance are in
[the server-moved NPC gait chart](movement-patrol-npc-gait.md#walk-and-run-clip-playback-rate).

## Own run and walk clip rate under Gravity

Scenario: `Own run and walk clip rate under Gravity`.

### Question

How does the client set the rate of the own run and walk clips when the server lowers the own speed?
Does the client react to the Gravity status, and does a low speed switch run to walk?

### Rule

The rate follows the speed byte of the server. It does not follow the distance moved, and it is not fixed.
While the player drives the character, there is no smoothing.

- Input factor from the stick or key vector length: above 0.9 gives 1.0; above 0.05 gives 1/3; else 0.
  In walk mode (actor byte `+0xFA`), a factor above 1/3 becomes 1/3.
- A factor of 0 becomes 1/3 when the drawn actor still moved in the update (actor byte `+0xF8`).
  That byte is set when a displacement in the update is longer than 0.02 yalm.
- `value = factor * current / base`, when the current speed is above 0. At current 0 the factor is not scaled.
- A mounted actor multiplies the value by 1.25.
- The value is at most 3.0, or 1.0 when entity word `+0x210` is not 0.
- Value up to 0.0001: idle clip. Up to 0.5: `wlk?` at `3 * value`. Above 0.5: `run?` at `value`.
- The clip rate is also multiplied by actor factor `+0x7E0`. Only actor creation writes it, as 1.0.

So a low speed does switch the run clip to the walk clip, at half of the base speed or less.
A wall that stops the character does not slow the clip, because the path does not measure distance.
The same current speed, capped at 30 yalm per second, scales the own movement step.

| Current (base 50) | Full input | Walk mode or light stick |
| --- | --- | --- |
| 50 | `run?` at 1.0 | `wlk?` at 1.0 |
| 37 | `run?` at 0.74 | `wlk?` at 0.74 |
| 26 | `run?` at 0.52 | `wlk?` at 0.52 |
| 25 | `wlk?` at 1.5 (value exactly 0.5) | `wlk?` at 0.5 |

Where the own speeds come from

- s2c `0x037`: packet `0x2C` bits 0 to 11 give the current speed, and bits 17 to 24 give the base speed, times 0.1.
  The handler stores them on the own entity (`+0x15C` and `+0x9C`).
- A position update in s2c `0x00D` also writes these two entity fields, from bytes `0x1C` and `0x1D`.
  The handler has no test that excludes the own character in the block that stores them.
- A per-update step copies them to the actor (`+0x98` current, `+0x94` base), while entity flag `+0x120` bit 9 is set.
- LSB lowers only the current speed for Gravity. The base speed stays the animation speed, 50 by default.

Gravity status effect

- No status check for icon 12 (Weight) was found in the input, speed or clip selection code.
- The input gate tests icons 0, 2, 7, 10 and 28, and in one case 14 and 633. These stop movement. Icon 12 is not one of them.
- So the client reacts to Gravity only through the speed byte.

The measured path (ratio of distance moved, smoothed) replaces the input path for the own character when:
the scripted movement byte `0x10489131` is set, entity bit `+0x124` 17 is set, actor byte `+0x101` is set
(set by a scripted move to a point), or entity word `+0x170` is 4.

### Inputs

- Input vector length, walk mode, current speed, base speed, mounted state.

### Where it was read

- Input and movement: `0x100A6240`; input factor `0x100A78D0`; thresholds `0x1032D9A4`, `0x1032B3E0`, `0x1032B84C`.
- Moved flag `+0xF8`: `0x100A57F0`, constant `0x1032C7B4`. Scripted move: `0x100AAD40`, `0x100A6070`.
- Value: `0x100C8930` (1.25 at `0x10332370`). Clip and rate: `0x100C8BB0`.
- Actor speed accessors: vtable `0x10331F40` slots `+0x1A0` to `+0x1AC`. Entity to actor copy: `0x1008E3F0`.
- Handlers: `0x037` at `0x1009D0F0`, `0x00D` at `0x10099AE0`.
- Status test `0x1021FC80`; input gates `0x10096270` and `0x100964F0`.
- Server: LSB `CBattleEntity::UpdateSpeed` and `char_status.cpp`.

### Unknowns

- Entity flag `+0x120` bit 7 with global `0x104819A5` replaces both speeds from another source; its use was not followed.
- Which displacement exactly sets `+0xF8`.
- The meanings of entity bit 17 and entity value 4.
- Status tests whose icon number comes from a register were not followed; they are in menu code.
- How the movement step and the clip rate look together on screen.
