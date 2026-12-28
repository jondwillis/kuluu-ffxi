# Name over an actor: target pulse charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Target name label pulse

Scenario: `Target name label pulse: period, amplitude, curve and which of main target and sub-target candidate pulse`.

### Question

Which counter changes the brightness of the name over a targeted actor, with what period, range and curve?
Does the main target pulse, the sub-target candidate, or both? Is another player's name treated like an NPC's?
Is the phase shared by all names, or started when the target is set?

### Rule

- Only the opacity (vertex alpha) of the name text pulses. Red, green and blue do not change.
- The counter is the client's frame counter. It rises by 1 on each frame of the main loop. It does not measure time.
- The angle is `16 * frame` degrees, modulo 360. One cycle is 22.5 frames; the sample values repeat every 45 frames.
- The curve is a sine. The alpha factor is `(96 + 32 * sin(angle)) / 128`, that is `0.75 + 0.25 * sin(angle)`.
- The new alpha is `floor(alpha * (96 + 32 * sin(angle))) >> 7`, where `alpha` is the alpha of the name colour.
- For the default alpha `0x80`, the result runs from `0x40` to `0x7f`. The sampled angles never reach 90 degrees.
- In seconds, one cycle is 22.5 divided by the frame rate: 0.75 s at 30 FPS, 0.375 s at 60 FPS.
- The phase is shared. It comes from the global counter, so a new target does not restart it.
- One actor carries the pulse flag: the actor that the latest target selection wrote.
  - With only a main target, the main target pulses.
  - While a sub-target is selected, the candidate pulses. The main target's name is steady at its own alpha.
  - Each move of the sub-target cursor moves the pulse to the new candidate.
  - Confirm or cancel of the sub-target returns the pulse to the main target.
  - If the first candidate is the main target itself, the main target keeps the pulse.
- Clearing the target clears the flag.
- Players, NPCs and other server actors use the same code. The pulse does not read the actor kind.
- Icons in the same string do not pulse. Their alpha stays `0x80`; the linkshell icon keeps the linkshell colour.
- The second string that is drawn with the name takes no pulsed colour.
- The pulse does not change the size of the lettering. Size has its own distance factor.

### Inputs

- The frame counter, and so the frame rate.
- The actor's pulse flag, set and cleared by target selection.
- The actor's name colour and its alpha.

### Where it was read

- Name draw: actor virtual `+0x284`, `f_100d0510` in all seven server actor vtables. Name pass `f_100817f0`.
- Colour and size for the draw: virtual `+0x278`, `f_100d04c0`, then `f_100830c0`.
- Pulse in `f_100830c0`: actor flags `+0x88` bit `0x4`, name colour `+0x78`.
  Constants: `0x1032b840` (pi / 180), `0x1032c08c` (32.0), `0x1032e3dc` (96.0); step is a shift by 4.
- Counter: `f_10014d50` returns `+0x34` of the object at `0x10457aac`. `f_10011a00` adds 1 once per frame.
  The reference host names this getter `frame_count` (`meta/builds.json`, `host/frame.c`).
- Flag set and move: `f_10159110`, target object pointer `0x10579924`, entry 0 at `+0x00`, entry 1 at `+0x28`.
  Clear: `f_10159b60`.
- Sub-target: start `f_1015aa10` saves the main target in entry 1. Candidate move `f_10159dc0`.
  Confirm `f_1015a5c0`; return to the main target `f_1015a610`.
- Text draw: `f_10086210` (name, with icon glyphs through `f_10121a20`); second string `f_10086900`.
- Alpha stage operation set by the name pass: modulate 4x.

### Unknowns

- The on-screen depth of the pulse. The pass multiplies texture and vertex alpha by 4, and the font's texel alpha was not read.
- The frame rate in play, and so the period in seconds on a given setup.
- The reference host, only with the frame rate uncapped, counts sixtieths of a second in place of frames.
- A second target write path (`f_10159110` with its second argument set) writes entry 1 during sub-target selection.
  Read statically, it can leave two flagged names. What calls it in play was not followed.
- Whether other code writes the flag. A search for bit operations on `+0x88` found only the writers above.
- What the second string holds.
