# Event fade ramp

Read statically from the November 2026 build (`build/reference-november/generated`) and the install
`build/game-installs/30261102_0`. No trial.

## Einherjar event 4 fade-in from black

Question: in zone 78, event 4 holds black and then fades in. What drives the fade, how long is it,
what is the ramp, and does it advance by frames or by elapsed time?

### Driver

- Event file 5898 (`ROM4/0/83.DAT`), block of actor `0x7FFFFFF0`, event 4, entry 745.
- The event starts routine `fdo1` with opcode `0x45` (offset 766) and waits for it with `0x55` (783).
  It then runs other steps, waits 30 frames with `0x1C` (840), and starts `fdi1` with `0x45` (843).
  It waits 30 frames (877) and ends. Offset 860 starts another routine, `main`, which was not followed.
- Opcode `0x45` (handler `0x100b4390`) reads file value 200 and adds 30704, which gives file 30904
  (`ROM/62/110.DAT`). Its last operand is 0, so the routine runs at time scale 1.0.
- `fdi1` is a scheduler chunk (type 7, offset 6016). Its visible stage is type `0x0F`:
  duration 60, stage delay 60, target bytes R `0x80`, G `0x80`, B `0x80`, A `0x00`.
- `fdo1` (offset 6272) is the same stage with target R, G, B `0x00`, A `0x80`.

### Ramp

- The stage (case `0x10058e96` of `0x10057fb0`) creates a fade object (table `0x1032c8bc`).
  A new fade replaces the running one. It starts from the colour in effect at that moment.
- The object holds `remaining = total = duration - 1 = 59`.
- Each update (`0x100605e0`) sets, per channel:
  `value = trunc(target + (start - target) * remaining / total)`, then subtracts the frame step.
  When `remaining` falls below 0, it sets the exact target and ends.
- The frame composite (`0x10011a00`, draw at `0x100126e2`) draws the rendered scene with this colour
  as a `MODULATE2X` factor (`0x1000c0b0`). So screen = `min(1, scene * C / 128)` per channel.
- The composite forces the vertex alpha to `0x80`. The alpha ramp (128 to 0) does not shade the scene.
  It is not an alpha-blended black overlay.
- Start of `fdi1` after `fdo1`: C = 0 (black). End: C = 128 (identity).
- With one step per update, update k (0 to 59) gives `C = floor(128 * k / 59)`:
  0, 2, 4, 6, 8, 10, 13, 15, ... 65 at k = 30, ... 125 at k = 58, 128 at k = 59.
- The ramp is linear, truncated to a byte, with no ease and no added hold.
  Only the first value equals the start. No clamp is needed for C.

### Time below luma 0.01 and the first 0.5 s

- For a fully faded-in scene luma L (0 to 1), luma at update k is about `L * C / 128`.
- Below 0.01 means `C < 1.28 / L`. For L = 0.5 that is k = 0 and 1 (2 of the 60 Hz frames, about 33 ms).
  For L = 0.2 it is k = 0 to 2.
- Over the first 0.5 s (k = 0 to 30) luma rises linearly from 0 to about `0.51 * L`.
- The black before the fade is not part of the ramp. `fdo1` leaves C = 0 until `fdi1` starts.
  So the measured black time includes the event waits above.

### Time base

- The step is elapsed time counted in 60 Hz frames, not one per rendered frame.
- `0x10011a00` sets the step to `60 / fps`, averaged over the last 4 frames and truncated.
  It has a configured minimum (the frame divisor) and a maximum of 20.
  `0x10014cf0` returns it with a floor of 1.0, and `0x10069f90` stores it for the schedulers.
- A fade of 60 therefore lasts about 1.0 s at any frame rate. At step 2 it shows every second value.

### Unknowns

- Whether menus, chat and other UI are drawn after the composite, and so are not faded.
- The number of rendered frames between the `0x0F` stage and the first darkened or lightened image.
  The colour set in one frame is composited in a later frame. The update order was not followed.
- The effect of the brightness setting byte at `0x10351174` when it is not `0x80`.
- The second branch of `0x1000c0b0` (two passes) was only checked for the same `MODULATE2X` colour operation.
- How the recompilation host renders `MODULATE2X`.
- What the second draw at `0x100127a7` to `0x10012864` adds to the image.
- The duration of the event steps between `fdo1` and the 30-frame wait, so the total black hold.
