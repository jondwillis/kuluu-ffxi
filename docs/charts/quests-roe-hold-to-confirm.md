# Hold-to-confirm Yes dialog charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Objective remove hold

Scenario: `Hold-to-confirm Yes dialog (Vana'Bout Remove objective): full-hold duration, gauge fill rate and the UI sounds during and after the hold`.

### Question

How long must Yes be held, how does the gauge fill, and which UI sounds play?

### Rule

- The Remove confirmation starts with the cursor on No. Only Yes needs a hold. No confirms at once.
- A gauge window is open while the cursor is on Yes, before any press.
  It is a small window over the left half of the question, with the gauge and its number, such as `41 %`.
- The question stands at the bottom of the screen, not under the detail.
- A full hold is 150 frame units of 1/60 s, which is 2.5 s.
- The gauge fraction is held units divided by 150, so it fills at a constant rate at any frame rate.
- With the confirm key, the fill starts when the key is down. The client confirms on the first update after the gauge is full.
- With the mouse, the button must be down on Yes for more than 30 units (0.5 s) before the fill starts.
- No sound plays while the gauge fills.
- Release before the gauge is full: system sound `0003` plays, the gauge returns to empty, and the dialog stays.
  Moving off the window's focus during a hold does the same.
- Full hold: system sound `0002` plays once, the answer is Yes, and the dialog closes.
- An answer of No plays `0002`.

### Inputs

- The confirm key state (down, released) or the mouse button on the Yes row.
- The frame time, clamped to at least 1 unit.
- The record id: this hold confirmation applies when the id is in the first 10 entries of the list at `0x1048173c`.

### Where it was read

- Caller `f_10233f80` (dialog mode 1, hold on Yes), string 0x20D of category 0xC; answer callback `f_10234050`.
- Dialog `f_10212520`, `f_102128c0` (gauge window `holdtime`), `f_102126d0` (input codes), `f_10212950` (cancel), `f_10212980` (answer).
- Gauge `f_1012de90` (150.0), `f_1012dec0` (start), `f_1012ded0` (reset), `f_1012dee0` (update).
- Input codes: `f_101acdf0` (keys), `f_1015f360` and `f_1015f420` (mouse).
- Frame time `f_10014cf0`, written in `f_10011a00` as 60 divided by the frame rate.
- System sounds `f_10037b90` (`0002`) and `f_10037bf0` (`0003`).

### Unknowns

- That the list at `0x1048173c` holds the Vana'Bout objectives was inferred. Its packet source was not read.
- The gamepad path was not separated from the key path.
- Whether confirm key auto-repeat reaches the dialog during a hold was not traced.
- How the sounds sound.
