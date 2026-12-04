# Lock bundle 9mxi leg L run sheet (zone 100)

Author: survey-a0a0-w41, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`.
Continues [leg G](lock-bundle-9mxi-legG-runsheet-20261204.md) and its [observations](lock-bundle-9mxi-legG-paired-observations-20261204.json).

Gaps run here: "Mog Cowboy: exchange bovine brands for rewards". Open gaps of this bundle that leg L does not run : "Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray", "Gobbie Mystrix talk preset 7: inventory-full second line ('You cannot obtain the / Come back after sorting your inventory.')", "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation", "Orvail Box Key: purchase and one-per-hour refusal", "Adoulin notorious monsters: reward-box eligibility, opening and expiry", "Ancestry Moogle: inspect equipment affected by a gender change", "Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085)", "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them". Also "Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards", "Chocobo Racing: combine same-type race trophies into one display".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 100, `mog-cowboy-talk-71-78`, actor 17187573 index 757 | `!zone 100`, `!pos -143.343 -59.835 233.347 100`, `!exec GetNPCByID(17187573):setStatus(0)` (the Moogle is disabled on a fresh server and does not spawn without it), `!additem 2677 1`, `!exec player:setLocalVar('synAward',1)`; Talk, pick prize row 1, then row 3, then the last row | prize text, confirm query, option, exchange lines | other prize rows |
| 2 | same, refusal | `!exec player:setLocalVar('synCost',2)` with 1 card; Talk, pick row 2, confirm | refusal line, option | refusal with too few brands |

Run the `setStatus(0)` line once per server start, before the first Talk, and confirm the Moogle appears in the reference entities list. Stop at the first fixture failure and record it.
