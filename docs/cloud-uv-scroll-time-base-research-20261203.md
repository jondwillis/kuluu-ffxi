# Cloud canopy UV scroll: reference time base (kuluu-next-dwfc.8.6)

Author: survey-f8a8-w88, 2026-12-03. Static research only. No client launch, lease or lock.
Reference pin `4cb22de`, game `30261102_0`. Generated tree `reference/xi-on-anything/generated/all/`.
Unpacked image `reference/xi-on-anything/generated/FFXiMain.unpacked.dll` (SHA-1 `cc04a9f42722033140f97e0536f966d119eddf45`).
Behaviour is described here. No recomp output is copied.

## Result

- The cloud UV scroll advances once per rendered frame by `payload x delta`.
- `delta` is the game frame delta in sixtieths of a second, whole numbers only, never below the frame-rate divisor.
- At the baseline 30 FPS pacing (divisor 2), `delta` is exactly 2.0. The scroll is therefore `payload` per 1/60 s, `payload x 60` per second.
- Kuluu advances `payload` per 1/30 s (`drive_zone_clouds` in `kuluu-render/src/zone_clouds.rs`, frames = elapsed seconds x `RETAIL_FPS` = 30). Kuluu clouds scroll at half the reference rate.
- Kuluu particles already use sixtieths for the same op (`advance_generator` in `kuluu-render/src/particle_sim.rs`, frames counted at `ROUTINE_FPS` = 60). Only the canopy path differs.

## Trace

1. Interpreter `0x1004a980` dispatches the generator tick list through the jump table at `0x1004e03c` (index = opcode - 1, site `0x1004a9f3`).
   Table entries were read from the unpacked image.
2. Op `0x27` goes to `0x1004c590`. It multiplies the f32 payload (op word + 4) by the frame delta at `[[0x1047d158] + 0xeb0]`.
   It adds the product to the element's U offset at `+0x120` and sets bit 0 of flags `+0x17b`.
3. Op `0x28` goes to `0x1004c5bd`. It does the same for the V offset at `+0x124`, then sets bit 1 of `+0x17b` (tail `0x1004ca52`).
   Both ops continue at `0x1004b87e`, the next-op step. Each op in the list adds once, so two `0x27` ops would add twice.
4. The offsets accumulate without wrap. Other writers: a copy from the parent element at creation (`0x1004ff37`) and two setters (`0x10052a20`, `0x10052a30`).
5. Draw side (`0x1003f79e`): when `+0x17b & 3` is set, the element builds an identity matrix with `_31 = U` and `_32 = V`.
   It sets texture stage 0 TEXTURETRANSFORMFLAGS to COUNT2 and sets the TEXTURE0 transform. The unit is one texture repeat (1.0 = full texture width).
6. Frame delta writer `0x10069f90` (object `[0x1047d158]`, the same object the ops read):
   - It reads `timeGetTime` (import `0x1032a400`), stores seconds at `+0xeac` and accumulates sixtieths at `+0xeb4` (f64).
   - It first stores `ms x 0.001 x 60` at `+0xeb0`, then overwrites `+0xeb0` with the result of `0x10014cf0`.
7. `0x10014cf0` returns `[[0x10457aac] + 0x28]` when it is at least 1.0, else 1.0 (constant `0x1032a61c` = 1.0).
8. Frame pacer (the function that contains `0x10012b0b` to `0x10012e1e`, game object `[0x10457aac]`):
   - It measures the frame in sixtieths through the timer object at `+0x1c`, and waits (yield loop) until the frame reaches the divisor at `+0x30`.
   - It keeps the last four frame lengths (ring `0x10457b14`, index `0x10457b24`), averages them (x 0.25 at `0x1032ace4`) and truncates to an integer.
   - It clamps the result to at least the divisor `+0x30` and at most 20.0 (`0x1032ace0`), and stores it at `+0x28`.
   - It increments the frame counter `+0x34` (wraps to 1), then calls `0x10015510` at `0x10012e1e`.
9. `0x10015510` tail-jumps to `0x1006b270` (site `0x100155b1`). That calls `0x10069f90` (delta) at `0x1006b283`, then the effect update `0x10044540`.
   The element update `0x10044ae0` calls the interpreter once per element per frame (site `0x10044bf2`; see `docs/particle-rotator-reflection-static-research-20261202.md`).

Host interaction (non-baseline): `host/frame.c` hooks the pacer (`frame_pace`, `0x10012c98`) and wraps `0x10014cf0` (`frame_dt`).
Both return to the original code unless the player's Uncapped frame rate is active (`g_on`). The baseline launcher uses `--fps-divisor 2`
and `FFXI_FPS_LIMIT=0`, so the original pacer value reaches the ops. `FFXI_FRAMELOG` prints nothing in that mode.

## Equivalence at 30 FPS

- At a steady 30 FPS each frame is 2 sixtieths, the 4-frame average is 2.0 and `delta` = 2.0. The scroll equals a fixed 60 Hz step.
- A slower frame stream truncates: an average of 2.9 still gives 2.0. Then the clouds slow in wall time. A paired capture must hold 30 FPS.
- At 60 FPS (divisor 1) `delta` = 1.0, so the wall-clock rate is the same. The rate does not depend on the frame rate while the pacer keeps up.

## Expected drift: La Theine Plateau (zone 102)

DAT `ROM/0/115.DAT` (file 202, SHA-256 `63a7f2474ec5c0fae8eec34f2a5f5d37ef95d55b8dec33bc1e9f43f433e872e2`).
Generator tick lists (offset at body `+0x78`), read with a scratch walker of the chunk tree:

| Set (LSB weather) | Generator | Base y | Tick op `0x27` payload | Reference U rate (1/s) | Kuluu U rate today (1/s) |
| --- | --- | --- | --- | --- | --- |
| `suny` (1 Sunshine) | `cld1` | 30 | 0.0002 | 0.012 | 0.006 |
| `suny` (1 Sunshine) | `cld2` | 0 | 0.0001 | 0.006 | 0.003 |
| `clod` (2 Clouds) | `cld1` | 0 | 0.0002 | 0.012 | 0.006 |
| `clod` (2 Clouds) | `cld2` | 20 | 0.0003 | 0.018 | 0.009 |
| `fine` (0 None) | `cld1`, `cld2` | 0, 40 | none (cld1 has op `0x05` spin) | 0 | 0 |

No La Theine `suny` or `clod` canopy has op `0x28`, so V stays 0. Only `rain/cld2` has both (0.0003, 0.0002).
Selbina (`ROM/1/43.DAT`, file 348) has the same `suny` and `clod` payloads.

Both `suny` canopies draw mesh `suny` with texture `suny_a01`, 256 x 256 (the only cloud texture in `weat/suny`; the mesh itself is obfuscated, so the binding is inferred).
For `suny/cld1`: reference 0.012 x 256 = 3.07 texels/s, 30.7 texels (0.12 repeat) in 10 s. Kuluu today: 1.54 texels/s, 15.4 texels in 10 s.
For `suny/cld2`: reference 1.54 texels/s, Kuluu 0.77 texels/s. Both layers scroll toward rising U.

Screen motion depends on the canopy mesh UVs and the camera. Both clients use the same mesh, so the score is the ratio of screen shifts at a matched camera.
Predicted Kuluu/reference ratio today: 0.50. Earlier pixel pairs agree: Selbina w58 measured +12 px versus +6 px at 2 s lag
(`docs/client-local-paired-observations-w58-20261202.json`), and w3 saw faster reference decorrelation (`docs/outdoor-sky-cloud-drift-paired-observations-20261202.json`).

## Live checks for the paired run

- Reference, read only through `game_lua`: `xi.memory.read_float(xi.memory.read_uint32(0x1047D158) + 0xEB0)` expects 2.0.
  `xi.memory.read_float(xi.memory.read_uint32(0x10457AAC) + 0x28)` expects 2.0. Frame counter `+0x34` of the game object should rise by about 300 in 10 s.
- The paired step is section 16 of `docs/lock-bundle-8nbt-runsheet-20261202.md`.

## Open questions

- The `suny_a01` binding of the canopy mesh is inferred, not decoded here. The UV-unit rates do not depend on it.
- Kuluu's DAT parser keeps the last `0x27` and `0x28` payload of a tick list. The reference adds each op. No surveyed canopy has two of either op.
