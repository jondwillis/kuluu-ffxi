# Lock bundle 9mxi leg I run sheet (zones 289, 245, 288, 104, 70, 280)

Author: survey-a0a0-w24, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Matches gaps by scenario text. Continues [leg H](lock-bundle-9mxi-legH-runsheet-20261204.md) and its [observations](lock-bundle-9mxi-legH-paired-observations-20261204.json).

Gaps run here: "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation", "Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards", "Stinknix: Celestite event 20071 (synS 2) in Kuluu", "Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending", "Chocobo Racing: combine same-type race trophies into one display", "Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result".

Open gaps of this bundle that leg I does not run (other legs or no fixture): "Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray", "Gobbie Mystrix talk preset 7: inventory-full second line ('You cannot obtain the / Come back after sorting your inventory.')", "Orvail Box Key: purchase and one-per-hour refusal", "Adoulin notorious monsters: reward-box eligibility, opening and expiry", "Ancestry Moogle: inspect equipment affected by a gender change", "Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085)", "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart; local vars set after each `!pos`) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 289, `dremi-talk-9700-9704`, actor 17961711 at `-10 -34 -457` | `vsScen` 12 with `vsStatus` 1 then 3, Talk; `vsScen` 13 and 14, Talk. Unkillable and no mobs, as in leg H | frame, status ribbon, event text | status 602 lines 7835 and 7829, nazar rows |
| 2 | 245, `stinknix-shop-20070-20071`, actor 17780841 at `-51.072 5.149 -119.2` | `synS` 2, Talk; end the event in Kuluu with agent `end_event` | event text, frame | Stinknix event 20071 |
| 3 | 288, `geas-fete-qm-affi-register-9200-9708`, `???` 17957437 | `gfReward` 2, silt 1000, Yes; open Status, Currencies 2 on both | frame | Currencies 2 totals, reference receipt lines |
| 4 | 104, `hotcold-field-jugner-901`, Alexius 17203813 | `synS` 0 Talk steps 1 to 9, then 1, 2, 5; frame per Talk | frame, chat log | field marker, dig lines 8646 to 8657 |
| 5 | 70, `michaela-talk-404-405` and `michaela-trophy-trade-staging`, actor 17064140 | Trade two cups 303, then the mixed pair, then cancel; reference trade through key events | frame | trophy Trade event and params |
| 6 | 280, `mog-garden-coastal-net-1005`, actor 17924149 at `18 1.883 -28` | `synT` 1 to 3, Trade; reference trade through key events | frame | coastal net Trade lines |

Stop a member at its first fixture failure and record it. If the reference cannot Trade through key events, record `unpaired` for members 5 and 6.

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; copy the built Kuluu to `build/w24/kuluu`.
2. Lease a pair, reference control port, key-drive port; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; launch reference with `run-reference.py`, Kuluu with `run-client.py --menu-profile baseline`.
4. Gate each Return on the reference menu state.
5. Exit both clients by own PID; release leases; `local N lock release`.
