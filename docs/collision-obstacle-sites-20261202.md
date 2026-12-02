# Convex collision obstacle sites (kuluu-next-qi9c)

Tool: `python3 scripts/collision_obstacles.py ZONE`. It runs
`ffxi-dat/examples/collision-triangles.rs`, which prints a zone's collision
triangles from the install (nothing is stored). The script groups near-vertical
faces, fits a circle to each footprint and picks a standing point 6 yalms out.
Test: `python3 -m unittest discover -s scripts -p 'test_collision*'`.

Coordinates are raw collision coordinates and are assumed to equal `!pos`
coordinates. The rotation byte assumes 0 = +x, rising toward -z. Neither
assumption is verified. Walk each pose in Kuluu once before a paired trial.
The off-normal angle shrinks below 35 degrees for small radii so the path still
meets the obstacle.

Run with `--max-radius 40 --max-residual 0.15 --min-radius 5`
(game 30261102_0 install, collision only, no identity check):

| Zone | Centre x, z | Radius | Fit rms | Arc | y range | Stand at x, y, z | Rot | Off normal |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 232 | 51.83, -107.82 | 8.48 | 1.04 | 309 | -21 to -12 | 55.58, -12.0, -93.84 | 57 | 24.2 |
| 232 | -19.82, 23.63 | 18.63 | 2.28 | 193 | -6 to 6 | 4.82, 6.0, 23.63 | 105 | 32.0 |
| 230 | 119.43, 42.21 | 22.62 | 2.41 | 270 | -1 to 4 | 148.05, 0.0, 42.21 | 104 | 33.6 |

Default thresholds also list small round pillars (radius 2.5 to 3.2): zone 232
at (-46.39, -66.07), (-38.05, 2.02) and (-13.28, 22.0). None of these is
identified as the fountain. The Port San d'Oria fountain stays unconfirmed
until a candidate is walked in Kuluu.
