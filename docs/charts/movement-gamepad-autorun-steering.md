# Movement: steering and ending auto-run with the stick

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain`, image base 0x10000000).
The third-person measurements in `docs/autorun-stick-steer-reference-20261228.json` were known before this reading.

## Auto-run steering by view and lock

Question: with auto-run on, what does the stick do in first person and while locked on, and which test ends the run?

### Stick value

1. A stick axis is an 8-bit value. An axis within 41 of 127 of its centre reads as zero, each axis alone.
2. The pair is then made a unit vector. A length over 0.9 keeps factor 1, and a length from 0.05 to 0.9 gets a third. Walk mode also gets a third.
3. "Side" and "back" below are the parts of the unit vector. The factor changes rates only. No end test depends on it.

### Third person, no lock

- The run direction turns by 120 deg/s times side times the factor.
- The stick direction is taken relative to the camera and compared with the run direction.
- The run ends when the stick points within 23.6 degrees of straight against the run.
  The exact test: the dot product of the two is negative, and the sine of the angle between them is under 0.4 in size.
- With the run along the camera, that means a back share over 0.917 (side share under 0.4).
- The test uses the current run direction, not the stick alone. So a held full side ends the run later.
  The run has then turned until it points against the stick on the screen.

### First person, no lock

- The stick steers. The body and the run direction turn together by 120 deg/s times side times the factor.
- The stick direction is taken relative to the body facing.
- The run ends when the dot product of the stick direction and the run direction is under -0.5.
  That is a stick more than 120 degrees from forward: a back share over 0.5.
- A full side stick has dot product 0. It never ends the run, because the reference direction turns with the body.
- A forward or centred stick changes nothing.
- When the strafe state is on (action `0x9c`), the side part does not turn the body and does not enter the end test.

### Locked on, in either view

- The run heads for the target. Its direction is set again on each frame, and its speed is kept.
- The stick does not steer and does not strafe while the run is on.
- The stick direction is taken relative to the camera. The run ends when its dot product with the run direction is under 0.3.
  That is a stick more than 72.5 degrees from the direction to the target.
- With the target straight ahead of the camera, a full side stick, any back stick, and a diagonal back stick end the run at once.
  A diagonal forward stick (0.7, 0.7) keeps it and has no other effect.
- After the end, the held stick moves the character by the normal lock-on rule: side circles the target, back retreats.
- At the target, the character stops when the two body radii touch. Auto-run stays on and starts again when the target moves away.
  On the last step, the character moves at 0.3 of the run speed.
- When the lock has no target object, the lock flag clears and the rule without lock applies.

### All modes

- The auto-run key or button is a toggle, so a second press ends the run.
- The end test runs only when the stick is out of its dead zone.

### Inputs

Stick, camera yaw, body facing, run direction, lock flag, target position, body radii, walk mode, strafe state.

### Where

- Input and movement: `0x100A6240`. First-person flag `0x10489130`, toggled in `0x100A5EF0`. Auto-run flag `0x10489131`, run vector `0x10489114`.
- Unit vector and factor: `0x100A78D0`; 0.9 at `0x1032D9A4`, 0.05 at `0x1032B3E0`.
- Third person: `0x100A79A0`; limits -0.4 at `0x1032EFA0` and 0.4 at `0x1032EF40`. Turn at `0x100A6CBF`.
- First person: turn of the body at `0x100A7381`, of the run at `0x100A765D`. End test at `0x100A7474`; -0.5 at `0x1032B3D0`.
- Locked: `0x100A7B80`; 0.3 at `0x1032C15C`, last step at `0x1032EFA4`. Lock flag is actor byte `+0xF9` (zero means locked).
- Strafe state: actor byte `+0xFB`, set in `0x100A70D5`. Walk mode: actor byte `+0xFA`.
- Set or clear auto-run: `0x100A6070`. Toggle: `0x100A5EF0` and `0x101267F0`.
- Stick bytes: `0x10005A40` (dead zone 0x2A), axis readers `0x10124E00`, `0x101220A0`, `0x101220D0`.

### Agreement with the measured case

- (0.55, 0.83) and (0.7, 0.7) have side shares 0.55 and 0.71, so the run stays on. (0, 0.4) to (0, 1) end it. These agree.
- (0.4, 0.9) ended the run. Its nominal side share is 0.406, or 24.0 degrees, which is 0.4 degrees outside the limit.
  In 8-bit steps it is (50, 114), 23.7 degrees. A camera a fraction of a degree off the run closes the rest. That offset was not measured.
- The turn rates and the end of a 3 s full side stick agree.
- `docs/movement-autorun-reverse-steer-observations-20261223.json` (keys, third person): a side key against a turned run ended it at 73 degrees and kept it at 70.
  The rule puts that limit at 66.4 degrees. The record used the newest camera row and states about 3 degrees of error.
  The camera was swinging back at about 25 to 35 deg/s, so a delay of 0.1 s between the row and the first key frame covers the difference. That delay was not measured.
- In the same record, a held key ends the run "once the run passes straight back". The rule ends it 66 degrees after that point. The record gives no end angle.

### Unknowns

- The third-person limit for a side key or full side stick: 66.4 degrees by this rule, 70 to 73 in the keyboard record.
- The camera offset that let (0.4, 0.9) end the run. A stick near (0.5, 0.9) tests the 0.4 limit clearly.
- The camera yaw while locked, which sets the exact stick angle at the 0.3 limit. It was not followed here.
- Which pad button holds action `0x9c`, and whether it is ever on by default.
- A second input mode (`0x1025F680` true) runs extra steps before the third-person rule. Its setting was not identified.
- Whether the character runs on behind the connection-lost box. No clear was found at the box itself.

## Auto-run after a login, a zone line or a status change

Question: what ends auto-run apart from the player's keys, and is it on after the next login?

Rule, read from code:

- The client clears it when the character selection ends, before each world entry. So the character stands still after a login,
  whether the last session ended by logout or by a lost connection.
- It also clears it when a zone builds the player's own character, at a zone line, when an event starts, at death or healing,
  and when the automatic-logout time runs out.
- The logout itself and the connection-lost box do not clear it.

Where: setter `0x100A6070`. Callers `0x10011FF4` (after character selection), `0x1008F740` (own character), `0x1008B100` (zone line),
`0x100AED00` (event), `0x100A5EF0` (death, healing), `0x1019DA10` (automatic logout).

Kuluu: `reset_local_movement` in `input/local_movement.rs` clears it when the in-game phase ends, for both endings.
The logout half was compared with `autorunlog.py`; the lost connection was not. The other callers were not compared here.
