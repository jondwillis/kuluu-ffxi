# When a lift carries an actor

Read with `scripts/reference_function.py` from game build 2026-11-02 (`FFXiMain.dll`, image base 0x10000000).
The rule comes from code. A stored paired run agrees with it (see Observed).

Scenario: `Lift: a player in the lift box but far from the deck stands on the deck`.

## Question

Which position makes the reference carry a player with a lift deck?

## Rule

- A zone file holds one oriented box for each lift. Its id starts with `@`. The box spans the whole shaft.
- After each movement step the client takes the actor's last position and its new position.
- The actor is on the lift when one of the two points lies in the box, or the line between them crosses a box face.
- The actor's height then becomes the deck's height, in the same step. The actor counts as grounded.
- The distance between the feet and the deck is no input. Neither is the direction of travel.
- The local player and every other actor run the same step.

So a player who walks under a raised deck stands on that deck in the next frame.
A player who falls into the shaft from the upper landing stands on the lowered deck at once.

## Observed

Stored run `artifacts/implement-2d89/s81/dropcamera/result.txt`, Metalworks (237), both clients placed at -56 -13.1 -12.
That point is in the shaft, about 8 yalms above a deck on its way down.

| Seconds | Reference feet | Kuluu feet, before the change |
| --- | --- | --- |
| 1 to 2 | -5.01, then -3.41 | -13.1, then 2.58 (the pit floor) |
| 3 to 5 | -1.82, 0.63, 1.96 | 2.58 |
| 5.5 and later | 1.96 | 1.64, then 1.96 |

The reference is on the moving deck at its first sample after the placement. Kuluu fell past the deck to the pit.
The Kuluu eye then stayed 16 yalms over the feet; the reference eye settled at 6.3.

## The camera after a placement over a deck

Scenario: `Lift: !pos 3.1 over a resting deck, the chase eye rests where it does on flat ground`.

Rule, in the order of one frame:

1. The camera seats on the sent point, as on any ground. The look point starts 0.5 over it, the eye 4.0 back and 2.0 over it.
2. The body stands on the deck in the same frame. The eye does not take that drop. It takes only the deck's own steps after it.
3. The look point moves toward the body for the first frame's ticks. Then the first line test runs from it to the eye.

Ride rule: on each frame that moves the deck under the actor, the eye takes the actor's height step. That did not change.

Observed in Metalworks (237), `!pos -56 -13.1 -12`, deck at -9.98, camera facing +x, 30 FPS:

| | Back | Over the feet |
| --- | --- | --- |
| Reference, deck at rest | 4.0 | 5.12 |
| Reference, deck leaving | 4.0 | 5.22 |
| Kuluu, before the change | 3.0 | 4.09 and 4.15 |

- 5.12 is the seat (2.0) plus the whole drop (3.12). An eye that took the drop would rest 2.0 over the feet.
- A placement over a deck 8 yalms lower shows the same: the reference eye stood 8.3 over the feet 1 s later.

What Kuluu met: the zone file has a door box `_6lj`, 1 yalm wide, at (-56.13, -14.22, -11.99), in the middle of the shaft.
Its underside is at -13.72, 0.12 over the first look point. No zone triangle crosses the line to the eye.

| Ticks of the first frame | Look point | Line to the eye | Computed rest |
| --- | --- | --- | --- |
| 2.0 | -13.56 | meets the underside | 3.0 in front, 4.4 up |
| 2.2 to 2.5 | -13.55 to -13.49 | meets the underside | 3.0 back, 4.1 to 4.4 up |
| 3 to 11 | -13.37 to -11.91 | clear | 4.0 back, 5.12 up |

Kuluu used the length of its render frame, 2.1 to 2.5 ticks on the loaded trial host. It now uses 3 ticks at least when the body drops.

Not proven:

- The tick count of the reference on that frame. In the same runs its eye ended 2.35 and 2.34 over flat ground points sent 3.04 and 3.10 high.
  Two ticks give 2.28 and three give 2.37.
- Whether the reference tests `_6lj`. The read code files every box whose id starts with `_` as closed, and no code that opens this one was found.
  If the reference skipped it, every tick count would give 4.0 and 5.12 too.
- The check is the same `!pos` on an idle reference at 30 FPS. An eye in front of the player shows that the box counts and the frame ran two ticks.

## Kuluu

`ZoneElevators::deck_under` gives the deck height for the box alone. The local player, the placement and the other actors use it.

- Before: the local player boarded only within 1.5 yalms of the deck.
- Kuluu does not test the crossing of a face. A box is about 5 yalms wide, so no step crosses one from outside to outside.
- A lift whose platform actor has not arrived has no deck height in Kuluu. Its box then carries nobody.

## Where

- Actor update `f_100a4ed0`, box test at `0x100a554f` through `f_10182b30` to `f_10177bf0`. Deck height at box record `+0xdc`.
- Platform height write `f_100c3920`. Timing of a ride: `docs/lift-observations.md`.
