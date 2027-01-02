# Chat name completion chart

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000). Seen live in both clients on 2026-12-30.

## Chat name completion

Scenario: `Chat name completion: key, candidates and order with recent Tell names`.

### Question

Which key completes a name in the chat line, where do the candidates come from, in what order do repeated presses offer them, and what happens with no match?

### Rule

- The key is Tab. It is the same completion that offers auto-translate phrases, and it opens a candidate window (`menu    fep`).
- The text to complete is the word before the caret, from the last space (half or full width).
- With a dictionary, item or key item match, the list holds the matches, then the typed word, then the player names.
- With no such match, it holds every category and then the player names. The typed word has no row.
- The line shows the typed word as it was typed. Its row starts with a capital.
- Enter puts a name in the line as plain text, without braces.
- Names are offered only when that word is 1 to 15 bytes long. A name matches by case-insensitive prefix.
- Name sources, in this order:
  1. Recent Tell recipients, newest first.
  2. The name of the current target (`f_1015ae80`, the object that `<t>` names).
  3. The party and alliance member slots 0 to 17, in slot order.
- No scan of other nearby players exists in this path.
- The recent names are the up to 8 names that the player sent `/tell` to, the list saved in `acq.dat`.
  A received Tell does not add a name. A new or repeated name goes to the front, and the ninth drops out.
- Completion reads a copy of that list, refreshed from it after a change.
- A name equal to one already listed is not added again. The test covers the names only.
- While the window is open, Tab selects the next candidate and Shift+Tab the previous one. The selection wraps.

### Inputs

- The chat line text and caret, the Shift keys (0x2A, 0x36), the recent list, the party slots and the dictionary.

### Where it was read

- Tab in `f_101b3fc0` (virtual key 9, case `0x101b43e2`), completion `f_101b72e0` (case `0x101b7316`).
- Word split `f_101b91f0`, candidate build `f_101b84b0`, next `f_101b8670`, previous `f_101b86a0`.
- Names `f_1018edc0`, duplicate test `f_1018f0e0`, prefix compare `f_10327340`.
- Recent list load `f_1018ec10` (`acq.dat`), add and move to front `f_1018ecb0`, from the `/tell` command `f_100785a0`.
- Copy to the completion list (+0x88, +0x8C) `f_1018ef50`, from `f_101acd40`.

### Unknowns

- The input-method path (`+0xF0EC` zero) takes the composition string instead of the last word.
- The order among the dictionary matches.
- When the copy of the recent list is refreshed (the flag at +0x10D).
