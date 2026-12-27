# Hold-to-confirm bar and player lock

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
The dialog and the gauge alone are charted in `docs/charts/quests-roe-hold-to-confirm.md`.

## Lock while the bar is open

### Question

The bar (window `holdtime`) is open and a lock starts or ends.
Does the bar stay, freeze, reset or close? Does a held Enter still complete? Which confirm window remains?

### Rule

- The client is locked while any of these holds: an event is active; the player's s2c `0x037` freeze flag or charm flag is set; or the server status is in the list below.
- The client acts on the change of that state, once per frame. It does not act again while the state stays the same.
- When a lock starts, the confirm dialog (window `comyn`) closes. Its close handler also closes `holdtime`.
- That close drops the answer callback without calling it. No answer is given, so the objective is not removed.
- A held Enter therefore does not complete. The bar does not stay or freeze.
- When that lock ends, neither window reopens. No confirm window remains.
- A dialog with its bar that is open during a lock behaves differently when the lock ends.
  The client closes `holdtime` only. The `comyn` dialog stays, with no bar.
- With the bar closed that way, a held or new Enter on Yes does not fill and does not confirm.
  A later cursor move on to Yes opens a new, empty bar. No still answers at once.

### Inputs

- The event-active flag (set by the event start handlers for s2c `0x032`, `0x033`, `0x034` and by a zone-in event).
- The local player's s2c `0x037` `Flags1`: bit 13 (freeze) and bit 30 (charm).
- The local player's server status: 6, 38 to 43, 50 to 53, or 56 to 62.

### Where it was read

- Lock test `f_10087070`, with status lists `f_100956f0` and `f_10095750`.
- Flag copy from the packet in `f_1009d0f0` (registered for opcode `0x37` in `f_10094190`): player entity `+0x128` bit 15 and `+0x12c` bit 13.
- Per-frame change test in `f_10160530`: mask `0x800` at a lock start, mask `0x1000` at a lock end.
- Close by mask `f_101609b0`, window table at `0x10373320` (0x2C bytes for each record: name, controller, two flag words).
  `comyn` has flags `0x31002` and `0x841`. `holdtime` has flags `0x1000003` and `0x7FF`.
- Window close `f_1015fee0`, `f_1015fd60`, `f_1011a3c0` (calls the close handler).
- Dialog vtable `0x1033CD78`: close handler `f_10212890`, callback reset `f_10212370`, key codes `f_102126d0`, cursor change `f_102128c0`.
- Gauge `f_1012de90` (open), `f_1012dec0` (start), `f_1012dee0` (update, run by the `holdtime` window).

### Unknowns

- What happens when the gauge becomes full in the same frame as the lock change. The order of the two updates was not traced.
- Whether a dialog with a bar can be opened while a lock is already active.
- Which sound, if any, the generic window close plays.
- Whether a held Enter sends repeated key events to whatever has focus after the close.
- The other callers of the close-by-mask function and the other masks (engage, window mode changes) were not followed.
