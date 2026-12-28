# HUD compass cover charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Windows that hide the compass and clock

Scenario: `Compass and clock while these windows are open: Party Member List, GM tell window, fishing ranking board, Search area list with the chat log shown`.

### Question

What decides whether the compass and the clock hide: a window flag, a rectangle overlap, or a window group? Which of these four windows hide them?

### Rule

- A flag on each window decides. No rectangle is compared.
- The flag is bit `0x4` of a per-menu flag word, taken from a table in the game code by menu name.
- A menu that the table does not list has no flag.
- The compass and the clock hide while any open window has the flag. A window in the closing or hidden state does not count.
- They show again when no open window has it. Both changes are fades, and the clock fades with the compass.
- A window without the flag leaves them hidden if a parent window with the flag is still open.
- The GM tell window (`gmtell`) has no flag.
- The ranking board (`ranking`) has no flag.
- The Search area list (`arealist`) has no flag.
- The normal chat log windows (`logwindo`, `logwin2`) have no flag. The full log (`fulllog`) has it.
- The search condition windows (`searchma` to `searchra`) have no flag. The search result window (`scresult`) has it.
- The party command menus (`prty1` to `prty8`) have no flag.

### Inputs

- The open window list, each window's menu name, and each window's state.

### Where it was read

- Menu table at `0x10373320`, 373 entries of 0x2c bytes: name at `+0`, flag word at `+0x2a`. Lookup `f_1015ff20` copies the word to the window `+0x38`.
- Test `f_101602e0(4, 0, 0)`: walks the open windows and skips state `0xe`.
- Fade control in the per-frame function `f_10160fd0` (`0x101616da` to `0x10161787`), calls `f_102203d0` (show) and `f_102203e0` (hide).
- Draw `f_102219c0`: fade state at `+0xd`, compass sprite index 1 of `0x10668040`, clock `f_10221800`.
- Ranking board opener `f_1020b8b0`.

### Unknowns

- Which menu is the Party Member List. The verdict for that window is not settled by this chart.
- That `ranking` is the fishing ranking board; the menu name and its opener `f_100bbaf0` do not say "fishing".
- Which parent windows stay open behind each of the four windows when a player reaches it.
- The other fade conditions: `[0x10457bd8]` other than `0x60`, `f_10087070`, and the draw gate `f_1015f2b0`.
- When the compass ring is left out and only the clock is drawn (`f_100ad7c0`).
