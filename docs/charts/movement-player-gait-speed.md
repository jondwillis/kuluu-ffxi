# Player gait speed chart

Read from game 30261102_0 (`build/reference-november/generated`).
The rate value, its smoothing, the walk and run thresholds and the clip advance are in
[the server-moved NPC gait chart](movement-patrol-npc-gait.md#walk-and-run-clip-playback-rate).
This chart adds what differs for a player.

## Another player's run or walk clip rate

Scenario: `Another player's run or walk clip rate seen by a watcher at base speed and under !speed 75 and 25`.

### Question

Which speed bytes of s2c `0x00D` feed a watched player's clip rate, and does the position feed change it?

### Rule

- Current speed is packet byte `0x1C` times 0.1. Base speed is packet byte `0x1D` times 0.1.
  Both are stored only when bit `0x01` of the send flags (packet `0x0A`) is set, with the position.
- A watched player uses the measured path, the same as an NPC.
  `ratio = drawn distance / (base / 60 * steps)` and `value = 0.25 * ratio + 0.75 * previous`.
  The current speed does not scale the ratio. A current speed of 0 makes the ratio 0.
- A mounted actor uses `base / 37.5` in place of `base / 60`.
- The position moves to the packet destination over a duration: the movement time (packet `0x18`, low 13 bits)
  minus the previous one, plus 8 frames. When the new time is not larger, the new time itself replaces the difference.
  The drawn actor then closes one eighth of its gap in each 1/60 s step.
  So the value follows the watched player's actual pace, with the lag of the feed and the smoothing.
- At a steady full-input run the pace is the sender's current speed, so the value is `current / base`.
- The value is capped at 3.0, or 1.0 when entity word `+0x210` is not 0.

Predicted at a steady run, base 50. LSB keeps a player's base speed at 50 under `!speed`
(it sets only the current speed; `base_entity.cpp` and `battle_entity.cpp`).

| Current | Value | Clip and rate |
| --- | --- | --- |
| 75 | 1.5 | `run?` at 1.5 |
| 50 | 1.0 | `run?` at 1.0 |
| 25 | 0.5 | threshold: `wlk?` at 1.5 up to 0.5, `run?` at about 0.5 above it |

### Inputs

- Packet bytes `0x0A`, `0x0C` to `0x18`, `0x1C`, `0x1D`; drawn position per update; frame time.

### Where it was read

- `0x10099AE0` (`0x00D` handler; speeds into entity `+0x15C` and `+0x9C`, scale `0x1032B378`).
- Duration: `0x1008CD20`. Entity movement: `0x1008CD90`.
- Value: `0x100C8930`, through actor vtable `0x10331F40` slots `+0x1A0` (current) and `+0x1A8` (base).

### Unknowns

- At current 25 the steady value sits on the 0.5 threshold. Whether feed jitter makes the watcher switch between walk and run.
- That the sender's pace is `current` yalm per second: the step `min(current, 30) / 60` was read,
  its product with the input vector was not followed.
- How evenly the server's movement times keep the drawn pace between packets.

## Own run and walk clip rate under Gravity

Scenario: `Own run and walk clip rate under Gravity`.

### Question

Does the own character's input path use the same value as the measured path, and what does a lower current speed give?

### Rule

The own character under input control does not measure distance, and the value has no smoothing.

- Input factor from the stick or key vector length: above 0.9 gives 1.0; above 0.05 gives 1/3; else 0.
  In walk mode (actor byte `+0xFA`), a factor above 1/3 becomes 1/3.
- `value = factor * current / base`, when the current speed is above 0. At current 0 the factor is not scaled.
- A factor of 0 with actor byte `+0xF8` set is replaced by 1/3 before the scaling.
- A mounted actor multiplies the value by 1.25.
- The value is capped as above. It chooses the clip by the same table: `wlk?` at `3 * value` up to 0.5, else `run?` at `value`.
- The own current and base speed come from s2c `0x037`: packet `0x2C` bits 0 to 11 and bits 17 to 24, times 0.1.

So Gravity, a lower current speed with the same base, slows the clip in proportion.
A run at half speed or less shows the walk clip.

| Current (base 50) | Full input | Walk mode or light stick |
| --- | --- | --- |
| 75 | `run?` at 1.5 | `wlk?` at 1.5 (value 0.5) |
| 50 | `run?` at 1.0 | `wlk?` at 1.0 |
| 25 | `wlk?` at 1.5 (value exactly 0.5) | `wlk?` at 0.5 |

- The measured path replaces the input path for the own character in these cases:
  byte `0x10489131` set (scripted movement), entity bit `+0x124` 17 set, actor byte `+0x101` set, or entity word `+0x170` equal to 4.

### Inputs

- Input vector length, walk mode, current and base speed.

### Where it was read

- Input factor: `0x100A78D0` (called from `0x100A6240`); thresholds `0x1032D9A4`, `0x1032B3E0`, `0x1032B84C`.
- Walk mode: `0x100A4690`. Value: `0x100C8930`; 1.25 at `0x10332370`.
- `0x037` handler: `0x1009D0F0`. Scripted movement byte: `0x100A6070`.

### Unknowns

- What sets actor byte `+0xF8`, and the meanings of `+0x101`, entity bit 17 and entity value 4.
- When actor factor `+0x7E0`, which multiplies the rate, is not 1.0.
- Whether the position feed or another message can change the own speeds between `0x037` messages.
