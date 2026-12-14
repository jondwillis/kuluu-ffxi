# Chat log mouse wheel: static research

Bead: kuluu-next-7m8.9.22. Author: impl-cc-w-q12. Date: 2026-12-13.
Reference: `reference/xi-on-anything` pin 4cb22de, game image `generated/FFXiMain.unpacked.dll`, generated C in `generated/all/`.
Method: static reading of the recompiled game code and the reference host layer. No client was launched.
Guest addresses below are provenance locators only. They stay out of Kuluu source.

## Rule

1. One wheel notch (120 units) becomes 2 wheel steps when the game reads the mouse through DirectInput. This is the normal Windows path.
2. Each wheel step sends one window command to the active menu, not to the window under the pointer. Wheel up sends "scroll up" (0x16). Wheel down sends "scroll down" (0x17).
3. The compact log windows (log window 1 and log window 2) ignore both commands. The wheel never scrolls the compact log.
4. The expanded log (`menu fulllog`, opened with Enter on the log) scrolls exactly one display row per command. One notch therefore moves the expanded log 2 rows.
5. A row is one wrapped display line, not one chat message. Long messages occupy several rows.
6. The step does not depend on the number of visible rows, the window size, or the chat filter. Only the limits depend on them.

## Details

- Wheel units per poll are the change in the DirectInput Z axis since the last poll, divided by 60 and truncated toward zero. The game then stores the new Z value, so a remainder under 60 is lost. A Kuluu trackpad stream has no exact counterpart.
- Without a DirectInput mouse, the window procedure handles the wheel message instead and divides its delta by 120. That path gives 1 step per notch. The game uses it only when it could not create the DirectInput mouse.
- Wheel steps go to the active menu only when the pointer is in its normal UI state and no modal state blocks input.
- Before dispatch, the pointer hit test moves the active menu's cursor to the item under the pointer. Then the menu receives the steps.
- Scroll up moves the view one row toward older lines. At the oldest buffered row, the log loads older rows from its history store and continues. It stops at the oldest stored row.
- Scroll down moves one row toward newer lines. At the newest row, the step fails and the log marks itself as "at newest". Further scroll-down steps are then ignored until a scroll-up step succeeds.
- The wheel moves the view only. It does not move the expanded log's line cursor. Up and Down commands move that cursor while the log has focus, and scroll only at its edges.
- Each successful step plays the menu cursor sound effect. A step at a limit plays nothing.
- During the expanded log's opening transition, the log ignores scroll commands.
- Page commands (0x18 and 0x19) move one page of visible rows. The wheel does not send them.

## Evidence locators

| Topic | Locator (generated C function or guest address) |
| --- | --- |
| DirectInput poll and Z delta divided by 60 | `generated/all/funcs_000.c`, poll near 0x10005f04..0x10005f78 |
| Window procedure wheel path, delta divided by 120, used only without DirectInput mouse | `funcs_000.c`, 0x1000185b..0x100018c6; flag 0x1034f92c set at 0x10007f6a |
| Wheel steps to the active menu, up = 0x16, down = 0x17, one command per unit | `funcs_020.c` f_10125360, 0x10125d11..0x10125dd5; target from UI manager +0x54, then +0x88 (0x101253d2..0x101253f3) |
| Generic menu command routing; 0x16 and 0x17 go straight to the handler | `funcs_020.c` f_10118260, switch table at 0x101184fc (default case 0x101184a0, handler vtable +0x18) |
| Compact log window 1 handler (name `menu    logwindo`, vtable 0x10335410) handles only confirm (5, opens `menu fulllog`) and cancel (6) | `funcs_025.c` f_10161aa0; name getter 0x101618a0 |
| Compact log window 2 handler (name `menu    logwin2`, vtable 0x10335470) ignores every command | `funcs_025.c` 0x10161e40 |
| Expanded log handler (vtable 0x10333b68, singleton 0x105781e0) command switch | `funcs_021.c` f_10138230, tables 0x101386dc and 0x101386b0; 0x16 to 0x101382d0, 0x17 to 0x1013830f |
| One-row step toward older lines, history load at the ring limit | `funcs_021.c` f_101380e0 |
| One-row step toward newer lines, "at newest" flag | `funcs_021.c` f_10138180 |
| Log ring holds wrapped display rows (100 entries) | `funcs_020.c` f_10129090 (wraps a message at the compact log width into rows) |
| Cursor sound after a successful step | `funcs_021.c` epilogue 0x10138666..0x1013867b, call to f_10037b30 (sound resource `0001`, type 0x3d) |

## Re-check and other menus (implement-6f5f-w1, 2026-12-13)

- Re-check of the same pin confirmed rules 1, 2, and 4. The expanded log jump table sends 0x16 to one older-row step and 0x17 to one newer-row step, once per command.
- The wheel loop sends one command per wheel unit. A positive unit (wheel up) sends 0x16, and a negative unit sends 0x17. The target is the active menu (UI manager 0x10621838, active entry +0x88).
- The generic menu router (f_10118260, index table 0x101184fc) handles commands 1..6, 9, 0x14 and 0x1d itself. It gives 0x16 and 0x17 no default meaning. Each menu handler decides.
- Sampled list menus that handle the wheel move one row per command: 0x10197c05 and 0x1019c9d5 (15 visible rows) and 0x10198825 (12 visible rows) shift the view by one row and play the cursor sound. 0x1014e43d and 0x101f6c94 move the selection by one.
- Other handlers give 0x16 and 0x17 unrelated meanings, for example text commands or a 15-unit scroll. This sample is not a census of every menu.

Correction: the earlier survey note named the state machine near 0x100db170 as the candidate log handler. That function has a separate command space (0..0xcb) and does not receive menu wheel commands.

## Reference host wheel defect

The live count in the Bead failed because of the reference platform layer, not the game code.
`runtime/portable/input.c` accumulates wheel travel and clears it on each read. `runtime/portable/dinput.c` returns that per-poll delta as the mouse Z axis.
It also accepts the absolute axis mode property as a no-op. The game asked for absolute axes and subtracts consecutive Z values.
So one notch reads +2 steps on one poll and -2 steps on the next. The view moves 2 rows and returns on the next frame.
Classification: reference host defect (platform layer). It is not original game behavior, and it is not a defect in the translated C.
A live count needs a host that reports a cumulative Z axis. Mouse X and Y have the same mismatch, but pointer position comes from window messages.

## Kuluu differences

- Kuluu scrolls each compact chat panel under the pointer by 0.12 row per wheel unit (`kuluu-render/src/hud/chat_panel.rs`, `list_view.rs`). The reference does not scroll the compact log with the wheel. Reason class: `needs-fix` for the baseline profile. Compact-log wheel scrolling can live in an optional enhanced plugin (intent `port-addition`).
- Kuluu routes the wheel by hover. The reference routes it to the active menu. Reason class: `needs-fix`.
- The expanded log must move 2 rows per notch, with the limits and sound above. Reason class: `needs-fix` until a paired check shows it.
- The earlier survey note found that, in camera mode 2 without UI capture, the wheel also feeds the camera zoom. This note did not re-verify it. Kuluu claims a wheel over the log before the camera zoom. Reason class: `undecided` until the zoom gate is checked.
