# Gatehouse lamp pools (kuluu-next-fk50.220)

## Blue channel of the lit floor

Question: the floor crop at zone 236 `!pos 142.002 4.969 -2.008` reads (114, 87, 50) in Kuluu and (124, 89, 34) in the reference.
Is the base floor, the blend or the pool colour wrong?

Sources: zone file 336 (game 30261102_0), `l3_kuluu.png` in `artifacts/implement-d433-w256` (Kuluu `e5344e35b`), and the stored readings of
`docs/zone-tour-paired-observations-survey-b64a-w56-20261227.json`. The reference frames are not on this host. Nothing was run.

### Data

- Pool: generator `t_ba/effe/ligh/gtlt`, mesh `lihe`, no texture, element colour (188, 158, 58, 80) as red, green, blue, alpha.
  Floor vertices have red, green, blue in the ratio 128, 101, 14 and alpha 64. The night alpha track `gttm` is 1.
- Pool colour on the floor is therefore in the ratio 1 : 0.66 : 0.04. It has almost no blue.
- The generator has no blend word, so it is additive (0x48 by default, `docs/port-water-draw-observations-20261129.json`). An additive pool cannot lower blue.
- Base: placement 255 `gatehouse_m`, texture `bas_wood` (mean 79, 75, 69), grey vertex colours from 128 at the edge to 13 at the centre.
  It has no area id and no light references, so the zone-wide night light applies. In clear weather that light is (80, 84, 112): ratio 1 : 1.05 : 1.4.

### Solution of the readings

Red and blue give the base and the pool, with the clear-weather light ratio assumed for all three. Green is the check.

| Reading | Base red | Pool red | Green predicted | Green read |
| --- | --- | --- | --- | --- |
| Reference (124, 89, 34) | 21 | 103 | 90 | 89 |
| Kuluu before the fix, same paired run (77, 64, 45) | 22 | 55 | 66 | 64 |
| Kuluu `l3` (114, 87, 50) | 33 | 81 | 88 | 87 |

- The old Kuluu reading was not a bare floor. It held the wrong pool mesh (vertex colour 173, 159, 137). So (77, 64, 45) must not be subtracted.
- In the paired run, the base agrees: 22 against 21. The base floor is not bluer in Kuluu.
- A modulated pool does not fit: it would leave the blue share of the base in the result.
- Over 270 floor points of `l3`, red minus blue follows the `lihe` vertex colours (correlation 0.99).
  The slope is 1.2 to 1.3. The decoded Kuluu rule gives 1.255. So Kuluu draws the mesh in the right place with its own rule.
- `l3` has a base 1.5 times that of the paired run. The floor's vertex colours and the pool both change fast across the crop,
  and a camera 1 to 2 yalms farther back gives a stronger pool there. A different camera distance, or different weather, is the likely cause. This is inferred.

No wrong Kuluu value was found. The two frames do not show the same patch of floor, or not in the same light.

### Points outside the pools

In `l3`, floor at x 450 to 600, y 560 to 690 reads (58, 55, 65). There is no stored reference reading outside the pools.

### One measurable check

Capture both clients in one run: same `!pos`, heading 0, focal 350, pitch 0.359, same clock and weather. Record both camera eye positions.
Read the crop x 100 to 300, y 450 to 600, and the unlit floor at x 450 to 600, y 560 to 690.

- With equal eye positions, expect the Kuluu crop near (125, 91, 36).
- If the unlit floor agrees and the crop does not, the pool gain is wrong. If the unlit floor differs, the zone light is wrong.
