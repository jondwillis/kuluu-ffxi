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
