# Event MOVE2 preemption charts

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
Event DAT in install `30261102_0`: zone 23 `ROM3/0/89.DAT`, zone 104 `ROM/20/41.DAT`.

## Second request during a MOVE2 leg

Scenario: `Event MOVE2 (0x5A) leg preempted by a second request before arrival: height at preemption, resumed path, arrival and speed` (Jugner Forest 104 event 31, actor 17203882).

### Question

What happens to the actor's position, height and speed when a more urgent request arrives before the leg ends?
What does the leg do when the first routine runs again? Which state holds it, and when is it cleared?

### Rule

The leg is two instructions, `5A 00 <x> <z> <height>` and then `5A 01`. Operands are in thousandths of a unit.

- `5A 00` stores the target in the running routine's own slot and continues to `5A 01` in the same frame.
- Each frame, `5A 01` measures from the actor's current position to the target, in three axes.
- It moves the actor along that line by `speed * frame delta / 60` and faces it along the line.
- When that step reaches or passes the target, the actor is put on the target and the routine goes on.
- No start point, elapsed time, direction or rate is stored. Speed is one value on the actor, shared by all its routines.

At preemption:

- Only the routine with the lowest priority value runs. With equal values, the higher slot index runs.
- The older routine stops at once and stays on `5A 01`. Nothing snaps, moves or is cleared.
- The actor stays where the last moving frame put it, with that height and facing.

While the second routine runs:

- Position, height, facing and speed change only as that routine's opcodes change them.
- The actor update does not drop an event actor to the ground, so without a move the height holds.
- A second walk `0x1F` takes its height from the ground each frame, where the ground query succeeds. `0x37` does so once.
- A second `0x5A` takes its height from its own leg, and keeps its target in its own slot.

When the first routine runs again:

- The leg continues from the actor's current place to the stored target, in a new straight line.
- It uses the speed that the actor has now. It does not restart from the old start, and does not finish at once.
- The remaining time is the remaining three-axis distance divided by the current speed.
- Height goes linearly from the current height to the target height.

Release of the slot:

- Opcode `00` or the last return of opcode `1B` frees the slot and yields for that frame. The older routine resumes next frame.
- The free does not zero the target. The next `5A 00` in that slot writes it again.
- A request for a tag that already holds a slot is dropped and its script goes on. It does not restart the leg.
- A request that finds no free slot is tried again in a later frame.

Zone 23 event 20, actor 16871591 (director is actor 16871590):

- Actor tag `0x38` (priority 11) places it at x 239.385, z -231.885, height -0.999, then on the ground if found.
- Actor tag `0x39` (priority 11) sets speed 1.3 and runs a leg to x 239.385, z -241.151, height 0.070.
- That leg is about 9.3 units, so 7.2 s.
- The director then waits 10 and 120 delta units, plus one wait for its routine `s074`.
- It requests actor tag `0x3A` at priority 8. That tag only sets speed 4.0 and ends.
- The actor pauses for that frame. It then goes on along the same line at 4.0.
- After 2.2 s about 6.5 units remain, which take about 1.6 s. Arrival is about 3.8 s after the start, not 7.2 s.
- The scene shows a slow walk that turns into a fast one, on the same path.

Jugner Forest event 31, actor 17203882 (director 2147483632):

- Actor tag `4` sets speed 1.3 and runs a leg to x -145.511, z 469.022, height 4.874. The director requests it at priority 11.
- The director's script holds no later request for this actor. No other block of the event file requests it by id.
- So in this event no second request preempts that leg. The event scenario as named does not occur.
- The rule above still applies to any preemption. In the same event, actor 17203881 has later, more urgent requests after a leg.
- Those follow many director waits, so the leg has probably arrived. This timing was not computed.

### Inputs

- The leg operands, the actor's current position and speed, and the frame delta.
- The priority and tag index of each request, and the opcodes of the more urgent routine.

### Where it was read

- Opcode table in `f_100bc280`. `5A` is `f_100b31f0`; `1F` is `f_100b2ea0`; `37` is `f_100b5dd0`; `32` is `f_100b5a10` (operand / 10).
- Scheduler `f_100bcd10` and run loop `f_100bccd0`; request opcode `27` `f_100b3930`, insert `f_100b39a0` and `f_100b3720`.
- Slot: 16 entries of 0x20 bytes from event object +0x24: priority +0, code offset +2, target +4 (x, height, z), tag +0x16.
- Actor event block (event object +0x260): position +0x140, facing +0x154, speed +0x168.
- Frame delta `f_10014cf0` (at least 1). Constants at 0x1032c160 (1/60) and 0x1032b22c (0.001).
- Slot release `f_100afc80` (`00`), `f_100b0760` (`1B`); full reset `f_100b38a0`.
- Event scripts: actor blocks 16871590, 16871591 (zone 23) and 2147483632, 17203881, 17203882 (zone 104).
- Actor update `f_1008f740` (event branch at 0x10090623 copies the block to the model and skips the ground query).
- Model position back into the block each frame: `f_1008cd90`, unless the block is borrowed (+0x264).

### Unknowns

- No trial saw the scene. The 7.2 s and 2.2 s figures assume a frame delta unit of 1/60 s, which was not followed to its source.
- The delta units of opcode `1C`, and the length of the director's wait for `s074`, were not read.
- A global (pointer at 0x1065dcbc, offset 0x1ac) equal to zero makes `5A 01` snap to the target. Its meaning was not identified.
- The frame in which a new request first runs depends on the actor update order, which was not traced.
- A MOVE2 step sets actor flag +0x124 0x20000, and the scheduler clears it each frame. The readers found use it for walk and turn animation.
- The walk animation shown during the pause and at the new speed was not read.
- Ground adjustment inside the model's own draw code was not followed.
- Jugner requests that name an actor by a selector, and branches that jump back to an earlier request, were not traced.
