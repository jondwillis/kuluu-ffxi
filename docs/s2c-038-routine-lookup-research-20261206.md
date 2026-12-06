# s2c 0x038 routine lookup: static research (2026-12-06)

Bead: kuluu-next-dwfc.5.32. Actor: research-kan1-w91. Mode: static research only. No client was launched.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
- Generated tree: `build/reference-november/generated/all/` (`build.json`: build 2026-11-02, game `build/game-installs/30261102_0`).
  The tree in `reference/xi-on-anything/generated/` is the 2026-09-03 build. Its addresses differ. Do not use it for this build.
- `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Addresses are locators in this build only. The generated C was read as evidence. Kuluu holds no copy of it.
- DAT scans used throwaway scripts outside the repository.

## Conclusion

The reference cannot find `kan1` from a 0x038 sent to the blank Dangruf Wadi NPC 17559913.
The 0x038 lookup searches only the caster's own model DAT, then one global system DAT.
It never searches the zone model DAT. `kan1` exists only as a kind-7 routine in the zone model DAT (file 291, `ROM/0/52.DAT`).
The lookup misses, the handler returns, and nothing plays. This matches the paired trial (`docs/geyser-paired-dwfc532-impl-gys2-w87-20261206.json`).

This is not a translation defect.
The class selection, the search, and the miss path agree with the disassembly comments in the generated C.
The client has a separate, explicit zone-root lookup for s2c 0x039. That separation shows that the design keeps zone routines out of the 0x038 path.

The earlier spec (`docs/s2c-038-schedulor-spec-20261205.md`) said the widening search reaches the zone DAT, with medium confidence.
That statement is false. Each DAT resource tree is self-rooted, so widening stops at the DAT root.

## Observable specification

### Rule 1: actor gates (handler `0x1009DEE0`)

The handler drops the packet silently when any of these is true. Order as in the code:

1. Caster or target index fails the entity-table bounds check (`0x10086FC0`).
2. Caster or target slot in the entity table (`0x10481CA0`) is empty.
3. Caster server id (+0x78) is not packet +0x04, or target server id is not packet +0x08.
4. Caster or target lacks actor word +0x120 bit 9.
   The model builder `0x1008F740` sets bit 9 before it builds the model and clears it at `0x10090335` when the build fails.
   So bit 9 means "model object exists at actor +0xA0". The handler does not test +0xA0 for null.
5. Global word (`0x10481AAC` OR `0x10480CF0`) bit 11 (0x800) is set and byte `0x10488FF8` is nonzero.
6. That global word has bit 5 (0x20) and caster or target has +0x120 bit 7.
7. Caster or target has actor word +0x124 bit 29.
8. Name `hov1` only: the settings check `0x100ADEE0` with option 0x92 fails.

There is no distance, visibility, or draw-state check in the handler or in the lookup.

Then the handler calls caster model vtable slot +0x298 with (name, target model, 0) at `0x1009E079`.
The handler ignores the result. A lookup miss gives no message.

### Rule 2: the caster model class selects the search

The model builder `0x1008F740` picks the class from actor byte +0xEE (switch at `0x1008F804`).
The 0x00E look parser `0x1009B550` sets +0xEE from the look type, packet byte +0x30 bits 0..2 (jump table `0x1009CE88`):

| Look type | Actor +0xEE | Model class (vtable) | Slot +0x298 |
| --- | --- | --- | --- |
| 0 standard model | 2 | `0x10331F40` (`0x100C56E0` or `0x100C5880`) | `0x100CEE40` |
| 1 equipped | 0 or 1 | `0x10331F40` | `0x100CEE40` |
| 2 | 3 | `0x10330D58` (`0x100AC8E0`) | `0x10084C30` |
| 3 | 4 | `0x10331288` (`0x100C3990`) | `0x10084C30` |
| 4 | 5 | `0x10331AA0` (`0x100C41F0`) | `0x10084C30` |

The NPC 17559913 has look type 0, model 50, so its model uses `0x100CEE40`.
Model 50 maps to file 0x514 + 50 = 1350 (`0x100C51C0`, base at `0x100C520D`), `ROM/3/24.DAT`.

### Rule 3: search for standard and equipped models (`0x100CEE40`)

1. It calls `0x100CE480` with (kind 7, name, mask -1, match 0, flag 0). That function searches three model resource scopes in order:
   1. Each resource handle in the model's part list (+0x7E4, node +0x1C).
   2. The handle at model +0x864 (vtable +0x400, `0x100A47F0`).
   3. The model resource root at +0xB4 (vtable +0x1DC, `0x10082200`).
2. For each scope it searches the subtree. Then it climbs one parent (`0x10072270`) and searches again, skipping visited directories. It stops at the DAT root.
3. A match with the same name as the model's last self-started routine (+0x7C4, written at `0x100D6812`) is skipped, because the flag argument is 0.
4. On a miss, it searches one global root, `[0x1047E2D8]+0x40008` (`0x100CEE8C`, search `0x100724C0`).
   Earlier research names it system DAT 0 (`docs/sgqb-spray-gate-research-20261203.md`). This was not re-checked here.
5. A hit starts the routine (`0x10072FB0`, `0x10056C70`) with the model as caster and the packet target as target.
6. A miss frees nothing visible and returns false (`0x100CEEDA`).

Two notes on the search:

- Scope 1 climbs parents but keeps its first search start (`0x100CE588` jumps to `0x100CE4DB`, which reuses edi). Scope 1 therefore searches only its first subtree. This is in the original instructions.
- No scope reads the map root. The map root is `[0x1065DCBC]+0x1AC`. In the model classes only door, transport, and footstep code reads it.

### Rule 4: search for the other classes (`0x10084C30`)

It searches only the model resource root (+0xB4) subtree for kind 7 (`0x10072430`). It has no widening and no global fallback.

### Rule 5: DAT trees do not join

The chunk loader `0x10073430` sets the root directory's parent (+0x28) to its own handle (`0x100734A8`).
`0x10072270` returns the chunk itself at a self-parented root, and the widening loop stops there.
So a search that starts in one DAT never enters another DAT.

### Rule 6: the zone root is reached only by s2c 0x039

- 0x039 handler `0x1009DD20`. Both actors 0: it calls the map object (`[0x1065DCBC]`, vtable `0x10337980`) slot +0x18 with (name, 0, 0).
- Actors set: it applies the 0x038 gates, with one change: it tests +0x124 bit 30, not bit 29. It has no `hov1` gate.
  Then it calls the same slot +0x18 with (name, caster model, target model) at `0x1009DECB`.
- Slot +0x18 is `0x1018CD40`. It searches the current map root (this+0x1AC) for kind 7 (`0x10072290`). A hit starts the routine with the given caster and target.

So a zone-DAT routine anchored on an actor needs 0x039 with the actor fields set.

## Data checks

- File 1350 (`ROM/3/24.DAT`, directory `toum`) has 7 chunks. Its only kind-7 routine is `shwh`. It has no `kan1`.
- File 291 (`ROM/0/52.DAT`) holds `kan1` at `h_gu/effe/ekn1`, `kan2` at `ekn2`, `kan3` at `ekn3`. `kkj1`..`kkj3` are at `h_gu/effe/e_ev`.
- 31 chunk DATs hold a chunk named `kan1`. 12 are kind 7 (other zones and models). `ROM/0/0.DAT` is not one of them.
- The 0x038 lookup for NPC 17559913 therefore misses in file 1350 and in DAT 0.

## Predictions

- A 0x038 that names any routine found only in the zone model DAT starts nothing on a standard-look NPC.
  This includes `kan2`, `kan3`, and `kkj1`..`kkj3` sent by 0x038 to the blank NPCs.
- A 0x039 with the actor fields set to 17559913 and name `kan1` starts the geyser routine on that NPC.
- A 0x038 that names `shwh` on NPC 17559913 starts that routine. Its effect was not studied.

## Kuluu change that follows

1. 0x038 (`AgentEvent::ActorRoutineStart` from s2c 0x038): search the caster's own model routines, then the global system DAT.
   Remove the zone scene fallback (`server_routine_source` in `kuluu-render/src/scheduler_runtime/server_routine.rs`).
   For look types 2..4, search only the model's own resource root, with no global fallback.
2. 0x039 with actor fields set: do not route it through the 0x038 path.
   Search the current zone model DAT, with the caster actor as host and the target actor as target.
   Apply the 0x038 gates with +0x124 bit 30, and no `hov1` gate.
3. Correct `docs/s2c-038-schedulor-spec-20261205.md` (the zone DAT reach and the Kuluu check) and the module docs and test in `server_routine.rs` that expect `kan1` from 0x038.
4. Expected trial result after the change: the Dangruf Wadi 0x038 `kan1` trial shows no routine and no `skan` in Kuluu, as in the reference.
   A 0x039 actor-form trial, if the trial server can send one, is a new paired row.
