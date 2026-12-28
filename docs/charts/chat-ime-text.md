# Chat IME text chart

Read from game 30261102_0 (`reference/xi-on-anything/generated`, build 2026-11-02). No trial ran.

## IME composed text in the chat line

Scenario: `Japanese IME composed text in the chat line: sent bytes and logs`.

### Question

How does the original receive text that a Windows IME composes, which bytes enter the chat line, how does the length limit treat a two-byte character, what is shown, and what turns this path on or off?

### Rule

Input:

- The committed text comes from a posted `WM_IME_COMPOSITION` (0x10F) whose flags hold the result string (0x800). The client reads it with `ImmGetCompositionStringA`, so it receives bytes in the system ANSI code page, Shift-JIS on Japanese Windows.
- While the IME is open, `WM_CHAR` adds nothing to the line, unless the IME is in its no-conversion mode (0x100). While it is closed, `WM_CHAR` adds the character. So committed text is not added twice.
- The composition text (0x08), its attributes (0x10) and the candidate list are read with IMM calls when the line is drawn or a composition message arrives.

Bytes in the line:

- A two-byte character stays as its two Shift-JIS bytes.
- A half-width katakana byte (0xA1 to 0xDF) becomes the two-byte full-width character.
- A full-width space (0x81 0x40) becomes one ASCII space.
- ASCII 0x20 to 0x7E stays as one byte. Other single bytes are dropped.
- The text enters at the caret, not only at the end.

Length limit:

- The normal chat line holds 120 bytes. Committed text goes in only when the whole committed string fits.
- When it does not fit, the client adds none of it. It never cuts a two-byte character, and it never keeps the first part of the string.
- The same limit also counts the line with its auto-translate phrases written out.

Display:

- The client draws the composition itself, inside its own chat line at the caret, with a colour for each clause state. The committed text then replaces it.
- The client draws its own candidate list, in the window `menu    fep`. The Windows composition and candidate windows do not show: their positions are set off screen, and the window procedure swallows the start, end, control and most notify messages.

Open and close:

- One flag remembers that the IME was open. Each opening of a normal text line opens the IME again when the flag is set and the IME is closed.
- A text entry of mode 1 or 2 (not the chat line) cancels the composition, closes the IME and sets the flag.
- When the chat line closes, the client stores the flag: set when the IME is open with a nonzero sentence mode, clear otherwise. It does not close the IME there.
- Opening the line with the slash key closes the IME, so `/` enters as ASCII. The client remembers to open the IME for a later line.

Condition:

- No check of the client language or the keyboard layout was found in this path. The IMM open state of the game window decides, together with an open chat line.
- Two optional DLL files beside the game, `ImeUiDll.dll` and `ImeUiDll2.dll`, select a variant. It changes some notify and composition steps, not the bytes above.

Submit:

- Enter passes the line's bytes to the command reader. That reader copies two-byte characters as pairs, into a 150-byte buffer, and does not change them to `?`.

### Inputs

- The posted IME messages, the IMM state of the game window, the chat line text and caret, and its 120-byte limit.

### Where it was read

- Message loop `f_10001520`, message switch `f_100016c0` (0x102, 0x10F, 0x281 to 0x286), window procedure `f_10016870` (case `0x10016c9b`).
- Composition handler `f_101b36b0`, notify handler `f_101b3ce0`, `WM_CHAR` handler `f_101b4cc0`, key handler `f_101b3fc0` (slash case `0x101b40e2`).
- Byte conversion `f_10125840` (katakana table 0x1036F3F0), insert `f_101b81d0`, limit and space rule `f_101ad220`, limit setter `f_101ad1a0`.
- Text entry vtable 0x10338BE0: open `f_101b5930`, close `f_101b5600`, cancel `f_101b50b0`, composition text `f_101b52f0`, candidate list `f_101b4e70`.
- Off-screen window positions `f_101b1540`, composition in the drawn line `f_101b88c0`.
- DLL variant flag 0x10457B9C, set in `f_100157e0`. Submit `f_101b9460`, `f_10080dc0`, pair copy `f_100769f0`.

### Unknowns

- The packet bytes after the command reader, and the log line of the sender and of other players: the send and log functions were not followed.
- Which code page a non-Japanese Windows gives, and so the bytes there.
- Whether a current Windows IME posts `WM_IME_COMPOSITION`. The client handles the posted message only, not one that Windows sends straight to the window procedure.
- The colours of the clause states and the look of the candidate list.
- What Enter, Escape and the half-width key do to an unfinished composition.
- Sound and message when a committed string does not fit. The composition handler ignores the failed result.
- Host difference: `runtime/portable/user32.c` posts no IME message and every IMM call is a stub that reports a closed IME.
  Its text events arrive as `WM_CHAR`, and a character above U+00FF becomes `?` (0x3F). The reference therefore cannot show this rule on that host.
