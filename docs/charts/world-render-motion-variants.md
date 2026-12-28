# World render: motion file rewrites and model variant clips

Static chart, 2026-12-27. Baseline game build `30261102_0`. No client was run.

## Motion file rewrite pose

Question: what does the client write into affected clips at load, how does pose code read it, and which joints change?

### Preparation (0x10019730, once per clip)

Neither branch writes a translation value. The file is chosen by the loader file id (0x10074290).

Scale branch, files 49442, 49449, 50189:

- Each joint scale value equal to 10.5 is replaced with -5.5.
- In these three files the only hits are joint 1, all three axes, constant, in `idl0` and `iwa0`.
- Keyed channels are rewritten except for their last key. These three files have no keyed 10.5.

Marker branch, NPC models 8-15 and 436-443 (files 1308-1315, 1736-1743) and models 8-15 of the second bank (39283-39290):

- It applies to clips whose name ends `l1`, `m1` or `p1`.
- A joint qualifies when its x, y, z rotation is zero and every keyed translation channel is zero.
- Constant translation values are not tested.
- A constant x, y or z rotation must be 0. A keyed rotation or translation channel is read up to, not including, its last key.
- The client sets the top bit of the joint's x translation channel offset word.

### How the pose code reads the marker

A clip plays in the layer given by its fourth name character, so `idl1` is layer 1 (0x100CD540).
Layers 4 to 0 are evaluated in that order, and the first clip to claim a joint locks out lower layers.
Layers 5 and 6 are blended over that result (0x1001A420).

The replacing evaluator (0x10019B30) treats a marked joint by layer:

- Layer 0: the marker is stripped. The clip's translation applies as usual.
- Layers 1 to 4: the joint is not claimed. A lower layer then supplies rotation, translation and scale together.
- Layers 1 to 4 with no lower claim: translation stays zero, with the marked clip's rotation and scale.
- Layers 5 and 6: the joint is not blended, so it keeps the base pose.

The clip's translation is therefore skipped, not held or scaled.
The cross-fade evaluator (0x10019EE0), used for a later clip in the same layer, ignores the marker.

### Which joints change on screen

A joint whose rotation channel words already carry the top bit in the DAT is declined before the marker is read (same function).
The marker changes only marked joints without that bit:

| Files (first bank) | Clips | Joints the marker changes |
|---|---|---|
| 1308 | `dbm1`, `dfm1` | 2, 4-7, 9-12 |
| 1309, 1310, 1313-1315 | `dbm1`, `dfm1` | 2, 7, 12 |
| 1311 | `dbm1` / `dfm1` | 4, 6, 12, 14 / 3, 8, 10, 12, 14 |
| 1312 | `dbm1`, `dfm1` | 2, 5, 7 |
| 1312 | `idl1`, `btl1`, `stp1` | 8 |

The 1736-1743 and 39283-39290 files follow the same per-model pattern.
On 1312 (model 12) joint 8 is zero in `idl1`; `idl0` moves it 0.05 to 0.32 on the third axis.
So the idle keeps that motion. Without the marker the joint would sit at zero offset.

Scale joints: joint 1 of the three rock-throw files is drawn at -5.5, not 10.5.

### Unknowns

- The layer at which a routine requests `dbm1` and `dfm1`: the digit (below 5) or 5/6.
- How the skeleton composes scale: whether child joints inherit -5.5, and the on-screen size and facing.
- Which clip holds layer 0 during a hit reaction.
- That the loader file id is always the clip's own file (one loader, 0x10072A70, was followed).

## Actor model variant two clips

Question: what sets model variant 2, for which models, and which clip serves idle, second idle, walk and run?

### What sets the variant (0x10087DC0)

The variant is two bits. An event override, when present, wins over the server field.

- Event opcode 0x95 (0x100B9C20) sets the override from a 2-byte operand on the running script's actor, then reloads its model.
- Event opcode 0x96 (0x100B9C70) clears the override and reloads.
- s2c 0x00E (0x1009B550): low two bits of packet byte 0x2A. It needs update-mask bit 0x04, status byte 0x20 even, and byte 0x2B bit 0x04 clear.
- s2c 0x037, own character (0x1009D0F0): bits 29-30 of the dword at 0x34, when the word at 0x54 is zero.
  A nonzero word leaves the variant as it was. LSB always sends these two bits as zero (`char_status.cpp` `unknown_3_29`).
- LSB sends `animationsub` in byte 0x2A of 0x00E, so `animationsub & 3 == 2` selects variant 2.

Witness: zone 243 event file (`ROM/21/52.DAT`), block of actor index 9, event 10188, offset 309.
Its whole script is opcode 0x95 with value 2.

### Which models

Name selection has no model check. Any actor with variant 2 gets the same names (0x1008A1A0).

### Clip names

| Use | Name |
|---|---|
| idle | `dft` |
| second idle | `df1` |
| walk | `ark` |
| run | `hsr` |

While the variant is 2 these replace whatever names the same routine would pick, the chocobo idle `chi` included.
An engaged pose chosen outside this routine is not covered here.
On model load the client copies idle, walk and run to the actor (0x1008A2F0).
The actor starts with `idl`, `wlk`, `run` and `tbl` (0x100C5D60).
The idle then alternates (0x1008DA00): every 600 to 1199 ticks a coin flip picks `dft` or `df1`.
The trailing digit of a clip name is its layer, so `dft0`, `dft1` and so on play together.

The run name is the constant `0x20727368` at `0x1008A2D6`, whose bytes in memory order spell `hsr `.
36 DAT files of the install hold a motion chunk named `hsr`, and none holds `shr`.
In NPC model files 1300-4799 and 39275-41999, `dft` occurs in 66 files and `ark` in 35.

### Unknowns

- What the actor shows while running, or for any variant 2 name its model lacks.
- Whether a packet-only variant change re-selects names without a model reload.
- One further gate in the 0x00E handler (a register test before the status block) was not traced.
- The model and name of the witness actor, and which event or server action starts event 10188.
- That the opcode's actor field is the block's actor (not traced through the event VM).
- Variants 1 and 3 have other effects (0x1008F250, 0x1008F740) that are not charted.
