# Equipment set editor

Static reading of the game build 2026-11-02. No client run.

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

Inputs: list page and row, rename text, command argument 1 (number) and argument 2 (`echo`).

Read from:

- Command record 0x10357800 (id 0x9E), handler 0x1007B570, dispatcher error path 0x10080DC0.
- Apply 0x101A90C0, range 0x101A90A0, record lookup 0x101A9A40, file name 0x101A9AB0.
- List window 0x101A8260, 0x101A8480; page read 0x101A9DF0, page write 0x101A9EA0 (callers 0x101A8480, 0x101A87B0, 0x101A8800).
- Row menu 0x101A9760; rename 0x101A8670, 0x101A8660, 0x101A8740, 0x101A9F60, 0x101A89C0.
- Contents editor 0x101371E0, 0x10136CE0, 0x10136D20. Text from files 55648, 55652, 55653.

Unknowns:

- Which key sends the list's cancel message while the rename line has focus, and whether the text-input engine restores the old text on Escape.
- The characters the text-input engine accepts in its mode 3.
- Whether a missing `es` file is created before first use.
- The help header of the set list itself.
- Whether a forced close (zone change, death, quit) loses the unsaved page; the close method 0x101A82D0 holds no write.

## Choosing a piece

Question: which requests does the contents editor send for a chosen piece, what does the answer change, and what does a late answer do.

Rules:

- The editor has two orders. In the first, Enter on a slot opens the piece list, and Enter on a row chooses it.
  In the second, the piece is picked first and the slot after it. One menu message switches between them.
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

Unknowns:

- Which key sends the message that switches the order. Kuluu has the slot-first order only.
- Kuluu plays no refusal sound for a refused choice.
