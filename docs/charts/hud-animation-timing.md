# HUD and window animation timing

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000).

## Question

Which HUD and window elements change with time and without input? What are their period, duration, curve and clock?
Where does Kuluu differ by more than 10 percent, or lack the animation?

## Clock

- Most elements count the frame time `d`, in units of 1/60 s ([shared clock](combat-low-frame-rate-clocks.md#shared-clock)).
  Many cut `d` to a whole number. `d` is 2 at 30 FPS, so these durations do not depend on the frame rate.
- A counter that reloads after it falls below zero adds one update. A reload of 3 then lasts 4 units at 30 FPS.
- The target name pulse and the TP pulse count frames. The compass, the clock, and the chat log count units.

## Table

"Same" means within 10 percent. Units are 1/60 s. "Row" is a matched scorecard row.

| Element | Reference | Kuluu | Source |
| --- | --- | --- | --- |
| Window open | 25 units (0.417 s), linear progress; 0 with Window Effect off | 0.4 s, same | `0x1011A9E0`, total at `0x1036D1CC` |
| List hand and side pointer | next picture each 4 units (15 a second) | 1/15 s, same | `0x1011B3B0` |
| Target window pointer | next picture each 4 units | 1/15 s for the party pointer, same | `0x10151660` |
| Long help caption | wait 60 units, then 60 px a second | same | [caption chart](hud-help-caption-scroll.md) |
| Idle server message in the help bar | next line each 90 units (1.5 s) | not compared | `0x1013B430` |
| Empty help bar and the frames that follow it | 180 units, then a 20 unit linear fade; 20 units back in | was 3.05 s and 0.3 s, no fade in; now the rule | [below](#empty-help-bar) |
| Chat log row | 20 units for one line | same | [scroll step](combat-level-up-line-spacing.md#the-scroll-step) |
| Chat log frame at zero rows | 20 unit linear fade out, 20 units back in | was a cut; now the rule | [below](#chat-log-frame) |
| Time-limit warning text | solid 0.35 s, falls to 0.25 at 0.62 s, solid again; restarts each second | was one linear fall to 0.3 in 1 s; now the rule | [below](#time-limit-warning) |
| Compass and clock, hide and show | 24 units (0.4 s): scale, opacity and a half turn | a cut; open gap | [below](#compass-hide-and-show) |
| Casting Time gauge | linear, total time in units | same clock | `0x1012D4F0`, row |
| Engaged gauge TP pulse | 7 or 9 frames, geometric | same | [TP chart](combat-self-gauge-tp-pulse.md), row |
| Target name pulse | 22.5 frames, sine | same | [name chart](nameplate-target-pulse.md), row |
| Map marker without registration | rises 22 units, falls 86 units: 1.8 s | 1.85 s, rise 0.37 s, same | `0x101F0560`, row |
| Fast map marker blink | rises 22 units, falls 22 units: 0.73 s, linear | own marker 0.75 s, held solid for 60 percent | `0x101F0560`; which marker uses it is unknown |
| Network arrows | one step each 1 to 11 calls | 30 a second, same | row "Network indicator: arrow animation step rate" |
| Status icon before expiry | recorded 0.72 s sine | same | row; the code was not found |
| Downloading data dots | recorded 0.69 s | same | row; the code was not found |
| Hover help on a resting pointer | 30 units | not compared | `0x1015F360` |

- HP, MP and target gauges: no frame-time user was found that eases a bar or rolls a number after a change.

## Empty help bar

Scenario: `Empty help bar: 3.0 s hold, 0.33 s fade out, and a 0.33 s fade in when a help line returns`.

- While the bar has no text, a counter runs down from 180 units. At zero, each window that follows the bar fades out.
- The fade is linear over 20 units. The windows then stay clear.
- When the bar has text again, the same windows fade in over 20 units, if the counter had reached zero.
- If the bar had not yet gone, the counter only starts again.
- Read in the window manager update `0x10160FD0` (`0x101614CF` to `0x101615A4`) and `0x1011A9E0` (`0x1011AB97` on).
- Kuluu comes back from the level it has. The reference starts at zero when text returns inside the 20 units.

## Chat log frame

Scenario: `Chat log frame: 0.33 s fade out after the last row leaves and 0.33 s fade in with the next line`.

- The compact log counts the rows it shows. When the count becomes zero, its frame fades out over 20 units, linear.
- When a row shows again, the frame fades in over 20 units. The text of the rows does not take this opacity.
- Read at the end of the log update `0x10163CB0` (`0x10164242` on).

## Time-limit warning

Scenario: `Battlefield time-limit box: shape of the warning pulse inside one second`.

- The text opacity starts at 255 when the shown second changes. It falls by 6 for each unit. Below 32 it starts again at 255.
- 128 is full strength, because the UI doubles the vertex alpha. So the text is solid for 0.35 s.
- It then falls to a quarter at 0.62 s, and is solid again until the second ends.
- Inputs: the remaining seconds and the warning time ([time-limit box](../battlefield-time-limit-box-20261202.md)).
- Read in `0x1012DA60`, factor 6 at `0x1032B3E8`.

## Compass hide and show

Scenario: `Compass hide and show: 0.4 s scale, opacity and half-turn transition`.

- A hide and a show each last 24 units. A share `r` moves linearly from 1 to 0, or from 0 to 1.
- The rose size is `r` times its full size. Its opacity is `r`. Its heading has an added turn of `(1 - r)` half turns.
- States at `+0xD`: 1 set up, 2 showing, 3 shown, 4 hiding, 0 hidden.
- Read in `0x10220850`, total at `0x10386F94`, draw `0x102219C0`.
- Kuluu removes the cluster from the layout in one frame. Three systems hide it, and other windows take its place.
  A hide animation needs one owner that keeps the cluster drawn but out of the layout. That is a new design.

## Unknowns

- Whether the text caret of an input line blinks. No frame-time user was found for it, and Kuluu's caret is steady.
- Whether the letters and dots of the compass take the half turn.
- The game pointer ring, the synthesis card time, the Maze Monger cell pulse and Kuluu's zone name banner were not traced.
- Which marker uses the fast blink. The own marker in Kuluu has the same period with a different shape.
- The visible opacity of the frames; the texel alpha was not read.
- Nothing here was run in either client after the changes. `g568_hud_timing.py` checks the log frame and the warning pulse.
