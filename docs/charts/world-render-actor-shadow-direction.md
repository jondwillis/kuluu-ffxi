# Actor shadow direction charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and zone DAT `ROM/0/78.DAT` (file id 338).
Axes are the game's own: y is negative upward, as in `!pos`.

## Actor shadow direction

Scenario: `Own-character shadow direction at night in Windurst Waters (zone 238)`.

### Question

Which light gives the direction and length of an actor's ground shadow?
How does the client choose between the sun, the moon and a zone lamp, and what limits the angle?
Does the own character use another rule? Where does the shadow point in zone 238 at (-39.996, -7.64, 244.035) at 22:00?

### Rule

Light choice, one light for each actor:

- A zone lamp is a candidate only if the floor under the actor lists it, and the actor is within the lamp's range.
- The floor lists up to four lamps. Lamps whose name ends in `lgb` are skipped.
- A lamp's weight is `strength / distance^2`. Only the strongest lamp is kept.
- That lamp ranks above the sun or moon when its weight is 0.001 or more. Otherwise the sun or moon gives the shadow.
- The ranked lamp gives the shadow only from the floor's first, second or third position.
  A lamp in the fourth position is not found again, and the sun or moon gives the shadow. No weaker lamp replaces it.
  The lamp still lights the body. An empty or skipped position keeps its place.
- Cause: the client holds five light records, the sun or moon first and the four floor lamps after it.
  It ranks all five, then looks up the winner among the first four records only, and takes record 0 on a miss.

Direction toward the light:

- Lamp: lamp position minus actor position.
- Sun or moon: the reverse of its travel direction. With `a = 2*pi * time of day / one day`, the travel direction is
  `(sin a, cos a, 0)` or its opposite, whichever does not point upward. So the sun and moon stay in one vertical x-y plane.
- A zone environment can replace the computed direction with a fixed one from its data.
- A direction that points below the horizon becomes `(0.45, -0.9, 0)`.

Smoothing and limit, kept for each actor:

- Each update moves a first value toward that direction by `t = min(frame units * 0.04, 1)`; frame units are at least 1.
- The result is normalised. If its elevation is below 60 degrees, `y` becomes `-sin 60 * horizontal length`.
  So a low light casts as if at `atan(0.866) = 40.9` degrees. A light at 60 degrees or higher keeps its own elevation.
- With no horizontal part, the direction is straight up.
- A second value moves toward that by the same `t`. It is normalised and gives the shadow axis.
  When both horizontal parts are under 0.01, x is set to 0.01.

Shadow length:

- The shadow is projected along that axis, so length follows the elevation and the actor's size. The lamp distance does not change it.

Own character and other actors:

- One function builds the axis for every actor. It has no own-character case.
- A per-actor virtual test forces the light straight overhead. Which actors pass it is not known.
- The shadow setting, the actor kind and the distance pick the drawing method or no shadow. They do not change the axis.

### Zone 238 at the test position

- The zone has 49 lamp generators, all named `LT..`, and the zone data names all 49.
- Two are in range of a point at y -7.64. `LT24` at (-42.4, -8.569, 246.57) is 3.62 away. `LT26` at (-37.23, -8.584, 246.212) is 3.65 away.
  Both have range 5 and authored strength 5. The next lamps are over 10 away.
- At (-40.6, 244.035), the pose of the paired frames, the collision floor is at y -5.0 (object `0x2ECCD8`, cell 69,161). The next surface is overhead at -12.9.
  A `!pos` to y -7.64 therefore lands at -5.0. The matched camera of the paired frames looks about 1.15 above that floor.
- That floor lists `LT27`, `LT26`, `LT25` and `LT24`, in this order.
- From y -5.0, only `LT24` is in range: 4.73 away. Its attenuation factor read in the reference at night was 0.333,
  so its weight is 0.134 against 0.001 for the moon. `LT26` is 5.38 away.
- `LT24` is in the fourth position, so the moon gives the shadow. The live reading at Vana 2:32 agrees:
  a directional light, direction (0.634, 0.773, 0), so the shadow points toward +x.

### Inputs

- Lamp: element type `0x47` in a generator (chunk `0x05`, byte `+0xB1` of the body); position at body `+0xA4`.
- Lamp range and strength: opcode `0x58`, four floats `a, b, c, d`: range `a * (c + 1)`, strength `b * (d + 1)`, times a live factor.
- Lamp names: the zone block (chunk `0x1C`) lists them; bytes of 0x80 or more are stored inverted.
- Actor position, floor lamp indices, time of day, zone environment, frame time.

### Where it was read

- Shadow setup and draw: `f_100cbde0` (from `0x100cbf6b`), `f_10033da0`, `f_10186260`, `f_101865b0`.
- Smoothing and limit: `f_10033ea0`; constants at `0x1032b850`-`0x1032b85c`.
- Light choice: `f_100cb4e0`; the chosen light goes to `0x1048b4b8`. Weight floor `0x1032b1a8` (0.0001),
  sun or moon weight `0x1032b22c` (0.001). The lookup of the winner is at `0x100cb899`-`0x100cb8c4`.
- Light slots: setters `f_100aaf50` (sun or moon) and `f_100aaf70` (four lamps), called from `f_100a57f0` and `f_100a4ed0`.
- Floor lamp indices: `f_1016a510`, `f_10183070`. Lamp table: `f_10179cf0`, `f_10179be0`, `f_10179b00`.
- Lamp element: `f_100562f0`, `f_10056400`, generator opcode `0x58` at `0x10051519`.
- Sun and moon: `f_1018a270`, `f_10188cf0`.

### Unknowns

- That the shadow falls on the side away from the light. The two draw functions were not followed.
- The lamps' live strength factor at 22:00, and whether they are on by day.
- That time of day 0 is 00:00, and which compass direction +x is.
- Whether zone 238's environment replaces the computed sun and moon direction.
- Which actors the straight-overhead test matches.

## Noon hold

Read from the same game for kuluu-next-fk50.272. No client was launched.

Scenario: zone 230 at `!pos -37 2 -5`, Vana 12:40 to 12:51, after a zone load. Reference launched with `--timing`.
The reference lays the silhouette under the feet. Kuluu lays it about 0.25 yalm to the east (+x).

### What is the same in both

- The floor there is at height 2.1, area 0, with no floor lamps (zone DAT collision data). So the zone's sun lights it.
- The sun toward-light x is `-sin(2*pi*hour/24)`. No record at this floor gives a fixed direction.
- The elevation at this hour is 75 to 80 degrees, so the 60-degree rule does not act.
- The silhouette camera and the ground mapping give the same side and length as `SilhouetteFrame::lay`.

### The hold

- The second smoothed vector gets x = 0.01 when `|x|` and `|z|` are both under 0.01. The test runs after each step.
- From x = 0.01 the next step gives `0.01 + (target - 0.01) * t`. It is inside the band again when `(0.01 - target) * t < 0.02`.
- So the vector stays at x = +0.01 after noon. The shadow lies 0.01 yalm per yalm of height to the west.
- The hold ends when the target passes `0.01 - 0.02 / t`: about 13:58 at 60 FPS, 12:56 at 30 FPS, 12:27 at 15 FPS.
- Frame units are the mean of the last four frame times, cut to a whole number (combat-low-frame-rate-clocks.md, "Shared clock").
  So uneven frames near 30 FPS still count 2. A clock that takes each frame's own time ends the hold at the first long frame.
- The hold needs a vector that starts beside the vertical, or that passed noon. A vector that starts at zero in the
  afternoon takes the target in its first step, when `|target| * t` is 0.01 or more.

### Ground offset for each yalm of height, + is east

| Vana | sun, no hold | held |
| --- | --- | --- |
| 12:00 | -0.010 | -0.010 |
| 12:40 | +0.176 | -0.010 |
| 12:45 | +0.199 | -0.010 |
| 12:51 | +0.226 | -0.010 |
| 13:00 | +0.268 | +0.268 at 30 FPS |
| 15:00 | +1.155 | +1.155 |

Kuluu gives a new actor a whole first step, so it shows the "no hold" column after a zone load.

### Unknowns

- The exact minute at which the hold ends in the reference. It still held at 12:51.

### Live readings, 2026-12-29

Both clients at 30 FPS, zone 230 at `!pos -37 2 -5` (`artifacts/implement-2d89/s68/noon-shadow/`).

- After a load at 12:40 or 15:00 the reference's vectors are zero for 0.9 s. The second one then takes the sun in one step. No hold.
- With the character in place since 11:55, the second vector reads (0.010, -1.000, 0) at each sample from 12:04 to 12:51.
- Kuluu 5d144e247 held at 12:38 and followed the sun by 12:42. It eased by each frame's own time.

### Value to read live

In the reference, three floats at `ActorPointer + 0x6d0` for slot 0 (the eased vector, game axes).
Held reads about (0.01, -1.0, 0). Not held reads x = -0.17 to -0.22 at 12:40 to 12:51.

## San d'Oria lamps

Read from the zone DATs (install 30261102_0) on 2026-12-29 for kuluu-next-fk50.273. Positions and offsets are in game axes.
The reference vectors are in `artifacts/implement-2d89/s68/shadow-vectors/result.txt`.

| Point | Floor light list | Lamp at the reference's offset | Offset | Distance | Range | Theta | Weight |
|---|---|---|---|---|---|---|---|
| 231, (131.287, -0.199, -3.0) | pl15, pl16 | pl15, first position | (1.68, -3.68, 0.98) | 4.16 | 6 | 8 | 0.46 |
| 230, (159.5, -2, 160.736) | pl38, pl39 | pl38, first position | (0.82, -2.33, 3.79) | 4.52 | 6 | 8 | 0.39 |

Both lamps pass each rule above: listed by the floor, in range, weight above 0.001 and a position before the fourth.
A static read of Kuluu's path finds no step that drops them: floor query, id mapping, range, weight and floor position.
The test `the_san_doria_lamps_lay_the_shadow_where_the_reference_reads_a_lamp` checks this (not yet run).

The paired frames of these two points do not compare one position. The reference's own character stands at the point.
Kuluu's own character stands to the left of it in the reference's picture, farther from both lamps.
The range leaves 1.84 yalm (231) and 1.48 yalm (230) before a lamp at the point drops out.
Kuluu's position in those frames was not recorded, so the pictures do not show a difference in the lamp choice.
To decide it, stand Kuluu's own character at the point and compare its shadow with the reference's own shadow.
