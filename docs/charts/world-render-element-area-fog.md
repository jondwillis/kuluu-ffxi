# Fog of an element by the area of its generator

Bead: kuluu-next-fk50.255. Read from game 30261102_0 with `scripts/reference_function.py` and from the DAT files of the same install. No client was launched for this chart.

## Question

The light beam of Stellar Fulcrum (zone 179) event 17 was darker in Kuluu (d0c9c82d4), and its white core was narrower.
Which fog does an element take?

## Rule

- The header of each generator holds an area FourCC at body offset `0x54`. Zero means no area.
- The element asks that area for its fog: colour, start and end together, in the landscape class.
- With no area, or with an area that the zone does not hold, the element takes the fog of the zone.
- An element that adds light fogs to black over the same range (`docs/additive-sky-sheet-fog-implement-2d89-w218-20261229.json`).
- The place of the player and of the camera takes no part.

## Data

| Record, clear weather | Fog colour | Start, end |
| --- | --- | --- |
| Zone 179, no area | (58, 60, 73) | 39.5, 250 |
| Zone 179, area `ev01` | (0, 0, 0) | 0, 99 |

- All 304 generators of zone 179 have area zero.
- 169 of the 232 zone pieces have area `ev01`. They include every piece round the player in the cutscene.
- 34 other zone files have generators with area `ev01` or `ev02`, for example zones 57, 72, 76 and 222.

## Check against the measured frames

Frames: `artifacts/implement-2d89/s69/stellar-fulcrum-beam/frames/`, 30 for each client. The layers of the beam were summed offline over 200 random phases. The layers and their order are the same in both sums; only the fog changes. The beam lies at a view depth of 15 to 25, so the `ev01` fog takes 15 to 25 percent.

| | Colour, x 650 to 671 | White width at rows 270, 300 |
| --- | --- | --- |
| Reference frames | (213, 218, 226) | 32.4, 34.1 |
| Sum with the zone fog | (210, 215, 226) | 31.1, 33.5 |
| Kuluu frames | (185, 180, 210) | 27.5, 30.4 |
| Sum with the `ev01` fog | (183, 177, 218) | 27.6, 30.0 |

At x 655 to 690 the sum is too dark for both clients by up to 24 levels, because the modelled beam is narrower at its outer edge. The change between the two sums there is (23, 30, 10), and the measured difference is (33, 39, 16).

## Where it was read

- Element state setup `f_100467e0`: the fog-off bit at `0x10046fb1`, the area at `0x10047002`, the fog call at `0x1004702f`, the colour, start and end writes in `f_100464d0`.
- The owner that the area comes from is the generator that made the element: `f_1004e8d0` at `0x100511c1` passes itself to `f_10044aa0`, which stores it on the element.
- Area lookup by FourCC, with the zone as the fallback: `f_1018cff0` and `f_10189f90`.

This corrects `docs/particle-element-light-ambient-observations-20261212.json`, which calls the owner an actor.

## Unknowns

- A lit element takes its ambient and diffuse light from the same area field. Whether Kuluu does the same was not checked.
