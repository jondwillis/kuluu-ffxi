# Lock bundle 43ya leg G run sheet (Mog Garden flotsam update reply and net award mapping)

Author: survey-a0a0-w58, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` baseline, game `30261102_0`, lock image `3177d4f6`. Bundle `kuluu-next-43ya`. Mapping Bead `kuluu-next-f6s0.24.21`.
Continues [leg F](lock-bundle-43ya-legF-runsheet-20261204.md) and the [w53 sweep](lock-bundle-mog-garden-provider-survey-a0a0-w53-20261204.json). Not yet run.

## Decode (static, pinned event file ROM/303/28.DAT, SHA256 a62cf271...)

Method: read the Flotsam block (actor 17924150, event 1065) and the Coastal Fishing Net block (actor 17924149, events 1004 and 1005) from the pinned file. Operand sizes come from `ffxi-event/src/opcode_meta.rs`; work-slot routing from `ffxi-event/src/vm.rs` as evidence only. No bytecode is copied into Kuluu.

Event 1065, in order:
1. Message 7411, query 7412 (`Pick it up.` / `Leave it be.`).
2. Leave it be: end parameter 0x40000000.
3. Pick it up: end parameter 1, then a tag send. The client sends an event update and waits for the s2c 0x05C reply.
4. The script then tests p0 as left by the reply. The start p0 is never read, which is why the w53 and w56 sweeps of start parameters showed no change.
5. p0 nonzero: query 7413 (default Wait). Posthaste sets end parameter 2 and sends another update. Wait ends with end parameter 0x40000000.
6. p0 zero: the event ends with the current end parameter (1 for Pick it up, 2 after Posthaste).

The catch or disposal and the shore state are the server's `onEventFinish` work on end parameter 1 or 2. The overlay does not produce them.

Event 1005 (Talk): message 7410 with the rank, bait line 7408 when p1 is nonzero, query 7399 (`Raise the net?`). Choice 1 ends with 0x40000000, choice 0 plays the net scene and ends with 0. No param selects a catch: the award is server-side after end parameter 0, so no overlay preset can produce it. Event 1004 (Trade): p0 zero gives 7405, p1 zero gives 7404, p1 nonzero gives 7402 and query 7403.

Undecoded: opcodes 0x3D and 0x29 on the p0-zero path of 1065 (not needed for the presets).

## Members (one hold, zone 280, fixture `mog-garden-flotsam-1065`)

| # | Gap scenario text | Actor, `!pos` | Inputs | Expected | Scores |
| --- | --- | --- | --- | --- | --- |
| 1 | "Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection" (Pick it up, reply p0 item) | 17924150, `10.722 1.5 -18.4 280` | reveal `!exec`, `synS` 1, `synU` 3 set after `!pos`, Talk, Pick it up. | 7413 query `Posthaste` / `Wait`, then Posthaste gives 7414 | query 7413 |
| 2 | same (Wait path) | same | `synU` 1, Talk, Pick it up., Wait | query 7413 once, then end | query 7413 Wait |
| 3 | same (zero reply) | same | `synU` 2, Talk, Pick it up. | no 7413, event ends | no query |

Record the 0x05C reply with `xi.packets.last(true,0x5c)` on the reference control port. If the reply arrives but 7413 is absent, the mapping is wrong: file a finding on `kuluu-next-f6s0.24.21`. The shore state after collection stays unproduced.

Gap "Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result" and "Mog Garden: collect a saltwater catch from the coastal fishing net": the catch award is not an event parameter (decode above). Record `unpaired: server-side award` for them; no net member runs.

Chacharoon gaps, not run here and not part of this mapping: "Monster rearing: choose a creature and parenting style, then observe its growth", "Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars".

## Checklist

1. `hub_push.py --sync`; `local any lock acquire`; record slot and host.
2. Place both characters with `python3 scripts/synthetic_provider.py place <char> mog-garden-flotsam-1065`; reveal actors.
3. Set vars after `!pos` (it clears local vars). Pair each member; capture reference and Kuluu.
4. End both clients by own PID; `local N lock release`.
