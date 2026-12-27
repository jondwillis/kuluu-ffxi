# Event deferred request charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
Event DAT `ROM/21/39.DAT` (zone 230).

## Opcode 0x7A case 4 deferred request

Scenario: `Event opcode 0x7A case 4 deferred request: what the peer actor does after the event's EXECEND` (zone 230 event 4001, actor 17719641 to 17719642).

### Question

What does the peer actor do after the requesting event runs opcode 0x21 (end event)?

### Rule

The request, opcode `7A 04` (8 bytes: priority byte at +2, peer actor id at +3, tag index at +7):

- The peer must exist, and both actors must take part in the event. Otherwise the request is dropped and the script goes on.
- The request goes into one pending place on the peer. The peer's running tags do not change.
- The requester waits only while that pending place is already taken. It does not wait for the tag to run.
- Opcode `7A 05` on an actor's pending place empties it.

At the end of the event (opcode `21`):

- On the next frame, every running tag of every participating actor stops. No tag resumes.
- The peer's pending tag then becomes its only running tag, and starts in that frame.
- Event cleanup waits until each promoted tag ends. A participant with no pending tag does not hold cleanup.

Zone 230 event 4001:

- Actor 17719641 runs `7A 04` first, for tag index 2 of actor 17719642, with priority 0x80.
- At event start the peer's tag for event 4001 sets its work value 0 to 962.
- After the event ends, the peer runs tag index 2. It empties its pending place, then tests work value 0 against 962.
- With 962 it ends at once, so the peer does nothing that shows.
- With another value it writes 962 to its first appearance value. It then plays routine `main` from file 5055.

### Inputs

- The tag index and priority in the request, and the peer's tag table.
- The peer's event work value 0.

### Where it was read

- Event opcode table in `f_100bc280`; `7A` is `f_100b3a50`, case 4 through `f_100b3cc0` and `f_100b37d0`; case 5 `f_100b3820`.
- Pending place: event object offsets +0x224 (priority, 0xFF is empty), +0x226 (code offset), +0x23A (tag index).
- Opcode `21` is `f_100b34e0` (end state byte `0x10481aa0`).
- `f_10096640` runs `f_100bd0e0` (stop all tags, promote the pending one), then `f_100b37a0` each frame until the tag ends.
- Cleanup `f_100ae960` runs after that. Tag scheduler `f_100bcd10`; participant setup `f_100bd1a0` and `f_100bcdd0`.
- DAT values: opcodes `03` (`f_100afec0`), `02` (`f_100afd10`), `B6` (`f_100b1150`), `62` (`f_100b44d0`, file base 5012).

### Unknowns

- No trial saw the peer. The work value 962 at the end comes from the two actors' code only.
- When the client sends the event end packet relative to this wait was not traced.
- `f_10096640` can also start the same end state from an input check. That input was not identified.
