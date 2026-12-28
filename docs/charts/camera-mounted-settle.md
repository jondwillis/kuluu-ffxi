# Mounted camera settle charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
Axes are the game's own: y is negative upward, as in `!pos`. "Above" below means toward negative y.

## Settled camera pitch of a mounted player after a server position set

Scenario: `Settled camera pitch of a mounted player after a server position set`.

### Question

After the server sets the position of a mounted player, where does the third-person camera settle?
Give the eye, the look-at point, the distance and the pitch, and what a mount changes.
Which parts of the camera are reset, and which are eased?

### Rule

Which position sets reset the camera (s2c 0x05B, by `Mode`):

- Modes 0, 1, 5 and 7 reset it, when the packet names the own character and the game camera is in control.
- Modes 3, 6 and 10 move or turn the character without a reset. The camera then follows from where it was.
- Modes 2, 4, 8 and 9 apply no position.
- During an event camera, no mode resets it.
- Mode 5 first replaces the packet height with the ground height found near it.

The reset, in third person (instant, in the same packet handler):

- The character takes the packet position and heading at once.
- Eye: 4.0 behind the character along the heading, and 2.0 above the feet.
- Look-at: the character position, 0.5 above the feet.
- The kept vertical offset between eye and look-at becomes 1.5.
- Nothing of the old pitch, distance or orbit angle survives the reset. The height holdoff does: see "The height holdoff outlives the placement".
- These offsets are constants. No ground height at the camera enters them.

Then each frame update (frame units are at least 1):

- Desired look-at: the character position, raised by `0.6 * H`.
- The look-at moves 25 percent of the remaining way to it for each frame unit.
- The eye is not eased toward a fixed spot. It keeps its place, with these corrections:
  - Distance from the look-at of 6.0 or more: pulled in by `(d - 6) * 0.012` of the offset each frame unit.
  - Distance over 100: pulled in much faster, by `(d - 100) * 0.5` yalms.
  - Horizontal distance under 3.0: pushed out, 0.125 of the shortfall each frame unit.
- Vertical offset: while the eye is above the look-at, its height over the look-at cannot fall below the kept value.
  The eye rises with the look-at. The kept value is then stored again each frame.
- A blocked line from look-at to eye moves the eye in front of the map geometry.

Height `H` (mounted: status 5 chocobo, or status 85 mount):

- `H` = the height of box 1 in the rider's own skeleton data, plus the mount's height value.
- A box is six floats in a table after the skeleton's joint list. Its height is the second float minus the first.
- Box 1 serves status 5, status 85 and status 1. Box 0 serves a standing character, who does not use this path.
- The mount's height value is byte 0x0E of the data of the mount model's info chunk (type 0x45), times 0.01 yalm.
  A byte of 0xFF means none. An info chunk named `moun` does not set it.
- On foot, `H` comes from the model's own bounds, and one model class caps it at 2.5. Mounted has no cap.

Settled result, with no input, level ground and no obstruction:

| Value | Settled |
| --- | --- |
| Look-at | `0.6 * H` above the feet, over the character position |
| Eye | 4.0 behind the heading, `0.6 * H + 1.5` above the feet |
| Horizontal distance | 4.0 |
| Straight distance | 4.27 |
| Pitch | 20.6 degrees down (`atan(1.5 / 4)`) |

- A mount raises the eye and the look-at by the same amount. It does not change distance or pitch.
- This needs `0.6 * H` over 0.5. A lower look-at would leave the eye at 2.0 above the feet.

### The height holdoff outlives the placement

The reset does not clear the holdoff count (`0x10457F24`). Only the camera setup at `0x1001E600` does. The recorded zone-ins show a cleared count.

- Input, an inner push or a carried floor sets the count to 10 (`0x1001F0E0`, `0x1001F141`, `0x1001FDCE`, `0x1001FE6D`, `0x1001F2AD`).
- Each frame takes its ticks off (`0x1001EF08`). While any remain, the eye does not rise with the look-at (`0x1001FE90`), and the lower offset is stored (`0x10020B81`).
- An eye that rests at the inner distance of 3.0 never reaches it: a step under 0.0001 is undone (`0x10020B37`). The push then sets the count again each frame, so it is always 10 there.
- A tilt down to the ground ends in that state: 3.0 back, pitch -0.572 for a look-at of 2.1.
- A placement from such a spot therefore keeps the eye 2.0 above the sent height for the first ticks. The look-at rises past it or close to it.
- The look-at stays for one frame after its first rise (`docs/camera-low-furniture-rule-implement-084c-w212-20261224.json`). The count runs on that frame too.

| Placement | Recorded reference | Replay, count kept | Replay, count cleared (Kuluu before) |
| --- | --- | --- | --- |
| Mounted, tilted up, sent 0.17 under the feet | 1.83 up, pitch -0.067 | 1.83, -0.067 at 2 and 4 ticks | 3.60, 0.359 |
| On foot, from a pulled-in eye, 15 FPS | 2.202 up | 2.202 | 2.640 |
| Rala Waterways, second `setPos`, sent 0.767 under | pitch 0.138 | 0.134 (one follow stage) to 0.208 (two) | 0.359 |

The eye seats on the sent height, not on the ground under the feet. A placement from a spot at full distance has no count left and gives 0.359.
Sent onto the feet at 30 FPS, the count runs out while the look point still rises. The eye rides that last part and ends 2.28 up, as the reference does (`docs/stage48-checks-implement-d433-w323-20261228.json`).
Kuluu's look-at has no still frame, so Kuluu takes that frame's ticks off the count at once. The results are equal.
The replay is `artifacts/implement-d433-w285/`.

### A placement under a lock

The reset does not touch the lock. The next frame runs the locked branch (`0x100201E6`-`0x10020765`) from the seat: eye 4.0 behind and 2.0 up, look-at 0.5 up.
The locked branch has no height hold. The look-at rises, and the eye only moves out into the distance band along its present line. The eye therefore ends lower than after a lock from the settled free camera.

West Ronfaure, player (-202, 195), rabbit (-202.5, 201.5), eye from the player. The sent height is not in the record (it says 50.3). The replay uses 50.366, which fits both clients:

| | South | Up | Pitch |
| --- | --- | --- | --- |
| Reference, recorded | 3.186 | 1.77 | 11.1 down |
| Replay from the seat | 3.178 | 1.773 | 11.1 down |
| Kuluu, recorded | 3.052 | 2.32 | 16.1 down |
| Replay with the look-at already risen | 3.051 | 2.30 | 15.9 down |

Kuluu started the look-at on the player's full height when a lock was held, and the eye rode that rise: 0.64 too high on the first frame.

### Where read

- 0x05B handler: `f_1009ee40`, `f_1009ee60` (mode table at 0x1009F29C); position apply `f_1009ecc0`, `f_10092c20`.
- Reset: `f_1008f200`, `f_10021680` (offset constants at 0x10021691 onward; 0.5 at 0x1032AA08).
- Control flag 0x10352220: set by `f_10084210`, cleared by `f_100842d0`, both called from the event opcode in `f_100b6440`.
- Frame update: `f_100a5e10`, `f_1001ee60`; height path at 0x1001F364 to 0x1001F446; distance loop from 0x1001FA4F.
- Status tests `f_10084350`, `f_10084370`; box choice `f_100cfb40` (table 0x100CFBC0); box table `f_10035250`.
- Mount actor link `f_100c59b0` (actor offset 0x768); height byte `f_100cf210` and `f_100223b0`.

### Unknowns

- The values of box 1 for each race and of the height byte for each mount. This chart parsed no DAT.
  `docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json` lists them.
- The recorded pitch of -22.53 after a mounted `setPos` differs from the 20.6 here. It was read on uncontrolled spots.
  A controlled reading (`docs/mounted-camera-riverne-water-newborn-paired-check-implement-084c-w655-20261226.json`)
  matches: Hume male, eye 2.76 above the feet at pitch 0.359 and distance 4.
- A flag on some actors adds the actor's height change to the eye each frame. It is set by a surface test in `f_100a4ed0`.
  Which surfaces set it, and whether a teleport onto one shifts the eye once more, is not followed.
- Whether ground follow changes the character height after modes 0, 1 and 7.
- The effect of the auto-follow setting (config 0x91) while the character moves.
- How collision eases the eye back after an obstruction.
- First-person view takes another path and was not charted.
