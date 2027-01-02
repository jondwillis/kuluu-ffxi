# Server updates of an actor that an event keeps

Read from game 30261102_0 (`build/reference-november/generated`).

## What an update changes on a kept actor

Scenario: `A server update of an actor that an ended event keeps changes only its position`.

### Question

An event script can mark an NPC as kept. Which parts of a later s2c `0x00E` does the client then apply?

### Rule

- The position and heading part (update bit 1) is applied, unless the script also locked the position.
- The claim part (bit 2), the general part with status, name and HP (bit 4) and the look are ignored.
- The mark belongs to the actor and only a script writes it. An update does not clear it.
- While the actor is not kept, every part is applied as usual.

### Inputs

- The update mask at packet offset `0x0A`, the kept mark, and the position lock.

### Where it was read

- Handler `0x1009B550`. It reads the mark (actor `+0x138`, top bit) at the start and tests it at
  `0x1009B9E2` (position lock `+0x13C` bit 0), `0x1009BCF3` (claim), `0x1009BDA9` (general, leaves the handler) and `0x1009C8F5` (look).
- Writer of the mark: event opcode handler `0x100BB180`.

### Unknowns

- What the player sees in a real event. No trial was run, and no event that keeps an NPC past its end was named.
- Whether the server ever sends such an update in normal play.
- Whether a zone-in or a removal is the only way out when the script does not release the actor.
