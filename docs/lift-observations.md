# Lift platform observations

This record states how the reference poses lift platforms from the server's data.
Kuluu owner: `kuluu-render-world/src/elevators.rs`.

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

## Fort Ghelsba riders

Evidence: pin `4cb22de`, game `30261102_0`, baseline profile, local LandSandBoat server, 2026-12-14.
Characters Surveythrr (reference) and Surveythrn (Kuluu) stood on the `@3x0` deck at the lower floor, z -28.007.
A lever pull changed the platform from 10 to 11. Readings: the reference `FFXI_MOTIONLOG` and paired frames.

- The reference rider rose linearly by 0.1343 a frame for 180 frames (6.11 s), from z -28.007 to -52.186.
  This is a third of the Metalworks first-ascent rate (0.3982 a frame).
- The reference camera stayed in chase: eye about 1.06 above the feet and 2.46 behind, through the ride and at the top stop.
- The reference drew the other rider on the deck beside the player at the top stop.
  Its actor position readback for that rider stayed at z -25.83, so the readback is not the drawn height for a lift rider.
- A second ride ran the deck down from the upper floor with Surveythrr on it. Surveythrn stood inside the box on the pit floor, z -25.83.
  At the lower stop the reference drew Surveythrn on the deck at z -28.007, 2.2 above its server height.
- Rule for other actors: the reference draws every other actor inside a shaft box at the deck height, whatever its server height.
  Both rides fit: 26.4 below the deck at the top stop, and 2.2 below it at the lower stop.

## Rider rate

What sets the reference rider's rate, from the stored rides and a Kuluu re-ride (2026-12-15):

| Lift | Leg (yalms) | Rider time | Rate | Deck routine |
| --- | --- | --- | --- | --- |
| Metalworks, paired ride 2026-12-15 (every ride) | 11.95 | about 7.4 s down and up | follows the deck, about 1.5 yalm/s | 7 to 8 s |
| Fort Ghelsba, ascent and descent | 24.18 | 180 frames (6.1 s wall) | 0.1343 a frame, both ways | 6.67 s (server states 7 s) |
| Palborough Mines | 33.14 | 7.1 s up, 8.1 s down (wall) | about 4.1 to 4.7 yalm/s | 8 s |

- The ride length does not set it: the longest leg has the middle rate.
- The deck's routine speed does not set it: the Fort Ghelsba rider is 1.1 times its deck, the Palborough rider about 1.
- Metalworks: the earlier first-ride rates (0.1991 and 0.3982 a frame) did not reproduce. In a paired ride the reference rider fell with the deck at 1.46 to 1.5 yalm/s in both directions, on later rides too. Kuluu now follows the drawn deck there.
- The frame rate does not set it: Fort Ghelsba holds one per-frame rate in both directions.
- Superseded 2026-12-26: the rider has no rate of its own in any lift. The deck covers its leg in the server's travel time less the whole seconds gone, and every actor in the shaft box takes the deck height.
  Fort Ghelsba states 7 s; with 1 s gone the leg lasts 6 s, which is the measured 180 frames. See `lift-deck-owner-and-camera-carry-implement-084c-w675-20261226.json`.
- Kuluu Fort Ghelsba re-ride after the change: ascent 6.0 s, descent about 6.2 s, against 6.1 s in the reference.
- Kuluu before the camera change: ascent eye 1.01 above the feet at rest, down to 0.6 below mid-ride, 1.14 above at the top stop.
  On the descent the eye stayed about 3.5 above the feet, because the free eye ignores drops.

## Fort Ghelsba camera

Evidence: pin `4cb22de`, game `30261102_0`, baseline profile, local server, 2026-12-15, one reference character.
Readings: `FFXI_MOTIONLOG` eye and feet heights every frame, from a ride started at each lever (indices 247 and 248).

| Phase | Eye above the feet | Eye behind the feet |
| --- | --- | --- |
| At rest on the lower deck | 1.142 | 2.03 |
| Ascent, mid-ride (0.1343 a frame) | 0.967, steady | 2.03 |
| Ascent, top stop | 0.97 rising back to 1.140 within about 1.5 s | 2.03 |
| Descent, whole ride | 1.140 exactly | unchanged |
| Descent, lower stop | 1.140 | unchanged |

- The reference eye rides the deck in both directions. It keeps its offset from the rider, with a 0.17 dip on the ascent.
- Kuluu adds the deck's step to the eye alone, as the reference does; the look point follows the player (`carry_on_deck` in `view_native/camera_collision.rs`).
  Ordinary falls off ledges keep the free eye's height hold.

## Open questions

- Travel start: Palborough `mv10` waits 480 frames before its 480-frame travel; `mv01` travels at once. The reference start delay was not timed.
- Lifts in Davoi and Pso'Xja were not observed.
- Own player in the box but off the deck: read in code, not observed. It stands on the deck (`docs/charts/movement-lift-boarding.md`).
