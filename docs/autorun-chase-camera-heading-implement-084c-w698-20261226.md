# Chase camera heading in an auto-run turn

Question: with A held for the same time in auto-run, why did the Kuluu camera heading lead the reference?

## Cause

The lead was in the measurement. Kuluu's camera law and frame order match the reference.

- Reference runs measured the camera heading from the eye to the look point (camera `+0x44` to `+0x50`).
- Kuluu runs measured it from the eye to the player.
- The look point trails a running player by 0.77 yalm, so the two headings differ during a turn.

Offline replay of stored runs, camera heading change at 0.1, 0.3, 0.6, 0.9, 1.2 and 1.6 s, degrees:

| Source | Measured to | Heading |
|---|---|---|
| Reference, recorded | look point | 0 2 10 21 34 53 |
| Reference, same runs | player | 1 5 14 27 41 60 |
| Kuluu `102dc2e83`, recorded | player | 1 4 13 27 40 58 |
| Kuluu `102dc2e83`, rebuilt | look point | 0 2 9 20 33 52 |

Run heading minus camera heading at 0.55, 0.7 and 1.0 s after the turn, degrees:

| Source | Offset |
|---|---|
| Reference | 75 68 56 |
| Kuluu `102dc2e83`, three runs, look point | 75 69 56, 75 69 57, 74 67 56 |

- Kuluu's look point was rebuilt from its drawn positions with the two follow stages. It was not read from telemetry.
- The same rebuild reproduces the recorded reference look point to 0.01 yalm.
- Reference positions replayed through Kuluu's law give the recorded reference heading to 0.1 degree.
- The same replay with the previous frame's position is worse: the look point misses by 0.17 yalm. Frame order is not the cause.
- The earlier offsets from the `w580`, `w656`, `w662` and `w682` runs have the same Kuluu error.

Inputs: `artifacts/implement-084c-w662/xc79/runs.json` (reference), `artifacts/implement-084c-w682/xc79/runs.json` (Kuluu).
Replay: `artifacts/implement-084c-w698/xc79/replay.py`.

## Rule

Reference pin `4cb22de1`, `FFXiMain.unpacked.dll`, static reading of the generated code.

- `0x1001EE60` is the free camera update. The camera holds the eye at `+0x44` and the look point at `+0x50`.
- `0x1001F5AE..0x1001F5F4` eases a copy of the look point 0.25 of the way to its goal, once per tick.
- `0x1001F602` calls `0x1001E780`, which stores the result at `+0x50`.
- The first follow stage, the distance band and their constants are in `docs/chase-cam-follow-law-implement-d433-w16-20261225.json`.

## Measuring Kuluu

`world_input` gives no look point. Take the camera heading from `camera.view_rotation_quat_xyzw`, the drawn view direction.
Never take it from the eye to the player.

## Guard

`an_autorun_turn_keeps_the_reference_camera_heading` replays the stored reference positions through Kuluu's law.
