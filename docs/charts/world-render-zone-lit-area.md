# The area that the zone's light also reaches

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000) and from the DAT files of the same install. No client ran for this chart.
It extends [Lights of each class of draw](world-render-light-by-draw-class.md).

## Question

Zone 182 (Walk of Echoes), weather `dark`, platform at (-420, -49), height 14. Kuluu drew the stone floor about three times darker than the reference.
The pillars beside it were equal. Which light does the floor take?

## Rule

An area with the id `subl` is special. The client remembers it when it makes the areas of a zone.
Each frame, the areas take their own weather record first and the zone takes its record last.
When the zone's record is indoor, the zone then writes these values over the record of `subl`:

| Value | In `subl` after the zone's update |
| --- | --- |
| Terrain light | The area's own light stays. The zone's light is added as the second light, in the slot that holds the moon outdoors. |
| Terrain ambient, fog colour, fog start and end | the zone's |
| Actor ambient, fog colour, fog start and end | the zone's |
| Actor light colour | the area's own. On maps 132 and 182 it is the zone's. |
| Actor light direction | the area's own |

- The diffuse multipliers stay those of the `subl` record. They scale the zone's colours too.
- The zone's light keeps its own direction. The tint of a dim light is tested on each light apart.
- No other area takes part. `ev01` and `ev02` use only their own record.
- An outdoor zone record writes nothing.

## Data

| File | Zone | Pieces with area `subl` | Zone record |
| --- | --- | --- | --- |
| 280 | 180 | 391 of 451 | indoor in all four weathers |
| 282 | 182 | 4309 of 8781 | indoor |
| 83914, 83933 | 279, 298 | the pieces and records of file 282 | indoor |
| 640 | scene map 540 | 41 of 175 | indoor in `aura`, `fine` and `clod` |

- The scan read the zone files of zones 0 to 299 and files 356 to 699. No other file has a `subl` area.
- File 640 is no zone's own file. Scene map 540 names it by the file rule.
- Zone 182: the zone light shines down, the `subl` light shines straight up. So the platforms are lit violet from above and orange from below.
- Zone 132 has no `subl` area in this install, so its exception shows nothing.

## Check against the recorded frames

The floor is placement 1630, model `atm06`, texture `atm_yuk1`. Its area is `subl`. It has no mirror, no lamp and opaque blend.
Its normals point straight up and its vertex colours are 128. The large pillars beside it (`hasira01`, `hasira03`, the arches) have no area.

| Term of the floor | Red | Green | Blue |
| --- | --- | --- | --- |
| Zone light, bytes (84, 63, 103), multiplier 2, times the cosine 0.958 | 0.631 | 0.473 | 0.774 |
| Zone ambient, bytes (100, 82, 143) | 0.275 | 0.219 | 0.407 |
| Sum: the reference's rule | 0.906 | 0.692 | 1.180 |
| Kuluu before the change: the `subl` ambient alone, bytes (100, 81, 163) | 0.275 | 0.216 | 0.463 |
| Ratio by the rule | 3.30 | 3.20 | 2.55 |
| Ratio in the frames, (36.5, 28.1, 51.7) over (11.5, 8.9, 20.7) | 3.17 | 3.16 | 2.50 |

The upward faces of the character were brighter in the reference too: the hair by a factor of 1.2 and the boots by 1.5.
The actor rule of map 182 explains this. The `subl` record gives a black actor light, so Kuluu drew only the ambient.

## A lamp that no generator feeds

- At zone load, each id of the light table gets a lamp slot, whether a generator names it or not.
- A slot starts as a black light. A chunk that lists it sets that black light, which adds nothing. It does not keep the lamp of the chunk before.
- Kuluu leaves such a slot empty. The result is the same.

## Where it was read

- Area `subl` remembered: `0x10188a0a`-`0x10188a1a`, in the area constructor `f_10188970`. Cleared by `f_10188a40`.
- Update order, areas before the zone: `f_10188a70`. Record bind `f_10189690`.
- Values from a record: `f_10189760`. Test and copy into `subl`: `0x10189a41`-`0x10189d75`. Map test at the start (`0x1018977f`) and at `0x10189cd6`.
- Terrain lights of a piece: `0x1017eb5d`-`0x1017eba7` with `f_1018a140`. Ambient `f_1018a3d0`. Actor light `f_1018a270`.
- Two terrain lights are used outside render mode 1 (`0x1017d119`-`0x1017d13a`). Maps 182, 723 and 742 leave mode 1 (`0x1017a77a`-`0x1017a7a4`).
- Lamp slots: start values `f_10179ab0`, slot of an id `f_10179cf0`, table walk `f_1017bca0`.

## Unknown

- An indoor zone record over an outdoor `subl` record. No such file was found. Kuluu then keeps the area's record.
- When the client draws file 640.
