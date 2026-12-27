# Menu direction repeat charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Held direction repeat

Scenario: `Held D-pad repeat rate in a menu at a low frame rate (30 to 40 FPS)`.

### Question

What is the first delay and the interval of a held direction, in what unit, and do the keyboard arrows and the D-pad share them?

### Rule

- A press moves once. A held direction then repeats on a frame-time clock in units of 1/60 s, not on a frame count.
- The clock adds the frame time on each held frame. A repeat fires when the clock is more than 16 units.
- After a repeat, the clock is set to 14 units. The next repeat fires when it is more than 16 again.
- At most one repeat fires for each frame.
- The frame time is a whole number of units: the mean of the last four frames, truncated, at least the frame-rate divisor, at most 20.
- At divisor 2 and 30 FPS or less, down to 20 FPS, the frame time is 2. First repeat: frame 9 (0.30 s). Interval: 2 frames (66.7 ms).
- At 60 FPS the frame time is 1. First repeat: frame 17 (0.283 s). Interval: 3 frames (50 ms).
- At a frame time of 3 or more (20 FPS or less), a repeat fires on each frame after the first one.
- At divisor 1 and a rate between 30 and 60 FPS, the frame time truncates to 1. The counts stay 17 and 3 frames, so both periods stretch.
  At 40 FPS this is 0.425 s and 75 ms.
- Keyboard arrows and the D-pad use the same threshold 16 and the same reset value 14.
- Each keyboard key has its own clock. All pad inputs share one clock, and a press or release of any pad input sets it to 0.
- The D-pad (POV hat) becomes an axis direction, so it repeats as any pad direction does.

### Inputs

- The held state of the four direction keys (DirectInput scan codes `0xC8`, `0xD0`, `0xCB`, `0xCD` by default) or of the pad.
- The frame time, and the frame-rate divisor.

### Where it was read

- Device update `f_10005a40`, called once each frame from the main loop `f_10011a00`.
  Keyboard clocks: `0x10005c90` to `0x10005db0`. Pad clock at input-state `+0x248`: `0x1000762d` to `0x10007715`.
- Threshold 16: input object `+0x94`, set in the constructor `f_10005630`. Reset subtrahend 2.0 at `0x1032a990`.
- POV to direction: `f_100059c0`, `f_10005a00`.
- Menu reader `f_101acdf0` (once each frame) with query `f_10124f00` mode 0: keyboard bit in `f_10124810`, pad bit in `f_10123240` and its three siblings.
  Direction bindings: table `0x1036e6e8`, actions `0x2b` to `0x2e`.
- Frame time: getter `f_10014cf0` (at least 1.0), stored by the pacer in `f_10011a00` at `0x10012bfe` to `0x10012c95`.

### Unknowns

- Whether a menu or list adds its own limit to the direction codes it receives.
- Whether a menu that does not use `f_101acdf0` reads direction with another rule.
- Whether a configuration path writes a threshold other than 16; only the constructor write was found.
- That the D-pad is assigned to menu direction under the default pad configuration; the assignment table is filled at run time.
- The measured repeat times on screen. The reference host can hand out a different frame time when its frame rate is uncapped.
