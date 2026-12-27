# Region Info charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Conquest map after a tally-end resend

Scenario: `Region Info Conquest map after a GM tally-end that resends unchanged data`.

### Question

What does the Conquest map do when the server resends the same conquest data at the end of a tally?

### Rule

A conquest packet that the client did not ask for does nothing:

- The client takes s2c 0x05E only while its own request (c2s 0x05A) waits for a reply.
- Otherwise it drops the packet. The map data, colours, and help line stay as they were.
- The next push of the same data is dropped in the same way, open map or closed.

The map gets data only from its own requests:

- Opening the page asks for data when more than 120 seconds passed since the last reply arrived.
- Inside 120 seconds it draws the kept reply and sends nothing.
- A request that was sent blanks the map first: region colours reset and the kept data is marked invalid.
- The reply repaints the map from the packet. It is not compared with the old data, so equal data gives the same map.
- The client adds no notice and no message for a reply, changed or not.
- While one request waits, the client sends no second one.

A push that arrives while a request waits is taken as the reply.

### Inputs

- s2c 0x05E: 176 bytes from packet offset 4.
- The time of the last reply, in seconds, from a millisecond system clock. A zone change is not an input read here.
- The pending-request mark.

### Where it was read

- Dispatch: `f_10094190` registers the 0x05E handler `f_100998a0`, which calls the one-shot callback at `0x10489044` and clears it.
  With no callback it returns and keeps nothing.
- Request: `f_10098010` sends 0x05A only while no callback is set.
- Page open: `f_101e8f50` calls `f_101ea1d0`, which calls `f_101e9600`; it holds the 120-second test (`0x10664744`).
- Reply: `f_101e96c0` copies the data to `0x1066474c`, sets the valid flag `0x10664740`, stamps the time, and colours the rows.
- Draw: `f_101e9f90`, then `f_101e98f0` and `f_101e9ad0` for page 0.
- Clock: `f_100dbf20` accumulates `timeGetTime` milliseconds into the seconds that `f_100dc130` returns.
- Window object: built once, by `f_101e8580` from `f_101d2790`, which zeroes the time stamp.

### Unknowns

- Which window event calls `f_101e95d0` (vtable `0x1033ad08`, offset 0x30). It zeroes the time stamp and asks again.
- How the blanked map looks before the reply.
- Whether a zone change clears a request that never got a reply (`f_10093720` clears the mark; its callers were not followed).
- The chat lines a tally-end sends are separate server messages and were not charted.
- Whether anything else sends 0x05A, for example at zone-in. The constant scan found the one sender above.
