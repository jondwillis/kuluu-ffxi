# Falling along a steep face

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
The rule comes from code only. No client ran.

Scenario: `A player on a face steeper than 45 degrees slides down it`.

## Question

From which slope does the player slide or fall, and how fast?

## Rule

- The limit is the height part of the face normal: 0.708, which is 44.9 degrees.
- A face below the limit is a floor. The player stands on it and does not slide at any slope.
- A steeper face never supports. The player is in the air on it, with no slide state and no slide speed of its own.
- Each update adds 0.0408 yalms for each sixtieth of a second to the fall step. At 30 updates a second the step grows by 0.082.
- When the player also moved more than 0.01 yalms sideways in that update, the growth is at most that distance.
- The fall step is at most 1 yalm for each update. The first update after a placement has at most 0.4. A floor contact sets it to 0.
- The step moves the contact sphere (radius 0.5) straight down in parts of 0.15 and stops at the first contact with the face.
- The face then pushes the sphere out along its normal by the square root of 0.25 less the squared distance.
  Only a fifth of the push applies to the height. So the push is mostly sideways, and downhill.

The slide is this pair of a fall and a push, repeated. The speed follows from it.
The table is computed from the rule for one endless plane at 30 updates a second. It is not a measurement.

| Slope in degrees | Sideways and down after 1 s | After 2 s |
| --- | --- | --- |
| 46 | 3.7 and 3.7 | 7.4 and 7.5 |
| 50 | 6.1 and 7.2 | 12.8 and 15.1 |
| 60 | 4.7 and 8.0 | 9.6 and 16.4 |
| 70 | 4.0 and 10.7 | 8.5 and 23.0 |

## Kuluu

Agrees. `reference_contact.rs` and `reference_motion.rs` have the same limit, push, step, growth and caps.
The Smoothed terrain policy is a different owner. It lands a fall on any face, and the baseline does not use it.

## Where

- Actor update `f_100a4ed0`: growth `0x1032ef44`, sideways limit `0x1032aa18`, first step `0x1032ef40`, cap `0x1032a61c`.
- Face test `f_101708f0`: slope limit `0x10337784`, height share of the push `0x1032b39c`.
- March and passes: `docs/charts/movement-step-and-wall-correction.md`.
