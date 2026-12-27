# Gamepad focus of the Options box charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
The host files are in `build/reference-november`.

## Options box focus in Items and Magic List

Scenario: `Gamepad input that moves focus into and out of the Options box in Items and Magic List`.

### Question

Which menu command code moves the focus into the Options box and out of it, and which pad input makes it?
What does the same code do on the keyboard, and where does the cursor stand after each move?

### Rule

- The command code is 8, from input action `0x11`. It is a press edge, not a held or repeating input.
- Under the default pad assignment the input is Y (XInput). The reference host names this function `Active Window`.
  No D-pad or stick direction makes code 8. Directions make codes 1 to 4.
- On the keyboard the same action is Numpad `+` with no Ctrl or Alt. Ctrl+F or Alt+F also makes it, unless the game turns that pair off.
- Items list, box not focused: code 8 moves the focus to the Options box. The handler sets no row condition.
- A Magic List with no rows, or one opened without a box: code 8 does nothing.
- Magic List with rows and a box: code 8 moves the focus to the box.
- In the box, code 8 and code 6 (Cancel) do the same thing. Both move the focus back to the list. Neither closes the window.
  From the Items box, the focus returns to the list window that entered it.
- A direction in the box does not leave it: the box handlers ignore codes 1 to 4.
- Entering sets no cursor row. The box cursor stands on its current row: the menu default after it opens, then the row it last had.
- Leaving sets no cursor row. The list cursor stands on the row that it had when the focus moved.
- While the Magic List is in its manual reorder mode, code 8 does not move the focus to the box.

### Inputs

- The focused window: the list or its Options box.
- The pad assignment (registry `padsin000`) and the Ctrl and Alt state.
- For the Magic List: the row count, and whether the list was opened with a box.

### Where it was read

- Menu reader `f_101acdf0`: action `0x11` in mode 1 (press) sends code 8. Query `f_10124f00`.
  Binding table `0x1036e6e8`, action `0x11`: keys `0x804e` (Numpad `+`, no modifier) and `0x1021` (F with Ctrl or Alt).
  Gate byte `0x1036df94` (1 in the image, written by `f_10125380`).
- Pad test for action `0x11`: `f_10122200` mode 1, press word `+0x228`, bit 2.
- Assignment parser `f_10005130`: string position to function bit through the table at `0x10350930`.
  Position 8 gives bit 2. In `padsin000` of `ffxi.reg`, position 8 is button 2.
  Host `host/modern.c`: button 2 is Y under XInput; position 8 is the row `Active Window`.
- Dispatch: `f_1015f2d0`, `f_101196f0`. Code 8 goes unchanged to the focused window handler.
- Items: window handler `f_101de150`, list handler `f_101dcc60` (code 8 at `0x101dce89`, table `0x101dcf34`).
  A second item list uses `f_101f4180` and `f_101f1f50`, with the same code 8 (boxes `itmsortw` and `itmsort2`).
- Items box `menu    itmsortw`: handler `f_101f5020`, return `f_101f4d10`.
- Magic list handler `f_1022e040` (code 8 at `0x1022e07a`; row count `+0x40`, box pointer `+0xc0`, reorder mode `+0x6c`).
  Box open `f_1022d9b0` (`mgcsortw` or `blusortw`), box handler `f_1022d8a0`.
- Focus change `f_1015f150`: it changes the focus order only. Default row at open: `f_10119d00`.

### Unknowns

- Whether a keyboard-size setting rebinds action `0x11`. Compact layouts are recorded to use plain F.
- The default row of each Options box menu definition; the DAT was not read.
- Whether the focus callback of the Items box (`f_101f4ca0`) moves the cursor when its second row is disabled.
- Which Items list has container type `0x11`, which opens no box (`f_101ddcd0`).
- Whether the menu definitions route Cancel to the handlers; the dispatcher otherwise closes the window itself.
- The button for another pad type or a changed assignment. The host's D-pad and Y numbering is for XInput.
- A mouse or touch route into the box (`f_101f3d70` sends code 8 on a click) was not followed further.
