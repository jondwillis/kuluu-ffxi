# Own-character footstep volume chart

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Own-character footstep volume

Scenario: `Own-character footstep volume index at two camera distances`.

### Question

How does the client compute the volume of the player's own footstep?
Is the distance law the same as for other actors, and is the listener the camera or the character?
What are the formula, thresholds and limits, and do pan or priority depend on distance?

### Rule

- The own character has no separate law. The actor footstep handler and the volume routine have no own-character branch.
- The listener is the camera eye. The character position is only the source.
- The source is the actor's position, not the foot bone that touched the ground.
- A footstep starts only when the unweighted eye-to-actor distance is below 30 yalms.
- The base volume index is 127. It is 101 (101.6, truncated) when the actor value at `+0x824` is below 0.5.
- The attenuation distance weights height by 3: `d = sqrt(dx*dx + (3*dy)^2 + dz*dz)`, eye to source.
- At `d <= 3` the index is the base index. At `3 < d <= 30` it is `trunc(base * (1 - (d - 3) / 27))`.
- At `d > 30` the index is 0, and no sound starts.
- Then, if the source is more than 0.1 behind the camera plane, the index is `trunc(index * 0.65)`.
  A source in front of the camera is not reduced.
- Then the index is `trunc(index * S)`, where `S` is the sound effect volume scale (1.0 at start).
  An index of 0 starts no sound.
- The index is computed once, when the footstep starts. A later camera move does not change that sound.
- The footstep is always centred (pan 64 of 0..127). Camera direction changes only the 0.65 factor.
  The one exception is `d < 0.1`: the base index is used and the pan value stays 0.
- Distance gives no priority. A new effect is refused when the count of playing effects is at the limit (12, or 20 under a flag).
  The client also allows at most 20 different sound resources to start in one frame.
- The device volume at centre pan is `((T[index] * 3974 >> 12) * 10000 >> 12) - 10000` hundredths of a dB.
  `T` is the 128-entry table. `T[0]` gives silence.

Examples with `S` = 1.0, a flat-ground source in front, and base 127:

| Eye offset (horizontal, height) | d | Index |
| --- | --- | --- |
| 2.0, 0.5 | 2.5 | 127 |
| 6.0, 2.0 | 8.49 | 101 |
| 12.0, 4.0 | 16.97 | 61 |

| Index | 127 | 101 | 64 | 25 | 1 |
| --- | --- | --- | --- | --- | --- |
| Device volume (dB) | -2.98 | -5.28 | -9.80 | -18.93 | -44.59 |

### Inputs

- Camera eye and view matrix.
- Actor position (actor `+0x5FC`) and the actor value `+0x824`.
- The sound effect volume scale.

### Where it was read

- Footstep handler `0x100D4BC0`, called from the actor update `0x100C63D0` (vtable `0x1032E710`, slot `0x20`).
  It finds the sound resource (type `0x3D`, fallback name `foot`) and calls `0x10036FA0` with range, width and pan all 0.
- Its 30 yalm gate compares the squared distance with 900 (`0x1032B3D8`). The base 101.6 is at `0x1033239C`, 127 at `0x1032B34C`.
- Position to volume and pan: `0x10036C70`. Defaults: near 3.0 (`0x103526EC`), far 30.0 (`0x103526E8`), set in `0x100355F0`.
  The height factor 3.0 is at `0x1032AD38`, the 0.65 at `0x103526E4`.
- Listener: `0x10015250` returns the camera object. `0x10021B70` copies its eye (`+0x44`) to `+0x60`.
- View matrix: `0x10021C10` uses a right-handed look-at (`0x102D9629`), so a point in front has negative depth.
- Start and limit: `0x10036F50`, `0x10036460`, `0x10038330` (limit 12 set at `0x100178B0`).
- Scale: `0x10036050` writes `0x10352704`.
- Device volume: table at `0x10389AB8`, pan table at `0x103899B8`, pan arithmetic `0x10249F30`.
- Routine command `0x78` in `0x10057FB0` also plays a material sound through the same routine, with a looping-capable emitter.
  A scan of ROM folders 0 to 59 found it in KO routines (`dead`), not in movement routines.

### Unknowns

- What the actor value `+0x824` is. It also picks the `w` variant of the sound name.
- The meaning of the handler's early exits (actor vtable `+0x260`, linked-object flags, actor status list).
- Which playing sounds the count of `0x10247790` includes, and which setting raises the limit to 20.
- Which actor class the own character uses. No subclass override of the handler path was looked for in every class.
- How the foot-contact test chooses the frame of a step.
- The sound effect volume scale that a saved configuration gives.
- Loudness at the output device. No trial measured it.
