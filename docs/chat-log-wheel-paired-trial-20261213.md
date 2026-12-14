# Chat log mouse wheel: paired trial (2026-12-13)

Bead `kuluu-next-7m8.9.22`. Actor `implement-6f5f-w1`. Pin `4cb22de`, game `30261102_0`, baseline profile.
It follows `chat-log-wheel-static-research-20261213.md`.

## Setup

- Reference A: stock reference root `build/reference-november`.
- Reference B: a local clone of that root with `build/w-m22/wheel-absolute-lz.patch` applied.
  The patch keeps `g_dz` cumulative in `input_mouse` (`runtime/portable/input.c`). It was written against `xi-ref-chatwin` 813fd32 and applies cleanly to the pin.
  The clone was built with `tools/build_posix.py app` and deleted afterwards. It is not committed.
- Kuluu: coordinator build of main `ac0aeb5d5` (`target/debug/kuluu`), key-drive wheel `{"wheel":[0,N]}`.
- Both sides: West Ronfaure, 45 `/echo wheel line N` lines, `F` then `Enter` opened `menu fulllog`, `Escape` back to `logwindo`.
- Reference wheel: SDL wheel events pushed through the control port Lua (`scripts/camera_view.py` pointer template), after a few pointer-motion events.
  Without the motion events the full log ignored the wheel. This is why the earlier w-m22 run saw no scroll.

## Results (rows moved by the full log view)

| Side | 1 notch up | 3 up | 1 down | 3 down | compact log, 3 up |
| --- | --- | --- | --- | --- | --- |
| Reference, patched host | 1 | 3 | 1 | 3 | 0 |
| Reference, stock host | 1 | 3 | not run | not run | not run |
| Kuluu | 2 | 6 | 2 | 6 | 0 |

## Finding

The reference executable moves 1 row per notch on this host, with and without the cumulative-Z patch.
An instrumented clone showed the game never creates a DirectInput mouse here (no `CreateDevice` for the system mouse),
so it uses the window-message wheel path. The static research predicts that path gives 1 step per notch.
The DirectInput path (2 rows per notch) applies on a host with a DirectInput mouse, such as retail Windows.
The patch is therefore not needed, and the earlier "host defect" reading only affects the DirectInput path, which this build does not take.

Kuluu moves 2 rows per notch. The compact log matches (0 rows).
The pinned executable (1) and the original-binary research (2) disagree. The row `Chat log mouse wheel` stays `different`, reason class `undecided`.
If the pinned executable governs, change `WHEEL_STEPS_PER_NOTCH` in `kuluu-render/src/hud/chat_panel.rs` to 1.0 and update its tests.

No golden: Kuluu exposes no state path for the chat log scroll offset, so frames are the only evidence.
