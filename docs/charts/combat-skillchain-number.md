# Skillchain damage number

Static chart, game 30261102_0 (`build/reference-november` translation and the shipped DATs).
The times were checked against the paired run of Bead kuluu-next-u1a63. The change has no trial.

## Release rule

Question: what shows the skillchain damage number, and when?

- The number is the additional-effect part (slot 1) of the action's entry.
- Routine stage 0x71 releases one part of the last released entry; its +8 dword names the part.
  The interpreter 0x10057fb0 reaches its case at 0x100593d4 and calls 0x1018de40, which calls 0x1009e090.
- 0x1009e090 reads the number at entry +0x24 and the message at +0x28 for part 1. It posts the line and builds the number.
  Part 0, the hit, is +0x14 and +0x18, released by stage 0x2B (0x1018dde0). Part 2 is the spikes block.
- ROM/0/0.DAT routine `mprc` is one 0x71 stage with part 1.
- Stage 0x80 starts the chain effect's `main` with a copy of the action context (0x1005baa0, 0x100a8e30).
- The `main` of each of the sixteen chain effect files links `mprc` once, near its end.

So the number has no timer of its own. It shows when the chain effect's routine reaches its `mprc` link.
The clock is 60 routine frames a second. It is 0.7 of that for an action with several entries, as for the rest of the routine
(docs/action-result-loop-implement-d433-w218-20261227.json).

## Frame of the `mprc` link

Seconds are from the start of the chain effect's `main`.

| Kind | Name | File | Frame | One entry, s | Several entries, s |
| --- | --- | --- | --- | --- | --- |
| 1 | Light | 0xCCF | 144 | 2.40 | 1.68 |
| 2 | Darkness | 0xCD0 | 177 | 2.95 | 2.07 |
| 3 | Gravitation | 0xCCB | 119 | 1.98 | 1.39 |
| 4 | Fragmentation | 0xCCC | 142 | 2.37 | 1.66 |
| 5 | Distortion | 0xCCD | 122 | 2.03 | 1.42 |
| 6 | Fusion | 0xCCE | 172 | 2.87 | 2.01 |
| 7 | Compression | 0xCC3 | 117 | 1.95 | 1.37 |
| 8 | Liquefaction | 0xCC5 | 129 | 2.15 | 1.51 |
| 9 | Induration | 0xCCA | 151 | 2.52 | 1.76 |
| 10 | Reverberation | 0xCC7 | 108 | 1.80 | 1.26 |
| 11 | Transfixion | 0xCC8 | 99 | 1.65 | 1.16 |
| 12 | Scission | 0xCC9 | 158 | 2.63 | 1.84 |
| 13 | Detonation | 0xCC6 | 63 | 1.05 | 0.74 |
| 14 | Impaction | 0xCC4 | 65 | 1.08 | 0.76 |
| 15 | Radiance | 0xEE5 | 151 | 2.52 | 1.76 |
| 16 | Umbra | 0xEE6 | 150 | 2.50 | 1.75 |

## The measured case

Circle Blade closed Reverberation on two monsters, so the effect ran at 0.7.
The bright generators `hr00` and `hr01` start at frame 76 (0.89 s), and `mprc` is at frame 108 (1.26 s).

| Interval | From the file, s | Reference, s |
| --- | --- | --- |
| Flash to number | 0.37 | 0.37 to 0.41 |
| First damage number to skillchain number | 1.26 | 1.26, 1.33 |

The second interval assumes what the run shows: the effect starts with the first damage number.
The 0x80 stage (`proc`, frame 120 of file 33234) and the damage share that moment.

Kuluu showed the number 0.9 s after its 0x80 stage, which is the frame of this flash.
That constant came with commit fca3cf44e, whose comment read a ring at frame 90 and a number at frame 117 of a burst.
No record of that burst names the skillchain. One constant cannot fit the sixteen files above.

## Not covered

- `wapr` in ROM/0/0.DAT also releases part 1, 20 frames after it starts. No routine in that file links it.
  Kuluu releases a skillchain number on a part 1 stage only after the chain effect has started.
  In the reference, an earlier part 1 stage of the weapon skill itself would release it. No such stage was looked for beyond Circle Blade.
- The reference posts the chain's chat line at the same stage. Kuluu holds its line until that stage too (kuluu-next-ptu4.41).
