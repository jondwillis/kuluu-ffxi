# Pointer at rest when a menu window opens

Static reading of `FFXiMain.dll`, game 30261102_0 (`reference/baseline.json`). No client ran.

## Trade window opened by keyboard over a resting pointer

Question: when a menu window opens under a still pointer, does the control under it take the focus?

Rule:

- No. When the current window changes, the client moves its pointer to the centre of that window's focused control (`0x1015fe20`, `0x10126000`, `0x10125b90`).
- It also ignores the pointer for 18 frame units. During that time the control hit test finds nothing (`0x1011a140`).
- This runs for keyboard, pad, mouse and server-driven opens alike. A window with no focused control gets the delay but no pointer move.
- The same move follows a focus change by key: the pointer goes to the new control, and the 18 units restart (`0x1011a240`).
- Any pointer movement ends the delay at once (`0x10125ad0`).

State that marks the pointer as moved: one flag on the mouse object (`[0x104e2f04]` + `0x4e`, set by `0x10126780`).

- Focus follows the pointer only while the flag is set and the delay is over. The test runs each frame, moved or not (`0x101267f0`, `0x1011a140`).
- The focus moves only when the hovered control number differs from the number of the last test (`+0x52`). The last test can be from an earlier window.
- Set by a mouse movement of more than 2 units on an axis, against the stored position, in a windowed mode (`0x100016c0`). Smaller moves add up.
- Set by any non-zero movement in full screen (`0x10005a40`, `0x10125ad0`).
- Set when the client reads a left, right or middle button action (`0x10124f00`, actions `0x8b`, `0x8c`, `0x96`; `0x10127400`).
- Cleared when the client reads any other key or pad action as active (`0x10124f00`). Ctrl, Alt and pad actions `0x89` and `0x8a` leave it.
- So the key that opens a window normally clears it. A window that opens later, on a server packet, finds it still clear.
- Also cleared at start-up (`0x101258d0`) and each frame while the menu manager byte `+0xb4` or `[0x10668034]` is set (`0x101267f0`).
- With the hardware cursor, the flag also shows and hides the pointer image (`0x10126780`, `0x10009780`).

Where the pointer is after the move:

- The client also calls `SetCursorPos` in window-mode values 0 and 3, with a hardware cursor and an active window (`0x10125b90`).
- In other windowed modes the system pointer stays put. The next mouse message puts the client pointer back under it (`0x100016c0`).
- That message also sets the flag. The control under the system pointer then takes the focus, unless its number equals `+0x52`.
- In full screen, movements are relative, so they continue from the focused control (`0x10005a40`).

Ordinary list menus and item grids:

- The rule lives in the shared mouse handler and hit test, over the controls of the current window. No window type is named there.
- Two custom list handlers read the same flag before they follow the pointer (`0x10139070`, `0x1013fc80`).

## Unknowns

- That the cells of the NPC and player trade windows are ordinary window controls was not read from their menu resources or classes.
- The window-mode values of `[0x10457c2c]` and the meaning of `[0x10457da8]` (taken to be the hardware cursor) were not named from settings.
- The unit of the 18-unit delay is the client's frame time (`0x10014cf0`); its length in seconds was not timed.
- The pointer target is the control's rectangle centre. The hit test adds a window offset that this target does not; its value was not read.
- A wheel step in a windowed mode reaches the movement path with screen coordinates. Whether it sets the flag or moves the pointer was not settled.
- `0x100a6240` also sets the flag on a held action `0x9c`, and two other screens clear it (`0x101f0670`, `0x101b3fc0`). None was named.
- Behaviour during a button drag (mouse object modes 3 to 6) was not followed.
