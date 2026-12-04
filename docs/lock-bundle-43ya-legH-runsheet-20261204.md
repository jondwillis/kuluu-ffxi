# Lock bundle 43ya leg H run sheet (Mog Garden net catch, flotsam collection, entry and gathering)

Author: survey-a0a0-w77, 2026-12-04. Label: `synthetic provider (not LSB-produced behaviour)`. Bundle `kuluu-next-43ya`. Not run: no member is producible (see below).

## Branch audit

| Gap | Branch | Status | Evidence |
| --- | --- | --- | --- |
| "Mog Garden: entry, Pond/Coppice/Mineral vein gathering and Garden furrows" | furrow, grove, vein, pond Talk, presets and Trade; entry menu rows | paired in legs A to F; entry and furnishing rows sit in the mog-house shard with their own needs-fix Beads | [leg F](lock-bundle-43ya-legF-paired-observations-survey-a0a0-w43-20261204.json), w89 file |
| "Mog Garden: collect a saltwater catch from the coastal fishing net" | rank line, bait, Trade, Raise the net? | paired (legs C, E, w89) | [leg E](lock-bundle-43ya-legE-paired-observations-survey-a0a0-w38-20261204.json) |
| same | catch award after end parameter 0 | not producible: server `onEventFinish` work, overlay has no finish handler | leg G decode |
| "Mog Garden: collect shoreline flotsam and inspect the shore after collection" | Talk, Pick it up. query, 7413 Posthaste/Wait, zero reply | paired (leg G, w89) | [leg G](lock-bundle-43ya-legG-paired-observations-survey-a0a0-w60-20261204.json) |
| same | award or discard and shore state after end parameter 1 or 2 | not producible by the current overlay | leg G decode |

Result: every branch the current overlays produce is paired. The two remaining branches need an `onEventFinish` overlay, filed as `kuluu-next-f6s0.24.8.1`. A hold on a local server would repeat scored members, so none was acquired.

## Members for the next hold (after `kuluu-next-f6s0.24.8.1`)

| # | Fixture | Inputs | Expected |
| --- | --- | --- | --- |
| 1 | `mog-garden-coastal-net-1005`, actor 17924149 | reveal `!exec`, synS 1, Talk, Yes | Obtained line and net scene, both clients |
| 2 | `mog-garden-flotsam-1065`, actor 17924150 | reveal, synS 2, synU 2, Pick it up. | Obtained or dispose line; actor state after |
| 3 | same | synU 3, Posthaste | actor state after end parameter 2 |

Run with `python3 scripts/synthetic_provider.py local any lock acquire`, release at the end, record server, slot and host.
