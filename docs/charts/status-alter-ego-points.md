# Alter Ego Points charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Enter before s2c 0x08E

Scenario: `Alter Ego Points: Enter on a category before any s2c 0x08E has arrived`.

### Question

What does Enter on a category do while the client holds no alter ego point data?

### Rule

- Opening the window sends the data request (c2s 0x0C2) when no 0x08E has arrived.
- The categories are listed at once, with the dim row colour, zero cost and zero upgrade data.
- In a place that allows editing, Enter on a category does nothing:
  no confirmation dialog, no message and no sound call in the window's own handler.
- In a place that does not allow editing, Enter prints system message 178 and calls the refusal sound function.
  This does not depend on the data.
- When 0x08E arrives while the window is open, the list is rebuilt.

### Inputs

- The "0x08E received" flag: set by the 0x08E handler, cleared when the client initialises the block.
- The editing-allowed flag: in the Mog House and not playing as a monipulator.

### Where it was read

- Handlers registered by `f_100e4340`; 0x08E handler `f_100e51b0` (flag bit 0x10 at context offset 0x40E65).
- Open `f_1014d140` (request `f_100e5180`, editing flag, refresh callback `f_1014d1a0`).
- List build `f_1014d380`; input `f_1014d240`; at-maximum test `f_1014d5f0`; affordability test `f_1014d640`
  (false while the received flag is clear); confirmation dialog `f_1014d6c0`, not reached.

### Unknowns

- Whether the shared menu framework plays a sound on Enter before the window handler runs.
- The text the level, maximum and cost cells print for zero data. The window passes a cost of 0 to the cost cell.
- How the dim colour looks on screen.
- How long the client keeps the data: which events other than initialisation clear the flag.

## Monipulator outside the Mog House

Scenario: `Alter Ego Points as a monipulator outside the Mog House`.

### Question

Can a monipulator edit alter ego points outside the Mog House?

### Rule

- No. In the open window, Enter on a category prints system message 178 and calls the refusal sound function.
- The rows use the dim colour.
- Outside the Mog House the monipulator state is not read, so the window behaves as for any other character there.

### Inputs

- The Mog House zone flag (bit 0x100 of `f_100fc2b0`), then the monipulator test `f_10097d50`.

### Where it was read

- `f_1014d140` sets the editing flag: `f_101cd640(0)` first, then `f_10097d50`.
- `f_1014d240` prints message 178 when the flag is clear.

### Unknowns

- Whether a monipulator's menus offer this window at all. The path from the menus to the window open was not read.
- The text and sound identity of message 178 and of the refusal sound function `f_10037c50` were not read from the DAT.
