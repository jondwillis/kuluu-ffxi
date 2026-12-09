# Thin-Bead static research (survey-8d0c-w84, 2026-12-08)

Static research only. No client was launched.
Identities: reference pin `4cb22de`, game build `30261102_0`, image `FFXiMain.unpacked.dll` (base `0x10000000`).
Recomp citations name functions and addresses in `reference/xi-on-anything/generated/all/funcs_NNN.c`. This doc describes behavior; it copies no recomp code.
Each Bead carries the full note. This doc keeps the durable rules.

| Bead | Result | Reason class |
| --- | --- | --- |
| `kuluu-next-dwfc.5.21` | Settled: copy source found | needs-fix |
| `kuluu-next-ch1f` | Rule found; 0.7-0.9 s residual needs a trial | needs-fix |
| `kuluu-next-ucg3.23` | Settled | needs-fix |
| `kuluu-next-yxn4.103` | Route; the spline contract was wrong | needs-fix |
| `kuluu-next-f6s0.27.6.2` | Settled | needs-fix |
| `kuluu-next-zdd.23.5.11` | Settled | needs-fix |

## dwfc.5.21: Shell hexagram copies

Shell uses spell animation 48, file 2848 (`ROM/10/56.DAT`).

- Scheduler `tgt0` starts `mah1` at frame 0, then `yur1`, `tam2` and `mah3` at frame 2.
- `mah3`, `tam2` and `yur1` are three parent emitters of mesh `maho`. They share keyframes `m3rz` and `m3sx`. Their start Z rotations are -3.1415, -2.792 and -2.094 rad.
- Each parent has a sec2 op `0x6A` that names a child: `mah3` to `mah2`, `tam2` to `tam1`, `yur1` to `yur0`.
- Each child has a sec2 op `0x4F` that names point list `s1pt` (kind `0x3E`, count 2, points (0,-1,0) and (0,+1,0)).

Reference rule (sec2 switch at `0x1004e924`, jump table `0x1005247c`, `funcs_005.c`):

- Ops `0x4E` and `0x4F` share handler `0x1004eaba`. `0x4E` takes a random point index. `0x4F` takes the generator's emitted-particle count modulo the point count.
- The sec2 `0x01` initializer increments that count (generator `+0x9c`) first, so the first particle takes index 1.
- The handler adds the point to the new particle's local position. If bit 0 of op byte `+0xC` is set, it transforms the point by a view matrix first. Shell's ops have the bit clear.
- Generators with flag `0x20000000` take another branch (`0x1004ec2c`).
- Op `0x6A` (handler `0x1004ee4a`, shared with `0x44` and `0x53`) creates the named child generator for each parent particle and links it to that particle.

Effect: each rotating parent carries a child that sits 1 unit off centre along the parent's local Y. The result is three copies plus the `mah1` base.
Kuluu parses `0x4E`/`0x4F` but `particle_sim.rs` does not apply the offset, so the children stack on the parent origin.

## ch1f: party battle music delay

There is no poll and no debounce. The selector runs every frame.

- The main update `f_10096640` clears flag `0x10481c9c`. Its actor walk (`0x1008e9a0`, then `0x1008db40`) sets the flag for a party-claimed mob within 45 yd. It then calls selector `f_10093e50`.
- Slots: 3 if the flag is set or the player is engaged in a party; 2 if engaged solo; else 0 by day (06-17) and 1 by night.
- A track change calls `0x10037350` with fade-out 60. A return to the field slot after slot 2, 3 or 7 also uses fade-in 60.
- The BGM task (update `0x10037400`) fades out over 60 `frame_dt` ticks (1.0 s), holds 4 frames, stops the old stream, opens the new track, then ramps the volume.

Predicted delay from flag to file open is 1.07-1.13 s. The observed delay is 1.8-2.0 s.
Settling trial: an instant GM `!pos` across 45 yd with `FFXI_SOUND_LOG` and the volume-log patch. Compare the first fade line and the `open` line with the move time.

## ucg3.23: range separator glyph

Item 15545 (`ROM/118/109.DAT`, block `0x19E7400`, stride `0x1400`, bytes rotated right by 5) uses separator bytes `0x81 0x60` at file offsets `0x19E74F9`, `0x19E7503` and `0x19E750C`.
This is one Shift-JIS character, two cells wide: U+FF5E in CP932, U+301C in JIS X 0208.
Kuluu `item_dat.rs` `decode_text` reads single bytes and yields U+0081 plus U+0060.
The same pair is common in `ROM/118/108.DAT` and `ROM/286/73.DAT`, so the fix must decode Shift-JIS pairs in general.

## yxn4.103: ferry arrival camera

The `0x3E` chunks hold ship paths, not a camera path.

- Transport DAT 31008 (`ROM/62/117.DAT`) holds `path` (7 points), `pat1` (7 points) and `pat2` (2 points). All points have local height 0.
- `pat2` is the docking leg (9.295, 0, -100) to (9.295, 0, -69.775). Schedulers `seq0` and `seq1` move the hull with stage `0x27`.
- Neither that DAT nor the Selbina zone DAT (file 348, `ROM/1/43.DAT`) has a kind `0x06` camera chunk. The zone DAT's only `0x3E` chunk is the seagull path `line`.
- The Selbina event DAT `ROM/21/57.DAT` zone block (actor `0x7ffffff0`) carries events 200-204, 220 and 221. The arrival event is among them. Its camera comes from event-VM camera ops (`0x46` family).

Route: pin the arrival event id and trace its `0x46` operands. Or run the reference with `FFXI_MOTIONLOG` (camera row) and a packet tap through the arrival.

## f6s0.27.6.2: Chocobet ticket detail line (exdata contract)

The item detail build `0x1013eb90` (`funcs_022.c`) handles item DAT type 17 (items 2479 and 2481) at case `0x1013f107`.
In the table, dword0 is bytes 0-3 LE and dword1 is bytes 4-7 LE.

| Field | Bits | Shown as |
| --- | --- | --- |
| race number | dword0 bits 0-17 | as is |
| grade | dword0 bits 18-23 | name from file 55688 (`ROM/187/69.DAT`) |
| left | dword0 bits 24-27 | value + 1 |
| right | dword0 bits 28-31 | value + 1 |
| quills | dword1 bits 0-9 | as is |

Item 2479 uses format `%d-%d(%d):%s(%d)` (left-right(quills):grade(race)). Item 2481 uses `%s(%d)`. A common tail wraps the line in `<...>`.
Sample `0x103E410C` with quills 1 gives `<1-2(1):C4 Chocobo Race(147724)>`, which matches the reference.

## zdd.23.5.11: c2s 0x096 material order and HashNo

Builder `0x100e41a0` (`funcs_014.c`) calls `0x100e4240` before send.

- Sort: for slot i from n-1 down to 1, the candidate starts as slot i. Slot j (j < i, in ascending order) replaces it only if its ItemNo is strictly greater. The candidate swaps with slot i; ItemNo (`+0x0A`) and TableNo (`+0x1A`) move together. The result is ascending, but equal ids do not keep grid order.
- HashNo at `+4` = ((count+5) * (ItemNo[0]+7) * (crystal'+3)) mod 127. ItemNo[0] is the first id after the sort.
- crystal' maps the crystal id: subtract `0x96A` for `0x196A..0x1971`, subtract `0x8E` for `0x108E..0x1095`, and keep any other id unchanged.
- Both samples in `docs/synthesis-order-impl-syn-w25-20261205.json` match: tea 42,43,44 and skin 47,46,45, with HashNo `0x42` and `0x0C`.

Kuluu `build_subpacket_combine_ask` keeps the given order and writes HashNo 0.
