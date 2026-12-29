# Zone arrival on the floor

Read from game 2026-11-02 (`reference/xi-on-anything/generated`, `FFXiMain`, image base 0x10000000) and the zone files in the table.
Axes are the game's own: y is height and negative upward. `!pos` gives x, height, z.

## Camera height after an arrival above the floor

Scenario: `!pos x height z zone` or `!zone`, with a sent height above the floor and no input.

### Question

The camera rests 2.64 over the feet at some arrivals, and 2.0 over the sent height at others. What decides?

### Rule

The zone-in code (`f_10094190`) chooses the start point of the own character before it creates the character:

1. It tests the sent point against the zone-line boxes of the zone (`0x10094891`, `f_10182af0`, `f_10177180`).
   - A zone-line box is an entry of the zone file's RID chunks whose tag starts with `z` or `Z`. Its destination does not matter.
   - The point is in the box when each box coordinate, after the box's turn and scale, is from -0.5 to 0.5. The limits count.
   - The height of the box counts too.
2. In no box: the character starts at the sent point (`0x10094899`).
3. In a box: a floor probe runs at the sent point (`0x100948dd`, `f_10182860`).
   - It starts 0.51 over the sent height and goes 30 down. On a miss it starts 0.51 under it and goes 15 up.
   - On a hit, the character starts at the hit height, 0.001 higher (`0x100948ef`). On a miss it starts at the sent point.

The camera seats on this start point: look point 0.5 over it, eye 2.0 over it.
On the floor, the eye then rises with the look point to 2.64. On a higher start point, the body drops, the look point follows it, and the eye keeps its height.

The boxes without a destination are the arrival places. The zone-line arrivals of the pinned LSB data are the box centres in 843 of 844 cases (Kamihr Drifts, sent from one line, is the exception).
An ordinary zone-line arrival therefore starts on the floor.

Every zone-in runs this rule, also a `!pos` that names the zone the player is in: the server sends 0x00A for it.
A `!pos` without a zone sends 0x05B, which has no box test. Its mode 5 always takes the floor (`docs/charts/camera-mounted-settle.md`).

### The look point after the seat

The look point follows the body in the two stages of a normal frame, from the seat on the start point.
The reference seats in one frame, and the body is on its floor by the next one.
So a drop never gives the look point time to rise to the anchor over the sent point.
At 3 yalms of drop the eye rests 5.0 over the feet at pitch 0.768, in 4 of 4 reference runs on 2026-12-28.

### A sent point over no collision

`!pos 234 17 -104 18` (Promyvion - Dem): zone file 118 has no collision face within 59 yalms of the point. The ground in the picture is drawn only.
The body stays on the sent point, and the look point rises as on a floor. The eye rests 2.64 over the feet.
The reference frame shows it: the feet are 155 of 720 rows under the picture centre. A resting eye gives 2.17 times the offset of a seated eye (2.0 up), which showed 72 rows in Kuluu.

### Checked against the measured points

Each sent point against the boxes of the zone file. "Floor" means that the first camera frame, or the rest height, is the one of a start on the floor.

| Zone file | Sent point (x, height, z) | Floor | Box | Measured start |
| --- | --- | --- | --- | --- |
| 101, `ROM/0/121.DAT` | 86.131, -67 to -63, 273.861 | -62 | `z2t3` | floor |
| 101 | 130, -62.5, 200 | -59.5 | none | sent |
| 101 | 95, -64, 255 | -61.0 | none | sent, then a wall push |
| 101 | 110, -62.485, 235 | -59.485 | none | sent |
| 101 | 150, -52.5, 120 | -49.5 | none | sent |
| 101 | 170, -42.5, 0 | -39.5 | none | sent |
| 101 | 200, -60.75, -200 | -57.75 | none | sent |
| 101 | -122.97, -65.5, 275.61 | none | none | sent; the body stays there |
| 232, `ROM/0/113.DAT` | 79.65, -19, -135.3 | -16 | `zmr5` | floor |
| 232 | 40, -20, -90 | none | none | sent; the body stays there |
| 232 | 60, -18.5, -120 | -15.25 | none | not decided: a wall pulls the eye in |
| 232 | 20, 3, -60; -12, 3, -42; 0, 3, -10 | 6 | none | sent |
| 232 | 0, 4.5 and 3 and -2, -40 | 6 | none | sent; from -2 the 6.0 band stops the eye |
| 100, `ROM/0/120.DAT` | 0, -43, 0 | -40 | none | sent |

- The point (-122.97, 275.61) looked like a second gate. It belongs to zone 100. Zone 101 has no floor there, so both rules give 2.64.
- The recorded under-floor arrivals of `docs/charts/camera-ceiling-collision.md` lie in no zone-line box. This rule does not change them.

### Kuluu

- `MzbCollisionGeometry::arrival_starts_on_floor` holds the rule. The ground seed of a zone-in reads it. A start on the floor leaves no `ChaseCamera::seat_rise`.
- Kuluu leaves out the 0.001.
- Kuluu lost the seat of some arrivals into the zone the player was in. The zone's collision was still loaded, so the movement step grounded the body first.
  The camera reset of the same frame then cleared the seat. The order depends on the fixed step, so other runs kept it. The seat now ends when the player leaves a zone.
- Kuluu waits for the zone's collision over many frames. The camera seats again on each solve while the body waits (`ChaseCamera::awaiting_floor`).
- After the seat, the look point runs whole reference frames until it rests (`SeatSettle`). The frame times do not move the rest.
- The body counts as dropped 1.5 ticks into the seat's frame (`SEAT_HOLD_TICKS`, a fit to the Port San d'Oria seabed).
- Arithmetic for a 3 yalm drop, anchor 1.139: the look point reaches 0.399 over the sent point in 1.5 ticks, then 0.472.
  The eye is 1.5 over the look point at the seat and rides only its rises: 3 + 1.5 + 0.472 = 4.97 over the feet.
- Before this rule the look point rose toward the anchor for as long as the load took, up to the whole 1.139.
  The fallback anchor 1.38 of a body without a skeleton added to it. Stage 56 rested at 4.76 to 5.62.

- Loaded collision without a face in the column ends the wait as well. Before, the camera seated again on every solve for as long as the body stood there, and its eye stayed 2.0 up.

## A placement beside a floor edge

Scenario: `setPos` inside the zone, onto a point whose column has no face at or under the sent height, with a floor edge less than 0.45 yalms away.

### Observation

Southern San d'Oria (zone file 330), beside NPC 17719641 on a floor at height 4. The floor ends at x 107.8. A riser and a 45 degree rim lead up to (108, 2.8), and a wall stands on x 108. A beam covers -2.8 to -2.0.

- Reference, `setPos(108, 4, 57, 128)`: eye (112.0, 2.489, 57.0), looking 0.092 down. With a look point 1.139 over the feet and a floor at 4, the eye is 4.03 from the look point. The body is therefore at x 108 and height 4.
- Kuluu before this rule, `setPos(108, 4, 56, 128)`: height -2.8, on the beam.

The column of either point has these up-facing faces: the rim at 2.8, on its edge, and at z 56 the beam at -2.8, on its edge.

### Rule

- Mode 0 of 0x05B copies the sent point. The actor frame then drops the body by one gravity step, and its contact sphere lands on the floor edge.
- The ground probe finds no face from 0.5 over the feet to 40 under them. The frame is not committed, and the body keeps the sent height (`docs/frame-commit-ground-gate-20261208.md`).
- The one-shot snap (`f_10182860`) would take the rim: its triangle test accepts a point up to -0.0001 outside an edge (`f_1016d960`, `0x1033778c`). From the rim the body falls to 3.29 in an offline replay and hangs there. The reference does not show that height, so the actor frame ran first.

### Kuluu

- `edge_hold` tests the first gravity step. A placement inside the zone uses it when the seed finds only a floor over the sent point.
- The recovery of a body under every floor also asks it. That recovery put the body on the beam: the rim is steeper than its floor limit, so the beam was the only floor in the column.
- A zone-in keeps the snap to the rim. No reference reading of a zone-in at such a point exists.

## A placement on the corner of a pillar

Scenario: `!pos -40 0 0 230`, arrived from another zone. The point lies on the faces of a stone pillar, not inside it.
Zone file 330. Coordinates are x, height, z.

| Face | Plane | Extent | Normal | Height |
| --- | --- | --- | --- | --- |
| chamfer | x - z = -40 | from (-40, 0) to (-44, -4) | +x, -z | -8.6 to 2.1 |
| side | x = -40 | z 0 to 4 and beyond | +x | -8.6 to 1.667 |
| step | z = 0 | x -40 to -36 | -z | 1.667 to 2.1 |

The floor is at height 2.1. After the zone-argument `!pos`, the reference stands at (-39.64, -0.71); Kuluu stands at (-40, 0).

### Rule read from the code

The face test (`f_101708f0`) skips a wall face whose closest point is the sphere centre itself (`0x10170b35`).
All three faces pass through the exact sent point. Their matrices are identity with a whole translation, so the distance is exactly zero.
So the code gives no push from the exact point, as Kuluu does.
An in-zone `!pos -40 0 0` stays at (-40, 0) in the reference.

### Frames after the placement

Each frame of the reference solves the standing sphere and then one gravity step, until a floor holds the body.
An offline replay of that loop gives the reference's x, z and height for all seven in-zone `!pos x 0 z` starts, within 0.001 yalm.

| Start | Reference rest (x, z, height) | Push |
| --- | --- | --- |
| (-40, 0), (-40.001, 0), (-40, 2) | stays | none |
| (-39.999, 0), (-40, -0.001) | (-39.646, -0.707), 1.751 | chamfer 0.5, then the step 0.354 |
| (-39.998, -0.002) | (-39.498, -0.002), 1.641 | side 0.5 |
| (-39.99, 0.01) | (-39.490, 0.01), 1.638 | side 0.5 |

- One pass takes only the nearest wall. At (-39.998, -0.002) the side face is nearer than the chamfer. At (-39.99, 0.01) the chamfer distance is zero, so it gives no push.
- A push along x alone leaves the body over the ledge at 1.667, so the march point stays above the step face.
- The chamfer push leaves the ledge. A later gravity step then puts the march point under the step top.

The same loop gives the zone 47 and Selbina dock points.

### Kuluu

- `settle_placement` runs these frames. It takes the older descent when a frame has no ground, or when the rest is 0.5 under the column floor (a lift deck).
- A zone-in that starts on the floor keeps the older descent (`settle_on_floor`).
- The session drops moves for 1 s after an in-zone placement and re-sends the sent point. `GroundCorrection` now carries the settled point, so the push reaches it.

### Unknowns

- `!pos -40 0 0 230`, with the zone argument, pushed the reference to (-39.646, -0.707). The exact point gives no push by the code, so its start differs by an unknown offset.
- The new code was not compiled or run.

## Data for these scenarios

### Inputs

- Sent position of 0x00A, RID chunks and collision of the loaded zone.

### Unknowns

- The boxes of sub-area files. Kuluu reads only the main zone file.
- A sent point in a box and more than 0.51 under its floor. The probe can then take a lower floor. No such arrival was recorded.
- A login over a drop, where the stage is still loading when the body lands, keeps the older seat path.
- The new code was not compiled or run when this chart was written.
