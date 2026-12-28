# Server-moved NPC gait chart

Read from game 30261102_0 (`build/reference-november/generated`, install `build/game-installs/30261102_0`).

## Walk and run clip playback rate

Scenario: `Patrolling NPC motion: completed walk loops per yalm over a steady 10 yalm walk on an unloaded host`.

### Question

How does the client set the playback rate of the walk and run clip of an NPC that the server moves?
Is there a clamp or a smoothing step?

### Rule

The rate follows the distance that the drawn actor covers in one update. It is not fixed.
The server's current speed byte does not scale it.

Position (actors other than the local player)

- The entity moves in a straight line to the packet destination over a packet-given duration.
- The drawn position then closes one eighth of its gap to the actor's goal position, once for each 1/60 s step.
  The loop runs once for each started step of the update's frame time.
- A move shorter than 0.01 yalm in one update does not count as motion.

Ratio

- `ratio = distance / (base / 60 * steps)`.
  `distance` is this update's move. `steps` is the frame time in 1/60 s units, at least 1.
- `base` is byte `0x1D` of the entity update times 0.1. Byte `0x1C` times 0.1 is the current speed.
  When the current speed is 0, the ratio is 0 and is smoothed like any other ratio. It is not a divisor.
- A distance below 0.0001 gives value 0 at once, with no smoothing.
- A mounted actor uses `base / 37.5` in place of `base / 60`.

Smoothing and clamp

- `value = 0.25 * ratio + 0.75 * previous value`, once for each update, not for each 1/60 s step.
- The value is at most 3.0. It is at most 1.0 when the entity word `+0x210` is not 0.

Clip and rate

| Value | Clip | Rate |
| --- | --- | --- |
| 0.0001 or less | `idl?` (`btl?` when engaged) | 1.0 |
| above 0.0001, up to 0.5 | `wlk?` | 3 * value (up to 1.5) |
| above 0.5 | `run?` | value |

- The rate is then multiplied by a factor of the actor (`+0x7E0`, 1.0 at creation).
- A changed rate for the same clip changes the speed of the playing clip. The frame is kept.
- A clip advances `speed * 0.5 * rate` keyframes for each 1/60 s step and loops at its cycle extent.
  The extent is the encoded frame count minus 1. That load step comes from
  `docs/skeletal-layer-input-producer-observations.json`, not from this reading.
  `speed` and the frame count come from the motion chunk (type `0x2B`, data offsets 6 and 4).

Loops per yalm at a steady pace

- Walk: `90 * speed * factor / (extent * base)`. The actual pace cancels out.
- Run: `30 * speed * factor / (extent * base)`.
- Example: Orc model 614 has `wlk0` of 21 frames at speed 0.5, and `run0` of 11 frames at speed 0.5.
  With base 4.0 and factor 1, walk gives 0.5625 loops per yalm (5.6 in 10 yalms). Run gives 0.375.

### Inputs

- Drawn position of this update and the previous one, frame time, entity bytes `0x1C` and `0x1D`.
- Motion chunk extent and speed of the model.

### Where it was read

- Packet speeds: `0x10099AE0` and `0x1009B550` into entity `+0x15C` and `+0x9C`, scale `0x1032B378`.
  `0x1008E3F0` copies them to actor `+0x98` and `+0x94`.
- Entity movement: `0x1008CD90` (duration `+0xF0`, destination `+0x24`).
- Position easing: actor update `0x100C63D0`, factor `0x1032B3BC`; 0.01 yalm at `0x1032AA18`.
- Value, smoothing, clamp: `0x100C8930` (actor `+0x824`). Frame time: `0x10014CF0`.
- Clip choice and thresholds: `0x100C8BB0`. Start or rate change: `0x100C83C0`.
- Keyframe advance: `0x1001A8E0`. DAT: Orc model 614 is `ROM/6/96.DAT`.

### Unknowns

- The step that copies the entity position to the actor's goal position each update was not followed.
  Ground collision (`0x100A4ED0`) also edits that goal.
- The meaning of entity word `+0x210`, and when actor `+0x7E0` is not 1.0.
- That one frame-time unit is 1/60 s is inferred from the constants.
- Which speed and base bytes the server sends for a patrol, so which clip a given patrol selects.
- When an NPC uses the sideways or backward clips (`mvl`, `mvr`, `mvb`; actor `+0x598`).

## Walk entry phase and first pose

Scenario: `Patrolling NPC motion: walk entry phase, run playback, and the first pose after a look change, zone entry and cutscene handoff`.

### Question

On which frame does a walk clip start when the NPC starts to move, and when it changes between walk and run?
Which motion does an actor show first after spawn, after a look change and after an event ends?

### Rule

Clip change (idle to walk, walk to run, run to walk, walk to idle)

- The change happens in the first update whose value selects the other clip.
- The new clip blends in over 16 steps of 1/60 s while the old clip blends out over the same time.
- The new clip does not start at frame 0. Its frame follows the frame of the old clip:
  `new = ((old + lead) * oldSpeed * newExtent / oldExtent) mod newExtent`.
- `lead = 16 * 0.5 * rate * newSpeed`, with the rate of the new clip.
- So the cycle fraction is not preserved when the old clip speed is not 1.
  For Orc idle (extent 14, speed 0.25) to walk, the start is the idle fraction times 0.25, plus the lead term.
- The first walking update has value `0.25 * ratio`, because the previous value is 0 at rest.

Run playback

- Above value 0.5 the clip is `run?` and the rate equals the value, up to the clamp. See the section above.

First pose after spawn

- A new actor has no current motion, value 0, and rate 1.0.
- Its first successful update starts the clip that the table gives, normally `idl?`, at frame 0.
- While the motion resource is not loaded, the client tries again in each update.

After an event

- No event-specific restart was found. The next normal update compares the selected clip with the current one.
  A different clip starts by the clip-change rule, from the frame of the event motion on that layer.

### Inputs

- Value and rate of the section above, current motion name (`+0x7D8`), old clip frame, both motion chunks.

### Where it was read

- `0x100C83C0` (selection), `0x100CD920` and `0x100CD540` (start), `0x1001A6E0` and `0x1001AD00` (phase and blend).
- Actor initial values: `0x100C5D60`.

### Unknowns

- Whether a look change builds a new actor, which gives the spawn rule, or swaps parts on the old one.
- How actor byte `+0x79C` (the other branch of `0x100C83C0`, no loop) is set and cleared around events,
  and which motion an event leaves as current.
- Whether zone entry places an already walking NPC with a moving first update.
- The visible weight curve of the 16-step blend.
