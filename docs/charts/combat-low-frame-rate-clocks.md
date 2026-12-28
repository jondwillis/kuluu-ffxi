# Clocks of actor, particle and event runtimes at a low frame rate

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).

## Shared clock

Question: which clock do the runtimes below advance by, and what happens to real durations at 30, 15 and 10 FPS?

### Rule

- They advance by one frame-time value `d`, in units of 1/60 s. It is not a fixed step for each frame.
- `d` is the mean of the last four frame times, cut to a whole number.
- `d` is at least the frame divisor and at most 20. Its getter also returns at least 1.
- With even frames, `d` is 2 at 30 FPS, 4 at 15 FPS and 6 at 10 FPS. Durations in 1/60 s units then keep their real length.
- Below 3 FPS the limit of 20 makes durations longer in real time.
- A mean that is not whole is cut. A 2.5 mean (24 FPS) gives 2, so durations become 1.25 times longer.
- Each update is one step in real time. A duration ends on an update boundary, so lower rates show fewer, larger steps.

### Where it was read

- Loop `0x10011A00`: per-frame ticks with a carried fraction, ring of four at `0x10457B14`, factor 0.25 at `0x1032ACE4`, limit 20 at `0x1032ACE0`.
- Getter `0x10014CF0`, lower limit 1.0 at `0x1032A61C`.
- `0x10069F90` stores the getter's value at `+0xEB0` of the object at `0x1047D158`. Particle and routine code reads it there.

### Unknowns

- The frame times that the recompilation host gives the loop, and their jitter at 30, 15 and 10 FPS.

## Knock-back shove, actor turn and rotation drive

Scenario: `Knock-back shove, actor turn and rotation-drive durations at a low frame rate`.

### Rule

- Actor turn: the actor update runs one easing step for each unit of `d`. Each step adds a fixed share of the wrapped angle difference.
- So a turn takes the same real time at 30, 15 and 10 FPS. At low rates, each frame shows a larger turn.
- One position follower in the same update also runs one step for each unit of `d`, with a share of 1/8.
- Actor motion layer countdowns subtract `d`. They also keep their real length.

### Inputs

Target angles, the actor's turn share, and `d`.

### Where it was read

- Actor update `0x100C63D0`: angle loops at `0x100C68A8` and `0x100C6C8A` (angles at actor `+0x61C`), position loop at `0x100C65D6`.
- `0x100C47F0`: angle loop at `0x100C489B` (angles at `+0x744`, share 0.125).
- Motion layer countdowns `0x100A9FC0`, `0x100AA1F0`, `0x100AAB70`, `0x100AADF0`.

### Unknowns

- The knock-back code was not found. Its clock is not established.
- Which of the two angle sets is the drawn heading of each actor kind.
- Which routine stage or task makes a rotation drive, and its clock.
- A routine-driven part follows [the routine clock](#mount-departure-and-cutscene-program-durations).

## Particle element ages and afterimage length

Scenario: `Particle element ages and afterimage length at a low frame rate`.

### Rule

- An element with a limited life subtracts `d` from its remaining life in each update. Its real life does not change at 30, 15 or 10 FPS.
- A generator adds `d` to its own age. It subtracts `d`, at most 10, from its emission countdown.
- When the countdown is below zero, the generator creates elements until it is positive again. One update can create several.
- So the number of live elements follows real time down to 6 FPS. Elements come in groups of one age.
- The limit of 10 acts only below 6 FPS.
- Some generator update commands use a second value: raw host time of the last frame, in seconds, with no limit.
  Each applies `value * seconds`, cut to a whole number, so small rates lose more at high frame rates.

Afterimage (routine stage `0x0E`)

- The drive ramp of colour, strength and zoom counts down by `d`. It keeps its real length.
- The trail itself is frame feedback. Each rendered frame draws the previous displayed frame over the scene.
- The feedback weight and zoom are not scaled by `d`. The trail length is a count of rendered frames.
- So the trail lasts twice as long at 15 FPS, and three times as long at 10 FPS, as at 30 FPS.

### Inputs

Element life, generator interval, life and flags, drive state, `d`.

### Where it was read

- Element life `0x10044AE0`; other element classes `0x10043B00`, `0x10043D00`, `0x10084F40`, `0x1003D220`.
- Generator `0x100496F0`: age `+0xC8` at `0x1004A7AD`, countdown `+0xCC` from `0x1004A633`, limit 10.0 at `0x1032ACEC`.
- Afterimage: stage handler `0x10058D94`, pass `0x100132B0` (second part from `0x100135BD`). The pass calls no frame-time getter.
  The pass was first traced in `docs/effect-stage-0x0e-research-implement-9e1d-r18-20261215.json`.
- Host seconds: `+0xEAC`, set in `0x10069F90`, read through `0x1004E3E0` in `0x1004A980` (`0x1004D832` to `0x1004D8C6`).

### Unknowns

- Other effects that can be called an afterimage, such as weapon trails, were not searched.
- Element `0x1003D220` (routine stage types 0x04 and 0x81) follows a source matrix by a share of byte/255 in each update, not scaled by `d`.
  What it draws was not established.
- A generator with flag 2 at `+0xDE` multiplies its countdown step by `0x10002D80`. That factor's source was not read.
- Visible result of the host-seconds commands (which element attribute each one changes).

## Mount departure and cutscene program durations

Scenario: `Mount departure and cutscene program durations at a low frame rate`.

### Rule

Routines

- A routine subtracts `d` from the delay of its next stage. It carries any excess into the following delays.
- So a routine's total length is the sum of its delays at 30, 15 and 10 FPS, rounded to an update.
- Stages whose times fall inside one update run in that update.

Event waits

- Event opcodes `1C` and `6F` count a wait down by `d` in each update. The excess is not carried.
- A wait of `N` then lasts `ceil(N / d)` updates, which is `N` rounded up to a multiple of `d`.
  For `N = 30`: 30 units at 30 FPS, 32 at 15 FPS and 30 at 10 FPS. `6F` loads 16.
- A chain of waits adds one rounding for each wait.

Event moves

- Opcodes `1F` and `5A` step by speed times `d`, as in [the event run chart](npc-event-actor-run-rate.md).

### Inputs

Stage delays and rate, event wait operand, `d`.

### Where it was read

- Routine tick `0x10057E10`: delay `+0x98`, elapsed `+0x94`, next stage at `0x10057F0D`.
- Event opcode table in `0x100BC280`: `1C` is `0x100B0870`, `6F` is `0x100B07F0`, `1F` is `0x100B2EA0`, `5A` is `0x100B31F0`.

### Unknowns

- That a mount departure is timed only by its routines. Which actor code moves the departing mount was not read.
- Which routine, event step or actor task ends a mount departure, and whether any part of it counts updates.
- The other timed event opcodes (`31`, `6C` and camera commands) were not read for carried excess.
