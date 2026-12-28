# Records of Eminence removal prompt chart

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000). No trial ran.

## Second prompt: No and Escape

Scenario: `Records of Eminence reset confirmation: No and Escape on the second prompt`.

### Question

After No, and after Escape, on the second prompt, which menu level stays, and is anything sent?

### Rule

- Selecting a removable objective holds the list and opens the first prompt.
- Yes on the first prompt opens a second prompt only for an objective with progress, or one in the hold-to-confirm list.
  Otherwise Yes removes it at once.
- The second prompt replaces the first in the same dialog window. Its cursor starts on No.
- No and Escape on the second prompt do the same: nothing is sent, and the dialog closes.
  Neither returns to the first prompt.
- The list stays held on that objective: its rows are disabled and the list cursor is off.
- From the held state, cancel returns to the live list. Confirm opens the first prompt again for the same objective.
- Only Yes on the final prompt removes the objective and returns the list to its live state.

### Inputs

- The dialog answer or cancel, the objective's progress, the hold list at `0x1048173C`, and the list view kind (`+0x68`).

### Where it was read

- Prompt open `f_10233d80`, first answer `f_10233f80` (strings 0x74 and 0x20D), second answer `f_10234050`.
- Dialog `f_10212520`, answer `f_10212980`, input codes `f_102126d0` (6 is cancel, allowed by `f_102123b0`).
- List events `f_10234190` in state `+0x64` = 1; hold `f_10223260`, `f_102232a0`; release `f_10223270`, `f_102232c0`.

### Unknowns

- How the held list looks on screen.
- The sounds of No and of Escape on the unheld second prompt.
