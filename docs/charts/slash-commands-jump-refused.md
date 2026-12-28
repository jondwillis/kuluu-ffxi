# Jump command charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
Message text from `ROM/165/70.DAT` of the same install.

## Jump during an event or another refusing state

Scenario: `/jump while the server refuses it (in an event): own motion`.

### Question

Does the client itself refuse `/jump` during an event or another state, and with which line? If it accepts it, does the own hop start before the server's echo?

### Rule

The client refuses `/jump` itself. It then starts no hop and sends no packet.

The command check tests these states in order and prints one line:

| State | Line |
| --- | --- |
| unconscious (status 2 or 3) | `You cannot use that command while unconscious.` |
| mounted | `You cannot use that command while mounted.` |
| fishing | `You cannot use that command while fishing.` |
| in an event | `You cannot use that command at this time.` |
| charmed (same state bit as the event) | `You cannot use that command while charmed.` |

A second check in the jump handler refuses with its own line while healing, sitting, mounted, fishing, in synthesis, or in a costume.
The lines are `... while healing.`, `You cannot perform that action while sitting.`, `... during synthesis.` and
`That command cannot be performed while wearing a costume.`

When the client accepts `/jump`:

- It acts only while the own status is 0 (idle) or 1 (engaged). In another status nothing happens.
- It marks a jump request on the own actor.
- The next actor update starts the own jump and sends c2s `0x11D` (own id and index). The client does not wait for s2c `0x11E`.
- The jump motion does not restart within 32 frame-time units of the last start.

A received `0x11E` marks the same request on the actor with the packet's index.

### Inputs

- The event flag (byte `0x10488ff8`), the charm bit, the own status, mount, fishing and other state bits.

### Where it was read

- Command table `0x10356408` (`/jump` at `0x10356ac8`: id 0x35, flags 0x0001). Dispatcher `f_10080dc0`; state check `f_10081230`;
  event and charm test `f_10087070`.
- Handler table `0x10357e30`: id 0x35 is `f_1007c4f0`; its state check is `f_101cd6a0` with mask 0x77.
- Lines: `f_1012b220` through the table at `0x10377478`, and `f_1012b2c0`; string indexes 67, 75, 77, 79, 151 and 81, 160, 75, 77, 78, 177.
- Start `f_1008b410` (actor +0x13c bits 0x400000 request, 0x200000 started); send `f_100a2720`; motion `f_100c63d0`; echo `f_100a2760`.

### Unknowns

- The state mask at `0x1047e5ac` was not traced to its writers. The mounted and unconscious rows come from the check and its line only.
- The handler also needs byte `0x1047e850`, set once by `f_100882d0`. Its condition was not read.
- The predicates of `f_101cd6a0` were not read. Each state name here comes from the line it prints.
- LSB sends `0x11E` to the sender too. The read code would then start and send again after the started bit clears.
  Whether the reference shows a second hop or resends was not concluded.
