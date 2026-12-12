# Config > Effects: Screen shaking rules and relation classes

## Sources

- Beads: `kuluu-next-vxne.4.2` (survey), `kuluu-next-vxne.4.3` (camera shake), `kuluu-next-vxne.4.5` (classification).
- Actor `implement-c5c6-r1`, 2026-12-12, Mac mini. Static reading only. No client launch: the host had 0 paired slots.
- Reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- Read `reference/xi-on-anything/generated/all/funcs_*.c` disassembly comments and `generated/FFXiMain.unpacked.dll` constants (SHA-256 `9ffe724c...`, the November image).
- Behaviour is described in our own words. Guest addresses are provenance only. No recomp code is copied.
- Cross-checked against the live Comet trace in `docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json`.
- Extends `docs/config-effects-toggles-research-20261202.md` (sections 2 and 3) and `docs/controller-vibration-research-20261202.md`.

| Address | Role |
| --- | --- |
| `0x1004c0d9`-`0x1004c317` | Particle element opcode 0x5F: gate, distance falloff, pad sum, camera request |
| `0x1004e530` | Sample of a generator register (curve at the current time) |
| `0x10021ba0` | Camera: accept a shake request |
| `0x10021900` (from `0x100219b2`) | Camera: per-frame update, shake advance |
| `0x10021c10` | Camera: view matrix build, shake applied to the look direction |
| `0x10014cf0` | Frame delta in 60 Hz ticks, at least 1 |
| `0x1006bfd0` | Uniform random value in [-x, x) |
| `0x10087070` | Exempt state that forces the shake even with the row ON |
| `0x100adf90` | Relation classifier for one source and one target |

## 1. Shake request (particle element opcode 0x5F)

The element runs once per frame for each live generator that carries it. Its operands are near, far, and, in the 4-word form only, a camera factor.

1. Gate: skip the whole element when Effects bit 17 (Screen shaking) is ON. The exempt state in section 4 overrides the skip.
2. Pre-cull: skip when the generator's view-space depth magnitude exceeds far.
3. Distance d: from the camera eye to the generator's world position. A camera-attached generator adds the eye position first.
4. Falloff: 1 when d < near. Between near and far, 1 - (d - near) / (far - near). Skip when d > far or the falloff is 0.
5. Strength: register sample x register base value x falloff x 255, truncated toward zero. A negative result becomes 0. There is no upper clamp.
   The register is the one the element header names. The base value is the register's stored float, so the generator scale is a real term.
6. Pad: add the strength to the controller vibration accumulator and mark it pending. This happens in both element forms.
7. Camera: only in the 4-word form with a nonzero factor, send a request of strength x factor to the active camera.

## 2. Camera shake state

The camera holds three floats: displacement, step, and a random multiplier. The step is not an amplitude envelope.
The w3 trace labels `+0x80` as "amplitude" and `+0x84` as "random 0.1-2.0". Read them as step and multiplier.

Accept a request r:

1. When the step is 0 (idle), set the multiplier to 1 and the displacement to r.
2. Then, when r is greater than twice the step magnitude, set the step to r / 8.

Advance once per rendered frame, in the camera update:

1. n = the frame delta in 60 Hz ticks, clamped to 1..8, truncated to a whole number.
2. Idle when displacement and step are both 0. Do nothing.
3. Move the displacement toward zero by n x step in one move.
   From a positive value, a result below 0 is a reversal. From zero or a negative value, a result above 0 is a reversal.
4. Without a reversal, keep the new displacement.
5. At a reversal, when the displacement and step magnitudes are both below 0.0001, set both to 0 and stop.
6. Otherwise multiply the displacement by 0.86. Set the step to |displacement| / 8. Draw a new multiplier, uniform in [0, 2).

Consequences:

- While requests keep arriving, each frame overshoots zero, so the sign alternates every frame. The w3 Comet trace shows this.
- After requests stop, the step is |displacement| / 8. A half-cycle then takes about 8 ticks, and the shake dies in a few half-cycles.
- Frame order in the trace: the camera advance runs before that frame's request. The first sampled frame shows the raw request.

Fit check: this rule reproduces all 96 frame transitions of the w3 Comet trace within 2e-5. It used n = 2 on frames near 2 ticks and n = 3 on frames near 3.6-4 ticks.

## 3. Applying the shake to the view

1. Build the unit look direction from the eye to the look-at point.
2. When the displacement is nonzero, add displacement x multiplier to the world-vertical component of that unit vector.
3. Normalise again. The new look-at point is the eye plus this direction. The up vector is unchanged.
4. The eye does not move. For a level view the pitch offset is about atan(displacement x multiplier) radians.

## 4. Exempt state

The shake runs even with Screen shaking ON while any of these hold:

- An event is in progress. The s2c `0x032`, `0x033` and `0x034` event-start handlers set the flag; event-end cleanup (`0x100ae3f0`) clears it.
- The local player has entity flag `+0x128` bit 15, or flag `+0x12c` bit 13 (the pet-or-charmed flag), or passes check `0x100956c0(0xff)`.

The last two states were not identified with a game state. No live check was made.

## 5. Relation classes (Effects rows 2-17)

Each side (source, target) gets a set of class bits. Classes are not exclusive.

1. You: the local player's actor, or the local player's pet. The pet comes from the player's pet index.
2. Monster: entity flag `+0x120` bit 13. This is tested even when You matched. A charmed or monster-type own pet can be You and Monster.
3. Party, tested only when neither You nor Monster matched:
   - a pet whose owner has derived flag `+0x1d0` value 4 (owner in own party list); or
   - a server id found in the own party list (group selector 0, not the alliance selector 5).
4. Non-party PC: when nothing above matched. This includes NPCs, alliance members in other parties, other players' pets, and a missing actor.

A row removes the effect when its bit is ON and its source and target masks both meet the classified bits.

## Kuluu differences

| Item | Reference | Kuluu at `ab642f542` | Reason class |
| --- | --- | --- | --- |
| Tick | Per frame, n = 60 Hz ticks clamped 1-8, one combined move | Fixed 30 Hz ticks, up to 4 per frame | `needs-fix` |
| Decay | Reversal: x0.86, step = abs(displacement) / 8, stop below 1e-4 | Linear 0.0007 per tick | `needs-fix` |
| Multiplier | 1 at start, then uniform [0, 2) at each reversal | 0.7 + 0.5 x rand(0.1-2.0) | `needs-fix` |
| Request | Idle sets displacement; raise step only when r > 2 x step | Strongest request per tick | `needs-fix` |
| Strength | Register base value term, no upper clamp | Base taken as 1, clamped to 255 | `needs-fix` |
| View | Add to the vertical look component, normalise, eye fixed | Rotate about camera right axis | Score in tolerance; check paired |
| Bit 17 gate | Skips pad and camera | Skips pad and camera | none |
| Exempt state | Event in progress forces the shake | Absent | `needs-fix` |
| Own pet | You | No class | `needs-fix` (`vxne.4.5`) |
| Party member's pet | Party | No class | `needs-fix` (`vxne.4.5`) |
| NPC, other pets, missing actor | Non-party PC | No class; missing target = source class | `needs-fix` (`vxne.4.5`) |
| Other-party alliance member | Non-party PC | Non-party PC (different `party_no`) | none; confirm in paired trial |
| Monster flag | Entity flag bit 13; also with You | `EntityKind::Mob`, exclusive | `undecided` |

## Open

1. Live classification cells: own pet, party pet, other-party alliance member, NPC and missing target (trials T6, T9, T10, T11 in `vxne.4.2`).
2. Comet with Screen shaking ON. Static reading and the w35 Quake ON trial both predict zero.
3. The two exempt entity flags and check `0x100956c0`.
4. Which schedulers carry the reference-counted context at scheduler `+0x90`. Only those reach the relation rows.
