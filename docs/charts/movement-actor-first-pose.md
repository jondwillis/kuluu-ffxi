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
- The event-end path is charted in [Event end hand-back](#event-end-hand-back).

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

- Whether a ready actor can still lack its idle motion file. That would allow a rest pose during the fade.
- Whether the first clip advances before its first draw.
- How many frames the load takes, and whether a patrolling NPC moves in that time at zone entry.
- The names of the states that delay a rebuild.
- A mounted actor takes its fade from a ready mount; this branch was not charted.
- That one frame-time unit is 1/60 s is inferred from the constants.

## Event end hand-back

Scenario: `Patrolling NPC motion: hand-back of an event actor at event end, blend or cut into idle or walk`.

### Question

When an event ends, does the client release the event's clip at once, blend it out, or keep it until a movement packet?
Which clip follows, and what decides it? Does the position snap to the server position, or does the NPC walk there?

### Rule

When it happens

- The client sends the event end packet (c2s 0x05B). In the same step it cleans up every event participant.
  It does not wait for a server reply or a movement packet.

Position

- An ordinary participant snaps. Its position becomes the destination of the latest position update, ground-corrected.
  The drawn position and its easing points are set to it at once. The NPC does not walk there.
- Position updates still write that destination while the event runs.
- A participant that the script marked to stay (opcode `AC`, sub 2; sub 3 clears it) keeps the event's place.
  Its position, destination and rotation are copied from the event. It also takes the script's end status (`AC`, sub 1).

Motion

- The client releases motion slot 4. Its layers fade out over 8 steps of 1/60 s.
- The motion files that the event loaded onto the actor are removed from the actor's list.
- The idle clip name is reset to the actor's default. An idle override that a script set is dropped.
- The current clip name is blanked, and the motion hold flag is cleared.
- So the next actor update selects a clip afresh, even if the name would equal the one before the event.
- The new clip blends in over 16 steps (about 0.27 s) while the old layer on the same slot blends out. It is not a cut.
- Its start frame follows the old layer's frame, by the clip-change rule of [the gait chart](movement-patrol-npc-gait.md).
- A clip's slot is the last character of its chunk name (`idl0`, `wlk1`). No other slot is released on this path.

Which clip follows

- The gait value of that update decides, not the event and not a packet type.
- 0.0001 or less gives the idle name (`idl?`). Up to 0.5 gives `wlk?`. Above 0.5 gives `run?`.
- A drawn position that does not move gives 0 at once. So a standing NPC goes to idle.
  A patrol that moves again goes to walk or run through the normal 16-step change.

### Inputs

- Participant flag (entity `+0x120` bit 0x80), stay flag (`+0x138` bit 31), destination (`+0x24`), gait value.

### Where it was read

- Cleanup entry `0x100AE960`; it sends 0x05B through `0x100A0660`, then runs `0x100AE3F0`.
- `0x100AE3F0`: the loop over the entity table `0x10481CA0`; name and idle reset at `0x100AE691` to `0x100AE6EB`.
- Snap: `0x100933C0`, then `0x100929D0` (actor `+0x34`, `+0x5C4`, `+0x5FC`).
- Event object free: `0x1008EE30` to `0x100BD5F0`. Slot release `0x10087E40` to `0x100CE160` (8.0), layer state `0x1001B520`.
- Event motion file removal `0x100D44B0` (tag 2, actor list `+0x7E4`).
- Script opcodes: `AC` `0x100BB180`; idle override `6B` `0x100B7070` and `5E` `0x100B71E0` (actor `+0x7C8`).
- Selection `0x100C83C0` (blend 16.0 at `0x100C8613`), clip choice `0x100C8BB0`, slot from name `0x100CD540`.
- Position updates during the event: s2c 0x00E handler `0x1009B550`.

### Unknowns

- What an event plays on slot 4. Opcode `23` also releases it; its pairing with talk motion was inferred.
- Whether an event clip on slot 3, 5 or 6 stays after the hand-back.
- Whether removing an event motion file stops a layer that still plays from it, before the 16-step blend ends.
- The blend time when actor byte `+0x79C` is set. It then comes from `0x100D4B20`, not 16.0. What sets the byte was not found.
- The gait value on the first update: whether the snap counts as movement, and what value the event left to smooth with.
- The heading after the hand-back for a participant that is not marked to stay: snap or turn.
- Entities with entity word `+0x1D0` bit 0x200 (read as the local player) do not snap in the same way.
- Events whose parameter word has bit 0x8000 also reset positions to the last packet position. When the server sets it is not known.
- Whether the LSB server sends patrol updates to a player who is in an event.
- Selection is skipped while actor word `+0x80` is not zero. Whether a running script action can delay the hand-back is not known.
- Opcode `97` (`0x100BA0C0`) also writes the whole stay word of one global entity. That entity was not identified.
- That one frame-time unit is 1/60 s is inferred from the constants.
