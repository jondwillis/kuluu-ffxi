# Gamepad trigger and macro palette charts

Read from game 30261102_0 (`reference/xi-on-anything/generated`, game build 2026-11-02, image base 0x10000000).

## Second trigger pull on an open palette

Scenario: `Gamepad: a second trigger pull while the macro palette of that trigger is open`.

### Question

What does a trigger pull do when its own palette is open, when the other palette is open, and when none is open?
Does a hold time, a repeat, a trigger threshold or a setting change the result, and what else closes the palette?
Why did a second pull close the palette in one run and leave it open in another?

### Rule

A pull is the frame in which the trigger goes from up to down. The left trigger owns the Ctrl palette, the right trigger the Alt palette.

- No palette open: the pull opens its own palette at once. The palette stays after the release.
- The other palette open: the pull closes it and opens its own palette in the same frame. The palette stays.
- Its own palette open: the pull closes it at once.
- The trigger stays down while no palette is open: its palette opens again when the game's whole-second counter has advanced.
  The wait starts on the first frame after the pull. The counter does not start with the pull, so the wait is any time up to 1 s.
  The palette that opens this way also stays after the release.
- So a second pull held for 1 s or more always ends with the palette open: it closes, then opens again.
  A shorter second pull ends open only when a second boundary falls inside the hold. For a hold of T seconds the chance is about T.
- While a palette is open, holding a trigger does nothing more. There is no repeated toggle.
- A release does nothing by itself. It sets the hold wait back to zero.
- The hold rule needs no pull while the palettes are allowed. A trigger already down when a palette closes by B, by a run macro,
  or when an event ends, opens its palette after the same wait.

Trigger threshold: with an XInput pad any nonzero trigger value counts as down. There is no margin between down and up.
A trigger that does not return fully to 0 gives no new pull.

Settings: the pad assignment decides which button is which palette (default: left trigger Ctrl, right trigger Alt).
No setting that changes the toggle, the wait or the threshold is read on this path.

What else closes the palette:

- Confirm runs the macro under the cursor and closes the palette.
- Cancel (B) closes it and keeps the cursor for the next opening.
- The Ctrl or Alt key held for the same one-counter wait replaces the other palette. The palette is then a keyboard palette and closes on release.

A pull or a hold is ignored in these states, and an open palette stays as it is:

- the player is not in the normal game state, is in an event, or is dead (action state 2 or 3)
- a menu window other than a palette has the focus, with two exceptions listed under Unknowns
- one of the text-entry or menu states of the gate function is set

Where the pad joins the keyboard path: one per-frame function serves both, with one open-palette value and one sticky flag.
The pad branch sets the flag and the keyboard branch clears it. Without the flag, the palette closes when neither Ctrl nor Alt is held.
The keyboard has no pull rule: Ctrl or Alt opens its palette only after the counter wait. A press of Ctrl or Alt never toggles.

### The two runs

The code explains both results. The input difference is the time that the second pull was held, with its phase against the second counter.
The left palette closed: no second boundary fell between the frame after the pull and the release.
The right palette was open at the end: a boundary fell inside the hold, so it closed and opened again.
Left and right follow the same rule. Two pulls of equal length can differ when they are shorter than 1 s.
The record does not give the hold times or the frames between, so this cause is not proved for those runs.
A pull that the gate or the threshold rejected would also leave the palette open.

### Inputs

- The two trigger values, their change since the last frame, and the pad assignment (registry `padsin000`).
- The open palette, the sticky flag, the start of the hold wait, and the whole-second counter.
- The held state of Ctrl and Alt.
- The focused window and the player state for the gate.

### Where it was read

- Palette function `f_101a4450`, called once each frame from the main loop `f_10011a00`, after the device update.
  Object at `0x10663954`: open palette `+0xc`, sticky flag `+0x18`, pad wait start `+0x14`, keyboard wait start `+0x10`.
  Actions `0x89` (Ctrl palette, pad) and `0x8a` (Alt palette, pad), press mode 1 and held mode 4. Keyboard actions `0x76` and `0x77`, held mode only.
- Query `f_10124f00`. Pad tests `f_10122690` (bit 9) and `f_101229c0` (bit 13): press word `+0x228`, held word `+0x220`.
  The binding table `0x1036e6e8` gives the two pad actions no key, and actions `0x76` and `0x77` have no pad test.
- Counter `f_10103b30`, `f_100dc130`, `f_100dbf20`: one step for each 1000 ms, plus a server offset.
- Gate `f_101a49b0`; focus tests `f_10160380` and `f_10160350`; event test `f_10087070`.
- Close by code: `f_1015fee0`. Palette window handlers `f_101a4f30` (Ctrl) and `f_101a55b0` (Alt): code 5 runs and closes through `f_101a4920`,
  code 6 closes through `f_101a4960`. A second run-and-close route is `f_101a5360`.
- Device update `f_10005a40`: XInput branch from `0x10006c7e`, trigger test at `0x10006d21` to `0x10006d4f`, press word at `0x100073ab`.
- Assignment: position table `0x10350930` (position 1 gives bit 9, position 3 gives bit 13) and the default `padsin000` (buttons 9 and 12).
  Host `host/modern.c` names buttons 9 and 12 LT and RT, and these rows Macro Palette (Ctrl) and Macro Palette (Alt).

### Unknowns

- The hold times of the two recorded second pulls, and whether the right palette closed and opened again on screen.
- The trigger threshold of a DirectInput pad. The XInput reader was followed; the DirectInput branch was not.
- The host reads SDL triggers and drops the low 7 bits, so a value under 128 of 32767 is 0 there.
- What the gate states at `0x10579924` (`+0x59`, `+0x68`, `+0xc4`), `0x1066438c` (`+0x1c`) and `0x10579384` (`+0x48`) mean.
- The two non-palette windows that still allow a pull (objects `0x10579328` and `0x10579408`).
  Their nearby names in `f_10159bc0` are `playermo` and `mp_pmode`; the link was not followed.
- Up and Down with an open palette (codes 1 and 2) act only while a trigger, Ctrl or Alt is held.
  They look like the macro set step of the keyboard rows; the step itself was not followed.
- A window that closes earlier in the same frame hides presses for the rest of that frame (`0x104e2df4`).
  The pull is then lost and only the hold rule applies. When this occurs in play was not followed.
- Whether another window or a zone change can remove the palette window while the open-palette value stays set.
  The next pull of that trigger would then only clear the value.
