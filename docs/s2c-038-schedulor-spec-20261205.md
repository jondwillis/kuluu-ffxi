# s2c 0x038 SCHEDULOR specification (static research, 2026-12-05)

Bead: kuluu-next-dwfc.5.30. Actor: impl-038-w76. Mode: static research only. No client was launched.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
- Game: install `build/game-installs/30261102_0`. `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Dangruf Wadi model DAT: file 291, `ROM/0/52.DAT`, SHA-256 `01980b398442673af7ee11a683b131ee3941e9afd48f01fa49590aca3c4e79c3`.
- The generated C is evidence only. Kuluu holds no copy of it.

## Layout

The packet is 20 bytes. The u16 header is 0x0A38: the low 9 bits are the id, and the high 7 bits are the size in 4-byte words (5 x 4 = 20). Offsets are from the packet start.

| Offset | Type | Field | Meaning |
| --- | --- | --- | --- |
| 0x00 | u16 | id and size | id 0x038, size 5 words |
| 0x02 | u16 | sequence | |
| 0x04 | u32 | UniqueNoCas | Server id of the actor that runs the routine |
| 0x08 | u32 | UniqueNoTar | Server id of the routine target |
| 0x0C | [u8; 4] | routine name | FourCC, in byte order (`kan1` is `6B 61 6E 31`) |
| 0x10 | u16 | ActIndexCast | Entity-table index of the actor |
| 0x12 | u16 | ActIndexTar | Entity-table index of the target |

The layout is the same as 0x039 MAPSCHEDULOR. The LSB header `0x038_schedulor.h` has the same offsets. A build-time pin checks them (`ffxi-proto/src/decode/schedulor.rs`).

Example, the Dangruf Wadi geyser trigger: `38 0A 00 00 69 F1 0B 01 69 F1 0B 01 6B 61 6E 31 69 01 69 01`. Actor and target are 17559913 (index 0x169). The routine is `kan1`.

## Semantics

Evidence: handler `f_1009dee0` (funcs_010.c). `f_10094190` registers it at 0x10094513.

1. The handler checks both indices against the entity table bounds (0x10086fc0).
2. Both entity-table slots (0x10481ca0) must hold an actor. The actor's server id (+0x78) must equal the packet id. A mismatch drops the packet.
3. Both actors need state bit 9 at +0x120.
4. Global flag 0x800 together with byte 0x10488ff8 drops the packet. Global flag 0x20 drops it when either actor has +0x120 bit 7.
5. Either actor with +0x124 bit 29 drops the packet.
6. Name `hov1` has an extra gate (0x100adee0, option 0x92).
7. The handler then calls the actor model's routine start (vtable +0x298) with the name, the target model, and 0. The call is at 0x1009e079.

Vtable +0x298 is the same slot that event op 0x2C SCHEDULOR uses. The packet is therefore the event op without an event context.

The routine search (`f_100cee40`) first looks in the actor's own resources. A widening search (`f_100ce480`) follows, then the global system DAT. The widening stops at the actor's own DAT root, so the search never reaches the zone model DAT (correction of the earlier medium-confidence claim; see `docs/s2c-038-routine-lookup-research-20261206.md`). The Dangruf geyser routines `kan1`..`kan3` exist only in the zone model DAT. Their actors are model-50 `blank` NPCs 17559913..17559915. A 0x038 naming them starts nothing. Only s2c 0x039 with the actor fields set searches the zone DAT (`docs/s2c-039-mapschedulor-spec-20261206.md`).

`kan1` timeline from the zone DAT: sound `skan` (2038) and steam and splash generators from frame 0. Stage `wave` (0x2C) at frame 920 for 500 frames draws no element. The routine ends at frame 2800, about 47 s.

## Kuluu implementation

- `ffxi_proto::decode::Schedulor` decodes the body.
- `kuluu-session` emits `AgentEvent::ActorRoutineStart` with `zone_dat` false. The snapshot carries it as `ViewerEvent::ActorRoutineStarted` (protocol v109, `zone_dat` since v111).
- `ServerActorRoutinePlugin` (`kuluu-render/src/scheduler_runtime/server_routine.rs`) starts the routine. It drops the event unless both actors are tracked. It tries the actor's own routines, then the global DAT. It does not search the zone DAT. A miss starts nothing.
- Zone model DAT generators place in zone coordinates (`ActionAssets::zone_space_unattached`). This also applies to MAPSCHEDULOR routines.

Not implemented, known gaps:

- the actor state bits (+0x120 bits 7 and 9, +0x124 bit 29);
- the global 0x800 and 0x20 gates;
- the `hov1` option 0x92 gate;
- the narrower search of look types 2..4 (the model's own root only, no global DAT).

## Kuluu check

1. `!pos -426.21 4.1 -4.3 191 171`.
2. `!exec GetNPCByID(17559913):entityAnimationPacket('kan1')` sends 0x038. Expect nothing: no `skan` sound and no generators, as in the reference.
3. An actor-form 0x039 naming `kan1` on that NPC starts the geyser routine instead. Expect the `skan` sound and the steam and splash generators near (-425.4, 5.29, 18.32), no visible `wave`, and an end after about 47 s.
