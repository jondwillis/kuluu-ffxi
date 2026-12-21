# s2c 0x030 synthesis element effect (static research, 2026-12-21)

Bead: kuluu-next-zdd.23.5.2. Actor: implement-3471-w198.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- The generated C is evidence only. Kuluu holds no copy of it.
- Paired observation of the visible result: `docs/november-field-survey-20261120.json`, scenario of kuluu-next-zdd.23.5.1.

## Layout

The packet is 16 bytes: the 4-byte sub-packet header and a 12-byte body.

| Body offset | Type | Field | Meaning |
| --- | --- | --- | --- |
| 0 | u32 | UniqueNo | Server id of the crafter |
| 4 | u16 | ActIndex | Entity-table index |
| 6 | i16 | EffectNum | Element: 0x10 Water, 0x11 Wind, 0x12 Fire, 0x13 Earth, 0x14 Lightning, 0x15 Ice, 0x16 Light, 0x17 Dark |
| 8 | i8 | Type | Result the server chose: 0 failure, 1 NQ, 2 HQ1, 3 and 4 higher HQ |
| 9 | i8 | Status | Animation byte of the crafter (44 for synth) |
| 10 | u16 | Timer | Frames; LSB sends 0 |

Pinned against the LSB header by `ffxi-proto/build.rs` (`s2c_layout::effect`). LSB sends it to the crafter and the players in range from `startSynth`, with the result code as `Type` and the crafter's `animation` as `Status`.

## Reference behavior

Handler `f_1009f990` (funcs_010.c). It checks the index against the entity table, requires the table slot's server id to equal UniqueNo, calls `f_1009f430`, and writes Status into the actor's animation field (+0x16c) unless actor bit 1 at +0x120 is set. `f_1009f430` stores the Timer, UniqueNo, EffectNum and Type on the actor (+0x152, +0x154, +0x158, +0x15b), sets stage byte +0x15a to 0 and sets bit 28 of +0x128.

The per-frame routine (funcs_010.c around 0x1009f4b0) runs while that bit is set. The effect file id is `0x1330 + EffectNum` below 100, else `EffectNum - 0x235b`. This is the file that s2c 0x03A type 1 loads. Stages, by jump table at 0x1009f78c:

| Stage | Action |
| --- | --- |
| 0 | Start the model's routine `res0` on the crafter. Next stage 10. |
| 10 | Wait until `res0` ends. Next stage 11. |
| 11 | Start routine `frst` of the effect file on the crafter. Next stage 1. |
| 1 | While `frst` runs: if the animation byte (+0x16c or +0x170) is 44, wait; with Timer above 0, count it down and stop `frst` at zero. If the byte is not 44, stop `frst`, start `stcr` of the file and the model's `res2`, go to stage 4. When `frst` has ended, start the end routine from the table below, set the timer to 0, go to stage 2. |
| 2 | Wait until the end routine ends. Start the model's `res2`. Next stage 3. |
| 3, 4 | Clear bit 28. |

End routine table at VA 0x1035c6e0, indexed by Type: 0 `ednn`, 1 `edmm`, 2 `edxx`. Type 3 and above has no name; the lookup finds nothing.

## Effect file content (file 4929, ROM/16/57.DAT, Wind)

Routines `main`, `stcr`, `frst`, `strt`, `loop`, `ednn`, `edmm`, `edxx`, `s000`. `frst` is 630 frames: a `ri0?` motion at frame 0 for 30 frames, then `strt` (160 frames) and five `loop` passes (90 frames each; particles `po00`, `kem0`, `uzu1`, `tub0`, sound 1041). `stcr` stops `frst`, `strt` and `loop` and stops the generators. `ednn` is 124 frames, `edmm` 99 and `edxx` 134. File 4930 is Fire. The model's `res0` (hm_s, 145 frames) plays `rx0?` then `rx1?`; `res2` plays `rx2?`.

## Kuluu implementation

- `ffxi_proto::decode::SynthesisEffect` decodes the body. `AgentEvent::SynthesisEffectStart` becomes `ViewerEvent::SynthesisEffectStarted` (protocol 162).
- `SynthesisEffectPlugin` (`kuluu-render-effects/src/scheduler_runtime/synthesis.rs`) runs the stages above through the shared routine cache. The kneel pose comes from animation byte 44, which `observed_rest_kind` maps to the kneel rest pose.
- The machine ends when the actor is no longer tracked, so a zone change and a disconnect clear it. A result clears the animation byte, which stops `frst` through `stcr`. An interruption does the same.

Not implemented: the Timer countdown (LSB sends 0), the actor bit gates, and the start-time gates of `f_1009f4b0` (+0x1bc and the model checks). Kuluu does not run the model's `res0` and `res2` routines; the rest pose plays `rx0?`, `rx1?` and `rx2?`, and the machine waits `res0`'s length before `frst`.
