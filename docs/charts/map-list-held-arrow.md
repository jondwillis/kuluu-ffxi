# Map list arrow charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Held arrow at the first and last row

Scenario: `Change Map and Markers lists: held arrow at the first and last row, and repeat rate`.

### Question

Does a held arrow stop at the first and last row or wrap, also to another page? Does a fresh press wrap? What are the delay and rate?

### Rule

- Both lists take directions from the general menu reader. Delay and rate are those in [input-menu-repeat.md](input-menu-repeat.md#held-direction-repeat).
- A repeat sends the same code as a fresh press. No step on the path tells them apart, so both stop or wrap alike.

Change Map list (menu `maplist`, five rows):

- Up on the top row and Down on the bottom row do not move the cursor to another row. Neither wraps, held or fresh.
- With more than five entries, Up on the top row scrolls the list one entry. Down on the fifth row does the same downward.
- The press that moves the cursor onto the top or fifth row does not also scroll. The next press or repeat scrolls.
- At the first and last entry nothing moves and no cursor sound plays.
- Left and Right page by five entries and never wrap.
- Left subtracts five from the scroll offset. At offset 0 it moves the cursor to the top row.
- Right adds five. At the last offset it moves the cursor to the fifth row.
- A list shorter than five keeps the cursor on an existing entry.

Markers list (menu `mapv3`, ten rows):

- Up on the first row goes to the tenth row. Down on the tenth row goes to the first row. This is true held or fresh.
- Up and Down never change the category (page).
- Right takes the next of four categories and Left the previous one. Both cycle: after the fourth comes the first.
- A held Left or Right repeats like any direction, so it keeps cycling.

### Inputs

- The direction code, the cursor row, and each menu row's four neighbour indices from the menu resource.
- For Change Map: the entry count and the scroll offset.

### Where it was read

- Reader `f_101acdf0`, window key handler `f_101196f0` (directions at `0x1011977d`), neighbour lookup `f_1011c6b0` (row bytes `+0x17` to `+0x1a`).
- Menu resources `menu    maplist ` (rows 1 to 5: Up of 1 is 1, Down of 5 is 5) and `menu    mapv3   ` (Up of 1 is 10, Down of 10 is 1) in `ROM/119/51.DAT`.
- Map window command handler `f_101f9270`: row 1 opens `mapv3`, row 2 the `scanlist` list, row 3 the `maplist` list.
- Change Map: list class vtable `0x1033bb18`, scroll handler `f_101f8280` (jump table `0x101f85dc`), page size 5 (`f_101d7e60`).
- Markers: handler `f_101fd680` (jump table `0x101fd88c`, codes 3 and 4), category step `f_101fc380`.

### Unknowns

- The row labels were not read. That `mapv3` is the Markers list is inferred from its category pages and marker-valid flags (`f_101fd680`).
- That a Markers row with no marker is still selectable by the cursor; only the confirm refusal on such a row was read.
- `f_101fc380` can call itself again, so a category may be skipped. Which categories are skipped was not read.
- The handler's `+0x38` branch, which gives Left and Right another meaning in one state.
- The on-screen repeat times.
