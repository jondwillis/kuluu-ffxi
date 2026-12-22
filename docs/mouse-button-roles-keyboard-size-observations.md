# Mouse button roles follow Config > Misc. 2 > Keyboard Size

Beads: `kuluu-next-lg9.21`, with corrections for `kuluu-next-lg9.11`. Actor `implement-1462-w7`, 2026-12-21, host JonathaMini8044.

## Answer

The unnamed mode predicate in `docs/mouse-walking-input-observations.md` is true exactly when Keyboard Size is Compact 2.
Compact 2 is the default, so a player on the baseline profile turns the camera with the left button and walks with the middle button.
The recorded runs disagree because `vxne.7` ran its pointer trials in Full. The other runs used the Compact 2 default.

## Identity

- Reference pin `4cb22de`, game `30261102_0`, unpacked `FFXiMain.dll` SHA256 prefix `9ffe724c`, no local patch.
- Launch: baseline profile, `--timing` (30 FPS), 1280x720, server xi-trial, character Shadecheck, West Ronfaure `!pos -426 -50 375 100`, third person.
- Settings: Mouse Control Type 1. Input: SDL pointer events pushed through the control port. The same input route was used in every state.
- Evidence: `artifacts/implement-1462-w7/` with `state-*.jsonl`, `probe.py`, `motion.log`, `reference-profile.json`, and the settings screenshots.

## Static result

Addresses are locators for this build, not contracts.

- The predicate (`0x1025f680`) reads one field of the Misc. 2 config page object and compares it with 2. It reads nothing else.
- That field is a mirror of Config option `0x42`, Keyboard Size: Full 0, Compact 1 1, Compact 2 2.
- The field has two writers: the page constructor (0) and the change listener for option `0x42`.
- The option has these sources: the registered default (2), the saved config load, and the three Keyboard Size buttons of Misc. 2.
  Two other config windows contain rows that set only 0 or 1. Their place in the menus was not identified.
- The option setter tells the listener about each change, so a new choice applies at once.

Candidates rejected:

| Candidate | Finding |
| --- | --- |
| Mouse Type 1 or 2 | Not read by the predicate. It selects only the reference point of the drag. Type 1 was set in every live case. |
| Registry value | Not read. |
| Target or lock-on | Not read. |
| Injected or real pointer | Not read. The injection route stayed the same while the roles flipped. A real pointer was not tried. |
| Launcher profile | Indirect only: a fresh isolated launch has no saved config, so it uses Compact 2. |
| First click or focus | Not read. The value was 2 before the first pointer event. |

## Live result

One session, in this order. "Mode" is the field that the predicate reads. All drags are 120 px to the right.

| Keyboard Size | Mode | Left drag | Middle drag | Right drag |
| --- | --- | --- | --- | --- |
| Compact 2 (fresh default) | 2 | yaw 1.738, moved 0.0 | walks 6.8 yalms | yaw 1.738, moved 0.0 |
| Full | 0 | walks 8.9 yalms | no motion; release opens the main menu | yaw 1.739, moved 0.0 |
| Compact 1 | 1 | walks 8.8 yalms | no motion; release opens the main menu | yaw 1.752, moved 0.0 |
| Compact 2 (set again) | 2 | yaw 1.738, moved 0.0 | walks 6.6 yalms | yaw 1.725, moved 0.0 |

Keyboard Size was changed only through the Config menu. Yaw is the radian total over about 42 frames of hold.
Yaw also changes while the character walks sideways, because the camera follows.

## Behavior to implement

Compact 2:

- Left drag and right drag are the same camera drag: same start rule, same rate, both axes. Left and right 40 px gave 0.570 and 0.569 rad in one pair, and 0.764 and 0.641 rad in another.
  The hold time is not frame-exact, so compare rates, not single totals. Left and right 30 px down gave pitch -0.679 and -0.674.
- The camera drag starts after more than 8 px of travel or after the hold countdown (25 ticks). It never walks.
- Left yaw for the same hold was 0.274 rad at 20 px and 1.148 rad at 80 px.
- Middle drag walks. The walk state starts on the press, without the 8 px or countdown wait.
- The walk threshold is unchanged: middle 40 px right and 30 px up did not move; 120 px right and 60 px up did.
- A middle click does nothing.

Full and Compact 1:

- Left drag walks with the thresholds in `docs/mouse-cam-view-and-mouse-control-observations.json`. Left 40 px did not move or turn.
- Right drag turns the camera.
- A middle press and release opens the main menu, with or without travel.

Keyboard Size Compact 2 also suppresses screen-edge panning through the same predicate.

## Right click and Commands

Keyboard Size does not decide this. In Compact 2 and in Full:

- Right click or 40 px right drag with no target: no menu.
- Right click with a target: the Target bar and marker go away, no menu (`full-t1.png`, `full-t2.png`).
- Left click on open ground with no target: opens Commands (`playermo`).

The survey-61fc report is a misreading. Its state files show `playermo` already open at `q02`, before the 40 px right drag at `q03`.
The same menu is visible in the `vxne.7` frame `t1-lclick-060.png`, after a left click on open ground.

`xi.game.target_window('Name')` kept the old name after the bar went away. Do not use it alone as a target readback.

## Why earlier runs disagree

| Run | Keyboard Size | Left drag |
| --- | --- | --- |
| `vxne.7` | Full; `settings-misc2-full.png` in its artifacts | walks |
| survey-cl2 | Not recorded; isolated launch, so default Compact 2 is inferred | turns |
| survey-cl3 | Its note says "Full keyboard", with no readback | turns |
| implement-1462-w1 | Not recorded; isolated launch, so default Compact 2 is inferred | turns |

The survey-cl3 label conflicts with this result. Its listed reference changes name only edge panning and axes, and its artifacts are not in the shared index.

## Not observed

- A real pointer, first-person view, left and right held together in Compact 2, and 60 FPS.
- Mouse Control Type 2 with the middle walk. Static reading shows that it uses the same reference-point choice.

## Difference from Kuluu

Reason class `needs-fix` for each: in Compact 2 Kuluu walks on left drag and does not turn; middle drag does not walk;
in Full and Compact 1 middle click does not open the main menu; right click with no target opens a menu in every size.
These Kuluu statements come from source at `feec4a597` and earlier Kuluu runs, not from a new Kuluu launch.
Whether Kuluu opens Commands on a left click on open ground was not checked.
