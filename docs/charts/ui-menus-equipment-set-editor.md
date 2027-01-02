# Equipment set editor

Static reading of the game build 2026-11-02. No client run, except where a part says "Observed".

## Page save, names, Escape, and command errors

Question: when is the set page written to disk, how long and what may a name be, what does Escape do
in the rename line and after Edit, which line shows for a failing `/equipset`, and what does the help header say.

Rules:

- Storage: 200 sets, 20 per page, 10 files `es0.dat` to `es9.dat`. A record is a 16-byte name and 16 slot entries.
- A page is read when the set list opens or changes page. Edit, Rename, paste, delete and "current equipment" change only the page in memory.
- The page is written when the list leaves it for another page, and when the player cancels out of the set list.
  Closing a set's sub-menu or contents editor writes nothing to disk. No logout or timer writer was found.
- Name: at most 15 bytes. The rename line opens with the current name. An empty line stores `Set` plus the three-digit set number.
- Rename line: the confirm event and the list's cancel message both store the line's text and close the line. The editor keeps no old name to restore.
- Edit: closing the contents editor copies its 16 slots back into the record, however it closes. There is no discard.
- `/equipset` with a set that holds no item and no removal sends nothing and prints nothing.
  With the extra word `echo` it prints `Set #N equipped.` (table 12, entry 0x15D).
- The 900 interval is in milliseconds: clock 0x100dc120 returns seconds × 1000 plus milliseconds.
  Apply tests it after the record lookup and the busy check, and restarts it only when it admits the use.
- `/equipset` with no number, a number outside 1 to 200, a set that cannot be read, a busy state,
  or a second use within 900 time units prints the typed line as `>> <line>`, then `...A command error occurred.` (table 9, entry 0x78).
  A macro-issued line prints only the second.
- Contents editor help header: `Equipment Sets` (table 13, entry 0xAC).

Observed in both clients (game 30261102_0, zone 230, set 1, rename line opened on `Set001`, then `ABC` typed):

- Escape closes the rename line and the row shows `Set001ABC`. The name is still there after the list is closed and opened again.
- The help bar title shows the stored name. It reads `Set001` while the line is open and `Set001ABC` after Escape. A name wider than the title box scrolls.
- The help bar text of the list is `Equipment Set (#1)`.
- The help bar text of a slot's piece list is `Select an item.` on Storage Options and on an item.
  It is empty on `Remove piece.` and `Keep same piece.`; the title stays.
- `/equipset`, `/equipset 201`, `/equipset 150` and a second use all print the typed line and `...A command error occurred.` in both clients, here with no page file.

The macro book list does the same (observed in both clients, book 20, `ABC` typed after `Book20`):

- Escape stores `Book20ABC`, which still stands there after the list is closed and opened again.
- The help bar title keeps `Book20` while the line is open. It takes the new name when the list opens again.
  Kuluu shows the new name there as soon as it is stored.

Inputs: list page and row, rename text, command argument 1 (number) and argument 2 (`echo`).

Read from:

- Command record 0x10357800 (id 0x9E), handler 0x1007B570, dispatcher error path 0x10080DC0.
- Apply 0x101A90C0, range 0x101A90A0, record lookup 0x101A9A40, file name 0x101A9AB0.
- List window 0x101A8260, 0x101A8480; page read 0x101A9DF0, page write 0x101A9EA0 (callers 0x101A8480, 0x101A87B0, 0x101A8800).
- Row menu 0x101A9760; rename 0x101A8670, 0x101A8660, 0x101A8740, 0x101A9F60, 0x101A89C0.
- Contents editor 0x101371E0, 0x10136CE0, 0x10136D20. Text from files 55648, 55652, 55653.

Unknowns:

- The characters the text-input engine accepts in its mode 3.
- Whether a missing `es` file is created before first use.
- Whether a forced close (zone change, death, quit) loses the unsaved page; the close method 0x101A82D0 holds no write.

## Choosing a piece

Question: which requests does the contents editor send for a chosen piece, what does the answer change, and what does a late answer do.

Rules:

- The editor has two orders. In the first, Enter on a slot opens the piece list, and Enter on a row chooses it.
  In the second, the piece is picked first and the slot after it. The window key switches between them ([The two orders](#the-two-orders)).
  Both orders use one choice routine.
- A choice 700 ms or less after the last one does nothing and plays the refusal sound. The clock starts at each choice that passes this test.
- Keep and Remove change the slot at once. They send nothing.
- The item that the slot already holds (same bag, index and item number) turns the slot back to Keep. It sends nothing.
- Any other item is asked about. A different slot that holds the same instance first goes back to Keep.
  Then the client sends one c2s `0x052`. The slot itself does not change yet.
- The send queue refuses a second `0x052` 1000 ms or less after the last one. Then the refusal sound plays.
- The piece list closes after every choice, a refused one too.
- s2c `0x116` replaces all 16 slots of the editor. Nothing compares it with the request.
  So a slot that changed after the request goes back to the state in the request.
- The answer goes to the editor object, not to a stored set. The stored set takes the 16 slots when the editor closes.
  An answer after that changes no stored set, because the next Edit loads its set again.

c2s `0x052`, 76 bytes:

| Offset | Value |
| --- | --- |
| 4 | equipment slot, 0 to 15 |
| 5 to 7 | not written: these bytes keep what the queue slot held |
| 8 | the chosen piece, 4 bytes |
| `0x0C` | the 16 pieces of the set, without the chosen one |

One piece: byte 0 has the kind in bits 0 and 1 (0 keep, 1 item, 2 remove) and the bag in bits 2 to 7. Byte 1 is the bag index. Bytes 2 and 3 are the item number.
s2c `0x116` has the same pieces from offset 4.

Read from:

- Choice `0x10137300`, called from the piece list `0x10136590`, the Remove and Keep rows (thunks `0x10136950` and `0x101369D0`) and the slot grid `0x10136EB0`. Only the first and the last can choose an item.
- Hold-off `0x101372E0`; same instance in another slot `0x10137280`; piece from an item `0x10137470`; keep `0x10137430`; remove `0x10137450`.
- Request `0x100E54C0`. Answer handler `0x100E5F90`, callback `0x10136170`, set by the editor open `0x10136190`; copy `0x10137250`.
- Order switch `0x10136670` (piece first to slot first) and `0x10136FD0` (back).

Kuluu: `EquipmentSets::choose_piece` and `take_checked`, `AgentCommand::CheckEquipSetPiece`, `ViewerEvent::EquipSetChecked`.
Kuluu stores the answer in the set whose editor is open, because it has no separate editor copy.

## The two orders

Question: which key switches between the slot-first and the piece-first order, and what does the piece-first order do.

Rules:

- The key is Select Active Window: F in the Compact layout, Numpad + in the Full one.
- In the slot-first order it acts while the grid has the keys. The list takes the keys, with the window switch sound (13).
- In the piece-first order it acts while no piece waits. The grid takes the keys, with the same sound.
- The key does not move the list. The list keeps the row and the page on which it last stood, from either order, until the
  editor closes. The first time that row is Storage Options.
- Enter on a slot in the slot-first order puts the list's page at the top and keeps the line of the cursor in the window.
  A shorter list takes the cursor to its last row.
- That list opens on the container of the piece that the set holds in the slot. For Keep and Remove it opens on Inventory.
- Enter on a list row makes that piece wait, with the confirm sound (2). The grid takes the keys.
- A waiting item limits the grid cursor to the slots that take it. The cursor goes to the first one in reading order.
  Right goes to the next one and Left to the one before. Up and Down do nothing.
- An item that the set already holds has only its own slot. Enter there turns that slot back to Keep.
- "Remove piece." and "Keep same piece." leave the grid cursor where it is and take every slot.
- Enter on the grid runs the one choice routine. A refusal plays the error sound (4). Then nothing waits and the list has the keys again.
- Cancel on the grid gives up the waiting piece. Cancel on the list closes the editor.
- In the slot-first order a list choice plays the confirm sound, or the error sound when it is refused.

Read from:

- Message 8 at the list window `0x101366C0`, `0x10136670`; at the grid window `0x10137170` (jump table `0x101371B4`), `0x10136FD0`.
- The sender of message 8: `0x101ACDF0`, through `0x1015F2D0` and `0x101196F0`, for key action `0x11`.
- The key table `0x1036E6E8`: row `0x11` has scan codes `0x21` (F) and `0x4E` (Numpad +), as row `0x78`, the window key of `0x101593F0`.
- List Enter `0x10136590`, Remove `0x10136950`, Keep `0x101369D0`; grid Enter `0x10136EB0`; cancels `0x10136630`, `0x10136FA0`.
- List row `0x101F8710`: the window line plus the first row of the page. Focus change `0x1015F150`, `0x1015FE20`,
  `0x1011A690`: none of them writes the line or the page.
- Page and container at Enter on a slot `0x10136EB0`, `0x10136AC0`; last row of a shorter list `0x101F8280`.
- Slot mask and first slot `0x10132AA0`; grid movement `0x10137040`, `0x10132C40`; cell order `0x1037077C`; slot cells `0x1037076C`.

Kuluu: `EditList::piece_first` and `list_row`, `waiting_slots`, and the keys and `open_slot_list` in `kuluu/src/view_native/text_input/equip_sets.rs`.

Unknowns:

- Whether the player's key settings (`0x10124B10`, `0x10124B40`) always change rows `0x11` and `0x78` together. Kuluu has one action for both.
- Whether the list keeps its cursor line in play when it opens a second time. No step that moves the line was found.
- Whether Enter on the grid that succeeds, and Cancel that gives up a piece, have a sound of the window system. The routines above play none.
