# Nameplate mark order chart

Read from game 30261102_0 with `scripts/reference_function.py`.

## Level Sync above the mentor mark

Scenario: `Level Sync mark ranks above the mentor mark`.

### Question

A player has several name marks at once. Which one mark does the nameplate show, and does Level Sync hide the mentor mark?

### Rule

The client shows one mark. It takes the first condition that holds, in this order:

| Order | Condition (actor field) | Glyph |
|---|---|---|
| 1 | `+0x124` bit 26 | 0x8E |
| 2 | `+0x124` bit 28 | 0x8F |
| 3 | `+0x210` not zero | 0xAB |
| 4 | the gait and event marks (`+0x1FF`) | 0x9E to 0xA7 |
| 5 | `+0x124` bit 22, GM marks | 0x90, 0xAE to 0xB0 |
| 6 | `+0x128` bits 11 to 13, when `+0x12C` bit 18 is clear | from a table |
| 7 | `+0x1DA` not zero | 0x94 |
| 8 | `+0x140` bit 3 | 0xAC |
| 9 | `+0x124` bit 21 | 0x9D |
| 10 | `+0x124` bit 20 | 0x91 |
| 11 | `+0x130` bit 23, Level Sync | 0xA8 |
| 12 | `+0x130` bit 14 | 0x93 |
| 13 | `+0x130` bit 12, mentor | 0xA2, or 0xB1 for a dynamic actor id |
| 14 | `+0x130` bit 13, new adventurer | 0xA1 |
| 15 | `+0x128` bit 9, bazaar | 0x9C |
| 16 | none | the caller's own mark, for example the linkshell pearl |

So a level-synced mentor shows the Level Sync mark, and the mentor mark comes back when the sync ends.

### Where it was read

Selector `f_10097500`, called from `f_10097840` and `f_10151770`. Level Sync test `0x10097697`, mentor test `0x100976B6`.
A matched trial shows the Level Sync glyph in place of the new adventurer mark (order 11 before 14).

### Unknowns

- No trial showed a mentor under Level Sync.
- The names of orders 1 to 3, 6 to 10 and 12 were not established here.
