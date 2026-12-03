# Reference Screen Edge Panning

Static research, 2026-12-02, survey-e1c4-za, host JonathaMini8044. No client launch, no live trial.
Census gap 216: "Config > Mouse/Cam.: Screen Edge Panning rotates the camera when the pointer reaches the window edge". Owner Bead `kuluu-next-vxne.21` (closed). Trial Bead `kuluu-next-vxne.33`.
Scorecard rows: "config: Config > Mouse/Cam.: Screen Edge Panning ON/OFF behavior" (matched, yaw only), "Camera pitch with arrow keys: rate and limits".
Source: pinned reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes, game build 30261102_0.
Game code: generated recomp of `FFXiMain.dll` (`generated/all/funcs_*.c`, asm comments) and `generated/FFXiMain.unpacked.dll` (ImageBase `0x10000000`) for float constants and tables.
Host layer: `runtime/portable/user32.c`, `runtime/portable/input.c`, `host/addons/lua/control.lua`, `host/addons/lua_xi.c`, `host/addons/harness.c`, and Kuluu `scripts/run-reference.py`, `scripts/launch_focus.py`.
Kuluu source compared: `kuluu-render/src/mouse/screen_edge.rs`, `kuluu-render/src/mouse.rs` (`mouse_camera_system`), at `151d90e3`.
Addresses are guest virtual addresses in this build. Implement Kuluu from this description, not from the recomp text.
Earlier evidence reused:

- `docs/screen-edge-implementation-20261127.json`: live yaw and eye-Y rates, Modal Root and Chat editor cases.
- `docs/screen-edge-additional-modes-20261127.json`: Type2, Chase, Y-inverted, Compact1 and corner cases.
- `docs/screen-edge-coordinate-qualification-20261127.json`: window rectangle and frame metric values.
- `docs/screen-edge-panning-prerequisites-observations.json`: November trial blockers.
- `docs/reference-camera-focal-research-20261201.md`: first-person flag candidate `0x10489130`.

## Summary

- The edge producer writes a camera axis pair each frame. The camera integrator reads it through the same axis path as the arrow keys.
- The band is two units at each edge of the UI rectangle. Corners drive both axes at once.
- Top and bottom edges change eye height, not an angle. The rate is ticks × 0.10667 eye units, so 6.4 units/s at 60 ticks/s.
- No fixed pitch clamp exists on this path. Collision probes and an eye-height drift hold bound it.
- The edge direction does not depend on X/Y Inverted. The producer cancels the integrator's inversion.
- No gate exists on Full vs Compact 1, Type 1 vs Type 2, Normal vs Chase Cam view, or axis inversion. Only Keyboard Size Compact 2 suppresses the edge (stored live cases in `docs/screen-edge-additional-modes-20261127.json` agree).
- Focus loss does not clear the guest cursor position. Static prediction: panning continues or resumes after focus returns without new motion. This needs a live trial.
- The earlier trial could not reach the edge because the control port has no pointer command. The launcher also starts the reference as a background app unless `--focus` is passed.
- A CoreGraphics mouse-moved event posted through JXA can drive the pointer. The recipe is below.

## Original game rules

### Edge producer (`0x10126050`)

- Called every frame from `0x10160c90` and `0x10162236`.
- It clears the four pointer axes on the cursor object `[0x104e2f04]`: `+0x8c` and `+0x90` (camera), `+0x94` and `+0x98` (non-camera).
- It returns with zero axes when the cursor enable byte `+0x4e` is 0.
- Windowed mode (`[0x10457c2c]` != 0) rescales the cursor position:
  - x' = round(x · W / (W − 2·SM_CXFRAME)).
  - y' = round(y · H / (H − 2·SM_CYFRAME − SM_CYCAPTION)).
  - W and H come from `GetWindowRect`. The metrics come from `GetSystemMetrics(0x20, 0x21, 4)`. Window mode 3 uses zero metrics.
- Gate (all must hold):
  - Pointer mode byte `+0x4c` is 0 or 2.
  - Config `0x8f` (143) raw value is 0. Raw 0 is ON. The Kuluu visible value ON=1 is the inverse encoding.
  - `0x1025f680` returns false. It tests `[0x10663924]+0x44 == 2`. That member is Keyboard Size (Full 0, Compact 1 1, Compact 2 2), per the live readback in `docs/screen-edge-panning-prerequisites-observations.json`. So Compact 2 suppresses edge panning at every edge (survey-ep1).
- Band: the bounds are shorts at `0x10622a6c/6e/70/72` (left, top, right, bottom).
  - x ≤ left+1 gives horizontal −1. x ≥ right−1 gives +1.
  - y ≤ top+1 gives vertical −1. y ≥ bottom−1 gives +1.
  - Both axes are computed independently. A corner gives two nonzero axes.
- Timer: `+0x9c` counts down by elapsed ticks to a floor of −6.0. Edge activity sets `+0x9c` = 160.0 and `+0xa0` = 1. No edge sets `+0xa0` = 0. The normal route then resets `+0x9c` to −6.0. No consumer of `+0x9c` or `+0xa0` was found.
- Routing, in order:
  1. If `[0x10664a40]` is set and its `+8` is nonzero: the axes go to `+0x94/+0x98` only. The camera gets nothing.
  2. Else if `0x10081550(0x1047e7b0)` and byte `[0x10489130]` are set: only the horizontal goes to `+0x94`. Top and bottom do nothing. `0x10489130` is a likely, unproven first-person flag.
  3. Else: `+0x8c` = −horizontal and `+0x90` = −vertical. Then config `0x8b` (139, X Inverted) negates `+0x8c` and config `0x8c` (140, Y Inverted) negates `+0x90`.

### Axis path to the camera

- The integrator (`0x1001ee60`) reads action 6 (horizontal) and action 7 (vertical) through the axis reader `0x10124e00`.
- Actions 6 and 7 have mask `0x10` in the word table `0x1036df98`, tested against `[0x1036f3d8]`.
- Each action has a primary and a secondary provider (pairs at `0x1036e110` + 8·action):
  - Primary: pad stick bytes `+0x250` and `+0x251`, value (b − 0x80) · 0.0078125.
  - Secondary (`0x10124770`, `0x101248e0`): the pointer axis `+0x8c` or `+0x90`, else the keyboard provider `0x101242c0`.
- The secondary provider uses the pointer axis only when:
  - menu state is not `0x60`, and
  - `0x101247e0(4)` is false, and
  - cursor mode byte `+0x4d` is not 5, and
  - `[0x10579924]+0xc4` is 0 or `0x101b7260` returns true.
- The keyboard provider maps arguments 1–4 to `+0x94`, `+0x98`, `+0x8c`, `+0x90`. A nonzero pointer axis wins over the arrow keys.
- The provider with the larger magnitude wins. A tie goes to the secondary provider.

### Camera integrator (`0x1001ee60`)

- Axes are read only when not (`0x1015a070()` and byte `[[0x10579924]+0x22]`).
- Config `0x8b` negates the horizontal axis. Config `0x8c` negates the vertical axis. With the producer's own negation, the edge direction is the same in all four inversion settings.
- Yaw per frame = ticks · axis6 · 0.0279244445 rad (constant `0x1032b3ec`). At 60 ticks/s this is 1.6755 rad/s.
- When actor vfunc `+0x330` is false, yaw is also scaled by 6.0 / max(distance, 0.01). Kuluu treats `+0x330` as the free-run byte, default 1, so this scaling is normally off.
- When `+0x330` is true and `[0x10457f2c]` > 0, yaw and eye rise are zeroed. The meaning of `0x10457f2c` is not established.
- Eye rise per frame = ticks · axis7 · 0.1066666692 (constant `0x1032b3e4`), added to the eye Y (`+0x48`). It is not scaled by distance.
- Nonzero input sets the idle counter `[0x10457f24]` = 10.
- Eye-height drift hold: when the counter is 0 and `[0x10457f2c]` ≤ 0, |eyeY − lookatY| is clamped to `[0x10457f28]`. The integrator sets `[0x10457f28]` to the current |eyeY − lookatY| at the end of each frame (`0x10020b81`). This holds height after input stops. It is not a pitch limit.
- Floor and ceiling collision probes (`0x101827e0`, `0x10182940`) use a 10.0 range and a 0.17 offset (`0x1032b398`).
- No fixed pitch angle clamp was found in this function or its eye helpers (`0x1001e760`–`0x1001ebb0`). Those helpers wrap yaw at ±π.

### Pointer position input (window procedure, `0x10001880`–`0x10001aff`)

- `WM_MOUSEMOVE` stores raw y at `+0x84` and scales the absolute position into the UI rectangle with the same window metric transform.
- It computes the delta from the previous cursor position (`+4`, `+8`).
- Dead zone: with no button held, |dx| ≤ 2 and |dy| ≤ 2 discards the event. The cursor does not move.
- Otherwise it adds the delta to `+4/+8` (`0x10125a60`, `0x10125ad0`). It clamps to 0 and to right−1 / bottom−1, then calls `0x10126780(1)` (set cursor enable `+0x4e`).
- So a single jump to the edge works. A slow crawl of 1–2 units per event never moves the cursor.

### Focus

- The guest message loop (`~0x100015e4`) discards `WM_ACTIVATEAPP` (0x1c) and 0x281 without dispatch.
- Window procedure `0x10016870`:
  - `WM_SETFOCUS`: `SetPriorityClass(0x20)` and `[[0x103d4d64]+0x1c]` = 1.
  - `WM_KILLFOCUS`: `SetPriorityClass(0x40)` and the flag = 0.
  - `WM_ACTIVATE` uses the default branch.
- The main loop reads the focus flag at `0x10006c92`. When `[0x10456de7]` is set and the window is unfocused, it skips `0x10008f00`. Otherwise it calls `0x10008f00(focused)`, which calls the dynamic callback `[0x10457708]`. Its effect is not established.
- No focus message path to the cursor enable byte `+0x4e` or to `+4/+8` was found. `0x10127400` (activation policy) is called from `0x101251f7` and `0x1012520c` and depends on `+0x4d`, not on focus.
- Static prediction: the cursor stays at the edge across a focus change. The producer keeps publishing the edge axis if the frame loop runs. Panning would continue while unfocused or resume on return without new motion. Live trial required.

## Reference host layer

- `runtime/portable/user32.c` `pump()` maps `SDL_EVENT_MOUSE_MOTION` through `view_map` and `ui_unsqueeze`, then posts `WM_MOUSEMOVE`.
- `SDL_EVENT_WINDOW_FOCUS_GAINED/LOST` posts `WM_ACTIVATEAPP`, `WM_ACTIVATE` and `WM_SETFOCUS` or `WM_KILLFOCUS`.
- Focus loss clears `g_keys` and calls `input_release_all()`. In `runtime/portable/input.c` that releases keys and mouse buttons only. It does not reset the pointer position.
- Focus gain posts no synthetic motion.
- `GetCursorPos` and `SetCursorPos` shims exist (`SDL_WarpMouseGlobal`, `user32.c:1623`). The edge producer does not call them.
- At window creation the host sends activate and set-focus directly (`user32.c:1043–1045`).
- `scripts/run-reference.py` sets `SDL_MAC_BACKGROUND_APP=1` and `SDL_WINDOW_ACTIVATE_WHEN_SHOWN=0` unless `--focus` is passed (lines 135, 404, 506). The window then never takes key focus, and macOS does not route mouse motion to it as a foreground app.
- Coordinate quirk (from `docs/screen-edge-coordinate-qualification-20261127.json`): the host returns a 1280×720 window rectangle but reports frame metrics 4/4 and caption 23. The windowed transform then stretches the position. Raw host x 1264 maps to internal 1271 (no edge). Raw 1265 maps to 1272 (edge). The right and bottom bands are therefore wider in host pixels than the left and top bands.

## Why the earlier trial failed

- `host/addons/lua/control.lua` has no pointer command. Commands: `state`, `chat_send`, `chat_log`, `chat_input`, `keys`, `key`, `release_keys`, `capture`, `entities`, `target`, `wait`, `lua`.
- `xi.memory` has read and write functions (`lua_xi.c:418–426`). Writing the cursor would be guest state injection. The November work rejected it, and this research keeps that rule.
- `host/addons/harness.c` mouse injection works only in `--addon-harness` mode without the game. The desktop host has no `SDL_PushEvent` path.
- The November trials used a private pointer adapter and hit a "phase 5" focus or device admission refusal. CUA returned `cgWindowNotFound`.
- The background-app launch hints explain the focus refusal. The missing pointer command explains the need for an OS route.

## Trial recipe (for `kuluu-next-vxne.33`)

Tools on JonathaMini8044: `cliclick` and pyobjc Quartz are not installed. JXA (`osascript -l JavaScript`) with `ObjC.import('CoreGraphics')` is available. Posting events needs Accessibility permission for the calling terminal.

1. Lease the trial account, control port and build directory with `scripts/lease.py`. Stop on "held by".
2. Launch the reference with the launcher baseline profile, windowed 1280×720, and `--focus`. Verify effective settings, including config 143 raw 0 (Screen Edge Panning ON).
3. Find the window frame (`System Events` process window position and size, or `CGWindowListCopyWindowInfo` for the pid). Content top-left = (frame x, frame y + frame height − 720).
4. Activate the reference by pid:
   `osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSRunningApplication.runningApplicationWithProcessIdentifier(PID).activateWithOptions(0)'`
5. Move the pointer in one jump (larger than 2 units) from the content centre to each target:
   ```
   osascript -l JavaScript -e 'ObjC.import("CoreGraphics");
   var p = $.CGPointMake(X, Y);
   var e = $.CGEventCreateMouseEvent(null, $.kCGEventMouseMoved, p, $.kCGMouseButtonLeft);
   $.CGEventPost($.kCGHIDEventTap, e);'
   ```
   Targets in content coordinates: right (1279, 360), left (0, 360), top (640, 0), bottom (640, 719), and corner (1279, 0). Return to (640, 360) between targets.
6. At each target, read for 2 s through the control port `lua` command with `xi.memory` read functions only: cursor `+4/+8`, axes `+0x8c/+0x90`, enable `+0x4e`, camera yaw and eye Y. Take a `capture` at start and end.
7. Pitch rate: at top and bottom, record eye Y per frame. Expected ±0.10667 per tick. Record start pitch and radius for the Kuluu pair.
8. Focus return: park at the right edge. Activate another app without moving the pointer (`osascript -e 'tell application "Finder" to activate'`). Read yaw for 2 s. Reactivate the reference by pid (step 4). Read yaw for 2 s without moving the pointer.
9. Then move 3 or more units along the edge (dead zone) and read again.
10. Optional: repeat step 5 right edge with X Inverted and with Y Inverted to confirm direction independence, and in first person to check routing case 2.
11. Restore settings and pointer, quit the reference, and release the leases.

Kuluu pair: run `scripts/run-client.py` with Minimum graphics at 30 FPS and the same JXA moves. Log eye Y per frame, not only pitch radians.

## Kuluu comparison (source only)

| # | Behaviour | Reference (static or stored) | Kuluu at `151d90e3` | Suggested status | Reason class |
|---|---|---|---|---|---|
| 1 | Corners | Both axes drive (producer; stored corner case) | `axis()` returns zero when both axes are nonzero (`screen_edge.rs:44`) | different | needs-fix |
| 2 | X or Y Inverted | Pans, same direction in all settings (producer case 3; stored Y-inverted case) | No edge pan unless both third-person axes are Normal (`mouse.rs:643–644`) | different | needs-fix |
| 3 | Top and bottom rate | Eye Y ± 0.10667 per tick, no distance scaling | Pitch rate 6.4·cos(p)/r rad/s, clamped to `PITCH_MIN/MAX` | unverified; pair eye-Y logs | undecided |
| 4 | Pitch limit | No fixed angle clamp; collision probes and drift hold only | Fixed `PITCH_MIN/MAX` clamp | unverified; trial the end stop | undecided |
| 5 | First person | Left and right feed action 4 (likely turning); top and bottom do nothing (routing case 2, flag unproven) | No edge pan unless Chase mode (`mouse.rs:640`) | unverified | undecided |
| 6 | Mouse button held | Gate is pointer mode `+0x4c` ∈ {0, 2}; button mapping to `+0x4c` not established | Suppressed while any button is held | unverified | undecided |
| 7 | Motion dead zone | No-button moves of ≤ 2 units are discarded | No dead zone | different | undecided (affects pointer generally, not only edge) |
| 8 | Focus return | Predicted: cursor persists, pan resumes without motion | Focus loss clears the cursor; a new cursor event is needed (`mouse.rs:494`) | unverified; live trial | undecided |
| 9 | Unfocused window | Predicted: pan continues if the frame loop runs | No pan while unfocused | unverified; live trial | undecided |
| 10 | Wide right and bottom band | Reference host frame-metric artifact | Symmetric one-unit band | different if scored | intentional, `reference-defect` |
| 11 | Yaw rate | 0.0279244445 rad per tick, flat with free run | 0.027924445·60 rad/s, flat | matched (stored) | none |
| 12 | Enabled modes | Menu state `0x60`, `+0x4d` 5 and `0x101247e0(4)` disable the pointer axis | World, Chat and Menu Root only | partly covered by stored Modal Root and Chat cases | undecided |

## Open questions

- Meaning of `[0x10457f2c]` (zeroes yaw and eye rise under free run).
- Meaning of route 1 (`[0x10664a40]+8`). `0x1025f680` is the Compact 2 Keyboard Size test (see the gate above).
- Which button and drag states set pointer mode `+0x4c` to values other than 0 or 2.
- Whether `0x10489130` is the first-person flag, and what action 4 does in first person.
- Consumer of the edge timer `+0x9c` and flag `+0xa0`.
- Effect of `0x10008f00` and its callback `[0x10457708]` while unfocused.
- Whether the reference frame loop and the edge pan run while the macOS window is unfocused.
