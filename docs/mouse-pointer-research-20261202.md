# Reference mouse pointer graphic and visibility

Static research, 2026-12-02, survey-e1c4-yt, host JonathaMini8044. No client launch, no live trial.
Census gap: "Mouse pointer graphic and visibility over the game window". Owner Bead `kuluu-next-lg9.18`.
Scorecard row: "input: Game pointer sprite over world and actors".
Source: pinned reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes, game build 30261102_0.
Game code: generated recomp of `FFXiMain.dll` (`generated/all/funcs_*.c`) and `generated/FFXiMain.unpacked.dll` (SHA256 `9ffe724c…3869`, ImageBase `0x10000000`) for tables, strings and the import table.
Packed `generated/FFXiMain.retail.dll` SHA256 `d809ebe3…48fb`.
Host layer: `runtime/portable/user32.c`, `runtime/portable/d3d8.c`, `scripts/run-reference.py` (Kuluu), `host/` and `runtime/` searched for SDL cursor calls.
Original-game trace: `specs/FFXiMain.2026-08-22.d3d8-surface.txt` in the reference (d3d8proxy on Windows).
Addresses are guest virtual addresses in this build. Implement Kuluu from this description, not from the recomp text.
Earlier evidence reused: `docs/pointer-hover-observations.md` (2026-11-30 live, implement-3cb8-ref4), `docs/mouse-walking-input-observations.md` (drag countdown), `docs/hud-visibility-observations-20261122.md` (Hide Windows is Scroll Lock), and the `kuluu-next-lg9.18` comments.

## Settings that select the pointer path

- Registry value `0021` is the hardware mouse cursor flag (config id `0x15`, global `0x10457da8`). Default 0.
- Registry value `0034` is the window mode (config id `0x22`, global `0x10457c2c`). 0 full screen, 1 windowed, 2 borderless window, 3 borderless full screen.
- The reference `host/signin.c` writes `0021`=0 and `0034`=1 as defaults. The bundled `ffxi.reg` has `0021`=0 and `0034`=3. `settings.reg` overrides `ffxi.reg`.
- So the reference baseline profile runs the software pointer path (`0021`=0). The hardware path is described for completeness only.
- The 2026-08-22 Windows trace shows 9482 device `ShowCursor` calls in 789 s, all from one call site (`0x100097a0`). That run had hardware mode on. It is not a baseline capture.

## Original game rules

### OS cursor

- The window class registers with a NULL class cursor (`RegisterClassA` in `0x100165b0`). The window procedure passes `WM_SETCURSOR` to `DefWindowProcA`. With a NULL class cursor, Windows then shows no cursor over the client area.
- The game does not import user32 `ShowCursor`. It hides the OS cursor only with `SetCursor(NULL)`.
- Device init (`0x100091b0`) ends with `SetCursor(NULL)`.
- The visibility helper (`0x10009780`) takes one flag:
  - Hardware mode on: device `ShowCursor(flag)`. When the flag is false, it also calls `SetCursor(NULL)`.
  - Hardware mode off, window mode 3: `SetCursor(NULL)` when the flag is false.
  - Hardware mode off, window modes 0, 1, 2: `SetCursor(NULL)` when the flag is true.
- In software mode the draw path calls the helper with false every drawn frame, and the motion path calls it with true on every move. Both reach `SetCursor(NULL)` in the matching window modes.
- Result: in software mode no OS arrow shows over the game client area, in every window mode. Outside the client area (title bar, other windows) Windows draws its normal cursors.
- Focus: `WM_SETFOCUS` and `WM_KILLFOCUS` set a focus flag. The only pointer consumer found is the OS cursor warp (below). Focus loss does not change sprite visibility.

### Hardware mode only (`0021`=1, not baseline)

- Device init loads 18 animated cursors from the install directory: `mousenor`, `mousehit`, `oarw_n` … `oarw_nw` (8), and `arw_n` … `arw_nw` (8). A missing file falls back to the system arrow.
- The selector (`0x100097f0`) maps pointer types: 0, 3, 6 → `mousenor`; 1, 2 → `mousehit`; 4, 5 → one `arw_*` direction cursor chosen by the drag direction.
- In this mode the game draws no sprite. Windows draws the selected cursor.
- `SetPosition` (`0x10125b90`) warps the OS cursor with `SetCursorPos` only in hardware mode, in window mode 0 or 3, while the window has focus.

### Software sprite (baseline path)

- The cursor manager (global `0x104e2f04`) holds position, draw position, deltas, an ease timer, the pointer type (0-6), the pointer state (0-6), a visible flag, the drag-arrow index, and a drag countdown of 25.0.
- The sprite draws only when the visible flag is set (`0x10126340`). It draws an animated frame from the variant table at `0x1036f500` at the draw position.
- Variant by pointer type (sheet names from the table):

  | Type | Meaning | Sheet | Notes |
  | --- | --- | --- | --- |
  | 0 | Normal | `anc_m1` | Plain arrow. |
  | 1 | Over an interactive menu item | `anc_m2` | Highlighted arrow. |
  | 2 | Over an actor in the world | `anc_m2` | Same sheet as type 1. |
  | 3 | Scroll-bar drag | `anc_scro` | Scroll grip pointer. |
  | 4 | Left drag | `kaipage` | Scale 2, rotated to the drag angle. |
  | 5 | Right drag | `kaipage` | Scale 2, rotated, tint `0x80202080`. |
  | 6 | Item drag | `anc_m1` | Also draws the dragged item icon at half alpha (`0x80808080`). |

- The 2026-11-30 live observation matches types 0 and 2: a small brown arrow over the world and a white ring around it over an actor or interactive UI. So `anc_m2` is the arrow with a ring.

### Pointer state machine (`0x101267f0`, per frame)

- States: 0 idle, 1 world, 2 menu active, 3 scroll-bar drag, 4 left drag, 5 right drag, 6 item drag.
- State to type:
  - 0 → 0. 3 → 3. 4 → 4. 5 → 5. 6 → 6.
  - 1 → 2 when the hover test finds an actor, else 0.
  - 2 → 1 when the pointer is over an interactive item, else 0.
  - The hover-dependent types apply only while Hide Windows mode is off.
- In state 0, any pointer delta leaves idle for state 1 or state 2 (`0x10126750`).
- Left drag (state 4) starts after the drag countdown (`0x101264d0`). Right drag (state 5) starts from the right button path (`0x10126600`). Their arrow angle comes from the drag vector.

### Visibility

- Motion shows the sprite. On a nonzero delta the motion handler (`0x10125ad0`) clears the ease timer and sets the visible flag. It also clamps the position to the screen.
- The idle state hides it. Keyboard menu navigation leaves the pointer in idle, so the sprite stays hidden until the next motion. This matches the 2026-11-30 observation. The keyboard-to-idle path is inferred, not traced.
- Hide Windows hides it. While the Hide Windows flag is set (input actions `0x3f`/`0x56` toggle it; Escape action `0x0f` clears it), the update forces state 0 and hides the sprite every frame. Motion does not bring it back.
- The opening movie hides it. While the movie player flag is set, the same forced hide applies.
- No time-based auto-hide exists. No idle timer or frame count hides a still pointer. The only countdowns are the drag countdown and the ease timer.

### Snap glide to a focused menu item

- A menu focus change by button (`0x10126000`) sets the ease timer to 18.0 and sets the target to the focused item's anchor point.
- While the timer runs, each frame halves the distance from the draw position to the target. The timer counts down by the frame delta.
- This is the "sprite appears on the menu item that gets focus" behaviour seen after a click closes a window.
- The draw position can differ from the logical position during the glide. This may explain part of the 10-20 px offset seen live. Not confirmed.

### Screen edge

- When the pointer reaches the screen edge in type 0 or 2, edge flags are set for screen-edge panning (config `0x8f`, `0x10126050`). That feature has its own census row.

## Host-layer rules (no counterpart in the original)

- `SetCursor` is a stub. It stores the handle and returns the previous one. It never hides the SDL cursor. `LoadCursorA` and `LoadCursorFromFileA` return fixed fake handles.
- `ShowCursor` drives `SDL_ShowCursor`/`SDL_HideCursor` through a counter, but the game never calls it.
- Device `SetCursorProperties`, `SetCursorPosition` and `ShowCursor` are stubs. `ShowCursor` only stores the flag.
- No other SDL cursor call exists in `host/` or `runtime/`.
- Result: in the reference, the OS arrow stays visible over the game window, and the game sprite draws as well. The original hides the OS arrow with `SetCursor(NULL)`. This is a host defect. Classify it as host-only with no original counterpart.
- `SetCursorPos` warps the real OS pointer with `SDL_WarpMouseGlobal`, after the `--ui-aspect` squeeze. Hardware mode is off in the baseline, so the game does not call it there.
- `GetCursorPos` maps the SDL global position through the view mapping and the `--ui-aspect` unsqueeze.
- The `d3d8.c` world-pointer and cursor-draw adjustments (`ui_is_cursor`, `ui_is_world_pointer`) matter only with `--ui-aspect`. The baseline profile turns it off.
- survey-e1c4-xo found the OS arrow not observable on the shared desktop. That observation does not contradict this rule, because the capture path may omit the OS cursor.

## Kuluu comparison

Kuluu owner: `kuluu-render/src/cursor.rs` `CursorPlugin`, with `MousePointer` and `CursorLockRequest` in `kuluu-render/src/mouse.rs` and `HoveredEntity` in `kuluu-render/src/picking.rs`.
Kuluu sets the OS cursor icon: `Default` arrow, `Pointer` hand over a hovered actor or hovered UI node, `Grabbing` during a camera drag.
It locks and hides the OS cursor only during a camera drag (right drag, or left drag in first person) while focused. It draws no in-frame pointer.

| Difference | Reference (original game path) | Kuluu | Suggested status / reason |
| --- | --- | --- | --- |
| In-frame sprite | Game sprite from `anc` sheets | OS cursor only, no sprite | different / needs-fix |
| OS arrow over the window | Original hides it. The reference host shows it beside the sprite | OS arrow always visible except during a camera drag | different / needs-fix for the baseline (hide the OS cursor and draw the sprite). The host-visible arrow is `intentional` `reference-defect` in Kuluu's favour |
| Actor and menu-item hover | `anc_m2` ring arrow, types 1 and 2 | OS hand icon | different / needs-fix (ring sprite). Same information, wrong graphic |
| Scroll-bar drag | `anc_scro` pointer | No distinct pointer | different / needs-fix |
| Left and right drag | Rotated `kaipage` direction arrow, sprite stays visible | Left walk drag: plain arrow. Camera drag: `Grabbing`, then the cursor is hidden and locked | different / needs-fix. Hiding during a camera drag has no reference basis |
| Item drag | `anc_m1` plus the item icon at half alpha | No drag icon | different / needs-fix (check the item drag census row) |
| Keyboard navigation | Sprite hidden until the next motion | Cursor stays visible | different / needs-fix |
| Snap glide to focused item | Pointer glides to the focused item after a button focus change | None | different / needs-fix |
| Hide Windows (Scroll Lock) | Sprite hidden. Motion does not reveal it | `ToggleHud` hides the HUD only. The cursor stays | different / needs-fix |
| Opening movie | Sprite hidden | No movie path | undecided (depends on movie support) |
| Idle auto-hide | None | None | matched by analysis. Needs a paired trial |
| Focus loss | Sprite unaffected. Only the hardware-mode warp stops | Lock released when unfocused | matched by analysis for the sprite. Needs a paired trial |
| Hardware cursor mode (`0021`=1) | Windows `.ani` cursors, no sprite | Not offered | undecided. Not in the baseline. A later Config row may cover it |

Architecture note for `kuluu-next-lg9.18`: the planned `GamePointerSpritePlugin` needs the full state set above, not only `{Arrow, Ring, Hidden}`. Suggested contract: `PointerState {Idle, World, Menu, ScrollDrag, LeftDrag, RightDrag, ItemDrag}` plus `PointerType` 0-6, a visible flag, and the glide target. `CursorPlugin` should stay the owner of OS cursor visibility and lock, with the baseline hiding the OS cursor over the client area.

## Open questions

1. Confirm that input actions `0x3f`/`0x56` are the Scroll Lock Hide Windows toggle. Scenario P5 answers it.
2. Capture the `anc_m1`, `anc_m2`, `anc_scro` and `kaipage` frames from the reference to confirm the graphic and animation of each type.
3. Trace the keyboard path into state 0. Confirm that every keyboard focus change hides the sprite, not only menu navigation.
4. Confirm that the sprite stays visible with a rotated arrow during a right camera drag and a left walking drag.
5. Measure the 10-20 px draw offset against the logical position. Separate the glide effect from a hotspot offset.
6. Confirm that the reference shows the OS arrow over the window in practice. The capture path of survey-e1c4-xo may omit OS cursors.
7. Confirm whether the sprite draws over the title screen and the character select screen, or only in game.

## Paired scenarios for a live trial

Use the baseline profile from `scripts/run-reference.py` and verify `0021`=0 and `0034` in the effective settings. Pair each scenario with Kuluu at isolated Minimum graphics, 30 FPS.
Record frames that include the OS cursor layer where the capture path allows it.

- P1 Idle world: stand in town with no menu open. Move the pointer over open ground, then stop for 30 s. Expect the `anc_m1` arrow, no auto-hide, and no OS arrow in the original. Record whether the reference host shows the OS arrow.
- P2 Actor hover: move over an NPC, then away. Expect `anc_m2` on the NPC and `anc_m1` off it.
- P3 Menu hover and keyboard: open the main menu, hover an item, then press the arrow keys. Expect `anc_m2` on hover, then no sprite after the key press until the pointer moves.
- P4 Snap glide: open a submenu by click, close it with a click, and record frames for 0.5 s. Expect the sprite to glide to the newly focused item.
- P5 Hide Windows: press Scroll Lock, move the pointer, then press Scroll Lock again. Expect no sprite while the HUD is hidden, even during motion.
- P6 Camera drag: right drag across the world for 1 s. Expect a rotated `kaipage` arrow that tracks the drag direction, still visible.
- P7 Walking drag: left drag from behind the player (Type 1, edge OFF). Expect a rotated `kaipage` arrow after the countdown.
- P8 Scroll bar: drag the scroll bar of a long list (for example the item list). Expect `anc_scro`.
- P9 Item drag: drag an item from the inventory to the trade or equipment window. Expect `anc_m1` with the half-alpha item icon.
- P10 Focus loss: move the pointer, click another application, then return. Expect no sprite change from focus alone.
