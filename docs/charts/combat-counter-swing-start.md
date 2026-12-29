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
- Kuluu counts `F/2 + 1` or `F/2 + 2`.

## Kuluu frames that the code accounts for

- The `0x2B` of `dada` is inlined at `F` and runs on time.
- `fire_hit_reaction` starts `cnt0` after the clock step of that update (`scheduler_runtime.rs`).
  `tick_active_schedulers` first runs it in the next update: one update lost.
- `dispatch_counter_swing_stages` starts `cni0` after the clock step again: one more update lost.
- A runtime start gets no birth units. `CALL_BIRTH_TICKS` applies only to inlined calls (`routine_timeline.rs`).

These two updates give `F/2 + 1`. Without them, Kuluu would give `F/2 - 1`.

## Unknowns

- One or two updates between `F/2 - 1` and the reference's `F/2 - 2`, or Kuluu's `F/2 + 2`, have no located cause.
- Which units the walker charges for the skipped blocks of `dam0`. The `0x64`, `0x67`, `0x69` and `0x6B` handlers were not read.
- How a routine task gets its second birth update. The task insert read (`0x10075120`) puts it before the current task.
- Whether a routine that packet processing starts also gets two updates in its first frame.
- The delays of the sword motion file's `cnt0` and `cni0`.
