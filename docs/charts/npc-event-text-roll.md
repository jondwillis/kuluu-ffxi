# Event text roll

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000) and from the DAT files of that install.
No client ran.

## Event opcode 0x71 cases 0x50 to 0x55

Scenario: `Event scrolling text window: event 0x71 cases 0x50-0x54 show a timed text roll and the script waits for its last line` (zone 291 event 9).

### Question

What does each case take, open, set, wait for, or close? How does the roll look and move?

### Rule: the cases

There is one roll object in the client, not one for each actor. Each operand is a u16 work or reference value.
Every case ends the actor's turn for that frame. Every case except a waiting `53` moves the script on in the same call.

| Case | Bytes | Operands | Effect |
|---|---|---|---|
| `50` | 4 | text id | Opens the roll. Loads its text and shows the backdrop. The text does not move yet. |
| `51` | 2 | none | Closes the roll at once: text, backdrop, and font resource. |
| `52` | 4 | seconds | Starts the movement. Ignored while the roll already moves, and for a negative value. |
| `53` | 2 | none | Holds the script until the last line has left the top. |
| `54` | 10 | left, top, right, bottom in percent | Sets the backdrop rectangle. The text does not move with it. |
| `55` | 4 | ARGB colour | Sets the backdrop colour. Colour 0 draws no backdrop. |

- With no roll open, `53` goes on at once. The other cases do nothing and go on.
- `54`: a left or top value of 0 or less means the screen edge. A right value of 0 or less means the full width.
  A top value of 0 or less also makes the bottom the full height, and the bottom operand is then unused.
- `53` does not start the movement. After `50` without `52` it waits with no end.
- The end of the event closes an open roll, with the same call as `51`. Leaving the game interface frees it too.
- No case reads input. The roll has no key that skips it, pauses it, or changes its speed.

### Rule: the text

- The text is a whole DAT file, not a zone message. Its file id is 100498 (0x18892) plus the text id.
- Only text id 0 exists in this install: file 100498, `ROM/342/14.DAT`, 15369 bytes, the game credits.
- It is plain single-byte text. CR LF, LF, or CR ends a line. The longest line has 32 characters. No line is wrapped.
- The client puts 20 empty lines before the file text.
- File 100498 has 1754 line ends. With the 20 empty lines and the empty last line, the roll has 1775 lines.
- The file starts with 16 empty lines. So the first visible line, `    FINAL FANTASY XI`, is line 37 of the roll.
- `+` is replaced with the name of the player's character. The file uses it once, near its end: `+,` above `Savior of Vana'diel`.
- Some single bytes select another glyph: `[ ] ^ } ~ | \ #` select client font codes 0x85xx, byte 0xA9 selects code 0x87C8, and `{` and `@` select a space.
  File 100498 uses three of them: `[` seven times (`Cl[ment`, `Andr[`), `~` three times (`Kr~ger`), and byte 0xA9 once (`2002-2015`).
  From the names, `[` is an e with an acute accent, `~` is a u with an umlaut, and 0xA9 is the copyright sign.
- A line that starts with a TAB is right-aligned to x 490. File 100498 has no TAB.

### Rule: place and look

Positions use a 640 by 480 space that is scaled to the interface size, separately on each axis.

- Text is left-aligned at x 310. Leading spaces in the file make the indents. A space without a glyph is 8 wide.
- The line pitch is 14. The first line starts at y 0. At most 37 lines are drawn, which is more than the screen height.
- The text uses the normal client text font at scale 1, with the neutral colour 0x80808080 (no tint). There is one colour for all lines.
- The default backdrop is opaque black, from x 294 to beyond the right edge, over the full height.
  So the scene stays visible in the left 294 of 640.
- The backdrop is drawn while the roll is open: before `52`, during the movement, and after the last line.
- The roll is drawn before the interface windows, so an open window covers it. There is no window frame and no fade of its own.
- `50` does not hide the HUD.

### Rule: the speed

- The whole roll takes the number of seconds in `52`, whatever its length.
  Ticks for each unit of height = seconds x 60 / (lines x 14). A tick is 1/60 s.
- The text moves up in whole units of the 480 space, at constant speed. Elapsed ticks come from the frame time.
- When 14 units have passed, the top line is dropped. The roll ends when no line remains, so lines x 14 units pass in total.
- Then the text is no longer drawn, and `53` goes on.
- The start position is fixed by the empty lines. The first text line starts at y 504 for file 100498, just below the screen.

### The only user: zone 291 event 9

A walk of all event DATs (`event_dat_opcode_scan.py`: 334 files, 217392 entries, 51 walks cut short) finds each of the cases 0x50 to 0x54 once.
All are in zone 291 (event file 85026) and belong to event 9. No event uses case 0x55.

1. Actor 17969924, main routine, offset 11029: asks actor 17969920 for its routine 4 (the picture sequence).
2. Offset 11036: puts 420 in shared work value 0x1002. Offset 11041: asks actor 17969919 for its routine 6.
3. Actor 17969919 routine 6, offset 121: copies 420 to its own work value 0. `50` with 0, then `52` with 420. Then it ends.
4. Main routine: runs a fade-in subroutine (`fdi1`), then `53` at offset 11051.
5. Actor 17969920 routine 4 runs 16 effects (`cr02`, `cr15`, and so on), each followed by a wait of 840 ticks (14 s).
   After the 16th wait, offset 651: `54` with 0, 0, 0, 0. The backdrop then covers the full screen. The text stays at x 310.
6. After `53`: a wait of 600 ticks (10 s), a fade-out subroutine (`fdo1`), and a wait of 60 ticks.
7. Offset 11062: asks actor 17969919 for its routine 7, which runs `51`. The event then continues with other scenes.

With 420 s and 1775 lines, the speed is 24850 units in 25200 ticks: 59.2 units for each second, and 0.237 s for each line.

Before the roll, at offset 11024, the main routine runs opcode `67` with -50 and -50. Opcode `68` at offset 11466 sets those values back to 0.
Both act on the two message window objects, not on the roll.

### Where it was read

- Opcode `71` is `f_100b7e10`; its case bytes are at 0x100b8374 and its case table at 0x100b8320. Run loop `f_100bccd0`.
- Roll owner: global 0x10622afc. Open `f_10164700`, close `f_10164870`, start `f_101648c0`, finished test `f_101648e0`.
  Rectangle `f_101648f0`, colour `f_10164910`, backdrop draw `f_101649d0`.
- Text object: `f_1019fdd0` (new), `f_1019ff10` (load), `f_1019ffd0` (empty lines and line count), `f_101a01d0` (speed),
  `f_101a00a0` (movement), `f_101a0180` and `f_101a0380` (draw), `f_101a0340` (next line).
- Characters: `f_1019f720`, line draw `f_1019f860`, TAB lines `f_1019fb20`. Name source `f_101cdac0`.
- Frame order: `f_10011a00` calls `f_10160fd0` (movement), then `f_10160c70` (roll first, then windows).
- Constants: 0x103382dc (310), 0x1032efb8 (180), 0x103382d8 (14), 0x1032aa18 (0.01), 0x1032b40c (8).
- Event cleanup `f_100ae960`; interface teardown `f_10167de0`. Frame delta `f_10014cf0` (at least 1 tick).
- File 100497 (`ROM/349/120.DAT`) is loaded with the roll. The roll text does not use its `chmkfnt` glyphs: the open call turns that font off.

### Unknowns

- How bright the text looks, whether it has an outline, and its exact glyph widths.
- What opcode `67` does to the message windows on screen, and whether event mode hides the rest of the HUD in this scene.
- Whether the player can cancel event 9 as a whole. The cases themselves read no input.
- Whether the 16 effects add waiting time, so when the backdrop becomes full-screen: 224 s after their start, or later.
- The glyphs of the 0x85xx codes. Two of them are inferred from the names in the file.
- What `50` does with a text id that has no file, or `50` on a roll that has already finished. No script does either.
- The meaning of duration 0 in `52`. No script uses it.
