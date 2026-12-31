# Equipment status snapshots

`EquipmentStatusPlugin` requests authoritative character status when Equipment or Status opens, once per session of the window.
Equipment sends two requests and Status one. See [the status query](charts/packet-request-bytes.md#status-query).
Candidate lists and storage drill-downs remain within that session.
Closing Equipment, zoning, or disconnecting resets its request lifecycle.

A change made in the Equipment window is followed by a character-status request. `/equip` and an equipment set send none.
Equipment presentation uses the resulting snapshot without local combat-stat formulas.
`EquipmentUiPlugin` owns the displayed Attack, Defense, and eight signed elemental values.

## Executable observations

The comparison used native commit `05e6caa` and reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Both clients used retail assets, baseline settings, muted audio, and a 1280×720 logical viewport.
The reference retained its recorded control, pointer, and audio adapters.
Effective graphics settings, executable hashes, game identity, inputs, and captures are archived under `artifacts/equipment-resistance-20261103/`.

The reference used its Equipment UI; native used exact-instance session Equip commands.
This observation verifies the status pipeline and presentation, rather than the native activation boundary.
Existing Equipment interaction observations cover that boundary separately.

Resistance vectors follow Fire, Ice, Wind, Earth, Lightning, Water, Light, and Dark order.
Each row matched exactly in both clients, including the visible signed values.

| Settled state | Resistance vector | Defense |
| --- | --- | --- |
| Original gear | `0,0,0,0,0,0,0,0` | 24 |
| Snowman Cap | `-12,12,0,0,0,0,0,0` | 25 |
| Add Carpenter's Smock | `-12,12,2,2,0,0,0,0` | 26 |
| Add Tanner's Cuffs | `-12,12,2,2,2,0,0,2` | 26 |
| Add Bronze Moogle Belt | `-12,12,2,2,2,1,0,2` | 26 |
| Replace cap with Shaded Spectacles | `0,0,2,2,2,1,1,2` | 26 |
| Remove headgear | `0,0,2,2,2,1,0,2` | 25 |
| Restore Hume Tunic | `0,0,0,0,2,1,0,2` | 24 |
| Restore Hume Gloves | `0,0,0,0,0,1,0,0` | 24 |
| Remove belt | `0,0,0,0,0,0,0,0` | 24 |

Reference gear actions sent `0x050` followed by `0x061` within the same observed frame.
Replies arrived one through seven frames later; the player-state observer recorded new values on the following frame.
Reopening Equipment preserved the restored values.

Original Main slots remained unchanged: Readability had an Onion Sword, while Cleanup had no weapon.
Their Attack values remained 14 and 16 respectively; this trial does not compare Attack formulas.
The native typeface remains an intentional presentation difference.

## Query cadence

Four quiet reference entries each emitted two `0x061` requests.
Their separations were 48, 43, 42, and 36 observed frames.
No gear change or pointer input occurred between each pair.
The cause was read from the executable on 2026-12-30: two owners ask, and the 1 s send interval delays the second.
[The status query](charts/packet-request-bytes.md#status-query) gives the rule. Kuluu follows it; the timing has no paired trial.

## Restoration

Both clients restored their original gear and exited normally with status zero.
All ten signed fixture instances were removed after logout.
Before-and-after database snapshots matched for inventory, equipment, position, GM level, HP, and MP.
No server-time setting changed.
The archived `verification.json` records exact-value checks, excluded inputs, rendered review, and restoration results.
