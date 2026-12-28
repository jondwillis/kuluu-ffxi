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

### Inputs

- Sent position of 0x00A, RID chunks and collision of the loaded zone.

### Unknowns

- The boxes of sub-area files. Kuluu reads only the main zone file.
- A sent point in a box and more than 0.51 under its floor. The probe can then take a lower floor. No such arrival was recorded.
- The new code was not compiled or run when this chart was written.
