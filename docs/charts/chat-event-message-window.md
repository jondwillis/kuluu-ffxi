# Event message window charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Earlier lines of the same event

Scenario: `Event dialogue message window: earlier lines of the same event while the next line waits`.

### Question

What empties the event message window: each message, a page flag, an opcode, or a close and reopen of the window?

### Rule

Scope: this is the rule of the event message window object. It does not yet answer the scenario.
Each page that the window draws is also written to the chat log (`f_10137a70` calls `f_10129090` with header 0x98 or 0xBE).
The close does not remove that copy. It clears one byte on the log entries (`f_1012a720`, entry +0x12).
Which of the two the recorded frames show was not read. The gap stays open.

- The window holds the pages of the messages that still wait in the message queue. It is not a history of the event.
- A message opcode (`1D`, or `48` without a name) adds one message to the queue and draws its first page.
- When the queue was empty, that add opens the window.
- A confirm press advances a page that waits for input. A timed page advances by itself.
- When the message has no more pages, it leaves the queue. When the queue is then empty, the window closes.
- The close destroys every page in the message window. So the next message opens an empty message window.
- With the usual `1D`, then wait (`23`), then `1D`, the second message shows alone.
- Two message opcodes with no wait between them share the window.
- Pages of one message add below each other. A page that ends with code `7F 32` or `7F 33` empties the window before the next page.
  A page that ends with `7F 31` does not.
- When a script menu is answered or cancelled (opcode `25`), the client drops all queued messages and closes the window.
  The menu prompt and all earlier lines go with it.
- The window draws at most 4 pages from its top entry.

### Inputs

- The event script's order of message, wait and menu opcodes.
- The `7F` page codes in each message string.
- The player's confirm press, or the page timer.

### Where it was read

- Message opcodes `f_100b2100` and `f_100b2200`; header bytes 0x96 and 0x97. Wait `f_100b2dd0` on state byte `0x104893b8`.
- Queue add `f_10127d80`, called from `f_10129090`; first page `f_10128050`; page parser `f_101280f0` (jump table `0x101285fc`).
- Page advance `f_10127f20` (clear test on flag 0x4000, `f_10137c00`); message removal `f_10127e00`.
- Window object: open call is vtable slot +0x48 (`f_10137d90`), close call slot +0x4c (`f_10137db0`), menu name at `0x10370924`.
- Page destroy on close `f_10137eb0`; draw `f_10137f40`; page add `f_10137a70`.
- Menu wait `f_100b2940` through `f_100ae3a0` to `f_10129330` and `f_10127e90`.

### Unknowns

- Whether the message window is on screen beside, over, or in place of the chat log.
- What entry byte +0x12 does to the drawn log. Its readers were not found.
- What removes copied lines from the log. No read path empties the log at a message, page code or menu.
- The step from the menu close request to the destroy call `f_10137eb0` is inferred from the window vtable.
- No frame-level read of a visible blink between the close and the next open.
- Other callers of `f_10129330` (`f_100883e0`, `f_10089100`, `f_10160530`) also empty the window. Their triggers were not traced.
- While the event allows cancel (opcode `2E`), a cancel key press also empties the window (`f_10138030`). It was not followed to the event end.
