# Lock bundle 9mxi leg M run sheet (zones 245 and 230)

Author: survey-a0a0-w67, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`.
Continues [leg L](lock-bundle-9mxi-legL-runsheet-20261204.md) and its [observations](lock-bundle-9mxi-legL-paired-observations-20261204.json).
Screen is locked: use control `screenshot` for the reference and key-drive `screenshot` for Kuluu. No timed frames.

Gaps run here: "Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085)", "Gobbie Mystrix talk preset 7: inventory-full second line ('You cannot obtain the / Come back after sorting your inventory.')".
Open gaps of this bundle that leg M does not run (no fixture or other legs): "Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray", "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation", "Orvail Box Key: purchase and one-per-hour refusal", "Adoulin notorious monsters: reward-box eligibility, opening and expiry", "Ancestry Moogle: inspect equipment affected by a gender change", "Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them", "Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards", "Chocobo Racing: combine same-type race trophies into one display".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 245, `greyson-talk-20082-20085`, actor 17781000 index 264 | `!pos -92 -0.255 -168 245` twice; `!exec player:setLocalVar('synS',1)`; Talk; screenshot the 20084 menu; pick each row once (re-Talk between rows) | menu rows, order, default, reply lines, option | event 20084 menu and reply rows (all succeed) |
| 2 | same | synS 2 (Mars ok, Venus short), 3 (orbs short, month limit), 4 (gil short), 5 (carry limit); Talk, pick the failing row | refusal lines 11071, 11075, 11074, 11111 | refusal rows |
| 3 | same | synS 6; Talk | line 11110 total of 12 vouchers | event 20085 line |
| 4 | 230, `gobbie-mystrix-presets-4000-4014`, actor 17719641 index 345 | `!pos 106 4 53.5 230` twice; synS 7; Talk by agent action; Return through lines; screenshot after the continue marker in both | both lines of the full-inventory text, line mode | Gobbie preset 7 second line |

Selectors reset on a zone change. Stop at the first fixture failure and record it.

## Result (survey-a0a0-w72, 2026-12-04, local slot 2)

Members 2 to 4 ran, plus buy-all on synS 1 and 2. Observations: the `continuation` entry in [the observations file](lock-bundle-9mxi-legM-paired-observations-20261204.json).
synS 3, 4 and 5 and both buy-all rows match. synS 6 matches except the item-name span (kuluu-next-ytaq). Gobbie preset 7 differs: Kuluu prints `the ..` and does not indent the second line (kuluu-next-0kt5).
Harness note: after an event ends, the next Talk often reads synS as 0. End the event, wait 3 s, re-set synS, then Talk again.
