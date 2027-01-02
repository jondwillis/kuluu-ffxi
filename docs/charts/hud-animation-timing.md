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
| Objective line in the help bar, after another line | 90 units free, then 90 frames: 4.5 s at 30 FPS | was at once; now the rule | [below](#objective-line-return) |
| Empty help bar and the frames that follow it | 180 units, then a 20 unit linear fade; 20 units back in | was 3.05 s and 0.3 s, no fade in; now the rule | [below](#empty-help-bar) |
| Chat log row | 20 units for one line | same | [scroll step](combat-level-up-line-spacing.md#the-scroll-step) |
| Chat log frame at zero rows | 20 unit linear fade out, 20 units back in | was a cut; now the rule | [below](#chat-log-frame) |
| Time-limit warning text | solid 0.35 s, falls to 0.25 at 0.62 s, solid again; restarts each second | was one linear fall to 0.3 in 1 s; now the rule | [below](#time-limit-warning) |
| Compass and clock, hide and show | 24 units (0.4 s): scale, opacity and a half turn | was a cut; now the rule | [below](#compass-hide-and-show) |
| Casting Time gauge | linear, total time in units | same clock | `0x1012D4F0`, row |
| Engaged gauge TP pulse | 7 or 9 frames, geometric | same | [TP chart](combat-self-gauge-tp-pulse.md), row |
| Target name pulse | 22.5 frames, sine | same | [name chart](nameplate-target-pulse.md), row |
| Map marker without registration | rises 22 units, falls 86 units: 1.8 s | 1.85 s, rise 0.37 s, same | `0x101F0560`, row |
| Fast map marker blink | rises 22 units, falls 22 units: 0.73 s, linear | own marker 0.75 s, held solid for 60 percent; same period, row | [below](#map-marker-blinks) |
| Network arrows | one step each 1 to 11 calls | 30 a second, same | row "Network indicator: arrow animation step rate" |
| Status icon before expiry | recorded 0.72 s sine | same | row; the code was not found |
| Downloading data dots | recorded 0.69 s | same | row; the code was not found |
| Pointer that rests on a menu row | input code `0x1D` after 30 units | none; open gap | [below](#resting-pointer-code) |
| Game pointer ring and arrow | recorded 0.240 s | 0.233 s, same | row; the code was not found |
| Synthesis result card | closes 300 units (5 s) after it opens | 5.3 s after the packet, same | [below](#synthesis-result-card), row |
| Maze Monger rune in hand | opacity 0.69 to full and back in 20 frames (0.67 s) | was 0.55 to 1 in 0.5 s; now the rule | [below](#maze-monger-held-rune) |
| Maze Monger rune on its own element | growing copy in 16 of each 40 frames (1.33 s) | white edge, no motion; open gap | [below](#maze-monger-matched-rune) |
| Zone name banner | none | 1.5 s and a 1 s fade, enhanced profile only | row "Zone arrival: centred area-name banner" |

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
- The added turn is clockwise on the screen. The letters and the dots move with the rose: same turn, same scale.
  Their pictures keep their size. The letters and the dots take the opacity; the tracking arrow does not.
- The clock keeps its size and full opacity. It is drawn from the first frame of a show to the last frame of a hide.
- States at `+0xD`: 1 set up, 2 showing, 3 shown, 4 hiding, 0 hidden.
- One test in each frame combines all reasons (`0x101616DA`): an event runs, the server locks the player, or an open
  window has the flag that hides the compass. No reason has a cut of its own.
- The test starts a show only from hidden and a hide only from shown. So a transition always ends before the next one.
- Outside the normal zone state the compass is not drawn at all. So a zone change is a cut, and the arrival is a show.
- In a zone with a route chart only the clock is drawn, without a transition.
- Read in `0x10220850`, total at `0x10386F94`, draw `0x102219C0`.
- Kuluu: `yield_compass_and_clock` combines the reasons. A window that takes the place of the compass has the layout at
  once; the compass leaves in a node outside the flow. The choice of the terrain map over the compass is a cut.

## Objective line return

Scenario: `Objective line in the help bar: returns 4.5 s after another line has left the bar`.

- The bar holds one server line (s2c 0x075). There is no rotation between lines.
- A new line shows at once when the bar and its title are free and no event runs.
- When something else takes the bar, the line leaves. It then needs 90 units (1.5 s) with a free bar.
- After that it counts 90 calls, one for each frame, and shows. That is 3 s at 30 FPS.
- While it shows, the client sets the same line again each 300 calls.
- Read in `0x1013B410`, `0x1013B430`, `0x1013B470`, `0x1013B4D0`, `0x1013B500` and `0x1013B5A0`.
- Not read: that the call runs exactly once for each frame. It is in the window's update slot.

## Map marker blinks

- The opacity byte moves between 0 and 128. Both blinks rise in 22 units.
- The player's own marker falls in 22 units (`0x101FA4B0` sets its flags to `0x9F`). An unregistered marker falls in 86.
- The tracked target's marker has the flags `0x99`: it does not blink.
- Kuluu's own marker holds solid longer. A vertex alpha that saturates would give that shape; it was not read.

## Synthesis result card

- The window that opens with the result sets a count of 300 units and opens the item card (`0x101E2D40`).
- Each update takes the frame time from the count. Below zero the card closes (`0x101E2E20`).
- The cancel code 6 closes it earlier (`0x101E2F70`).
- It does not open while another item card is open.

## Maze Monger held rune

Scenario: `Maze Monger board: pulse of the rune in hand`.

- An opacity byte moves by 8 in each frame, up past `0xA0` and down past `0x60`: `0x58` to `0xA8`, 20 frames for a cycle.
- `0x80` is full strength, so the rune is solid for almost half of the cycle.
- Read in `0x101FF6C0` and `0x101FF2D0`.

## Maze Monger matched rune

Scenario: `Maze Monger board: growing copy over a rune on its own element`.

- A count goes from `0x30` to `0x80` by 2 in each frame: 40 frames for a cycle.
- Up to `0x60` (24 frames), one copy lies on the rune with the alpha byte `0x50`. Read in `0x101FF2D0`, kind 4.
- From `0x60` on (16 frames), two copies move out, one up and left, one down and right. They go from 0 to 5 px and fade from `0x50` to 0.
- Kuluu draws the same two copies in the color of the element, without the white edge that it had.
- Kuluu draws both copies while they rest too, so the rune is slightly denser there.

## Resting pointer code

Scenario: `Menu row under a resting pointer: input code 0x1D after 0.5 s`.

- The code is not for a resting pointer. `0x1015F360` has one caller, `0x10160FD0`, and runs only while the left button is held.
- A press held for more than 30 units on the control with the focus sends the code `0x1D` in each frame.
- The generic window rule (`0x101196F0`) ignores it. The count window (`0x1013BAC0`) steps its count with it.
- See [every window](input-window-pointer.md#every-window). Kuluu does the same, so a pointer at rest has no timed action in either client.

## Unknowns

- Whether the text caret of an input line blinks. No frame-time user was found for it, and Kuluu's caret is steady.
- Whether a custom window other than the count windows uses the input code `0x1D`.
- Whether a window that takes the compass's place draws over the leaving compass. In Kuluu it does.
- The visible opacity of the frames; the texel alpha was not read.
- Nothing here was run in either client after the changes. `g568_hud_timing.py` checks the log frame and the warning
  pulse; `g569_compass_presence.py` checks the compass.
