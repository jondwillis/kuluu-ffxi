# Lock bundle 9mxi leg G run sheet (zones 70, 100, then 288/289 leftovers)

Author: survey-a0a0-w2, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Matches gaps by scenario text. Extends [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md) blocks B13, B14, B10, B11.

## Members (run order, one hold)

| # | Gap scenario text | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- | --- |
| 1 | National Chocobo Races: registration, Official Race and Private Race | 70, `alangriche-talk-420-429-450`, actor 17063941 | `!pos -499.454 0 -371.542 70` twice; `synU` unset; Talk 11 times (events 420 to 429, 450); each Return through the lines and menus | event dialog stream plus screenshot per query | event 421 to 429 and 450 rows |
| 2 | Mog Cowboy: exchange bovine brands for rewards | 100, `mog-cowboy-talk-71-78`, actor 17187573 | `!pos -143.343 -59.835 233.347 100`; `!additem 2677 12`; `synAward` 1; Talk; pick a prize; read `Event 72 ended with option N.` | menu frame and log | prize menu and option rows |
| 3 | Geas Fete leftovers | 288, `geas-fete-qm-affi-register-9200-9708` Affi 17957449; `grimslight-talk-900` | `!zone 288`; `gfRefuse` 2 at the ???; Affi `vsScen` 3 Talk; `rdS` 1 register | dialog stream plus frame | Affi refusal, register rows |
| 4 | Escha Ru'Aun Vorseal leftovers | 289, `dremi-talk-9700-9704`, actor 17961711 | `vsScen` 8, 10, 12 (page 2, effects, status), then 5, 6 | dialog stream plus frame | Dremi rows |

Stop a member at its first fixture failure and record it. Members 3 and 4 run only if load and context allow.
Not run on purpose: 362 trade presets (no reference trade driver), 445 Shiftrix zone 291 (separate leg), 365 cheer row (not reachable with presets 1 and 3).

## Checklist

1. `hub_push.py --sync`; `host_capacity.py` (done: room for 2 paired workers); build current `target/debug/kuluu`.
2. Lease a pair, reference control port, key-drive port; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; place both characters; launch reference with `run-reference.py`, Kuluu with `run-client.py --menu-profile baseline`.
4. Per member: place, set vars after `!pos` (a zone reload resets local vars), pair, capture, record.
5. Exit both clients by `/shutdown` or own PID; confirm exit; release leases; `local N lock release`.
