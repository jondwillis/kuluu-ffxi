# Lock bundle 43ya leg F run sheet (Mog Garden p0-zero refusal Trade presets)

Author: survey-a0a0-w43, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`, slot 2). Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`.
Continues leg E (`docs/lock-bundle-43ya-legE-paired-observations-survey-a0a0-w38-20261204.json`). Bundle `kuluu-next-43ya`.
Result: [observations](lock-bundle-43ya-legF-paired-observations-survey-a0a0-w43-20261204.json).
The screen is locked. Evidence is reference control `capture` frames (XIF1, 16-byte header then BGRA, converted) and `chat_log` mode 190, Kuluu key-drive screenshots and agent events.

## Members (one hold, zone 280, fixtures `mog-garden-furrow-1012-1014`, `mog-garden-grove-1017-1032`, `mog-garden-vein-1041-1056`, `mog-garden-pond-dredger-1003`)

| # | Gap scenario text | Actor, index, `!pos` | synT | Reference text | Kuluu text | Result |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | "Mog Garden: furrow, grove, vein and pond p0-zero refusal Trade presets" (furrow plant) | 17924128, 32, `3 0.1 2.053 280` | 2 | `Plant   in your garden?`, query `Plant the ?` | `Plant a . in your garden?`, `Plant the .?` | different |
| 2 | same (furrow fertilize) | same | 4 | `Fertilize the furrow with the ?`, `Use the ?` | `... the .?`, `Use the .?` | different |
| 3 | same (grove) | 17924132, 36, `-12 0.5 0.9 280` | 2 | `You cannot use that  on the grove.` | `... that . on the grove.` | different |
| 4 | same (vein) | 17924139, 43, `8 -1.6 17.7 280` | 2 | `You cannot pour   on a mineral vein.` | `... pour a . on a mineral vein.` | different |
| 5 | same (pond) | 17924147, 51, `0.5 1.0 11.889 280` | 3 | `You cannot use that here.` | same | matched |

Differences are one defect: an item placeholder with item id 0 expands to nothing in the reference and to `a .` or `.` in Kuluu (`kuluu-next-yxn4.56`, needs-fix).

## Inputs per member

1. `!exec for i=17924128,17924150 do local n=GetNPCByID(i) if n then n:setStatus(0) end end`; `!additem 17396 3` (2 s apart).
2. Reference: `reference_trade.py --port P --index I --slot 8:1 --pos "<pos>"`; send `!exec player:setLocalVar("synT",N)` about 19 s after it starts.
   The script may stop at the quantity prompt: press Enter, Right four times, Enter. Then press Enter to page the event text.
3. Kuluu: `!pos <pos>`, then `!exec player:setLocalVar('synT',N)`, then agent `npc_trade` with the inventory slot of the added stack (13; slot 12 was locked), then key-drive Enter.
4. `!pos` clears local vars: set synT after the rezone. End both clients by own PID; `local 2 lock release`.

Scorecard rows and the census gap are updated; see the observations file.

## Other open gaps naming the bundle (not run in leg F)

- Mog Garden: gathering actors other than the first furrow (more furrows, groves, veins, pond dredger) and furrow Trade
- Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result
- Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection
- Monster rearing: choose a creature and parenting style, then observe its growth
- Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars
- Mog Garden: furrow presets 2-8, grove, vein and pond Trade presets, and the second and later furrows, groves and veins
- Mog Garden: furrow, grove, vein and pond Trade presets and the second grove and pond

Leg E and leg C scored most of these; the remainder need a catch, shore state or growth the overlay cannot produce.
