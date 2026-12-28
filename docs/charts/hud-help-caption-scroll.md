# Help bar caption scroll charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## First long hint and pointer hover

Scenario: `Help caption scroll pause on the first long hint of a new process and on pointer hover`.

### Question

How long does an overflowing hint wait, how fast does it move, does it pause at the end or repeat?
Which state holds the counters, what resets them, and does the first hint of a process differ?
Does pointer hover use the same path as a cursor move?

### Rule

- A hint overflows when its width is more than the width of the text area. A hint that fits stays still.
- An overflowing hint waits 60 frame-time units (1 s), then moves left at 1 menu pixel for each unit (60 px/s).
- At a frame time of 2 (30 FPS), the first movement is on the 31st update after the hint is set. Each step is then 2 px.
- There is no pause at the end. The hint plus two spaces loops without a gap and without a second wait, until it is reset.
- The first hint of a process has no separate start value. Each reset loads the same 60 units.
- A reset sets the offset to 0 and reloads the wait. These events reset:
  - a line of the bar receives a different text, on any of its four lines, shown or not;
  - a line that holds text is cleared;
  - the bar returns from its idle server-message rotation.
- Setting the same text again does not reset. The scroll continues.
- A menu that loses focus clears the row hint that it set. On regaining focus it sets the hint again, so the wait restarts.
- While a busy animation covers the bar, the text is not drawn, and the wait and offset are frozen.
- While the help window is not shown, its update does not run, so the counters do not advance.
- Pointer hover and cursor keys reach the same function that sets the row hint. Hover has no delay of its own.
- Hover sets the cursor only in the active menu, after the pointer moves to a different item.

### Inputs

- The row hint text, its width, and the text area width.
- The frame time in units of 1/60 s ([Held direction repeat](input-menu-repeat.md#held-direction-repeat) gives how it is made).
- The busy animation mask, and whether the help window is shown.

### Where it was read

- Window `menu    helpwind`: pointer `0x105793b0`, created once at start by `f_10166640`, vtable `0x10334e18`.
- Scroller: sub-object at window `+0x20`, four line buffers of `0xCB` bytes at `+0x74`. The highest non-empty line is shown.
- Menu row hints use line 1. Line 3 is the server-message rotation.
- Fields: phase `+0x3a0` (0 still, 1 wait, 2 move), wait `+0x54`, offset `+0x4c` in 1/16 px, text position `+0x48`, width `+0x50`, area width `+0x60`, busy mask `+0x64`.
- Reset `f_10222c90`: offset 0, wait `0x3c`. Set text `f_10222640` (appends two spaces to an overflowing text), clear `f_102227c0`.
- Update `f_102229f0`: speed factor 16.0 at `0x1032b1ac`, frame time from `f_10014cf0`. Draw and wrap `f_10222ae0`.
- Update is window vtable slot `0x28` (`f_1013b730`), called once each frame by `f_10160fd0`. Draw is `f_1013b750`.
- Row hint `f_10119b30`. Cursor keys: `f_101196f0` to `f_1011a320`. Hover: `f_101267f0`, hit test `f_1011a140`, to `f_1011a240`.
- Focus change `f_1015fe20`, `f_1011a690`; row hint clear `f_1011b9f0`.
- Server-message rotation: object `0x105793b4`, `f_1013b410`, `f_1013b500`.

### Unknowns

- Which menus raise a busy animation on a row change, and whether that animation is the `Downloading data` display.
- The text area width on screen. The window layout `f_1013b7e0` sets it to the window width minus 12; the constructor value is 236.
- Whether the layout runs before the first hint of a process is set. If not, that one overflow test uses 236.
- That `menu    helpwind` is the bar at the top of the screen; its position comes from resource data that was not read.
- The measured times on screen, including the frame time during the first frames after a zone load.
