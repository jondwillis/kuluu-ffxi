# Target keys while engaged chart

Read from game 30261102_0 with `scripts/reference_function.py`.

## Target keys on the main target while engaged

Scenario: `F1, Escape and party keys on the main target while engaged, unlocked and locked on`.

### Question

The player fights a monster and presses a target key: F1 to F6, Tab, or Escape. Can the main target change?

### Rule

- No. While the player is engaged and has a valid main target, the target keys do nothing. There is no sound and no message.
- The client keeps one engaged flag for this. It is set when the attack request goes out, and when the server's battle state says so.
  The end of the fight clears it.
- The test runs before the key's own lookup, so F1 (self), F2 to F6 (party rows) and Tab share one result.
- Confirm still works. One more action (code 0x11) also passes the test. Its key was not identified.
- With a target lock and no sub-target cursor, a second test stops every target key except confirm and one other action (code 5).
  It applies while engaged and while not engaged.
- When the engaged player has no valid main target, the engaged test is skipped and the keys select as usual.
- An open sub-target cursor has its own path. These tests do not hold its keys.

### Check against a trial

A paired run in West Ronfaure pressed F1 and Escape, engaged only and engaged with a lock. The monster stayed the target in both clients.
The row `F1 and Escape while engaged with a monster, unlocked and locked on: the battle target stays` is matched.
F2 to F6 take the same path as F1.

### Where it was read

Key pass `f_10159bc0` with key table `0x10372F28`: F1 to F6 give the codes 6 to 11.
Valid target test `f_10159a40` and `f_10159b20`. Engaged test at `0x10159D2E`, flag `0x104840C8`. Key lookup `f_10159dc0`, lock test `0x10159DC8` to `0x10159DEA`.
Flag set at `0x1007C17B` (attack request) and `0x1009679A`; cleared at `0x1009F147`, `0x100A207D` and `0x10096C27`.

### Unknowns

- No trial pressed F2 to F6 with a party member present while engaged.
- The key of code 0x11, and what it selects.
- How often an engaged player has no valid target. In that state the reference selects and Kuluu refuses.
