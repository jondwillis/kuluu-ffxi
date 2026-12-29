# World render: bee clips (standard model 272)

Static chart, 2026-12-29. Baseline game build `30261102_0`. No client was run.
It builds on the clip rate rule in [motion stage](world-render-motion-stage.md) and the clip names in [motion variants](world-render-motion-variants.md).

Standard model 272 is file id `0x514 + 272 = 1572` (`f_100c51c0`), which is `ROM/172/70.DAT`.
Times are in ticks of 1/60 s. `dt` is the client's frame time in ticks.

`dt` is an integer. The client averages the last four real frame times and drops the fraction.
It then limits the result to a range from the frame divisor (1 for 60 FPS, 2 for 30 FPS) to 20.

## Bee idle clips and wing flap rate

Question: which clips does the standing bee play, on which layers, and how many loops per second does each make?

### Rule

- The idle request plays every clip whose first three letters are `idl`. The fourth character is the layer.
- The model holds two, `idl0` and `idl1`. It holds no other idle clip.
- Each layer has its own clip position and loops on its own.

| Clip | Layer | Frames | Loop length `L` | Speed | Ticks for one loop at the normal rate |
|---|---|---|---|---|---|
| `idl0` | 0, body | 13 | 12 | 0.3 | 2 x 12 / 0.3 = 80 |
| `idl1` | 1, wings | 3 | 2 | 1.0 | 2 x 2 / 1.0 = 4, but not used (see below) |

- `idl0` advances by `dt x 0.5 x 0.3 = 0.15 dt` frames on each update. One loop takes 80 ticks: 1.333 s, or 0.75 loops per second.
- `idl1` meets a special case. A clip with `L` exactly 2 and speed exactly 1.0 advances by 1 frame on each update.
  In this case the client ignores `dt` and the playback rate factor.
- An actor updates its motion once in each game frame. So one `idl1` loop takes two game frames, whatever their length.
- Flap loops per second = game frames per second / 2:

| Game FPS | `idl1` loops per second | Same clip under the normal rate |
|---|---|---|
| 60 | 30 | 15 |
| 30 | 15 | 15 |
| 20 | 10 | 15 |
| 15 | 7.5 | 15 (steps a whole loop each frame, so it looks still) |

- The special case and the normal rate agree only at 30 FPS.
- The clip starts at frame 0, so the frames shown are 0, 1, 0, 1. No position between two frames is sampled.
- Frame 2 has the same rotations as frame 0. The clip therefore has two wing poses, and they swap on every game frame.
- In `idl1` only joints 14 and 15 move visibly. 18 of its 30 joints are marked as not claimed.
- No random phase is applied. All bees that started on the same parity swap wings together.
- Model scale is not an input. A gait or stage rate factor changes `idl0` only.
- `btl1` (engaged) has the same 3 frames and speed 1.0, so it follows the same special case.

### Inputs

- Clip frame count and speed in the DAT, and the number of game frames. For `idl0`, also `dt`.

### Where it was read

- Clip advance `f_1001a8e0`: special case at `0x1001a96b` to `0x1001a9a9`, wrap at `0x1001aa55`. Constants `0x1032a990` = 2.0, `0x1032aa08` = 0.5, `0x1032a61c` = 1.0.
- One update for each layer 6 to 0: `f_1001a3e0`, from `f_1002c2a0`, from the actor update `f_100c63d0` at `0x100c7fa7`.
- Idle request `f_100c83c0`, start frame 0 and pass count 0. Clip search and layer `f_100cd540`.
- Frame time: `0x10012b12` to `0x10012c95` in `f_10011a00`, getter `f_10014cf0`.
- DAT chunks `idl0` at `0x220c0`, `idl1` at `0x2d310`, `btl1` at `0x2c730`.

### Unknowns

- Whether the client skips the actor update for a bee that is far away or not drawn.
- Whether a capture tool sees every game frame. Sampling below the game rate shows a false, lower flap rate.
- How a cross-fade changes the wings in the 16 ticks after the idle starts.
- The exact game FPS at a divisor. A recorded trial found at least 34 ms for each update at divisor 2, which is 29.4 FPS.
  At that pace `idl1` makes 14.7 loops per second (`docs/title-clip-duration-rule-implement-2660-w47-20261219.json`).

## Bee death clip and corpse clip

Question: which routine and clips run on death, and how long after the death clip starts does the corpse clip start?

### Rule

- Server status 2 or 3 starts routine `dead` on the actor. `dead` tests a value, then runs child routine `ded0` or child routine `corp`.
- `dead` waits 1 tick, tests, and waits 1 more tick. So the child starts 2 ticks after `dead`.
- A stage runs first, and its delay then holds the next stage. `ded0` therefore gives this order:

| Ticks from the start of `ded0` | What runs |
|---|---|
| 0 | child `vded` (death sounds), and motion `ded?`: duration 104, one pass, delay 42 |
| 42 | fall sound stage, delay 64 |
| 42 + 64 = 106 | motion `cor?`: duration 2, loops |

- `ded?` plays `ded0` on layer 0 and `ded1` on layer 1 (wing joints 14 and 15).
  Both have 27 frames at speed 0.5. Their natural time is `2 x 26 / 0.5 = 104` ticks, so the rate is `104 / 104 = 1.0`.
- The death clip lasts 104 ticks, or 1.733 s. It then holds its last frame for 2 ticks.
- The corpse clip starts 106 ticks after the death clip: **1.767 s**. From the start of `dead` it is 108 ticks, 1.800 s.
- The two `cor?` clips have 2 frames at speed 1.0. The motion there is one pose.
- There is no blend time on either stage, and no separate fall step.
  The fall is in the clip: joint 1 of `ded0` moves from height -1.23 at frame 0 to -0.04 at frame 10 and 0.25 at frame 11.
  Frame 11 is tick 44 (0.733 s), next to the sound at tick 42. The body then settles until about frame 25.
- These times are in `dt` ticks. At a steady 60 or 30 FPS they equal real time.
- A frame rate between whole steps makes the client slow, because `dt` drops the fraction.
  Real seconds = `106 / 60 x (real frame time in ticks / dt)`. At 40 FPS with divisor 1: `1.767 x 1.5 / 1 = 2.65 s`.
  At 25 FPS: `1.767 x 2.4 / 2 = 2.12 s`. At 16 FPS: `1.767 x 3.75 / 3 = 2.21 s`.
- The wait carries its overshoot into the next stage, so a long frame adds at most one frame to the total.

### Inputs

- Status value of the entity, the stage delays and durations in the DAT, clip frames and speeds, and `dt`.

### Where it was read

- Status to routine: table `0x1032e498`, used at `0x1008ca82` in `f_1008c6c0`. Start `f_100cee40`: it passes no action context and no requested length, so the time scale is 1.0.
- Routine clock `f_10057e10`: delay added at `0x10057f17`, stage run at `0x10057f2d`, overshoot at `0x10057f82`.
- Motion stage at `0x1005cb23` in `f_10057fb0`.
- DAT chunks: `dead` `0x20`, `corp` `0x7e0`, `ded0` routine `0x1120`, `vded` `0x1410`, clips `ded0` `0x1c7f0`, `ded1` `0x2def0`, `cor0` `0x1a350`, `cor1` `0x2e4d0`.

### Unknowns

- The exact pace of an update. At the recorded 34 ms for divisor 2, 106 ticks are 53 updates, or 1.80 s.
- What value `dead` tests (variable type 3, id `0x3a`, against 0). A corpse seen on arrival probably takes the `corp` branch, but that was inferred.
- The delay from the server's packet, or from the last hit, to the start of `dead`.
- How much of the last frames an observer sees as movement: the body is almost still from frame 20 (tick 80) on.
