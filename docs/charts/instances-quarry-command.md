# Quarry command chart

Read from game 30261102_0 with `scripts/reference_function.py`.

## Quarry in a Conflict match

Scenario: `Ballista: /quarry in a match sends c2s 0x01A action 0x15`.

### Question

What does `/quarry` check, and what does it send, in a match and outside one?

### Rule

1. The player's record must have the match flag (bit 10 of `+0x1D0`), and the player's state byte must not be 8, 9 or 0x28 to 0x2B.
   Otherwise the command prints system message 167 and sends nothing. A trial outdoors showed that refusal.
2. The client's action state must be free (value 0x60). Otherwise nothing happens, with no message.
3. The client sends c2s 0x01A with action 0x15 on the player itself. The two extra values are 0.

- `/sprint` and `/scout` have the same shape, with actions 0x16 and 0x17.
- The number of Petras is not tested.

### Where it was read

Command handler `f_1007ee90`, table entry `0x10358464`. Match test `f_101cd920`. Action sender `f_100780a0`.
Siblings `f_1007ef50` (0x16) and `f_1007eef0` (0x17).
Refusal row: `/quarry with no argument, outdoors`.

### Unknowns

- Enter on the Quarry row of the self action list sends the same packet as `/quarry` (reference c2s tap, 2027-01-02).
- What the server answers. LSB does not run a match.
