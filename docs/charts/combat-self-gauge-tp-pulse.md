# Engaged self gauge: TP pulse chart

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000).

## Self gauge TP pulse

Scenario: `Engaged self gauge TP pulse period, and the pulse after a disengage and second engage`.

### Question

Which clock, waveform, period, colour and opacity drive the TP pulse of the player's own gauge panel (`gaugewin`)?
At which TP does it start, and do 1000, 2000 and 3000 differ? What does a second engage start from?

### Rule

Clock and waveform:

- The panel holds one level. Each main-loop frame changes it once. No elapsed time enters the formula.
- The level starts at 1.0 and rises. A rising frame multiplies it by 1.25. When the result is above 2.0, the next frame falls.
- A falling frame multiplies it by 0.75. When the result is below 1.0, the next frame rises.
- The turn does not clamp the level. It overshoots, to at most 2.5 and at least 0.75.
- The curve is therefore geometric, not a sine or a triangle. It never repeats exactly.
- One cycle is 7 or 9 frames, mostly in turn. The computed mean is 7.92 frames.
- In seconds, the mean is 7.92 divided by the frame rate: about 0.26 s at 30 FPS and 0.13 s at 60 FPS.

Opacity:

- Only the vertex alpha of one bar pulses. Red, green, blue, the bar length and the TP number do not.
- The alpha is `min(255, floor(level * 127)) - 127`, kept in 8 bits. `0x80` is full opacity, because the UI doubles vertex alpha.
- So a level of 1.0 is transparent, 1.5 is half opaque, and about 2.0 or more is fully opaque.
- A level below 1.0 gives a negative number, which wraps to `0xE0` through `0xFF`. The UI clamps it to full opacity.
- So the bar fades almost to nothing, shows at full opacity for one or two frames, then starts again from a low opacity.
- The first frames after a start have alpha `0x00`, `0x1F`, `0x47`, `0x79`, `0x80`, `0x69`, `0x2F`, `0x03`, `0xE3`, `0xFB`, `0x1A`.

TP levels. The pulse is the same at each level; only the colour and the bar on top differ:

| TP | Pulsing full-length bar | Steady bar drawn over it |
| --- | --- | --- |
| 0 to 999 | none | `#0060B0`, length `TP / 1000` |
| 1000 to 1999 | `#0060B0` | `#00B060`, length `(TP mod 1001) / 1000` |
| 2000 to 2999 | `#00B060` | `#2060D0`, length `(TP mod 1001) / 1000` |
| 3000 | `#2060D0` | none |

- The colours are the tint values. The UI doubles them and multiplies them by the bar texture.
- The divisor is 1001. So at TP 1000 the steady bar has full length and lies over the whole pulsing bar. At TP 1001 its length is 0.
- In the same way, TP 2000 and 2001 give steady lengths of 0.999 and 1.0. At TP 2002 the length is 0.

Phase:

- The pulse restarts at level 1.0, rising, on the first update where TP is 1000 or more and the previous TP was below 1000.
- A change between levels, such as 1999 to 2000, keeps the phase.
- Below 1000 TP the level does not change.
- The panel opens when the player's state becomes engaged, and closes when the player leaves that state.
- A closed panel gets no update. The pulse stops; it does not run on in the background.
- Each opening sets the previous TP to 0. So a second engage at 1000 TP or more restarts the pulse at level 1.0, rising.

### Events

- While an event runs, a closed panel does not open, also when the event sets the player's state to engaged.
- The state change is not lost: the panel opens after the event when the player is still engaged.
- An open panel is not closed by the event itself. It closes when the player's state leaves engaged.
- Observed in zone 51, event 518: the event puts the player in the fighting stance, and the reference shows no panel
  (`artifacts/implement-2d89/s82/zoneroutine/zoom.png`). The other two rules are read from the code at `0x10160684`.

### Inputs

- The player's TP, the player's engaged state, and the main-loop frame count, and so the frame rate.

### Where it was read

- Window table `0x10373320`, record 47: name `gaugewin`, object `0x105793A4`, flags `0xC03`.
- Object vtable `0x10337320`: open `0x1013A750`, draw `0x1013A7A0`, update `0x1013AA60`.
- Level at `+0x24`, bar colour `+0x28`, previous TP `+0x2C`, direction `+0x2E`.
- Constants: 1.25 at `0x1033238C`, 2.0 at `0x1032A990`, 0.75 at `0x1032AD34`, 1.0 at `0x1032A61C`, 127 at `0x1032B34C`.
- Update call: `0x101613CC` and `0x101613D5` in `0x10160FD0`, called once in each pass of the main loop `0x10011A00`, at `0x1001293A`.
- Open and close: `0x10160530` compares the player state (`+0x170`, engaged is 1). `0x101609B0` sends event `0x20` or `0x40` to the windows whose flags hold `0x400` or `0x800`.
- Window open `0x1015F920` calls the object's open method on each path that shows the window. Window close is `0x1015FD60`.
- Colour: `0x10121540` multiplies the element colour by the tint. `0x10161A80` sets the doubled colour and alpha stages.

### Unknowns

- The cycle length was computed from the rule, not observed. The frame rate that the host reaches decides the seconds.
- The bar element's own colour and texture were not decoded. The stated opacity assumes an element colour of `0x80808080` and an opaque texel.
- How the steady bar blends with the pulsing bar below it. The blend mode comes from the element data, which was not decoded.
  Recorded trial colours have more red than the tints alone give, so an additive blend is likely. The screen colour is then not the tint.
- Whether the one or two full-opacity frames at the bottom of the fade are visible as a flash.
- When the client's TP value changes on a TP gain, weapon skill or disengage.
