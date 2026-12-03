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

## Low basin search (survey-f8a8-w25)

The first table needs wall height of 1 yalm and 8 faces. A fountain basin is lower.
A second run used `MIN_HEIGHT` 0.4, `MIN_FACES` 6, radius 2 to 14, residual 0.2 and arc 150
(same install, collision only). A `--png` option now writes a top-down map with candidates marked.
The map for zone 232 is `artifacts/survey-f8a8/w25/zone232.png` (untracked).
Walls fit by large circles are buildings, not fountains.

Basin-like sites (concentric rims, low walls). Pose is x, y, z, rotation byte, as above:

| Zone | Centre x, z | Radii | y range | Stand at | Rot | Note |
| --- | --- | --- | --- | --- | --- | --- |
| 230 | 119.94, 88.01 | 4.78 and 3.92 | -3.24 to 0.36 | 130.72, 0.0, 88.01 | 115 | Two concentric rims, 315 deg arc. Best fountain candidate. |
| 232 | -13.3, 22.0 | 3.23, 2.9, 2.7, 2.61 | -14.1 to -9.0 | -4.23, -8.0, 22.36 | 118 | Stepped rims on three levels. |
| 230 | 156.21, 139.03 | 3.51 | -19.5 to -2.0 | 165.72, -2.0, 139.03 | 117 | Three identical copies; likely a repeated fixture, not one basin. |

Zone 232 is Port San d'Oria, 230 is Southern San d'Oria. The recording named the Port.
The best low-rim site is in zone 230, so the zone is unresolved.
Stay with the live walk in kuluu-next-qi9c acceptance 3 to pick the one that looks like a fountain.
Dumps for re-run are `artifacts/survey-f8a8/w25/z230.tri` and `z232.tri` (untracked, use `--triangles`).

## Verification (survey-f8a8-w31, 2026-12-03)

- The zone 230 site is the Southern San d'Oria fountain basin. Both clients render the same round basin from stand 130.72, 0, 88.01 rot 115.
- `!pos X H Z zone` has no rotation argument and resets the reference camera and heading to 0.
- Stage rotation with the `chars.pos_rot` column and a relog, or start west of the basin and walk.
- The control state reports x, y (the `!pos` Z depth) and z (height). Heading in rad is the rotation byte times 2 pi / 256.
- Paired walk from 109.2, 0, 86.0 heading 0: see docs/convex-wall-fountain-paired-observations-20261202.json.
- The zone 232 stepped rims were not walked.
