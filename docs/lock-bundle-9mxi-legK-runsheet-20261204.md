# Lock bundle 9mxi leg K run sheet (zone 70)

Author: survey-a0a0-w39, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Matches gaps by scenario text. Continues [leg J](lock-bundle-9mxi-legJ-runsheet-20261204.md) and its [observations](lock-bundle-9mxi-legJ-paired-observations-20261204.json).
Reference Trade route (kuluu-next-17g0): `scripts/reference_trade.py --index 204 --slot ROW --slot ROW --pos "-319.4 0 -527 70"`; second slot is Right then Enter from the grid.

Gaps run here: "Chocobo Racing: combine same-type race trophies into one display". The Geas Fete residual ("Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards": tooth, time limit, receipt lines) needs no multi-item Trade, so leg K does not run it.

Open gaps of this bundle that leg K does not run (other legs or no fixture): "Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray", "Gobbie Mystrix talk preset 7: inventory-full second line ('You cannot obtain the / Come back after sorting your inventory.')", "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation", "Orvail Box Key: purchase and one-per-hour refusal", "Adoulin notorious monsters: reward-box eligibility, opening and expiry", "Ancestry Moogle: inspect equipment affected by a gender change", "Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085)", "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 70, `michaela-talk-404-405` and `michaela-trophy-trade-staging`, actor 17064140 index 204 | `!zone 70`, `!pos -319.4 0 -527 70`, `!additem 303 1` twice and `!additem 304 1`; Trade two cups 303, then 303 with 304; reference through `reference_trade.py`, Kuluu through agent `npc_trade` | frame per step, Kuluu event dialog, reference chat text | multi-item trophy Trade event and params |

Stop at the first fixture failure and record it.

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; use `build/w35/kuluu`.
2. Lease a pair, reference control port, key-drive port; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; launch reference with `run-reference.py`, Kuluu with `run-client.py --menu-profile baseline`.
4. Gate each Return on the reference menu state.
5. Exit both clients by own PID; release leases; `local N lock release`.
