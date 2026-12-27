# Event-moved actor run clip rate chart

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
Event DAT in install `30261102_0`: zone 261 `ROM9/5/58.DAT`.
It builds on [the gait chart](movement-patrol-npc-gait.md) and [the MOVE2 chart](npc-event-move2-preemption.md).

## Run clip frames per yalm on an event move

Scenario: `Event actor run clip frames per yalm on Ceizak event 36 with the client frame rate at 60, and under injected frame stalls`.

### Question

Does an event-moved actor use the server-moved gait value, and from which speed?
What is one move step at 60 FPS and in a 0.2 s frame? Do clip and position use the same frame time?

### Rule

Speeds while the event runs

- The same gait value is used. An event-moved local player takes the distance path, not the input path.
- Each event actor has a script speed `S` and a base speed `B` in its event block.
- Both start at 5.0. The event setup then replaces `B` with the entity's server base speed. `S` stays.
- Opcodes `32` and `59` set `S` (operand / 10). Opcodes `91` and `AC` can write `B`.
- The move opcodes `1F` and `5A` step the position at `S`.
- The gait reads current speed `0.8 * S` and base speed `0.8 * B`. The current speed only gates a zero value.
- So the steady gait value is `S / (0.8 * B)`.

One step

- The path step is `S * d / 60`. The clip step is `speed * 0.5 * rate * d` keyframes.
- `d` is the same frame delta for the move, the easing, the gait value and the clip.
- `d` is the mean of the last four frame times in 1/60 s units, cut to a whole number.
- `d` is at least the frame divisor (1 at 60 FPS, 2 at 30 FPS) and at most 20.
- A 0.2 s frame does not give one large step. At 60 FPS the next four frames each have `d = 3`.
- At 30 FPS with a 0.2 s frame, the next four frames each have `d = 4`.

Run clip frames per yalm

- Run clip (value above 0.5): rate is the value. Frames per yalm are `37.5 * speed / B`, times the actor factor.
- The result does not depend on `S`, the frame rate or the clip length.
- With clip speed 0.5 and `B = 5.0` it is 3.75.

Ceizak event 36

- Actor 0x01105202 runs in tag 23. It sets `S = 7.5` and walks one `1F` leg.
- It then sets `B = 10.0` with `91` (operand 1) and walks the later legs. The value there is 0.9375.
- Its first leg uses the server base speed. With `B = 5.0` the value there is 1.875.
- The player's root task (zone player actor) sets `S = 4.0` and walks with `1F`. With `B = 5.0` the value is 1.0.

Predictions for actor 0x01105202 after `91` (`B = 10.0`, actor factor 1, steady run)

| Case | Frames per yalm |
| --- | --- |
| 60 FPS | 3.75 * run clip speed |
| 30 FPS | 3.75 * run clip speed |
| 60 FPS, one 0.2 s frame, no position easing | 3.75 * run clip speed |
| 60 FPS, one 0.2 s frame, with position easing | 0.1% lower over a 16 yalm window |

- The recorded 3.75 agrees with run clip speed 1.0. The clip speed of this model was not read.
- The stall row is a model of the stated rules, not a measurement.
- With easing, the value rises about 4% after the stall, then dips about 2% below steady.
- A start from rest ramps the value from 0, so a window that holds the start reads lower.

### Inputs

- Script speed `S`, entity base speed `B`, run clip speed, actor factor, frame times and frame divisor.

### Where it was read

- Gait value: `0x100C8930`. Speed getters `0x10082070` (+0x98) and `0x10082090` (+0x94), setters `0x10082080`, `0x100820A0`.
- Event speeds: `0x1008E3F0` (event branch, factor 0.8 at `0x1032AA34`). Running flag byte `0x104819A5`, set by `0x10096640`.
- Block defaults `0x100BD1A0`; setup of `B` `0x100BCDD0`.
- Opcodes: `0x100B5A10` (`32`), `0x100B6A60` (`59`), `0x100B9B70` (`91`), `0x100BB180` (`AC`), `0x100B2EA0` (`1F`), `0x100B31F0` (`5A`).
- Frame delta: getter `0x10014CF0`, writer at the end of `0x10011A00` (cap 20 at `0x1032ACE0`).
- Position easing: `0x100C63D0`. Clip advance: `0x1001A8E0`.
- Event 36 blocks: player `0x7FFFFFF0` (root tag), and actor `0x01105202` (tag 23).

### Unknowns

- The run clip speed and actor factor of actor 0x01105202 were not read.
- The server base speeds of the actor and the player were not read from a packet.
- Which leg of tag 23 a recorded trace measured is not known.
- Whether easing is skipped for an event actor (actor flags `+0x101` to `+0x104`, `+0x5E2`) was not traced.
- Later tasks that the event 36 director requests were not decoded. One of them could change a speed or move another actor.
- The scale of opcode `91` (operand times 10.0) was not explained.
- The order of the gait update and the clip advance within one frame was not traced.
- No host replacement of the frame delta was checked beyond a text search of `runtime/`.
