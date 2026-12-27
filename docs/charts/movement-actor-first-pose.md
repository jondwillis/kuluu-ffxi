# Actor first pose chart

Read from game 30261102_0 (`build/reference-november/generated`, install `build/game-installs/30261102_0`).
The gait value and the clip table are in [the gait chart](movement-patrol-npc-gait.md).

## First pose after a look change, zone entry and event end

Scenario: `Patrolling NPC motion: first pose after a look change, zone entry and cutscene handoff`.

### Question

Does a look change (s2c 0x00E) keep the current clip and frame?
Is there a frame in which the actor is not drawn, or shows its rest pose?
Which clip, frame and gait value does a patrolling NPC have on its first drawn frame after zone entry?
Does an event motion blend into idle or walk when the event ends, or cut?

### Rule

Look change

- A model id or equipment value that differs from the stored one marks the look as changed. An equal value does not.
- The client then deletes the whole actor and builds a new one. It does not swap parts.
  The old clip, frame, blend layers and gait value are lost. There is no fade out on this path.
- The rebuild waits while the entity is in one of several guarded states. The states were not all identified.
  Model kinds 6, 7 and 8 do not wait.
- The new actor is not drawn while its resources load. So the NPC is absent for at least one frame.

First drawn frame of a new actor (look change and zone entry)

- A new actor starts with fade 0, gait value 0 and no current clip.
- The fade stays at 0 until the actor is ready. An actor with fade 0 is not drawn.
- From the ready update the fade rises by 1/32 for each 1/60 s step, to 1. That is 32 steps, about 0.53 s.
  The client therefore fades the NPC in. It does not pop in at full opacity.
- In one update the client selects the clip first, then raises the fade, then submits the draw.
- The first clip has no earlier layer. It starts at frame 0 at full weight, so no blend from the rest pose was found.

Clip and gait value on that frame

- The client computes the gait value in each update, also while the resources load.
- So the value is 0, and the clip is `idl?`, only if the drawn position did not move during the load.
- A patrolling NPC that moved during the load can have a value above 0. Its first clip is then `wlk?` or `run?`, at frame 0.

Event end

- The normal selection restarts a clip only when the selected name or rate differs from the current one.
- The event-end path was not followed. No blend or cut rule is stated.

### Inputs

- s2c 0x00E model kind (`+0x30`, low 3 bits) and model id (`+0x32`) or equipment values.
- Load state of the new actor, frame time, drawn position, status (entity `+0x170`).

### Where it was read

- s2c 0x00E handler `0x1009B550` (registered in `0x10094190`); equipment compare `0x1009AFE0` and `0x1009B3F0`.
- Entity pass `0x10095900`: teardown on a changed look `0x10095DD0`, guard `0x10095850`, delete `0x10092900`.
- Actor creation `0x1008F740`, later in the same pass. Actor initial values `0x100C5D60`.
- Ready test `0x100D12D0` (actor virtual `+0x1E4`, vtable `0x1032E710`). Load steps `0x100D1070`.
- Actor update `0x100C63D0`: selection call `0x100C7256` / `0x100C759A`, fade ramp `0x100C76C0` (step `0x1032C088`).
- Selection `0x100C83C0` (value before the ready test), first layer weight `0x1001AD00`.
- Draw with alpha 0 or no mesh: `0x100CBDE0`, `0x1002B6E0`.

### Unknowns

- The event-end path: which motion layer an event motion uses, and its blend-out time.
- Whether a ready actor can still lack its idle motion file. That would allow a rest pose during the fade.
- Whether the first clip advances before its first draw.
- How many frames the load takes, and whether a patrolling NPC moves in that time at zone entry.
- The names of the states that delay a rebuild.
- A mounted actor takes its fade from a ready mount; this branch was not charted.
- That one frame-time unit is 1/60 s is inferred from the constants.
