# Chocobo race entry wait

## Keep-polling interval and total wait

Gap: activities, Chocobo race desk keep-polling entry wait: poll interval and total wait time.
Bead: `kuluu-next-f6s0.27.8.5`. Game build 2026-11-02 (`30261102_0`). Static reading, no trial.

### Question

While event 427 in zone 70 waits for the race entry, what sets the time between two c2s `0x05B` sends?
What ends the loop, and after how many sends?

### Rule

The interval is a script wait of 60 units plus one server round trip.
The loop is a counted script loop with no client-side clock limit.

One pass of the loop, in order:

1. Wait, event opcode `0x1C`, operand reference value 60.
2. Set the send value to 5 and send c2s `0x05B`, opcode `0x43` sub 0.
3. Wait for the server release, opcode `0x43` sub 1.
4. Read result parameter 7 and update the counter.

- The wait unit is the game frame delta: sixtieths of a second. 60 units is about 1 s.
- Each frame, the wait subtracts the frame delta, never less than 1. It ends on the first frame where the remainder is below 0.
  So a 60-unit wait takes 61 units at delta 1 and 62 units (31 frames) at delta 2.
- The delta is measured time, not a frame count: the pacer averages the last four frames, truncates to whole sixtieths,
  and clamps from the frame-rate divisor to 20. Frames longer than 20/60 s make the wait slow against the clock.
- The wait yields the script for the frame on which it ends. The send happens on a later frame.
- The send does not yield. The release wait yields until s2c `0x052` with mode byte 1 arrives.
  s2c `0x05C` only stores the eight result parameters; it does not release the wait.
- The release wait has no timeout. With no `0x052`, the client sends nothing more.
- A send that cannot get an outgoing packet buffer retries on the next tick.

So the time between two sends is about 1.03 s plus the time until `0x052` arrives, rounded up to frames.

Loop end:

- The script sets result parameter 7 to -4 and the counter to 0 before the loop.
- It runs a pass while the counter is 30 or less.
- After a reply, parameter 7 = -4 adds 1 to the counter. The server leaving it unchanged counts the same.
- Parameter 7 = -5 or -6 sets the counter to 31, which ends the loop after that send.
- Any other value leaves the counter unchanged, so the loop goes on without limit.
- With every reply at -4, the loop ends after **31 sends**, about 32 s plus 31 round trips.

After the loop:

- -5: the caller takes its success branch.
- -4 (31 sends used) or -6: the caller prints one message (reference value at index `0x1A`) and goes back to its menu path.

The script prints one message once before the loop.

### Packet fields

c2s `0x05B`: event target id, `EndPara` = 5, target index, `Mode` = 1 (update pending), zone number, event id.

### When the loop runs

The script sends value 258 first (from one of two menu paths). The loop starts only when the reply leaves parameter 7 at 0.
Values -1, -2, -3 and -7 there print messages and do not enter the loop.

### Where read

- Event DAT `ROM4/0/75.DAT` (zone 70), block 1, actor `0x01046005`, event 427.
  This is the only one of the event-427 blocks with a script longer than one instruction.
- Loop: offsets 5592 to 5662. Callers: 3649, 4140, 4639, 5135. Caller result test: 3652.
- Opcode handlers: wait `0x100b0870`, send and release wait `0x100b63a0`, compare `0x100afd10`,
  increment `0x100b0390`, operand read `0x100af4c0`.
- c2s `0x05B` builder `0x100a0510`; s2c `0x052` handler `0x100a2050`; s2c `0x05C` handler `0x100a00f0`.
- Frame delta getter `0x10014cf0`; pacer description in `reference/xi-on-anything/host/frame.c`.
- VM run loop `0x100bccd0`, slot tick `0x100bcd10`.

### Unknowns

- What the retail server replies, and after how long. Vendored LSB sends `0x052` mode 1 after every update.
  No LSB zone 70 script for event 427 was found, so no server value for parameter 7 is established.
- The wait counter's value at event start. A wait that completed earlier in the script leaves it below 0, which reloads it.
- That the event tick runs exactly once per game frame. The tick has one caller chain; its rate was not traced to the main loop.
- The pacer's arithmetic was read from the host's description of it, not traced in the generated C.
- The meaning of "synPoll 3" in the Bead title. Value 5 is what this loop sends.
- Whether a player cancel can leave the loop.
