# Lock bundle 43ya leg B run sheet (Rendezvous Point, Ajahkeem, Mog Garden leftovers)

Author: survey-a0a0-w17, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Extends the [43ya run sheet](lock-bundle-43ya-runsheet-20261203.md) blocks Z231, Z243 and Z280. Bundle `kuluu-next-43ya`.
Prior evidence: `docs/lock-bundle-43ya-paired-observations-survey-5ef9-w89-20261204.json` (furrow, net, flotsam paired).
Chacharoon (gaps 386, 387) is skipped: `docs/lock-bundle-9mxi-legG-paired-observations-20261204.json` scored it under bundle 9mxi.

## Members (run order, one hold)

| # | Gap scenario text | Zone, fixture, actor | Inputs (both clients, GM lines 3 s apart) | Capture | Scores |
| --- | --- | --- | --- | --- | --- |
| 1 | Adventuring Fellow: choose a combat style (13744-13755) and its acknowledgement (13756-13767), and the post-Yes 'What do you say?' query | 231, `rendezvous-point-talk-779-781`, actor 17723650 | `!zone 231`, `!pos 108.392 -0.199 -11.292 231`, `rpScen` 1, Talk, Yes, combat styles | frame per list, `0x5b` option | 437 |
| 2 | Adventuring Fellow: change headwear and fashionable equipment at the Rendezvous Point | 231, same | headwear row, fashion row | frame per list | 438 |
| 3 | Adventuring Fellow: earn Fellow Points and exchange them for fellow items | 243, `ajahkeem-fellow-points-10104-10106`, actor 17772771; `fellow_point` 500 | `synS` 1, Talk, Spend, item lists | frame per list | 517 |
| 4 | Mog Garden: gathering actors other than the first furrow (more furrows, groves, veins, pond dredger) and furrow Trade | 280, `mog-garden-pond-dredger-1003`, `mog-garden-grove-1017-1032`, `mog-garden-vein-1041-1056` | reveal `!exec`, `synS` 1 at each actor, Talk | frame per query | 157 residual |

Other open gaps naming the bundle, run only if time remains after member 4:

- Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result (synT 1 to 3, no reference trade driver).
- Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection (not producible by the overlay).
- Monster rearing: choose a creature and parenting style, then observe its growth (Chacharoon, scored partly by 9mxi leg G).
- Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars (same).

Stop a member at its first fixture failure and record it. Member 4 runs only if time remains.

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; build current `target/debug/kuluu`.
2. Lease a pair, reference control port, key-drive port; `local any lock acquire`; record slot and host.
3. Creds via `local N creds`; seed `char_points.fellow_point` 500; place both characters; launch reference with `run-reference.py`, Kuluu with `run-client.py --menu-profile baseline`.
4. Per member: place, set vars after `!pos`, pair, capture, record.
5. End both clients by `/shutdown` or own PID; release leases; `local N lock release`.
