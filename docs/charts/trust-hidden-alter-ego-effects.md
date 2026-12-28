# Hidden alter ego charts

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).

## Effects on a hidden alter ego

Scenario: `/hidetrust on: a lasting effect on the hidden alter ego`.

### Question

When an alter ego is hidden, does the client skip its scheduler routines and particle generators, keep them running unseen, or draw them without the model?
Does an effect that started before the command stop?

### Rule

A hidden alter ego is unloaded, not drawn invisibly.
From the next actor pass the client destroys its model object and runs no per-frame actor step for it.
The model's attached children and the references that tasks hold to it go with the model object.
An effect owned by that model therefore has no actor to be drawn on. Nothing keeps it running unseen on a hidden model.

Which actors are hidden, decided again each frame:

- Config variable 0x99, bit 5, is set. `/hidetrust on` sets it and `off` clears it.
- The entity has the alter-ego flag: bit 22 at `+0x12c`, taken from bit 0 of byte 0x28 of the entity update packet.
- The entity is not in the client's party member list. A listed alter ego stays visible.
- Entity flag bit 8 at `+0x120` is not set.

What the actor pass does with a hidden entity:

- It calls the unload routine: the attached models go first, then the model object, and the loaded flag is cleared.
- It does not count the actor against the Character Models Displayed limit.

Exceptions. In these cases the pass treats a hidden entity as usual:

- its hold count at `+0xf2` is above 0, or entity flag bit 7 or 8 at `+0x120` is set
- its actor kind at `+0xee` is 3, 4 or 5
- bit 3 at `+0x130` is set; this keeps a hidden entity loaded

### Where read

- Command table entry 0x66 `/hidetrust` (name at 0x103571d0); handler row in the table at 0x10357e30; handler 0x1007de50.
- Setting read and write: 0x10194e60 and 0x10194ec0 (variable 0x99).
- Only reader of bit 5 apart from the command: the visibility step 0x1008e4d0, which sets bit 23 at `+0x120`.
  The party list walk is 0x100e8cc0 and 0x100e8db0. The step is reached each frame from 0x10096640 through 0x1008e9a0.
- Only reader found for bit 23: the actor pass 0x10095900, at 0x100959f7, 0x10095b60, 0x10095c29 and 0x10095ce2.
- Unload: 0x10092900. Model destructors: 0x100c5540 and 0x100c4190, which reach 0x10082b10 and 0x100d44f0.
- Weak actor reference: 0x10081550 returns no model while the loaded flag is clear.
- Alter-ego flag: written at 0x1009a8a7 and 0x1009c56e.

### Tests named by reader

| Reader | Test on the hidden alter ego |
| --- | --- |
| Actor pass (load, per-frame step, draw eligibility) | bit 23 at `+0x120`, with the exceptions above |
| Scheduler start | none found |
| Generator update | none found |

The scan looked for a test of bit 23 after a 32-bit or byte load of `+0x120`.
A reader that reaches the bit another way would be missed.

### Unknowns

- Whether a routine or generator that already runs ends at once when its actor reference resolves to nothing, or finishes in the world.
  This includes particles already emitted.
- What a routine that an action starts on an already hidden alter ego does.
- Who raises the hold count at `+0xf2`. Only forwarding methods call the increment slot in the code that was searched.
- Who sets bit 3 at `+0x130`.
- Whether the member list includes the other parties of an alliance.
- Whether an effect returns when the alter ego is shown again.
