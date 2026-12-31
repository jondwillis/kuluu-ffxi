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

## Kuluu

`ZoneElevators::deck_under` gives the deck height for the box alone. The local player, the placement and the other actors use it.

- Before: the local player boarded only within 1.5 yalms of the deck.
- Kuluu does not test the crossing of a face. A box is about 5 yalms wide, so no step crosses one from outside to outside.
- A lift whose platform actor has not arrived has no deck height in Kuluu. Its box then carries nobody.

## Where

- Actor update `f_100a4ed0`, box test at `0x100a554f` through `f_10182b30` to `f_10177bf0`. Deck height at box record `+0xdc`.
- Platform height write `f_100c3920`. Timing of a ride: `docs/lift-observations.md`.
