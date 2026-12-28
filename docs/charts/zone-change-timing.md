# Zone change timing

Game build 2026-11-02 (`build/reference-november`). Times in "units" are 1/60 s of game frame time.

## Zone line and Mog House entry timing

Question: which waits separate s2c 0x00B from c2s 0x00A, how long is each, and what gates the fade from black?

### Rule

Before s2c 0x00B (zone line or Mog House door):

1. The player frame update finds a zone line under the player, or a Mog House door command names line `zmrq`.
2. The client starts routine `fdo0` (fade out) and a 60-unit timer.
3. It queues c2s 0x05E only after the timer has run out. The request then leaves with the next outgoing datagram.
   The fade out therefore precedes the request and the reply.

After s2c 0x00B (state not 1, 4 or 8):

4. The handler queues c2s 0x00D and stores the address and port. It starts no fade.
   A server-ordered change with no zone line therefore gets no fade from this path.
5. The connection waits for all pending background tasks to end.
6. It then waits for the next outgoing datagram, which carries c2s 0x00D.
   That datagram follows the adaptive send interval, measured in milliseconds of wall clock.
   In the connected state the interval grows by 50 ms (ceiling: base + 3000 ms) while the server's acknowledgement lags
   by more than one packet. It shrinks by the base while it does not lag.
7. It closes the connections, and the game frees the zone in the next frames.
8. No fixed disconnect wait and no fixed black hold were found between these steps.
9. On the new connection, c2s 0x00A is queued on each network tick until s2c 0x00A arrives.
   It leaves on each send slot, so the send interval is the retry timer. It is wall clock, not frames.

After s2c 0x00A:

10. The client loads the zone and waits for its own actor to be ready. In a Mog House it also waits for the house object.
11. It sends c2s 0x00C. With no zone-in event (0x00A `EventNo` = 0), it arms the fade in.
12. It then waits until the entity updates received reach `SendCount` (u16 at packet offset 0xAC), or for 600 units (10 s).
    One zone number in 0x00A (`0x2D4`, field `MyroomMapNumber`) skips this wait.
13. Routine `fdi0` (fade in) starts, with a 60-unit timer. No new zone line request leaves until it ends.
14. With a zone-in event, the client starts the event and arms no fade in. The event script owns the fade.

### Frame rate

- Each timer subtracts the whole part of the frame time each frame. Frame time is in units and is at least 1.
- A timer ends when it goes below 0, so 60 units needs 61 subtracted.
- At 60 frames per second or slower, 60 units is about 1 s. Truncation of a fractional frame time lengthens it.
- Above 60 frames per second, the clamp makes each frame count 1 unit, so the timer ends sooner in real time.
- The send interval and the retry use a millisecond clock.

### Inputs

- s2c 0x00B `LogoutState`, address and port.
- s2c 0x00A `EventNo`, `MyroomMapNumber`, `SendCount`.
- Actor ready flag (bit 9 of actor +0x120), count of pending tasks, send interval.

### Where read

- Handlers: 0x00B `0x100FB880`, 0x00A `0x100FAE40` (registered by `0x100F9C60`).
- Fade states and c2s 0x05E: `0x1008ABE0`. Fade out starters: `0x1008B100` (zone line), `0x1008AEC0` (door command).
- Fade in arm and c2s 0x00C: `0x10093DB0`. Zone-in frame gate and 600-unit wait: `0x10096640`; limit set in `0x10093720`.
- Connection steps: `0x100DA750`, table `0x1036302C`, functions `0x100EF710` to `0x100EF770`.
- Send pacing: `0x100FAB40`, `0x100DBFE0`, `0x100DBEB0`. c2s 0x00A: `0x100FB980`.
- Zone teardown: `0x10011A00` (mode 0xC), `0x10014390`, `0x10093B70`. Frame time: `0x10014CF0`.
- Routines `fdo0` and `fdi0`: resource 0x78B8, found in `ROM/62/110.DAT` of the partial Sidecar install.

### Unknowns

- How long `fdo0` and `fdi0` change the picture. Each carries the value 30; the routine interpreter was not followed.
  The client's own timers are 60 units.
- Whether the screen stays black after `fdo0` is stopped, and what is drawn while the zone is absent.
- The base send interval and the interval on a new connection.
- The game modes between teardown and the new connection (7: `0x10013F10`, 8: `0x10014030`), and any wait in them.
  Recorded trials measured about 3.2 s from 0x00B to 0x00A. The waits above do not account for that time.
- Zone load time. The load path looked synchronous; this was not checked in full.
- The drawn length of the Mog House fade in was measured at 0.86 to 0.95 s
  (`docs/mog-house-transition-stage-times-paired-implement-d433-w62-20261225.json`). Other arrivals were not measured.
- A fade from other code on a server-ordered change (event, spell or warp animation).
