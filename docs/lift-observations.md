# Lift platform observations

This record states how the reference poses lift platforms from the server's data.
Kuluu owner: `kuluu-render/src/elevators.rs`.

## Evidence identity

- Reference: pin `4cb22de`, game `30261102_0`, baseline profile, LandSandBoat trial server.
- Character: `sv2ref1114`/Surveytwor. Date: 2026-11-15.
- Platform state: control `lua` reads of entity `Status`, `ServerId` and `Movement.LocalPosition` for every entity in the shaft.
- Deck position: frames facing the shaft, and the open or closed state of the gate entities at each landing.
- Game data: the RID boxes, the `mv01`/`mv10`/`mv00`/`mv11` routines and the MZB placements of zone DATs 243 and 337 in the same install.

## Observations

| Lift | Platform entity | Server label | Animation | Deck at rest | Gate open |
| --- | --- | --- | --- | --- | --- |
| Palborough Mines `@3z0` | (179.03, 62.61), RID centre | `@3z0` | 11 | upper floor | upper |
| Metalworks, shaft at y -12 (DAT `@6l0`) | (-55.98, -12.02) | `@6l1` | 10 | upper floor | upper |
| Metalworks, shaft at y +12 (DAT `@6l1`) | (-56.01, 12.01) | `@6l0` | 11 | lower floor | lower |

The Metalworks labels are the LandSandBoat labels; the server puts each label on the entity that stands in the other shaft's box.
After a lever pull in Palborough Mines, the platform changed from 11 to 10. The deck then left the upper floor and the upper gate closed.

## Rule

- The server label names the shaft that a platform entity drives. Its position does not.
- Animation 11 moves the deck to the shaft's upper floor (RID second height) and plays `mv01`.
- Animation 10 moves the deck to the lower floor (RID first height) and plays `mv10`.
- LandSandBoat calls 10 `ELEVATOR_UP` and 11 `ELEVATOR_DOWN`. The reference does the opposite.

The rule fits all three rows.
The earlier Kuluu rule (bind by position, 10 to the upper floor) also fits Metalworks, because its two inversions cancel there. It fails for the single Palborough shaft.

Data that does not decide direction:

- RID height order: both zones store the lower floor first.
- `ElevatorTravel` stage arguments: zero apart from delay and length.
- Deck placement: the Palborough deck and the Metalworks `@6l1` deck are authored at the lower floor, the Metalworks `@6l0` deck at the upper floor.

## Open questions

- Travel start: Palborough `mv10` waits 480 frames before its 480-frame travel; `mv01` travels at once. The reference start delay was not timed.
- Lifts in Davoi, Fort Ghelsba and Pso'Xja were not observed.
