# Free camera collision charts

Read from game 30261102_0 (`reference/xi-on-anything/generated`, `FFXiMain`, image base 0x10000000) and the camera triangles of zone DAT `ROM9/0/5.DAT` (file id 83893, zone 258).
Axes are the game's own: y is negative upward, as in `!pos`.

## Settled camera in the Rala Waterways corridor

Scenario: `Rala Waterways corridor (258 !pos -267 -5 -380): settled chase camera pitch after !pos with no input`.

### Question

Which rule makes the reference camera rest at (-270, -5.94, -380), under its look point, where Kuluu rests at (-271, -8.41, -380)?

### Answer

It is not a ceiling rule. The corridor ceiling is at y -10.95, 2.5 above the highest eye, and no test reaches it.
The sent point (y -5) is 0.767 under the floor (y -5.767), so the first look point is under the floor too.
The first segment test then meets the floor from below and pulls the eye beside the look point. The eye comes out again only to 3.0, along the floor.
This is the rule of the Whitegate berth (`docs/camera-berth-under-floor-placement-implement-d433-w196-20261227.json`).

### Rule

One frame of the free camera, in this order. All of it is in `f_1001ee60`.

1. Look point: it follows the body in two stages. After a placement it starts 0.5 over the sent point.
2. Distance band, once for each clock tick (`0x1001fa4f`-`0x1001fe88`). Under 3.0 from the look point, the eye moves out by 0.125 of the gap (`0x1001fd89`).
   Under 3.0 on the ground, it also moves out level by 0.125 of that gap (`0x1001fe04`). From 6.0 it moves in (`0x1001fd32`).
   An inner push also stops the height hold for some ticks.
3. Height hold (`0x1001fe90`-`0x1001fee5`): an eye over the look point keeps at least its last height over it. An eye under the look point has no hold.
4. Segment test (`0x1001ff29`, routine `0x10182b80`): one segment, no sphere, from the look point to the eye. Triangles stop it from both sides.
   - Clear: the look point joins a trail of recent look points (`0x1001ff3f`).
   - Hit, with no push running and at least 4 trail points: the eye stays and recovery along the trail starts (`0x1001ff49`-`0x1001ff65`).
   - Other hit: the eye moves to the hit, then 0.5 more toward the look point (`0x1001ff74`-`0x1001fff5`).
     There is no shortest distance and no clamp. A hit nearer than 0.5 puts the eye past the look point.
5. Clearance, only when the eye moved more than 0.01 this frame (`0x1002079c`). Each of the three keeps 0.17:
   - Floor: probe `0x101827e0`, reach 10, called at `0x100207d1`. The eye rises to 0.17 over it.
   - Ceiling: probe `0x10182940`, reach 10, called at `0x10020818`, only if the floor did not lift the eye. The eye drops to 0.17 under it.
   - Sides: two segments across 0.34 at the eye (`0x1002091e`, `0x10020947`).
6. Last segment test, look point to eye (`0x10020a96`). A hit leaves the eye 0.2 in front of it (`0x10020aa3`-`0x10020b24`).
7. An eye that moved less than 0.0001 goes back to its start (`0x10020b37`).

No step sets the pitch. It is the direction from the eye to the look point.
Under a real low ceiling the eye therefore comes in along its line (step 4), rests 0.17 under the ceiling (step 5) and goes out level to 3.0 (step 2).

### Computed against measured

Offline replay with the zone's own triangles. Distances are from the look point's ground position; "up" is over the floor at y -5.7675.

| Frame | Measured reference eye (back, up) | Computed |
| --- | --- | --- |
| placement | 4.0, 1.23 | 4.0, 1.23 |
| 1 | 0.245, -0.176 | 0.245, -0.176 |
| 2 | 0.810, 0.330 | 0.816, 0.331 |
| 3 | 1.656, 0.237 | 1.553, 0.245 |
| rest | 3.000, 0.170 | 3.000, 0.170 |

- Reference rest: measured (-270.0, -5.9375, -380), computed (-270.0, -5.9375, -380).
- Kuluu rest: measured (-271, -8.407, -380). The same rules give (-271, -8.4075, -380) from a pose that stands on the floor.
- The frame lengths used for rows 2 and 3 are a fit to the logged look heights. Row 1 and the rest need no fit.
- The side on which the eye comes out depends on the frame lengths. Of 125 patterns of 2 to 6 ticks, 100 rest behind the player and 25 in front.
  Kuluu's fixed pattern rests behind.

### Where Kuluu parts

Kuluu has steps 1 to 7 with these values, and its settle step gives the reference's eye from the right start.
The first difference is before step 1: Kuluu starts from a pose that stands on the floor, not from the pose of the sent point.

Cause 1, a repeated zone-in seats the camera again after the body landed:

- The client can receive the zone-in packet more than once. Each one seats the camera.
- Kuluu remembers the sent point only for a seed over the floor (`seat_rise` in `kuluu/src/view_native/input.rs`). For a seed under it, the second seat stands on the floor.
- The recorded eye heights fit a seat on the floor at 1.68, 15.86 and 24.79 clock ticks after it, at 58.19, 58.48 and 58.75 s of `kuluu_v1.jsonl`. The height is final at 59.15 s.
  The gap closes at the one-stage rate of a new seat. A body that only dropped to the floor would close it in two stages, and that needs more time than the log has.
- The sent height is back in the snapshot at 58.19 s while the camera already stands on the floor.
- The second packet itself was not logged.

Cause 2, the collision tree of the zone left behind can use up the placement:

- Kuluu keeps the placement until zone collision exists, then settles it (`settle_placement` in `kuluu/src/view_native/camera_collision.rs`).
- The old tree stays until the new geometry was unchanged for 1 s (`kuluu/src/view_native/collision_bvh.rs`). It has nothing at the new place, so the test is clear and the placement counts as settled.
- This follows from the code. The recorded run does not show whether the old tree was still there.

Either cause gives Kuluu's measured eye. The change covers both:

- A zone-in seed under the floor is remembered until the camera has tested it. A same-zone placement seats on the sent height too.
- The camera uses the tree only when it comes from the DAT of the zone the player is in.

### Matched rows the change must keep

At heading 0, "kept" is the replay from the sent point and "lost" from the floor. The change can only turn "lost" into "kept".

| Row | Kept (x, up) | Lost | Recorded reference |
| --- | --- | --- | --- |
| `!pos -551 -4 -7.5 7` | 3.00, -0.28 | -4.00, 2.64 | in front, eye (-548, -4.27) |
| `!pos -556 -4 -7.5 7` | 3.00, 0.24 | -4.00, 2.64 | in front |
| `!pos -550 -4 -7.5 7` | -4.00, 2.64 | the same | behind |
| `!pos -136.9 0 -65.58 234` | -0.52, 1.14 | the same | -0.52, 1.14 |
| `!pos -89.688 6.585 -212.458 172` | -1.56, 1.14 | the same | -1.558 |
| Zone-in at `123.4 0 82`, zone 230 | -3.00, 0.24 | -4.00, 2.64 | 3.0 back, 0.35 up |
| Whitegate berth `!pos 20 2 152 50` | -3.00, 0.17 | -3.40, 2.41 | -3.00, 0.17 |
| `!pos -41 -30 -19 268` (equal pitch 0.359) | -4.00, 2.64 | the same | pitch 0.359 |
| `!pos -1 -55 -637 130` (equal pitch 0) | -1.26, 1.14 | the same | pitch 0 |

Same-zone placements, walls, Mog House and furniture rows do not change zone, so the tree they use is the same as before.
The zone-in rows with a seed over the floor (login, `!zone`, ferry and airship arrivals) keep their seat height. They were not replayed here, so check one after the build.

### A placement inside a closed door

`!pos 486 -227.6 -20 78`, heading 0. The sent point is the centre of the closed door `_260` (RID entry of `ROM4/0/31.DAT`): 0.3 thick on x, 3.2 high, 5.0 long, camera flag clear. The floor is 1.5 lower.

- Placement frame: the first hit is the near face, 0.15 back on x. The 0.5 step carries the eye 0.318 past the look point.
- The final segment of the same frame meets the far face. Its 0.2 step brings the eye back to 0.0373 behind and 0.0140 up.
- The log has that value: eye (485.9627, -228.1140), look point (486, -228.1).
- The later frames run while the look point sinks, and the eye rests 0.05 behind. The reference has no clamp and no rule that keeps the side. The two steps cancel here.

Kuluu left out the final segment on that frame. For a sent point over the floor it also ran no frames for the sinking look point.
Its eye then started 0.318 in front. From there the rest side follows the frame length: behind at 2 ticks, in front at 3 to 8 ticks. A 15 FPS launch runs 4.
The change adds the final segment and those frames. The replay rests at -0.05 for all 125 tick patterns tried.

A harness pose request had a second path: it ran the final segment only, which turned the eye round in this door. It has no reference counterpart. It now stops in front of the first surface.
In the replay, 24 of 24 requested yaws read back. Before, 10 of 24 came back turned round.

The record is `docs/paired-questions-implement-d433-w270-20261227.json` (commit c5a665c66). The replay is `artifacts/implement-d433-w266/zone78/`.

### A look point on a wall plane

Western Adoulin (zone 256) at (-84, 18), height 2.85. The player stands exactly on a wall plane: x -84.0, from z 15.9 to 20.7, both sides hit. No closed door box is within 100 yalms.

- The segment test drops a hit only for t below 0 or from 1 up (`0x1016cbc2`-`0x1016cbe4`, `0x1016cfd2`-`0x1016cff4`). A segment that starts on a surface therefore hits it at 0.
- The 0.5 step puts the eye 0.5 past the look point. The final segment of the same frame starts on the same plane, and its 0.2 step puts the eye 0.2 behind.
- Computed rest: 0.200 behind the player and 1.14 up, at headings 0 and 128, for every frame pattern tried. Recorded reference: 0.2 behind at both, 3 runs each.
- Kuluu dropped a hit at 0. The walls 0.4 east and 0.579 west then held the eye at 0.079 west for both headings, as recorded.

Kuluu now counts a hit at 0. The 12 recorded Ru'Lude placements and the other replayed places keep their results.
The reference record is `docs/open-world-leftovers-paired-observations-survey-b64a-w42-20261227.json`. The replay is `artifacts/implement-d433-w266/zone256/`.

### The Selbina wall stop

Stop (22.9, 82.5), zone 248, wall walk of `docs/camera-wall-stop-rest-distance-implement-d433-w149-20261226.json`. The same rules give both the near and the full rest. No rule differs between the clients.

- A pillar face stands behind the stop. From the look point it is hit at 1.13 at azimuth -120 and at 0.57 at -180. From -110 to -70 nothing is within 8 yalms.
- The eye comes to rest near or full by the side of that edge (about -117) on which it slides. The walk and its frame lengths decide it.
- Replay of the logged Kuluu walks on their own frames: rests 0.43, 0.98, 0.76, 0.64 and 3.05. Recorded: 0.39, 1.01, 0.66, 0.67 and 3.03.
- The reference walks on their logged times: runs 15 and 18 rest at 3.00 as recorded. Runs 11, 16 and 17 do not, because the log does not give the ticks of each frame.
- Over 40 random splits of each reference walk into frames of 2 and 3 ticks, every recorded rest is reached within 0.02. One walk can rest near or full: run 11 near in 15 of 40, run 18 in 19 of 40.
- Near rests over all splits: 0.55 for the five reference walks, 0.59 for the five Kuluu walks.
- A hit at distance 0 does not matter here: the logged replays are the same with and without it.

The recorded shares (2 of 6 against 10 of 12) therefore compare different walks. They cannot show a rule difference. The replay is `artifacts/implement-d433-w285/selbina.py` and `selens.py`.

### The bookshelf turn

Held turns beside a Mog House bookshelf (`docs/furniture-camera-collision-strip-rule-observations-20261223.json`). The reference eye alternates between 0.6 and 2.9 because each frame ends at another azimuth.
The 0.5 step and then the 0.2 step against the odd-place strip triangles give 1036 of 1045 recorded frames. Kuluu uses the same two steps in the same order.

What is left comes after the last test. Kuluu solves on 30 Hz terrain frames and draws a blend of the two latest eyes. The reference draws the eye it solved.
A blend of an eye at 2.3 and one at 0.6 is an eye at a distance that no test gave.

Share of samples within 0.2 of a stored reference sample. The reference ran at 15 FPS, 4 ticks a frame.

| Samples | -110 to -80 | -75 to -55 |
| --- | --- | --- |
| Kuluu, recorded at 15 FPS | 0.61 | 0.85 |
| Replay: 30 Hz solves, drawn as a blend | 0.53 | 0.84 |
| Replay: 30 Hz solves, newest drawn | 0.83 | 0.91 |
| Replay: one solve of 4 ticks a frame | 0.90 | 0.95 |
| Reference against itself | 0.82 | 0.94 |

The blend keeps the camera beside a player who is drawn with the same blend, so it was not changed here. The replay is `artifacts/implement-d433-w285/shelf/`.

### Other open camera differences

- Engaged lock after a server position change (West Ronfaure): explained, not a collision rule. See `docs/charts/camera-mounted-settle.md`, "A placement under a lock".
- North Gustaberg, sent y 9: the same rule, but not the same cause. Kuluu does start from the sent point there, and its frame lengths bring the eye out in front.
- North Gustaberg, sent y 11.5: open. Kuluu gives (-4.0, 2.64) from the sent point and from the floor, so the readings cannot tell them apart.

### Inputs

- Body position, sent position, heading, frame time in ticks, camera triangles of the loaded zone, closed door boxes.

### Where it was read

- `f_1001ee60`; segment `f_10182b80`; floor `f_101827e0`; ceiling `f_10182940`.
- Values: 0.5 at `0x1032aa08`, 3.0 at `0x1032ad38`, 6.0 at `0x1032b3e8`, 0.17 at `0x1032b398`, 0.2 at `0x1032b39c`, 0.01 at `0x1032aa18`, 0.0001 at `0x1032b1a8`.
- Reference motion log: `artifacts/implement-d433-w259/rala/ref_motion_v1.log`. Replay and output: `artifacts/implement-d433-w266/`.

### Unknowns

- The reference pitch of 0.138 after a same-place `setPos` fits the kept height holdoff (`docs/charts/camera-mounted-settle.md`). It was read once, in `docs/zone-tour-paired-observations-survey-b64a-w56-20261227.json`.
- The new code was not compiled or run when this chart was written.
