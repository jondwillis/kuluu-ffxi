# Lock bundle 43ya leg C run sheet (Mog Garden provider residuals)

Author: survey-a0a0-w34, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Continues [leg B](lock-bundle-43ya-legB-runsheet-20261204.md) and its [observations](lock-bundle-43ya-paired-observations-survey-a0a0-w17-20261204.json). Bundle `kuluu-next-43ya`.
The screen is locked: window capture returns 0 frames. Evidence is reference control-port screenshots, Kuluu key-drive screenshots, chat text and Kuluu agent events, matched by sequence.
Reference Trade: try the reference Trade command once (target the NPC, then Trade from the menu; `kuluu-next-17g0`). On failure skip every Trade scenario and record `unpaired`.

## Members (run order, one hold, zone 280)

| # | Gap scenario text | Fixture, actor | Inputs (GM lines 2 s or more apart, local vars set after `!pos`) | Scores |
| --- | --- | --- | --- | --- |
| 1 | "Mog Garden: furrow presets 2-8, grove, vein and pond Trade presets, and the second and later furrows, groves and veins" | `mog-garden-furrow-1012-1014`, furrow 17924128 | reveal `!exec`, `synS` 2 to 8, Talk each | furrow stage lines |
| 2 | "Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result" | `mog-garden-coastal-net-1005`, actor 17924149 | `synT` 1 to 3, Trade through the reference Trade command | net Trade lines |
| 3 | "Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection" | `mog-garden-flotsam-1065`, actor 17924150 | `synS` 2, Talk, record the 7413 query or its absence | flotsam item query |
| 4 | "Mog Garden: gathering actors other than the first furrow (more furrows, groves, veins, pond dredger) and furrow Trade" | `mog-garden-grove-1017-1032`, `mog-garden-vein-1041-1056`, `mog-garden-pond-dredger-1003` | second actors 17924129, 17924133, 17924140; Trade presets | second-actor and Trade lines |

Gap "Mog Garden: collect a saltwater catch from the coastal fishing net" and "Mog Garden: entry, Pond/Coppice/Mineral vein gathering and Garden furrows" are scored through members 1 to 4.

Chacharoon gaps (scored under bundle 9mxi, see leg B), not run here: "Monster rearing: choose a creature and parenting style, then observe its growth", "Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars".

Run result: members 1 (presets 2-8) and 4 (second furrow and vein) and the net Trade refusal paired; see [observations](lock-bundle-43ya-legC-paired-observations-survey-a0a0-w34-20261204.json). Residual gaps: "Mog Garden: furrow, grove, vein and pond Trade presets and the second grove and pond", "Mog Garden: coastal fishing net accepted-bait Trade lines and the catch result".

## Checklist

1. `hub_push.py --sync`; `host_capacity.py`; `local any lock acquire`; record slot and host.
2. Creds via `local N creds`; place both characters in 280; launch gated runners.
3. Per member: place, set vars after `!pos`, pair, capture, record. Stop at the first fixture failure.
4. End both clients by own PID; release leases; `local N lock release`.
