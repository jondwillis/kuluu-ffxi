# Fish command chart

Read from game 30261102_0 with `scripts/reference_function.py`.

## Fish command without a rod or bait

Scenario: `/fish with no rod or no bait sends the action before the server refuses`.

### Question

Which checks does `/fish` make before it sends anything, and does it look at the rod or the bait?

### Rule

The command runs these checks in this order. It never reads the equipment.

1. A player lock without its exception flag: nothing happens.
2. The player is engaged (status 1): nothing happens.
3. A set flag on the player's record (bit 10 of `+0x1D0`), outside two gait ranges: nothing happens.
4. A state that blocks commands, such as resting: the command stops, with that state's refusal line.
5. The spot in front of the player is not water, or the zone is 211: "You cannot fish here." and nothing is sent.
6. A fish request is already waiting, or the player is already fishing or in one of the crafting-type states: nothing happens.

When all pass, the client marks a fish request as waiting, sends c2s 0x01A with action 0x0E, and drops the current target.
So with no rod or no bait the action still goes out, and the refusal line comes from the server.

### Where it was read

Command handler `f_1007abf0`, table entry `0x103580BC`. Checks `f_101cd640`, `f_101cd780`, `f_101cd3c0`, `f_101cd920`, `f_101cd6a0`.
Water test `f_10178d00`, zone test `f_101cd8f0`. Waiting flag `0x10488FF9`. Send `f_1009fb50`, which calls the action sender `f_100780a0` with 0x0E.
Status tests inside the send `f_100956f0` and `f_10095750`: 6, 38 to 43, 50 to 53, and 56 to 62.

### Unknowns

- When the client clears the waiting flag after a server refusal. A second `/fish` depends on it.
- What the flag in check 3 means.
- The refusal text of a server that is not LSB.
