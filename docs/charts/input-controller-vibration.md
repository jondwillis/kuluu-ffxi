# Controller vibration

Static chart, game 30261102_0 (`build/reference-november` translation). No trial.

## Effect vibration sources and level

Question: which events start a controller vibration, at what level, and what stops it?

Sources. Only three code paths add to the vibration input of the pad object (pointer at 0x10456dd0):

1. Effect generator command 0x5F (generator interpreter 0x1004a980, case at 0x1004c0d9). This is the only source found for battle effects.
2. The call-sound pulse (0x100381d0), for chat call sounds.
3. A timed track (0x102542f0, reached through 0x10252b30 from the boot path 0x10011a00), read as the opening movie player.

The routine interpreter 0x10057fb0 writes no vibration input, and no packet handler writes it directly.
So a skillchain vibrates the pad only if an effect that it plays holds a generator with command 0x5F.
No path to the motors reads the skillchain kind, the damage, or the target.

Command 0x5F:

- Parameters: near distance, far distance, and in the four-word form a camera-shake scale. A curve channel is named in the command word.
- Skipped when bit 17 of config value 0x92 is set. An exemption state (0x10087070) ignores that bit.
- Distance runs from the effect position to the camera position. At or below near the factor is 1. Above far nothing is added.
- Between them the factor falls linearly. No actor identity or target check was found.
- Added amount = curve value x channel gain x distance factor x 255, never below 0. Live particles sum.
- The curve gives any fade. No other fade exists.
- A nonzero shake scale also shakes the camera by amount x scale.
- Many effect files of the pinned game hold such generators, often named `vib0` and `vib1`.

Motor output (0x10007ae0, XInput path at 0x10007cd0):

- Gate: `padmode000` field 2 (force feedback). Field 6 selects XInput.
- Each frame: value = effect sum plus one tenth of a second sum that has no writer; the sums then reset.
- Value x 2; below 10 becomes 0; above 256 becomes 256.
- The motors are written when a 5-tick hold expires, from that frame's value only. Other frames are discarded.
- Both motors get value x 10000 / 256 x 4, so the highest level is 40000 of 65535.
- The DirectInput path uses a force-feedback effect instead. The reference host ignores it (`runtime/portable/dinput.c`).

Ending: the next write with value 0 stops the motors. A sent nonzero speed holds until another write (`runtime/portable/input.c`).
No separate stop for zone change, focus loss or death was found.

Read: the addresses above; curve evaluation at 0x1004e530; gate parsing at 0x10005490.

Unknowns:

- The files that the client loads for each skillchain kind, and whether they hold a 0x5F generator.
  So the onset, duration and level of skillchain vibration are not known.
- The menu row that sets config 0x92 bit 17. It was not followed in this chart.
- The state that 0x10087070 reports.
- How often command 0x5F runs for one particle. Per frame is inferred.
- The content of the timed track at 0x102542f0.
