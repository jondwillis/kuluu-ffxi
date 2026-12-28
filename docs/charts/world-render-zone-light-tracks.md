# Zone point lights on key-frame tracks

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000) and from the DAT files of the same install. Nothing was run.
The lamp registry and the use of its values are in [Actor light and shadow charts](world-render-actor-light-and-shadow.md#lights-on-an-actor-and-a-zone-chunk).

"Power" is the lamp's falloff value `p`; the light at distance `d` is colour times `p / d²`. Scenario texts call it intensity.
One frame below is one unit of the client's effect step. The rate code uses 60 units a second.

## Intensity and range tracks

Scenario: `Zone point light with a life intensity or range track: intensity over one period, the dark time between elements, and its start at zone load`.

### Question

How does a light element sample a track on its power or range? Is the light continuous or pulsed, when does it start, and what ends it?

### Rule: value of a track

- The track replaces the authored value. It is not a factor on it.
- Time base: the element's own life. Progress is `1 - remaining / life`, from 0 up to but not including 1. With life 0 progress stays 0.
- The value at key 0 is not the one in the file. The authored value takes its place, so the curve starts at the authored power or range.
  All other keys are absolute values, the last one too. If it differs from the authored value, the light jumps at the renewal.
- Interpolation comes from the low 4 bits of the fourth dword of the set-up op (`0x7C` or `0x7D`):
  - 0: linear between two keys.
  - Not 0: an ease between two keys. With `u` the fraction of the segment, the weight is `2u²` below 0.5 and `1 - 2(1 - u)²` from 0.5 on.
- An updater whose track is missing writes 0.
- Op `0x58` holds four floats: range, power, range add, power add. The lamp gets `range * (1 + range add)` and `max(power, 0) * (1 + power add) * fade`.
  A track replaces only the first or the second float. Both factors still apply to the sampled value.
- `fade` starts at 1 each frame. Other updaters, such as the camera distance fade `0x2E`, multiply it.
  It scales the power only, not the range. A lamp is updated only while `fade` is at least 0.01; below that the lamp keeps its last values.

### Rule: period, renewal and dark time

- Each frame the remaining life falls by the step. When it is below 1, the expiration ops run.
- Op `0x05` (section 4) sets the remaining life back to the full life. The same element goes on, at progress 0 in that same frame.
  So a renewed light has a period of `life` frames, no gap, and no black frame. The header wait plays no part.
- A generator with flag `0x400` (continuous) keeps one element and builds another only when it has none.
- Without `0x400`, the generator builds a burst every `wait + 1 + random(0 to variance)` frames. The first burst comes at the first update after the start.
- Without op `0x05`, the element is destroyed when its life runs out. Its destruction sets the lamp's colour, power and range to 0: the light is black.
  The dark time is then `period - life` when the period is longer than the life.
- When the life is longer than the period, two elements share one lamp for the overlap. The end of the old one blacks the lamp; the next draw of the new one writes it again.
- The first drawn frame of each element registers the lamp with its colour and range but power 0. The sampled power arrives with the second drawn frame.
- Colour can follow the life too. Op `0x2A` with updater `0x18` replaces the red byte by the sampled value times 255, with the same time base, first value and interpolation.
  The lamp takes the element's current colour each drawn frame.
- An element whose id is not in the zone file's light table lights nothing.

### Rule: start and end

- A generator with flag `0x1000` (auto-run), fixed attachment and no `weat` ancestor directory starts when the zone's resources are built. No routine is needed.
  The light is lit from its first drawn frames on. Auto-run under `weat` starts with its weather instead.
- A generator without `0x1000` stays stopped, and its lamp black, until a routine starts it.
- A renewed light has no end of its own. It ends when its elements are destroyed: a stop that removes elements, a weather change for `weat` generators, or zone unload.

### Data in this install

717 light generators (element type `0x47`) of the zone files carry a power, range, position or factor track. The other 15,566 light generators carry none.

| Power or range track | Generators | Behaviour |
|---|---|---|
| continuous, auto-run, renewed, not under `weat` | 474 | no gap, runs from zone load |
| continuous, auto-run, renewed, under `weat` | 20 | no gap, runs with its weather |
| continuous, renewed, not auto-run | 152 | dark until a routine |
| burst, not auto-run | 56 | dark until a routine |
| burst, auto-run, not renewed | 2 | the only pulsed ones at zone load |

- Pulsed 1: `sizu` in `ROM2/12/120.DAT` (`d_ri/effe/mizu`). Life 121, period 420, so 299 dark frames. Linear power 0, 20 at 0.083, 0 at 1.
- Pulsed 2: `l04b` in `ROM3/0/48.DAT` (`e_cr/effe/cry6`). Life 300, period 298: the elements overlap by 2 frames, so there is no authored dark time. Its track itself flashes 0 to 520.
- Weather: the 20 are `plt1` to `plt7` in `ROM3/0/51.DAT`, under `weat/aura`, `weat/clod` and `weat/suny`. The three sets share ids, so they share lamps; range, power and life differ by weather.
- Colour: all 146 track lights of `ROM3/0/8.DAT` also have a red track, `lp1r` (0.08 to 0.3) or `k000` (up to 1). They are not auto-run.
- Zero factors: 18 auto-run lights in `ROM3/0/3.DAT` and `ROM3/5/7.DAT` have range add and power add -1. They stay black until something else changes the factors.
- Routine bursts: each `0x02` stage found for these 56 lights has a duration of 0 or 1, so each start gives one element.
- Ease: 504 of the 704 power tracks and 59 of the 60 range tracks. So a linear sampler is wrong for most of these lights.
- Range example: `lt03` in `ROM3/0/13.DAT` (`d_cr/effe/z_wa`). Life 300, range 20, 30 at 0.5, 20 at 1; power 10 (the file says 20 at key 0), 20 at 0.5, 10 at 1. Both ease.
- Key 0 example: `li11` in `ROM3/0/12.DAT` (`d_go/effe/poin`). Life 600, range 40, 20 at 0.5, 40 at 1. Key 0 of the range track holds 0 in the file and is not used.

### Inputs

- Generator header: wait, variance, flags `0x400` and `0x1000`; op `0x01` life; op `0x58`; ops `0x7C`, `0x7D` and their tracks; section 4 op `0x05`; the frame step.

### Where it was read

- Set-up ops, in `f_1004e8d0`: `0x58` at `0x10051519`, `0x7C` at `0x10050779`, `0x7D` at `0x100507b1` (start value from the element), life `0x10051469`.
- Updaters, in `f_1004a980`: `0x5B` at `0x1004c793`, `0x5C` at `0x1004c7f8`, progress `0x0E` at `0x1004d6bd`, factor tracks `0x5D`, `0x5E` at `0x1004bf34`, `0x1004bf83`.
- Samplers: linear `f_100544d0` over `f_10054500`; ease `f_100546f0`. Both swap the first value.
- Red updater `0x1004bc69` with sampler `f_1004e4e0`.
- Element frame `f_10044ae0`, expiration ops `f_1004e720` (`0x05` at `0x1004e799`), generator frame `f_100496f0` (`0x1004a5f7`-`0x1004a7a4`), continuous test `f_100539e0`.
- Light element: class table `0x1032c758`, first and later draws `f_10056400`, destruction `f_10056390`. Registry `f_10179be0`, `f_10179b00`.
- Draw gate `f_10045ae0`, `f_100458f0` (limit `0x1032aa18`). Start at resource build `f_10047ce0`, start `f_100531d0`, weather start `f_1018c020`.

### Unknowns

- Whether an element's first update and first draw fall in the frame that builds it. This moves each start by one frame.
- Whether the lamp update runs before or after the zone chunks of the same frame are drawn. After would delay the light by one frame.
- How the one frame with colour and power 0 looks. A chunk then uses a quadratic term of 1, so it gets a very weak light, not black.
- Which routines start the 208 lights that are not auto-run, and when.
- Whether the client skips generator updates for an area that is far away or not drawn.
- The brightness on screen of a sampled power.

## Moving zone lights

Scenario: `Zone point light that moves on position tracks: drawn position over one period and the chunks it lights`.

### Question

Does the lamp follow the tracks each frame, relative to which origin, and does the authored list of lights per chunk change?

### Rule

- Tracks `0x21`, `0x22` and `0x23` drive X, Y and Z, each apart. An axis without a track stays at the authored coordinate.
- A key value is an offset. The position is the element's coordinate at set-up plus the sampled value.
  The set-up coordinate is the op `0x01` position, plus any set-up op that ran before the track op.
- The offset at key 0 is always 0, whatever the file holds. Time base and the two interpolations are those of the power track.
- Offsets run along the zone axes, in zone units. The lamp takes the raw element position; no parent, joint or generator matrix is applied. File Y points down, so a negative Y offset raises the lamp.
- The lamp's registered position is written on each drawn frame. A renewed light starts again at the authored position with no gap. With life 0 the light does not move.
- The list of lights does not follow. A zone chunk keeps the up to 4 entry numbers of its object record, and a collision object the 4 of its transform record. The slot numbers behind the entries are written by the zone load only.
- A list entry names a registry slot, so a listed chunk or actor uses the lamp's current position, range and power.
  - A chunk that is not listed is never lit, however close the lamp comes.
  - A listed chunk loses the light only through the lamp's range and falloff.
  - An actor over a listed collision object measures range and direction to the current position.

### Data in this install

- 223 light generators have a position track: 216 with a power track (205 on X and Y, 10 on Y, 1 on Y and Z), and 7 with a Y track only.
- The 7 (`izum` in `ROM2/0/2.DAT` and `ROM/332/99.DAT`) have life 0. They stay at the authored position although their track reaches 3.
- The 216 are in five zone files: `ROM3/0/15`, `ROM3/0/17`, `ROM3/0/19`, `ROM3/0/21` and `ROM3/5/1`. All are continuous, auto-run and renewed, and all position tracks ease.
- Example: `a003` in `ROM3/0/15.DAT` (`d_ho/effe/khu1`), at (28.3, -7.5, 149.56), life 1000, range 20, power 20:

| Progress | X offset | Progress | Y offset |
|---|---|---|---|
| 0 | 0 | 0 | 0 |
| 0.257 | -1.28 | 0.244 | -1.578 |
| 0.513 | 3.94 | 0.495 | 0 |
| 0.71 | -1.76 | 0.735 | -1.46 |
| 1 | 0 | 1 | 0 |

  Power: 20, 33 at 0.152, 18.74 at 0.327, 32 at 0.506, 19.38 at 0.671, 32.4 at 0.828, 20 at 1.

### Inputs

- Op `0x01` position and life, ops `0x21` to `0x23` with their tracks and interpolation bits, op `0x58`, and the light lists of the zone file.

### Where it was read

- Set-up `0x100504c1`, `0x10050707`, `0x10050740`; updaters `0x0F` to `0x11` at `0x1004b975`, `0x1004b9e8`, `0x1004ba40`.
- Header position `0x100513df`-`0x100513f0`. Lamp position from element `+0x54` in `f_10056400`, stored by `f_10179b00`.
- Lists: slot numbers set at load by `f_1017bca0`; actor side `f_10183070`; chunk side `f_1017df90` (read for the chart linked above).

### Unknowns

- The size of the light's step on screen, and which chunks near one of the 216 lights are listed for it.
- The frame order unknowns of the section above apply here too.
- The other zone draw variants were not followed for their light lists.
