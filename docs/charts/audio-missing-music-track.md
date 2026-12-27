# Missing music track charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Missing track file

Scenario: `audio: Orchestrion and Spinet playback of a track the install lacks: what plays and what is logged`.

### Question

When the client is asked to play a music track whose file is absent, what plays? Is there a retry, a message or
a state change? Which folders does the client search, and in which order? Does the Orchestrion or Spinet path
check for the file before it sends or commits the choice?

### Rule

A new selection of the absent song (zone-in slot, s2c 0x05F, or battle and mount selection):

- The playing track fades out and stops, as for any song change.
- The client then tries to open the new file. No folder has it, so it queues no play command.
- The result is **silence**. The previous track does not come back, and there is no substitute track.
- The open failure path writes no message and no log line, and reports no error to its caller.
- The slot keeps the absent song id. The client records that song as selected and as current.
- There is no timed retry. Only event opcode 0x5C sub 0xB1 opens the current song again, and it fails again. Another selection of the same id,
  including a new s2c 0x05F, changes nothing.
  A later selection of a different song plays normally.

Folder search, first successful open wins:

- `<working directory>\sound\win\music\data\musicNNN.bgw`, then the same path under `sound2` to `sound9`, in number order.
- `NNN` is the song id with at least three digits.
- The table has 16 entries. The unused entries 10 to 16 are empty, so the client also tries `\musicNNN.bgw` at the drive root.
- The working directory is read once, when sound starts.

Orchestrion and Spinet:

- The furniture menu is the event script 30034. It runs no music opcode (0x5C) and no playback query.
- The script sends the choice to the server with event opcode 0x43. It does **not** check for the file first.
- The client hears the choice only when the server sends s2c 0x05F for slot 6. The rule above then applies.
- So a preview or a commit of an absent track is sent and accepted as usual, and the Mog House music stops.

The immediate change also ends in silence:

- Proximity music objects, event opcode 0x5C sub 0xB1, and one other caller use it. It has no timed fade.
- It queues a zero-length fade-out (command 9), tries the open, then queues a volume ramp (command 8).
- Command 9 marks the stream to stop when its ramp ends. Command 8 does not clear that mark.
- So the previous track stops at the next mixer tick, although no new file opens.

### Inputs

- s2c 0x05F: u16 slot and u16 song. LSB sends slot 6 for the Mog House on each event update and at event end.
- The install's `sound*` folders and the process working directory.

### Where it was read

- Selector `f_10093e50`, s2c 0x05F handler `f_100999f0`, change request `f_10037350` (returns early for the current song).
- Request task `f_10037400` (jump table 0x10037708): fade, wait, stop (`f_102479f0`), then play `f_100382a0`.
- Path search `f_10247c10` (same loop in `f_10247ad0`), format string 0x103899a4. It queues command 7 only after an open.
- Folder setup `f_100355f0` (table 0x103527ac), entry setter `f_102479b0`, table of 16 entries at 0x1066a2c0.
  Caller `f_10016150` passes the result of `GetCurrentDirectoryA`.
- Stream open `f_1024c5f0` returns silently on an unreadable file and leaves the old stream in place.
- Mixer commands 8 (`f_1024ca70`) and 9 (`f_1024cb10`), stop mark at offset 0x54, ramp tick `f_1024a110`.
- Immediate change `f_100378b0`, callers `f_10251660`, `f_100b6e30` (event opcode 0x5C) and `f_1024ee80`.
- Event 30034: town event DAT file 6056 (zone 236), block 80, 2130 bytes; the block has the same size in zones 230, 231, 234, 238 and 239.
- LSB `scripts/globals/symphonic_curator.lua` (what the server sends) and `zone_entities.cpp` (the furniture entity).

### Unknowns

- Nothing was run. The silence and the absence of any on-screen message are static readings.
- The host layer's own log may record the failed open. The original game code logs nothing.
- The value at 0x103d4db8+0x20 must be 1 to 3 for the paths above. Other values use `c:\image\...` developer paths.
- Who calls the second path search `f_10247ad0` (music named by a `BGM` record), so whether that entry stops the old track.
- Which player action reaches `f_1024ee80`, and the second change-request caller `f_1023ad30`.
- Whether retail servers answer the furniture event the way LSB does.
- A present but damaged file: the open checks the header only after the old track has stopped.
