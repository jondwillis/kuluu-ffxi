# Search result comment charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Comment reply after the Options box closes

Scenario: `communication: Search result Options comment reply delayed until after the Options box closes or a new search replaces the results`.

### Question

Do the comment lines print when the reply arrives after the Options box closed, or after a new search replaced the results? When do they print?

### Rule

- Opening the Options box on a result that has a comment sends the comment request at once. The box does not wait for the reply.
- The lines print when the reply arrives. Nothing checks whether the Options box, or the result list, is still open.
  Closing the box cancels nothing.
- A new search cannot replace the results while the reply is pending. A search and a comment request share one busy state.
  A search started while busy is dropped; it is not queued. The result-list actions that test the state first play a sound.
- While a reply is pending, opening the Options box on another result still opens it, plays the same sound, and sends no request.
- A successful reply prints a header line and then three comment lines, each cut at 40 bytes with trailing spaces removed.
  An empty comment prints nothing, not even the header.
- The header names the result that the request was for, with main job, sub job and their levels, or the main job alone.
  A main job with a master level uses the master level form. A main job 0x17 prints the name alone, and an anonymous result prints `？　？　？`.
  A reply for another character id, or a record without bit 0x40 in its first byte, gets the header `??????:`.
- A failed reply prints nothing and ends the busy state.

### Inputs

- The result record: comment flag (bit 0x10 of the byte at 0x30), character id (0x18), jobs and levels (0x20 to 0x25).
- The reply: kind 3, type 4, then the character id and the comment text.

### Where it was read

- Options box open: `f_1020d860` calls `f_1020c9f0`, which sends through `f_100e3040` and `f_100e2fd0` with callback `f_1020ca50`.
- Busy state: word at `0x10386acc`, 4 is idle. Test `f_1020ba20`. New search entry `f_1020bfe0` returns at once when not idle.
- Box close: `f_1020d620` closes the menus and does not write the busy state.
- Reply: queue handler `f_100e2060` (request type 4) calls `f_1020ca50`, which calls the printer `f_101ded50`.
- Header format strings at `0x1038020c` to `0x1038023c`. Sound: `f_10037c50`.

### Unknowns

- How long a reply may take before the connection layer reports a failure, and whether a lost reply leaves the client busy.
- Whether a zone change or a logout clears a pending request.
- The per-line text conversion before printing (`f_101b8850`, `f_101cbb40`), which can append `...`.
- The chat channel and colour of the lines, and which sound `f_10037c50` plays.
