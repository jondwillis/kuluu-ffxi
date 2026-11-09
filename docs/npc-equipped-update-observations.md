# Original NPC update flag contract

This read-only research supports `kuluu-next-48rn`.
It used the identified October original main module and reference pin `feca21f0ad3393a44d6b87f328949f805cecd60e`.
The original packed `FFXiMain.dll` SHA-256 is:

`042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872`

The investigated unpacked `FFXiMain.dll` SHA-256 is:

`e53eb32def76ed80d73629e04bcca7702f026c51cf93b25aedce33de6cc7d2cf`

The October function metadata SHA-256 is:

`250a16cb455aa600dbbb4bdf3c0b2b28ae018d29f6e670c7c6f063f1f026de46`

Private evidence remains under `artifacts/npc-look-discrepancy-20261109/original-update-flags/`.
Its `original-branches-private.json` records registration, instruction spans, and the dispatch table.
Its SHA-256 is `adbc4cd0efc37a9a420f423eac7b1ef8332c3e82a264780f51cda63f2bc3a360`.
The private `seals.json` records reviewed source and research identities.
Its SHA-256 is `52f04ed259ffdd2363e9fb57e25d24dec8e1ffca215568f5bbc20f6ed2eb3e6a`.
Guest addresses, layouts, and instruction bytes remain private.
Generated translation supplied navigation only; original PE bytes verified every retained instruction.
Existing static-NPC packet observations and the operational producer report were reviewed first.
Operational server code did not establish client behavior.

## Bounded branch result

The original registration assigns opcode `0x0E` to the investigated NPC handler.
Its equipped appearance branch requires the equipment-update bit `0x10`.
Low-three-bit appearance kinds one and seven have separate branches with this same gate.
The kind-one callee updates race, hair, and eight equipment slots.
Changed slots set corresponding model-update bits.
The detailed kind-seven callee semantics were not traced.

For an initialized kind-one NPC with a dynamic entity index:

| Update flags | Name branch | Equipment branch |
| --- | --- | --- |
| `0x09` | Ordinary name update admitted by `0x08` | Skipped because `0x10` is absent |
| `0x57` | Extended equipped name admitted by `0x40` | Admitted by `0x10` |
| `0x01` | Neither dynamic name flag is present | Skipped because `0x10` is absent |

The ordinary and extended name branches read different payload regions.
The ordinary name region overlaps equipment storage.
The gates select distinct consumers despite that overlap.
Consequently, name payload bytes do not authorize replacing existing equipment when the equipment-update bit is absent.

The equipment column also holds for appearance kind seven's separate gate.
Its extended-name behavior is not established by this table.
These are branch admissions, not unconditional successful state changes.
Earlier index, identity, allocation, and lifecycle guards remain applicable.
The name setter also has a separate existing-state guard.
An uninitialized equipped entity requires a complete initial mask.
An ordinary name packet alone does not establish initial equipped appearance.
Lower entity-index ranges have additional data-file and fallback name paths outside this bounded dynamic case.

## Existing runtime observation route

The current `xi.game` adapter already exposes read-only entity getters.
Use `entity_by_server_id` and validate `ServerId` plus `TargetIndex` before reading the subject.
The relevant getters are `Name`, `Race`, `Look.Hair`, and the eight named `Look` equipment fields.
`ModelUpdateFlags`, `ActorPointer`, and `Status` provide separate diagnostic state.
An actor pointer does not prove parsed model readiness or visible rendering.
Model-update flags can be consumed between samples; zero alone does not prove no update occurred.

The getter adapter's field labels have attributed layout provenance.
The original kind-one callee corroborates the race, hair, equipment, and update-flag storage used for this narrow readback.
This does not validate every adapter field or model interpretation.
Existing `xi.packets.last` and bounded subject-filtered `packet_in` callbacks provide the actual raw packet boundary.
No new hook, guest write, function call, or FFI is required.

Capture initial and ordinary packets, typed appearance and name readbacks, then actual rendered output.
Keep packet receipt, original state publication, model processing, and rendered appearance distinct.
The existing qualified static packets carry canonical equipment but do not establish ordinary renamed-update consumption.
The owned reference trial remains responsible for that missing runtime evidence.

## Scope

No client, server, database, or GPU work occurred during this research.
No production source or native behavior changed.
The original branch result corroborates decoder ownership; it does not establish which packet caused the earlier native corruption.
Actual producer boundaries and matched original readbacks remain required for that attribution.
An independent implementer can use this contract to preserve established appearance when an ordinary update omits equipment authority.
This binary research is separate from later native implementation.
