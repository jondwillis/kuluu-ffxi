# Thunder weather bolt chart

Read from game 30261102_0 (`build/reference-november/generated`, install `build/game-installs/30261102_0`).
[The weather change chart](world-render-weather-change.md) covers which weather directory runs.

## Thunder bolt size, peak and fade-out

Scenario: `Thunder bolt (thd1) screen size, peak brightness and fade-out distance at matched element distance`.

### Question

What sets the size, the peak colour and alpha, and the fade-out distance of a `thd1` bolt?

### Rule

The generator (Behemoth's Dominion, `weat/thdr/thd1`)

| Value | Data |
| --- | --- |
| Model | mesh `thun` (type `0x2E`); texture `thunder2` |
| Life | 20 sixtieths (0.33 s), random span 0 |
| Position | (0, -130, 0), so 130 yalms up, plus a random horizontal offset |
| Offset | radius 200 to 350 yalms, any azimuth; the height axis is scaled by 0.2 and the base elevation is 0 |
| Rotation | 90 degrees about X |
| Scale | (8, 25, 8), with no random part and no change over life |
| Colour | random addition to red and green of 0 to 107, to blue of 0 to 127 |
| Alpha | keyframe track `k002`: (0, 0), (0.183, 0.24), (1.0, 0) over the life fraction |
| Blend word | `0x48` (the creation default; the generator has no blend opcode) |
| Distance fade opcodes | none; no near or far value in the generator |

Alpha

- Each update sets the alpha byte to `track(age) * 255`. The life fraction is `1 - remaining / total`.
- The first key's value is replaced by the element's alpha at creation, divided by 255.
- The peak is 0.24, so byte 61, at 0.183 of the life (about 0.06 s). It then falls linearly to 0.
- At draw, the alpha is multiplied by two element factors. Both are 1.0 for this generator.

Draw state

- Blend word `0x48` gives source `SRCALPHA`, destination `ONE`: the bolt adds to the frame.
- Lighting is off and culling is off. The draw ends with the alpha function set to always.
- The size on screen is the mesh size times the scale, under the normal perspective projection.

Fade by distance

- The bolt has no fade of its own. Zone fog is on for it, because flag bit 25 of the generator flags (value 5) is clear.
- For an additive element the fog colour is set to black. So fog removes the bolt linearly with distance.
- Fog start and end come from the weather lighting record (type `0x2F`) of the current weather.
  `thdr` in this zone holds end 203 and start 0 at all five times.
- The client multiplies start and end by a draw-distance factor: a graphics setting float (`0x10457C68`, default 1.0),
  halved in one setting case. A zone floor at `+0x1D4` of the weather manager can raise it.

Conflict

- The ring starts at 200 yalms and the bolt is 130 yalms up. With an eye near the ring centre it is at least 238 yalms away.
- With end 203 that is past the fog end. An older capture saw bolts, fading between 262 and 308 yalms.
  So this reading misses a factor on the fog range, or the ring centre is not the eye. Neither is settled.

### Inputs

- The `thd1` generator and its `k002` track, the `thdr` lighting record, draw-distance setting, zone floor,
  and the camera view.

### Where it was read

- DAT: file 227, directory `f_qu/weat/thdr`: `thd1` (type 5), `k002` (type `0x19`), type `0x2F` records.
- Creation `0x1004E8D0`: opcodes `01`, `09`, `0F`, `16`, `1F`, `2D`. Update `0x1004A980`: opcodes `0E`, `1B`.
  Random helpers `0x1006BF60`, `0x1006BF80`, `0x1006BFD0`. Curve `0x10054500`.
- Element class vtable `0x1032BD80`. Draw `0x10046070`, state `0x100467E0`, world matrix `0x10045D40`.
- Fog: `0x1018CFF0`, `0x1018A6F0`, factor `0x1018A880`, render states `0x100464D0`.
- The host names the two draw-distance floats and the zone floor (`host/host64.c`, draw distance). Reference runs use factor 1x1.

### Unknowns

- The fog range that applies to the bolt in a run, against the older capture (see Conflict).
- The origin of the ring: camera, actor or zone. No step that adds the camera position was found or ruled out.
- The element's colour and alpha before the random addition. No `thd1` opcode sets them, and no default was found.
  So the peak colour is not known.
- The vertex extent of mesh `thun` (the chunk is encoded), so the bolt's size in yalms.
- The texture stage operation, and the texture's own colour and alpha.
- Who writes the zone floor `+0x1D4`, and its value in this zone.
- How often `thd1` fires and how many bolts live at once. The generator header was not decoded.
- What `lig1` and `thd2` add to the same flash.
