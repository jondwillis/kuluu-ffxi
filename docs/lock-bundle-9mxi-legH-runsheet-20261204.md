# Lock bundle 9mxi leg H run sheet (zones 288, 289, 291)

Author: survey-a0a0-w11, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Matches gaps by scenario text. Continues [leg G](lock-bundle-9mxi-legG-runsheet-20261204.md). Blocks Z9 and Z10 of the [bundle run sheet](lock-bundle-9mxi-runsheet-20261203.md).

Gaps: "Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards" (needs 9mxi residuals), "Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation".

## Members (run order, one hold)

| # | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart; local vars set after each `!pos`) | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | 288, `geas-fete-qm-affi-register-9200-9708`: `???` 17957437 at `-238 0 609.5`, Affi 17957449, Register 17957450 | `!zone 288`; `!pos` twice; `!addkeyitem 2895`; `gfRefuse` 2, Talk `???`, pick a row, Yes; then `gfRefuse` 0, `gfReward` 2, `!addcurrency escha_silt 1000`, Talk, Yes | event text stream, one frame per query | refusal 7689 to 7696 (2), payout lines, Currencies 2 totals |
| 2 | 288, same: Register 17957450 at `-357 0.16 -169` | `rdS` 1, Talk; `gfMask` 5, Talk `???` | frame | Register rows, sparse offer menu |
| 3 | 289, `dremi-talk-9700-9704`, actor 17961711 at `-10 -34 -457` | `vsScen` 12 with `vsStatus` 1 then 3, Talk; `vsScen` 13 and 14, Talk | frame, status ribbon | status 602 lines 7835 and 7829, nazar rows |
| 4 | 291, `vorseal-shiftrix-9700-9704`, actor 17969977 at `-502 -19.4 -484` | `!zone 291`; `!pos` twice; `vsScen` 3, Talk | frame | Shiftrix introduction and status lines |

Stop a member at its first fixture failure and record it. Not run on purpose: 362 trade presets and Michaela trade (no reference trade driver), Stinknix synS 2 (long cutscene).

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; copy the built Kuluu to `build/w11/kuluu`.
2. Lease a pair, reference control port 54710, key-drive port 54711; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; launch reference with `run-reference.py` (no `--reference-root`), Kuluu with `run-client.py --menu-profile baseline`.
4. Gate each Return on the reference menu state; reference `target` after Escape and 1 s.
5. Exit both clients by own PID; release leases; `local N lock release`.
