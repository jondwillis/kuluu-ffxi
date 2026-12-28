# Particle generator flag bit 30, rate track and default blend

Read from game 30261102_0 (`build/reference-november/generated`). Nothing was run.

## Header flag 0x40000000, emission count and default blend of an effect generator

Question: what does generator header flag `0x40000000` do? How does a rate track combine with the header period?
What blend does an element without op `0x1E` draw with? The case is Rage, mob skill 265, file 3909, target routine `tgt0`.

### Rule: flag 0x40000000

- No reader was found. The flag word is object `+0xD8` (body `+0x68`). The only instruction on it that uses bit 30 copies it when a template is cloned.
- The search covered each use of `+0xD8` in the generator, element and routine code, the constant `0x40000000` in the whole image,
  shifts by 30, and byte tests at `+0xDB`, `+0x6B` and `+0x7B`. A test in an indirect form that hides the constant would be missed.
- The flag cannot explain a difference between two effects. Kuluu is right to have no reader for it.
- The bits with a reader or writer are 0-8 (count), 9, 10 (continuous), 11 (stopped or started), 12 (auto-run), 14-27 (late start frames) and 29 (batched).

### Rule: rate track (section 1 op 0x04)

- The generator's progress is its age over its window. The routine stage sets the window: the stage duration, plus 1 when the template's window is 0.
- At progress 0 the header period and count apply. From the next update on the track replaces both. The header period is not a factor or a limit.
- For a sampled rate `r` per second over 0, the wait field is `trunc(60 / r)` (at most 32767) and the count field is `trunc(r / 60)`.
  One burst comes each field + 1 frames and has count + 1 elements. A longer pending wait drops to the new field.
- A rate of 0 or less, or a missing track, parks the wait at 32767 frames.
- A selector with a clear low nibble samples linearly. The first key's value is replaced by the generator's own initial value.

For `syu1` (header period 13, rate 10 to 40 at 0.649, then 1; duration 170; life 60) this gives 20 to 30 live elements near progress 0.65.
The header period alone would give 5. So the higher count is the reference rule, and Kuluu already follows it.

### Rule: default blend

- The element build writes blend word `0x48` before it runs the other set-up ops. Op `0x1E` replaces it.
- `0x48` is additive: source alpha, one (measured in `docs/port-water-draw-observations-20261129.json`).
- So all Rage elements but `dis0` (`0x44`) are additive. Kuluu uses the same default.

### Shipped data

Of 332,756 generators in 11,753 files, 42,486 in 576 files carry the flag. Most are in zone files.
Some of these generators belong to effects whose rows are matched, by zone and name:

- Northern San d'Oria lamps: `pl01` to `pl20` (file 331).
- North Gustaberg falls: `tkb1` to `tkb5` and `sma1` to `sma5` (file 206).
- Metalworks smoke columns: `sk01` to `sk04` (file 337).

A rule that thins or dims every flagged generator would break these rows.

### What this leaves for Rage

The three rules agree with Kuluu, so they predict the dense cloud that Kuluu draws, not the faint one that the reference drew.
From the data and the mesh stage table (`docs/particle-mesh-stage-tables-observations-20261129.json`), each layer near its peak adds this much red:

| Generator | Live elements | Mean texture alpha | Red one element adds (0 to 1) |
|---|---|---|---|
| `hon1` | about 10 | 0.50 | up to 0.3 |
| `syu1` | 20 to 30 | 0.06 (at most 0.27) | mean 0.05 to 0.1 |

`syu1` and `syu0` alone would look like faint wisps. A reference without `hon1` and `tub0` fits the frames, but no count was read.

### Where it was read

- Generator update `f_100496f0`: progress `0x10049713`, rate `0x10049a10`-`0x10049bb5`, wait and bursts `0x1004a62d`-`0x1004a7a4`.
- Track sampler `f_10054500`, with the replaced first value `f_100544d0`. Clone `f_100536c0`, header copy `f_10053450` (bit 30 at `0x10053636`-`0x10053645`).
- Stage start `f_100575a0`: window `0x1005796e`-`0x1005799e`, late start frames `0x100579a4`-`0x100579b9`.
- Element build `f_1004e8d0`: default blend `0x100514dc`, op `0x1E` at `0x10051d05`. Op `0x45` without a parent element does nothing (`0x1004f8e5`).

### Unknowns

- Live element count of `hon1`, `tub0`, `syu1` and `syu0` in the reference about 110 frames after `tgt0` starts.
- The element alpha at that moment, and the source and destination blend of one `hon1` draw.
- Whether each client starts `tgt0` once for one skill use.
