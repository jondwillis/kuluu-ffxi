# Start of the counter and retaliation swing

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
DAT values are from install 30261102_0. Bead: kuluu-next-haqjw.

## Chain and authored delays

Units are routine frames of 1/60 s. The player routines were read from `ROM/108/112.DAT`, which is not the sword motion file.

| Link | File | Delay before the next link |
| --- | --- | --- |
| mob `ati0`, `ati1`, `ati2` call `dada` | `ROM/172/69.DAT` (model 268) | 32, 30, 26 |
| `dada`: `atpr`, then `crtl`, `0x2B`, `dam0` | `ROM/0/0.DAT` | 4 |
| `dam0` links `cnt0` (`0x09`) on its taken branch | `ROM/0/0.DAT` | 21 as a flat sum of all blocks |
| `cnt0`: counter stage `0x5C` | player | 0 |
| `cni0`: motion stage `0x05` | player | 0 |

## Rule

- Stages `0x03`, `0x09` and `0x5C` start a routine through `0x10056BB0`. It calls `0x100748C0`.
- `0x100748C0` runs slot `0x20` of the routine task vtable (`0x1032C860`). That slot is the walker `0x10057E10`.
- So a started routine runs its first update inside the start call, with the full frame time.
- The walker adds a delay before it runs a stage and waits after the stage. A negative balance carries into later delays.
- The recorded observation gives a called child 4 units in its birth frame
  (`docs/melee-0x2b-frame-after-call-implement-ad37-w35-20261216.json`).

## Measured

Both clients at 30 FPS. One update is 2 units. `F` is the `dada` delay of the mob's clip.
The counts are updates from the first sample of the mob's clip to the first sample of the player's swing.
Source: `artifacts/implement-2d89/s68/counter-number/swing-*.json` (stage 68).

| Mob routine | `F` | Reference | Kuluu |
| --- | --- | --- | --- |
| `ati0` | 32 | 14, 14 | 17 |
| `ati1` | 30 | 13 | 16, 17 |
| `ati2` | 26 | 11, 11 | 15 |

- The reference count is `F/2 - 2` in every round.
- So the reference runs the whole chain after `dada` in no update. The 21 flat units of `dam0` are not charged.
- Kuluu counted `F/2 + 1` or `F/2 + 2` before the change below.

## Live trace of the reference

One counter round set, mob model 268, 30 FPS (`artifacts/implement-2d89/s68/counter-number/chain-*`).

- A frame here is the listener's frame number. The listener stamps a packet with the frame before the update that routines start in
  (`scripts/reference_routine_trace.py`).
- `0x028` is stamped 107. `ati0` is first seen in frame 108 with elapsed 4, and the mob's clip starts there. Then it gains 2 a frame.
- In frame 122 `ati0` passes its `dada` delay. `dada`, `cnt0` and `cni0` are all first seen in that frame, with elapsed 6, 4 and 2.
  The player's swing clip starts then.
- All rounds agree: `ati?` to `dada` takes 14, 13 and 11 frames for `F` = 32, 30, 26, which is `(F - 4) / 2`.
- First-seen elapsed: `atk0` 2; `ati0`, `ati1`, `ati2`, `vatk`, `aloc` 4; `hwat` 2 or 4; `dada` 6; `damg` 6 or 4;
  `cnt0`, `dcnt` 4; `cni0`, `damv`, `vdam`, `hit1` 2.

## Kuluu before the change

- The swing routine got one update (2 ticks) in its first frame, not 4. It was one update late.
- `fire_hit_reaction` started `cnt0` after the clock step, and `cnt0` first ran in the next update.
- The counter stage started `cni0` after the clock step again, so one more update was lost.
- Result: `F/2 + 1`, as measured.

## Kuluu rules

Not compiled or compared live yet.

- `SWING_BIRTH_TICKS` (2) moves the stages of a melee swing routine earlier, so it has 4 ticks after its first update.
  The voice routine `atk0` keeps its frames. Inlined calls keep `CALL_BIRTH_TICKS`.
- A routine that the damage callback or the counter stage starts runs its first tick in that update
  (`ActiveScheduler::ticking_this_update`). It gets no birth ticks.
- The damage callback and the target routine steps now run before the particle, sound and motion steps.
- The `0x2B` of a swing then runs `F/2 - 2` updates after the swing starts: 14, 13, 11.
- The recorded packet counts for the Forest Hare are 15, 14, 12
  (`docs/melee-0x2b-frame-after-call-implement-ad37-w35-20261216.json`).
  They count from the packet stamp, which is one frame before the routines start. So they are also 14, 13, 11 updates after the start.

## Melee hit spark (stage 69, `artifacts/implement-2d89/s69/counter-number/melee*`)

- In the reference `dada`, `damg`, `chit` and `hit1` are first seen in one frame.
- In Kuluu, on its own clock, `chit` started one update after `dada`, because a target link waited for the next update.
  A target link now runs its first tick in the update of its stage. Not compiled or compared live yet.
- A counter has two links in a row: `dcnt` to `damg` to `chit` (ROM/0/0.DAT). Two link passes run in one update.
- The monster's `dada` is already on the reference's update: 14, 13 and 11 after its swing starts.
- The player's `dada` is one update late: 16 and 14 against 15 and 13 (`ati0`, `ati1`).

## Waits after a call

Stage 69 records. `wait` is the balance left after the stage that follows a call. Authored delays are from ROM/32/21.DAT.

| Call | Authored delay | Reference `wait` |
| --- | --- | --- |
| `ati0` to `skaz` (`0x57`) | 4 | 2 |
| `ati1` to `skaz` (`0x57`) | 6 | 4 |
| `cni0` to `skaz` (`0x57`) | 8 | 6 |
| `cni0` to `dcnt` (`0x03`) | 58 | 56 |
| `ati?` to `dada` (`0x03`) | 42 to 62 | 12 less |

- In each case the caller's elapsed also gains 2 more than the frames give.
- So each of these calls takes one update from the caller. `dada` comes at 15 and 13, `dcnt` at 18 after `cni0`.
  Kuluu reads 16, 14 and about 19.
- ROM/32/15.DAT has the same `ati0` and `ati1`, but a `cni0` with 6 and 46. The records fit ROM/32/21.DAT.
- The walker (`0x10057E10`) changes a wait only by the frame step, a stage delay and its own deficit.
  The `0x57` and `0x03` handlers start the child through `0x10056BB0` and `0x100748C0`. Neither writes the caller's wait.
- The code read does not give the mechanism.

## Which starts are charged

Records: `artifacts/implement-2d89/s69/call-charge/` (swings, counters, `effects/`). Fit: `artifacts/implement-2d89-w250/charge/`.

A routine's elapsed gains one step, plus one step for each routine it starts that places a generator (`0x02`) or a sound
(`0x0A`) in that frame, itself or through a routine that it starts. A start through `0x2B` counts when the reaction places one.

| Frames | With a call | Fit | No call | Fit |
| --- | --- | --- | --- | --- |
| After a task's first | 84 | 77 | 4335 | 4331 |
| A task's first | 289 | 123 | 166 | 109 |

- After the first frame, the 7 call misses start through a routine that the records do not list (a critical swing, roll switches).
  The 4 other misses are tasks that end or loop.
- The first frame does not fit. `CALL_BIRTH_TICKS` and `SWING_BIRTH_TICKS` stay, and a call inside them is not charged.
- Fighter's Roll (`effects/roll.jsonl`): `xc01`, `yc01` and `sub0` start on the frames that the charge gives for 16, 154 and 218.
- The task creation code that walks the caller a second time was not found. The `0x0A` handler and the task inserts
  (`0x10075060`, `0x10074e60`) move the manager's saved next, so a new task runs once in the same pass.

## Kuluu rule for a charged start

Not compiled or compared live yet.

- The flatten charges a `0x03` or `0x57` start after the caller's first update when `creates_in_first_update` is true.
- A called routine spends its first update in the call frame. So its own starts are charged from tick 5 of its delays.
  In `effects/roll.jsonl` `sub0` (`d_01`) starts a routine at tick 5 and gains 2, then 4.
- The passes of a target block pay it too. The second Circle Blade `hit1` follows the first by 34 ms at an authored 58 ms
  (`docs/parity-scorecard/effects.json`, the 0.7 row of kuluu-next-lzfe9).
- The charge comes out of the caller's next waits, as a walker deficit does.
- A call under a branch of its own routine is not charged, because the flatten cannot tell which case of a switch runs.
  A routine that runs whole under its caller's branch charges its own starts.
- Not covered in the flatten: `0x09` links, blocking links, and a start whose only object is behind `0x2B`.
  So the `dada` start does not shorten the end of `ati?`.

The task graph (`RoutineTasks`: spell and item finishes, and model routines) has the same charge:

- A `0x03` or `0x57` start costs the caller 2 ticks when its authored frame is after tick 4 (`CALL_BIRTH_TICKS`).
- A child that runs `0x2B` in its first update counts, because the reaction places the generator. The graph cannot see which reaction runs.
  Without this, neither `mdam` start in `effects/cure4.jsonl` (`tgt0`) and `effects/fire4.jsonl` (`main`) is charged.
  Fire IV's `proc` start in the same records places nothing and is not charged.
- Not compiled or compared live yet.
- A graph has no control-flow routines, so it has no branch-held start.
- Not covered: `0x09` and blocking links. A resisted or missed spell, whose reaction can place nothing, is not measured.

Updates earlier at the visible stages of one target, from the DAT files (authored clock):

| Spell file | Updates earlier |
| --- | --- |
| Cure IV (`ROM/10/12`) | 0; only the END of `tgt0`, by 1 |
| Fire IV (`ROM/11/20`) | 1, from the stages after the `mdam` start |
| Curaga (`ROM/10/15`) | `tgt0` stages and `mdam`: 2 |
| Protectra (`ROM/11/5`) | 0; only the target loop and END stages, by 1 |

Updates earlier at each visible stage under this rule, from the DAT files:

| Routine line | Updates earlier |
| --- | --- |
| Player `ati0`, `ati1`: `dada` and after | 1 |
| Player `cni0`: `dcnt` and after | 1 |
| Model 268 `ati0`, `ati1`, `ati2` | 0 |
| Fighter's Roll (`ROM/164/55`): `xc01`, `yc01`, `sub0` and `trg0` | 0, 1, 2, 2 |
| Elvaan motion row (`ROM/192/98`): `c2c0`, `c3c0`, `c4c0`, `t4t0` lines | at most 1, 3, 3, 1 |
| Ground ring (`ROM/369/5`): `main`, `cst2`, `tgt1` lines | at most 2, 1, 2 |

The last two lines also count calls that a branch may guard.

## Not measured

- Item, ability, event, NPC turn and death starts.
- The swing speed 0.7 of a multi-swing round, and other frame rates than 30 FPS.

## Unknowns

- Which units the walker charges for the skipped blocks of `dam0`. The `0x64`, `0x67`, `0x69` and `0x6B` handlers were not read.
- How a routine task gets its second birth update. The task insert read (`0x10075120`) puts it before the current task.
- The delays of the sword motion file's `cnt0` and `cni0`.
