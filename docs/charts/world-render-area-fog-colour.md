# Fog colour of an area-bound zone piece

Bead: kuluu-next-fk50.271. Read from game 30261102_0 with `scripts/reference_function.py` and from the DAT files of the same install. No client was launched for this chart.

## Question

The inside of the Southern San d'Oria gate arch (zone 230) was brighter and bluer in Kuluu than in the reference.
Which fog colour does a zone draw use?

## Rule

- Each zone object has an area, or none. The zone draw reads the fog of that area: colour, start and end together.
- When the area changes between two draws, the draw function `f_1017df90` asks the area for its fog (`f_1018a6f0`).
  It writes the answer to the fog colour (render state `0x22`), fog start and fog end.
- An object without an area takes the fog of the zone, colour included.
- The player position does not select the colour of a zone draw.

## Data

| Piece | Area | Terrain fog colour at Vana 12:00, weather `fine` | Fog start, end |
| --- | --- | --- | --- |
| Tunnel inside the gate (`mid_03`) | `ev01` | (28, 29, 36) | 0, 302 |
| Arch rim and wall (`mid_03s`, `mid_04`) | none | (111, 126, 145) | 0, 450.5 |

## Check against the measured frames

Frames: `artifacts/implement-2d89/s68/sandoria-equal-camera/view1_*.png`, Vana 12:44, clear.

- The inside pieces in the measured box are at a view depth of about 58. So their fog fraction is 58 / 302 = 0.19.
- At 12:44 the zone fog colour is about (109, 120, 134). The reference mean is (30.6, 29.9, 31.1).
- With the area colour, the unfogged mean is (31, 30, 30).
- With the same pieces fogged to the zone colour over the area range, the mean is (46, 47, 50). Kuluu measured (46.4, 47.4, 50.1).

So Kuluu took the area's fog range but kept the colour of the view.

## Where it was read

- Zone draw `f_1017df90`: area test at `0x1017e9d3`, fog call `0x1017ea06`, colour write `0x1017ea17`.
- Objects without an area: the path at `0x1017ed1a` writes start, end and colour from the zone's values.

## Unknowns

- The fog colour of an element (particle or model generator) by area.
- The fog colour of an actor by area. Actors still take the colour of the view in Kuluu.
- The colour of an area during a weather change. Kuluu uses the target weather's record for an area draw.
