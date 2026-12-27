# Movement step and wall correction charts

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
The rules come from code only. No client ran.

Height is positive downward, as in the client. "Frame time" is in sixtieths of a second.

## Wedge the contact solver cannot resolve

Scenario: `Terrain correction failure when a held run enters a wedge the contact solver cannot resolve`.

### Question

How often does the wall correction run for each step? What happens when it finds no valid place?

### Rule

The player stops. The position from before that solve is kept. No rule moves the player through the faces.
The next update tries again from the same place, so a held run stays stopped while the input does not change.

Solves in each update, from the accepted position to the position plus the step:

- One horizontal solve. When the flat step is 4 yalms or more, it is cut into `1 + floor(length / 4)` equal parts.
- Then one downward solve for gravity.
- A part that reports floor contact ends the horizontal move there. The later parts are dropped.
- Each later part starts at the previous part's planned end, not at its corrected point.
  So a wall or failed result in an earlier part does not carry forward (steps of 4 yalms or more only).

One solve tests a sphere of radius 0.5, centred 0.5 above the feet:

1. March. The centre moves along the straight line in increments of 0.15, from the start to the target.
   Each increment tests the nearby faces once. The first wall contact ends the march.
   The rest of the distance is dropped for this update.
2. Settle. Up to four passes test the current point again. A clean pass accepts that point.
3. When the fourth pass still has a contact, the solve fails. Its result is its own start point.

Contact rules:

- A contact needs a squared distance below 0.249 (radius squared less 0.001).
- A face with |normal height part| below 0.708 is a wall. It counts when one vertex is above the sphere centre.
- One pass applies only the nearest wall contact. The centre is put 0.5 from the closest point of that face.
- A push against the face's own normal is not applied and is not a contact.
- A steeper face is a floor or a ceiling. A floor contact puts the centre 0.5 above the face. A ceiling moves nothing.

So in a wedge, each pass pushes out of one wall into the other. Four such passes keep the old position.

A second "no valid place" case: the floor probe under the solved point finds nothing.
The previous position is then restored. After 120 such updates the client probes again and takes the floor attributes.

### Inputs

The accepted position, the step, the zone's collision faces, and furniture boxes near the player.

### Where

- Actor update `f_100a4ed0`: calls the move routine `f_100a57f0`, then `10182fe0`, then the floor probe `10182aa0`.
- Split into parts: `f_1016fdb0` (factor -0.25 at `0x10337788`). One part: `f_1016ff00`.
- March and passes: `f_101706b0` (increment factor 0.3 at `0x1032c15c`). Face test: `f_101708f0`.
- Wall limit `0x10337784`; contact tolerance `0x1032b22c`; face records `f_1016f5a0`.

### Unknowns

- Which faces the march skips. It skips on the sign of one normal part in a frame built from the move.
  That this means faces turned away from the motion is inferred from `f_1016f5a0` and `f_10170ff0`, not proved.
- No run has shown a wedge. Which real geometry fails all four passes is not known.
- A point outside the collision grid makes `f_1016ff00` return without writing a result. The visible effect was not followed.
- The actor's virtual slots are not named. That `+0x304` is true for the own player is inferred.

## Held run under a low and uneven frame rate

Scenario: `Held run under a low and uneven frame rate on open ground and along one wall`.

### Question

Is the step the speed times the frame time? With which cap? Is a long frame split into smaller steps?

### Rule

Frame time:

- Each frame the client reads the milliseconds since the last frame and converts them to sixtieths.
- It sleeps until this value reaches the frame divisor (2, so at most 30 frames each second).
- The movement step uses this frame's own value, capped at 20 (one third of a second).
- A second value, used by most other timers, is the truncated mean of the last four frames, clamped to [divisor, 20].
  The gravity increment uses this second value.

Step:

- `step = direction * speed / 60 * frame time`. Speed is capped at 30 before the division.
- The direction comes from the two movement axes, turned by the camera yaw.
- Its length is 1 above 0.9 of the input range, one third above 0.05, and zero below. A diagonal is not faster.

So on open ground the distance per second equals the speed at any frame rate down to 3 frames each second.
Below that rate each update still moves one third of a second of distance.

A long frame is not split into smaller game updates. There is one step for each frame.
Only the collision test divides it: parts of under 4 yalms, each marched in 0.15 increments (see above).

Along a wall the frame rate matters. The march ends at the first contact and drops the rest of the step.
A player who touches a wall and runs into it at a slant gets little more than one 0.15 increment each update.
Only the part of that increment along the wall remains. So the speed along the wall falls as the frame rate falls.

Actor blocking is separate from walls. A step that ends inside another actor's radius is refused.
After 30 sixtieths of refusal by the same actor, the step is allowed (`f_100a8770`).

### Inputs

Frame duration, frame divisor, actor speed, movement axes, camera yaw, and collision faces.

### Where

- Frame loop `f_10011a00` from `0x10012b12`; timer `f_10019550`, `f_100194f0`; getter `f_10014cf0` (at least 1).
- The unaveraged value is `+0x2c` of the object at `0x10457aac`; the averaged value is `+0x28`.
- Input step `f_100a6240` (from `f_100a5ec0`): speed cap `0x1032afd8`, 1/60 at `0x1032c160`.
- Axis length `f_100a78d0`; camera yaw `f_100a79a0`; then the collision path of the first section.

### Unknowns

- The measured distance per second, step lengths and end point at normal and low rates.
- The wall rule's numbers follow from the march. No trial has measured a run along a wall.
- Some actor states double the speed (`f_10084350`, `f_10084370`). The states are not named.
- Lock-on movement (`f_100a7b80`) and the branch behind virtual slot `+0x198` build their own vectors. Neither was read through.
- How the host's `timeGetTime` and `Sleep` differ from Windows was not read.
