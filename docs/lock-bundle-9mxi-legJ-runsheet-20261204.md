# Lock bundle 9mxi leg J run sheet (zone 70)

Author: survey-a0a0-w35, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Matches gaps by scenario text. Continues [leg I](lock-bundle-9mxi-legI-runsheet-20261204.md) and its [observations](lock-bundle-9mxi-legI-paired-observations-20261204.json).
Reference Trade route (kuluu-next-17g0): target the NPC by control `target` index; numpad- opens Commands; Trade is row 8; Enter; pick the item; Right 4 times to OK; Enter.

Gaps run here: "Chocobo Racing: combine same-type race trophies into one display", "Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards" (Currencies 2 totals only).

Open gaps of this bundle that leg J does not run (other legs or no fixture): "Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray", "Gobbie Mystrix talk preset 7: inventory-full second line ('You cannot obtain the / Come back after sorting your inventory.')", "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation", "Orvail Box Key: purchase and one-per-hour refusal", "Adoulin notorious monsters: reward-box eligibility, opening and expiry", "Ancestry Moogle: inspect equipment affected by a gender change", "Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085)", "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 70, `michaela-talk-404-405` and `michaela-trophy-trade-staging`, actor 17064140 index 204 | `!zone 70`, `!pos -319.4 0 -527 70`, `!additem 303 1` twice and `!additem 304 1`; Trade two cups 303, then 303 with 304, then cancel; reference through the Commands menu route, Kuluu through agent `npc_trade` | frame per step, Kuluu event dialog, reference chat text | trophy Trade event and params |
| 2 | any zone, same hold | `!addcurrency escha_silt 1000`; try a reference Status > Currencies route by keys; Kuluu Status menu | frame | Currencies 2 totals |

Stop a member at its first fixture failure and record it. Skip member 2 when no reference Currencies route exists.

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; copy the built Kuluu to `build/w35/kuluu`.
2. Lease a pair, reference control port, key-drive port; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; launch reference with `run-reference.py`, Kuluu with `run-client.py --menu-profile baseline`.
4. Gate each Return on the reference menu state.
5. Exit both clients by own PID; release leases; `local N lock release`.
