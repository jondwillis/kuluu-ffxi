# Thin-Bead static research 2 (survey-8d0c-w88, 2026-12-08)

Static research only. No client was launched.
Identities: reference pin `4cb22de`, game build `30261102_0`, image `FFXiMain.unpacked.dll` (base `0x10000000`).
Recomp citations name functions and addresses in `reference/xi-on-anything/generated/all/funcs_NNN.c`. This doc describes behavior; it copies no recomp code.
DAT layouts below are interoperability contracts, with their provenance. Each Bead carries the full note.

| Bead | Result | Reason class |
| --- | --- | --- |
| `kuluu-next-yxn4.103` | Settled statically: arrival event 202, camera routine `s000`; event id wants one packet-tap check | needs-fix |
| `kuluu-next-nxel` | Settled: loop byte source and clip selection | needs-fix |
| `kuluu-next-dwfc.5.7.1` | Route: no capture in the repo; trial written | needs-fix |
| `kuluu-next-ch1f` | Rule refined; residual candidates named; trial written | needs-fix |
| `kuluu-next-1wdz` | Settled: `@tl0`/`@tr0` are routines that play clip `wlk0` | needs-fix |

## yxn4.103: Selbina ferry arrival camera

Selbina event DAT `ROM/21/57.DAT`, zone block (actor `0x7ffffff0`):

- Events 220 and 221 hold only an end byte.
- Events 201 and 203 set the player position (`0x47`), wait, release the camera (`0x46 00`) and end. They have no camera path.
- Events 200 and 204 are the boarding scenes. Event 200 plays routine `s010` (cameras `c101`, `c105`, `c103`, `c104`).
- Event 202 is the arrival scene. It locks the camera (`0x46 01`) and fades in (`0x45` key `fdi2`, file 30904). It plays routine `s000` from file 30852 (`ROM/62/100.DAT`), waits 900 ticks, then releases the camera (`0x46 00`).
- The `0x45` file id is 30704 plus the work value (`f_100b44c0`, see `docs/archanne-event-10007-static-research-20261202.md`). Work values: 200 for `fdi2`, 148 for `s000`.

Opcode `0x46` (`f_100b6440`, jump table `0x100b6674`) has no camera operands in these events:

- Case 0 restores the default chase camera and sets the player-camera flag `0x10352220`.
- Case 1 clears that flag, so scheduler camera stages own the view.
- Case 2 is a width-4 query. Case 3 is the latched player-relative offset (width 8).

Routine `s000` (900 ticks in all) has two camera stages (scheduler stage `0x04`):

| Stage | Ticks | Position path | Target path |
| --- | --- | --- | --- |
| `c001` | 600 (10 s) | (-59.400, -3.824, -114.197) to (38.099, -3.824, -117.620) | (-57.723, -3.667, -66.674) to (38.555, -3.667, -70.072) |
| `c002` | 300 (5 s) | (38.099, -3.824, -117.620) to (38.098, -26.325, -117.617) | (38.555, -3.667, -70.072) to (16.115, -10.745, -77.655) |

- Both chunks are kind `0x06`, world space (attach word 0), smoothing type 4, focal length 350 at every point. The layout follows `ffxi-dat/src/camera.rs`; its field names come from unverified `research/XIClient`.
- Height path: the camera holds Y = -3.824 for 10 s, then cranes up 22.5 units in 5 s. FFXI Y points down.
- The first shot is about 1.7 above the deck patch (Y -2.1) and 4.8 above the dock floor (Y 1.0). It stands about 45-50 south of the dock and looks north.
- `c001` lasts 600 ticks, the same as the ship's docking leg `pat2` (w84). The reference "low shot from the water beside the moving hull" matches `c001`.
- Remaining check: a packet tap at the next arrival should show s2c `0x032`/`0x034` event 202.

## nxel: action-finish clip loop count

Clip selection for s2c `0x028`:

- `f_100a9230` maps `cmd_no` 3, 14 and 15 to categories 0, 1 and 2.
- `f_100d25e0` adds the animation id (u16 at action record `+0x0e`) to a race-indexed base table.
- Category 1 uses base table `0x103604f4`.
- Category 0 uses `0x103604bc` below animation 256, and `0x10360484` (minus 256) at 256 and above.
- Category 2 uses u32 table `0x1036052c`.
- Elvaan male: `cmd_no` 14 animation 20 is file 58829 (`ROM/192/98.DAT`); `cmd_no` 3 animation 271 is file 61562 (`ROM/80/31.DAT`).

Scheduler stage op `0x05` (play clip), as the reference reads it (`f_10057fb0`, case `0x1005cb23`):

| Offset | Field |
| --- | --- |
| `+0x08` | Clip name, 4 chars. A trailing `?` selects the slot variant (`e20?` gives `e200` or `e201`). |
| `+0x10` | Float, passed through |
| `+0x18` | u16 transition in (frames) |
| `+0x1c` | u16 transition out (frames) |
| `+0x1e` | Loop count: byte AND `0x7F` |
| `+0x1f` | High nibble: clip mode. 1 = first half, 2 = second half, 0 = whole |

- First half ends at (frames + 1) / 2 - 1. Second half starts at (frames + 1) / 2.
- The loop byte reaches the clip node `+0x2C` through `f_1001ad00` (store at `0x1001ADBE`).
- DAT values: `e20?` loop byte `0x81` (loop 1); `e22?` loop 1; `ma0?` loop 2. They match `docs/motion-trace-paired-observations-20261204-w33.json`.
- Kuluu difference (needs-fix): `ffxi-dat/src/scheduler.rs` reads offset 30 as a u16. That gives 129 for `e20?` and mixes the mode nibble into half-clip stages.
- The meaning of bit 7 of the loop byte is unknown. The reference masks it out.

## dwfc.5.7.1: airborne position set in Yahse

No packet capture of this case is in the repo. The Bead carries the trial:

- Start in zone 230 and set position into zone 260. Then set position again inside 260.
- Tap s2c `0x00A`, `0x065` and `0x05B` on both clients and sample player Y for 15 s.
- Same packets with a reference fall means Kuluu needs a floor-follow rule after a position set.

## ch1f: party battle music latency

Additions to the w84 rule:

- `0x10037350` returns early for the current track. Otherwise it sets the current track at once and ends the previous BGM task.
- State 2 counts down from 4 until negative: 5 updates, not 4.
- State 3 builds the path `music%3.3u.bgw` and probes it with a synchronous file open. It then queues the stream start to the sound thread.
- The `[sound] open` log line marks that probe. Stream open and prebuffer time are not inside the measured gap.
- Prediction at 30 fps: about 1.2 s from the selector change to the probe.

Candidates for the 0.6-0.8 s residual:

1. Frame rate: in baseline 30 FPS pacing, `frame_dt` is a 4-frame average truncated to whole sixtieths (`host/frame.c`). Below 30 fps the 1.0 s fade wait stretches.
2. Command latency: the w17 move times are GM command times, not the time the client applied the move.
3. Claim flag latency: the 45 yd test needs the mob's entity update after the move.

The trial on the Bead times the applied move from a packet tap and records the reference frame rate.

## 1wdz: turn-in-place routines

- `@tl0` and `@tr0` are scheduler routines in the `turn` directory of model 2712 (`ROM9/1/112.DAT`, file 53007).
- `@tl0` plays `wlk?` first half, loop 1, transition in 30, then `idl?`. `@tr0` plays `wlk?` second half, loop 1, then `idl?`.
- The selector is `f_1008af60`. It runs from the heading update `f_1008cd90` when the actor class and state gates pass.
- Headings use 4096 units per turn. In s2c `0x00E` direction bytes (256 per turn):

| (new - old) mod 256 | Routine |
| --- | --- |
| 0-32 or 224-255 | None |
| 33-128 | `@tr0` (second half) |
| 129-223 | `@tl0` (first half) |

- Three w33 turns and the no-turn case match. The 192 to 0 turn was logged as whole, but the rule gives second half. A re-trial that logs the clip start frame settles it.
