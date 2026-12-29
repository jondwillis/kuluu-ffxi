# Mount clip playback rate chart

Read from game 30261102_0 (`build/reference-november/generated`, install `build/game-installs/30261102_0`).
The clip table and the clip advance are in
[the server-moved NPC gait chart](movement-patrol-npc-gait.md#walk-and-run-clip-playback-rate).
The mounted value factor is in [the own gait chart](movement-own-gait-speed.md#own-run-and-walk-clip-rate-under-gravity).

## Mount Info byte 0x0F

Scenario: `Mount clip playback rate on mounts whose Info byte 0x0F is not the default`.

### Question

Where is the mount Info byte 0x0F read, and which clips does it scale?
Does the rider follow it, and which mounts hold a value other than the default?

### Rule

The byte is a percent factor on the mount's clip rate. It multiplies the rate. It does not replace it.

- The rider's update picks the clip name and rate for the rider, from the gait value.
  It then gives the same clip to the linked mount, at `rider rate * byte / 100`.
- This holds when a clip starts, and when only the rate of the running clip changes.
- It holds for every clip that goes to the mount this way: idle (rate 1.0), walk (`3 * value`) and run (`value`).
- The rider's own clips keep the unscaled rate.
  With a rider pose digit, the rider plays the pose clip and the mount gets the plain name.
- A status 85 mount's clip frame is not copied from the rider. It advances at its own rate, so the two drift apart.
  A chocobo gets the rider's frame and rate, and its byte is never used.

| Byte | Mount rate |
| --- | --- |
| 0xFF, or no Info chunk sets it (initial value) | rider rate (factor 1.0) |
| 100 | rider rate |
| 0 | 0: the clip holds its frame |
| n | rider rate * n / 100 |

The default is 0xFF, not 0. The `moun` chunk is skipped. A later Info chunk with another value wins.

A clip loop on the mount therefore takes `100 / byte` times as long as at the default.

### Mounts

All installed mount models (files `0x19131 + id - 1` with a `moun` chunk) set the byte. None holds 0 or 0xFF.
Names are from LSB `scripts/enum/mount.lua`.

| Mount id | Byte (percent of the rider rate) |
| --- | --- |
| 12 moogle | 50 |
| 22 goobbue | 60 |
| 15 warmachine | 65 |
| 11 beetle | 75 |
| 7 ram, 9 crawler, 29 buffalo | 80 |
| 3 tiger, 25 adamantoise, 33 byakko | 90 |
| 4 crab, 5 red crab, 32 iron giant, 39 (not in the LSB enum) | 120 |
| 26 dhamel | 150 |

The default rate of 100 holds for ids 1, 2, 6, 8, 10, 13, 14, 16 to 21, 23, 24, 27, 28, 30, 31, 35 to 38 and 64.
Id 34 has no file.

### Inputs

- Rider clip name and rate, the mount link, and the mount's Info byte 0x0F.

### Where it was read

- Clip and rate dispatch to rider and mount: `0x100C83C0`, called from the actor update `0x100C63D0`.
- Byte accessor: `0x10022380` (0xFF gives 1.0, else the byte times 0.01 at `0x1032AA18`). Its only caller is `0x100C83C0`.
- Initial value 0xFF: `0x10022230`. Loader from the model's Info chunks: `0x100CF210`.
- Mount test: actor vtable `0x10331F40` slot `+0x358` (kind 84), the same test that reads `moun`.
- DAT: the scan read the type `0x45` chunks of each mount file. Each has one plain Info chunk, of 16 bytes.

### Kuluu

Implemented, not compiled or trialled. `ffxi_dat::cib::Cib::mount_clip_rate` reads byte 0x0F.
`kuluu_render_actors::mount_scale::ridden_clip_rate` gives the factor to a ridden model with a `moun` chunk.
It scales that actor's idle and gait clips in the baseline and native pose paths.
Actions on a mount stay unscaled.

### Unknowns

- No trial ran. The clip period of a scaled mount was not observed.
- The loader also copies byte 0x0F into a second actor field when byte 6 is unset. What reads that field was not followed.
- The meanings of actor kinds 5 to 36 and 61 to 81, which take the frame-copy branch like a chocobo.
- Whether another path (an action or an event on a mount) sets a mount clip's rate without this factor.
