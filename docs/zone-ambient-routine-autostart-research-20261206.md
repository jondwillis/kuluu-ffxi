# Zone ambient routine auto-start: reference source research (Bead kuluu-next-fk50.119, 2026-12-06)

Question: in zone 262 the reference runs `nam1`..`nam4` (`ROM9/0/9.DAT`) from zone-in and repeats them. No DAT routine starts them, and the server never names them. What starts them, when, and what drives the repeat?

Answer: the engine starts them from a data rule in the routine itself. No packet, name table, or per-zone code is involved. The rule is general and matches 1039 routines across the install.

## Evidence identity

- Reference pin `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Generated tree `build/reference-november/generated/all/`, build 2026-11-02.
- Game install `30261102_0`. `FFXiMain.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` (packed on disk).
- Unpacked image `build/reference-november/generated/images/2026-11-02/FFXiMain.unpacked.dll`, sha256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Vtables and jump tables were read from this image.
- Method: static reading of the generated C (disassembly comments) and a byte survey of the install DATs. No client was launched. Addresses are guest addresses in that build.

## Routine chunk layout (kind 7)

Offsets are from the chunk header start.

- `+0x20`: u32 offsets of section 1, section 2, and section 3, then u32 total delay.
- Stage dword: opcode = low byte, length = `(dword >> 8) & 0x1F` dwords. The u16 at stage `+4` is the stage delay. Opcode `0x00` ends a section.
- Section 2 is the effect list. Section 3 follows the section 2 end stage in the same chunk.

`nam1` at file offset `0xAEE150`: sections at `0x40`, `0x50`, `0xD0`, total `0x2BC` (700). Section 3 is `01 01 00 00 | 00 01 00 00`: one `0x01` stage, then the end stage. The section 2 stage delays sum to 700 (0+0+30+160+50+131+1+328). `nam2`..`nam4` have the same shape. `kil1`..`kil4` have an empty section 3.

The earlier findings doc said the headers carry "no loop or auto-start flag". That is not correct: the section 3 `0x01` stage is that flag.

## Observable specification

1. **Activation at load.** When the client loads a DAT, it activates each resource in three passes (flags 1, 2, 4). Pass 4 activates every kind not activated before, and kind 7 routines activate there.
2. **Loop property.** A routine is "looping" when section 3 holds a `0x01` stage, or section 2 holds a `0x52` stage.
3. **Auto-start property.** A routine auto-starts when it is looping and section 2 holds no `0xA2` stage.
4. **Auto-start action.** On activation, an auto-start routine starts one instance at once, with no caster and no target. No name is checked.
5. **Repeat.** Each tick, the instance counts down the current stage delay, scaled by the instance speed. When the stage list is done and the countdown reaches zero, the end handler runs.
6. **End handler.** It walks section 3. Any `0x01` stage restarts the same instance from the first stage. A set loop flag (from stage `0x73`) also restarts it. Otherwise the instance is marked done and destroyed on the next tick.
7. **Period and count.** The period is one pass of section 2, which is the sum of its stage delays. The count has no limit. The repeat stops only by StopRoutine (`0x5F`, for example `kil1`..`kil4`) or by resource release.
8. **Release.** Releasing the resource kills its live instances and unlinks it.
9. **Order at zone-in.** The zone model DAT load (and so the auto-start) runs before the client sets the zone root. After that, the zone root weather generators start, and then the client starts `@ini` by name.

For zone 262, rules 1 to 7 start `nam1`..`nam4` at zone model load. Each repeats every 700 delay units, without limit, until a `kil` routine stops it. The 1000-frame generator life overlaps the 700-unit period. That gives the 2 live instances per generator seen in the reference.

## Provenance (functions)

| Address | Role |
| --- | --- |
| `0x1018C970` → `0x1018CAD0` | Map load. Calls the zone DAT loader at `0x1018CB52`, then the root set `0x1018CC70` at `0x1018CB5E`. |
| `0x1017A3C0` | Zone DAT loader. Calls the DAT load wrapper `0x10072FD0`. |
| `0x10072FD0` → `0x10073430` | DAT chunk registration. Calls the pass function with flags 1, 2, 4 (`0x10073657`, `0x10073687`, `0x100736BA`) and 7 (`0x10073727`). `0x10073750` is a second walker with the same passes. |
| `0x10073A60` | Pass function. Flag 1: kinds `0x58 0x3D 0x20 0x5D 0x1B 0x18`. Flag 2: kind `0x0A` and a list of others. Flag 4: any kind whose `+0x1A` bit 3 is clear. Calls vtable slot `+0x20` at `0x10073A9D` or `0x10073B10`, then sets bit 3. |
| `0x1032D644` | Kind 7 resource vtable (written at `0x100716CB`). Slot `+0x1C` = `0x100569D0` construct, `+0x20` = `0x10056A50` activate, `+0x24` = `0x10056AA0` release. |
| `0x10056A50` | Activate. Turns the section offsets into pointers (`+0x70`, `+0x74`, `+0x78`), sets the duration `+0x7C` (`0x10056AE0`), then calls `0x10056E80`. If true, calls `0x10056B80(0, 0)` at `0x10056A92`. |
| `0x10056E50` | Loop predicate: `0x10056E10` (section 3 has `0x01`) or `0x10056DD0` (section 2 has `0x52`). |
| `0x10056E80` | Auto-start predicate: loop predicate and no `0xA2` in section 2. |
| `0x10056B80` → `0x10056CE0`, `0x100748C0` | Instance creation with null caster and target. |
| `0x10057E10` | Instance tick. Countdown at `+0x98`, stage pointer at `+0x88`, speed at `+0x9C`, frame delta at `[[0x1047D158] + 0xEB0]`. Calls `0x10057C20` when both are done. |
| `0x10057C20` | End handler. Walks section 3 (`+0x78`). A `0x01` stage, or loop flag `+0x141`, restarts with `0x100573E0(resource, 0, 0)`. Otherwise it returns true and the tick sets `+0x145`. |
| `0x10056AA0`, `0x10056EB0` | Release. Kills instances through the task list `0x1047E2F0` (task tag `0x4D730000`). |
| `0x1018BD70` | Weather object (vtable `0x1033795C`). Selects `weat/<weather>`, with fallback `suny`. It stops the old directory's routines (`0x10056EB0`) and starts the new directory's auto-start routines (`0x10056E80` → `0x10056B80`). |
| `0x1018CEB0` | Starts `@ini` (`0x696E6940`) from the zone root through map slot `+0x18`. Zone 262 has no `@ini`. |

The named start paths do not start `nam*`. They are the 0x039 handler `0x1009DD20` and the event VM opcodes `0x2D`, `0x51`, `0x54`, and `0x60` sub-byte 2. All search the zone root through map slots `+0x18`, `+0x1C`, `+0x20` (`0x1018CD40`, `0x1018CD90`, `0x1018CDE0`). Zone 262's event DAT does not name `nam*`.

## Generality survey

A throwaway scan (not in Git) of every DAT in `30261102_0` applied rules 2 and 3 to all kind 7 chunks.

- 1058 looping routines in 140 files. 1039 of them auto-start. 19 are blocked by `0xA2` (for example `ROM/222/82.DAT m_ev/suzu/*`).
- `ROM9/0/9.DAT` matches exactly `f_en/effe/sea0/nam1`..`nam4`, each 700. No other routine in that file matches.
- Other zones show the same pattern: sea loops (`f_ya/effe/umi0/umi1..3`, 1800), bird and insect flights under `mode/` (`0x52` form), crystal glows (`crys/nen1`, 566), and weather birds under `weat/<weather>/`.

So the rule is general data, not a zone 262 special case.

## Kuluu gap

- `ffxi-dat/src/scheduler.rs` stops at the first `0x00` stage, so it never reads section 3. It treats `0x01` as a no-op marker.
- Kuluu starts zone routines only from s2c 0x039 (`ViewerEvent::ZoneRoutineStarted`). Nothing runs at zone model load.
- Implementation needs: parse section 3; compute the loop and auto-start properties; start auto-start routines at zone DAT load; restart at the end of each pass; stop on `0x5F` and on zone unload.

## Open items

- **Weather directories.** Pass 4 may also activate `weat/<weather>/` routines at load, or the weather object may own them alone. The source read did not settle this. It does not affect `nam*`, which sit under `effe/`.
- **Delay unit.** The tick subtracts the frame delta at `[[0x1047D158] + 0xEB0]`. The wall time of 700 units follows Kuluu's existing routine delay unit. Confirm it with the trace below.

## Live-trace check

Use this if a paired trial must confirm the spec.

- Break at `0x10056A92` (the auto-start call in `0x10056A50`). Log the 4-byte routine name at the resource chunk name, the return address of `0x10056A50`, and the frame counter. Expect `nam1`..`nam4` once each during the zone 262 model load.
- Break at `0x10057C5C` (the restart call to `0x100573E0` in `0x10057C20`). Log the routine name and the frame counter. Expect a restart every 700 delay units for each `nam` routine.
- Break at `0x10056EB0` at zone-out. Expect the `nam` instances to end there. For `kil*`, break at the stage `0x5F` handler instead (not located in this read).
