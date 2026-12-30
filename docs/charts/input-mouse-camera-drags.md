# Mouse drags: walk and camera

Static reading of `FFXiMain.dll`, game 30261102_0 (`reference/baseline.json`). No client ran.

## Shared mechanism

- Windowed modes take the mouse from window messages (`0x100016c0`). Full screen uses a foreground DirectInput mouse (`0x10007ef0`, `0x100089d0`, `0x10005a40`).
- The cursor object (`[0x104e2f04]`) holds one held bit for each button. A press sets it (`0x10125dc0`, `0x10125e90`, `0x10125f60`). A release flips it off.
- A held button becomes a drag after the pointer moves more than 8 pixels, or after 25 frames (`0x101264d0`, `0x10126600`).
- A walk drag needs no menu on screen. A camera drag also works in one other input state (`[0x10457bd8]` values `0x60` and `0xd0`).
- The drag ends when the held bit of its button is clear (`0x101267f0`).
- Each drag measures the pointer from an anchor. Config `0x90` selects it: 0 is the press point, 1 is the window centre (`0x10127730`).
- Walk drag (`0x10127470`, `0x10127590`): each axis is -1, 0 or +1. It acts from 1/21 of the window width or height.
- Camera drag (`0x10127620`, `0x10127690`): each axis is proportional to the offset. It is full at 1/5 of the width or height.
- The drags feed the same four axes as the movement and camera keys (actions 4 to 7, table `0x1036e110`, `0x101242c0`).

Keyboard size is config `0x42`, with values 0, 1 and 2 (`0x1019c7d0`, `0x1019cbb0`). The mouse code tests only for value 2 (`0x1025f680`).

| Held button | Values 0 and 1 | Value 2 |
| --- | --- | --- |
| Left | walk | camera |
| Right | camera | camera |
| Middle | no drag found | walk |

In full screen, the client's button swap flag (`0x10456dea`) exchanges left and right before this table (`0x100088f0`).

## Mouse Control Type 2 right-drag in first person

Question: what does a right-drag do in first person with the second mouse control setting?

Rule:

- First person (flag `0x10489130`) does not change which button starts the camera drag.
- The first-person look reads only the two camera axes, so a walk drag does not turn the view (`0x10020ba0`).
- The camera axes set a view offset from the character's heading. It does not change the heading (`0x10021110`, `0x10020ba0`).
- The full-deflection offset is 1.8849 radians of yaw and 1.41367 radians of pitch. Each frame the view moves a quarter of the way to its target.
- So a still pointer holds the view at a fixed angle. The view returns to the heading when the drag ends.
- Config `0x8d` and `0x8e` invert the first-person horizontal and vertical directions.
- With config `0x90` = 1, the anchor is the window centre. So a drag that starts off centre gives an offset at once.

Where read: `0x100a5e10`, `0x10020ba0`, `0x10124e00`, `0x10126600`, `0x10127620`.

The recorded Type 1 pair (`docs/config-first-person-mouse-drag-paired-observations-survey-0a90-w39-20261205.json`) agrees: 120 pixels of 1280 gave about 50 degrees of yaw.

## Keyboard Size Compact 2 left drag

Question: does a left drag walk, turn the camera, or do nothing?

Rule:

- With keyboard value 2, a left drag turns the camera. It does not walk.
- The walk drag moves to the middle button. A right drag still turns the camera.
- The camera anchor is the point of the latest left or right press, or the window centre with config `0x90` = 1. A second press while the other button is held keeps the first anchor.
- With value 2, the pointer at a window edge does not rotate the camera (`0x10126050`). Values 0 and 1 rotate it when config `0x8f` is 0.

Where read: `0x10126600`, `0x101264d0`, `0x10125dc0`, `0x10125e90`; the keyboard dialog rows at `0x1019c7d0`.

## Window focus loss during a right-drag

Question: does camera motion stop when the window loses focus during a right-drag?

Rule for the game:

- Focus loss does not clear the held buttons. `WM_ACTIVATE` changes only the keyboard and pad devices (`0x100087d0`).
- The game takes no mouse capture: the image names no `SetCapture` import.
- The drag ends only when the game receives the release of that button, or a later press and release of it.
- Until then, each frame keeps the drag at the last pointer position received. Third person goes on turning; first person holds its offset.
- The message loop (`0x10001520`) runs frames with no activation test of its own.
- In full screen, a lost DirectInput mouse gives no events (`0x100089d0`, `0x10005a40`). No release is made up.

Host layer (`runtime/portable`), not the original:

- `user32.c` posts `WM_ACTIVATE` and `WM_KILLFOCUS`, then releases every held key and button in the DirectInput state (`input_release_all`).
- That release posts no window message. In a windowed mode the host's focus handler alone does not end the drag.

## Observed in both clients

Paired run 2026-12-30, zone 100, level ground, first person, Mouse Control Type 1, 1280x720 (`artifacts/implement-2d89/s79/drags/`):

- Keyboard value 0, left drag 150 px up: the character runs forward and the view stays level.
- Keyboard value 0, left drag 150 px right: the body turns at 109 degrees a second. Up and right together run and turn at 77 degrees a second.
- Keyboard value 2, middle drag up: the character runs forward.
- Keyboard value 2, left drag 64 px right: the view holds 26.5 degrees from the heading and returns on release. That is the camera drag's fifth of the width.

## Unknowns

- "Mouse Control Type 2" is taken to be config `0x90` = 1. The help text (`ROM/97/42.DAT`) offers cursor or character as the movement reference; no menu label was read.
- "Compact 2" is taken to be keyboard value 2, the third value of the setting. No menu label was read.
- The first-person look has input conditions that were not named.
- A gate on focus inside the frame was not searched.
- Whether Windows delivers the release to an inactive game window needs a run on the original.
- Whether SDL delivers its own button release to the host on focus loss was not read.
