# s2c 0x03A MAGICSCHEDULOR specification (static research, 2026-12-06)

Bead: kuluu-next-f6s0.66.3. Actor: refres-03a-w1. Mode: static research only. No client was launched, and the control port was not used.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Generated tree `reference/xi-on-anything/generated/all` (`build.json`: build 2026-11-02, game `build/game-installs/30261102_0`).
- `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`. Unpacked image `generated/FFXiMain.unpacked.dll` SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. The jump tables and vtables below were read from the unpacked image.
- DATs, install `30261102_0`:
  - Cure effect file 2801, `ROM/10/9.DAT`, SHA-256 `b325661573236dca0425c7e449040d2f0965f929aa6e59b5fe4587d242bf8e83`.
  - Hume male skeleton file 7072, `ROM/27/82.DAT`, SHA-256 `876ac423db19a85fa2bbf8ca41f53bad09fb6a3c064f864572998cd33f91674f`.
  - Global system file 0, `ROM/0/0.DAT`, SHA-256 `5b2ac1bc3efbb73a3c9ffbb884ed6b7066355910a91635bfeef14bd027c6c158`.
- Addresses are locators in this build only. The generated C was read as evidence. Kuluu holds no copy of it.
- DAT stage lists came from a throwaway dump tool outside the repository that calls `ffxi_dat::scheduler::Scheduler::parse`. That parser is not an authority. The paired trial confirms the timing it gives for `sswh` (see Rule 5).
- Paired evidence: `docs/packet-handlers-paired-survey-131d-w240-20261206.json`, observation `cast_0x03A`.

## Layout

The packet is 20 bytes, header u16 `0x0A3A` (id 0x03A, 5 words). Offsets are from the packet start. The handler reads every field below.

| Offset | Type | Field | Meaning |
| --- | --- | --- | --- |
| 0x00 | u16 | id and size | id 0x03A, size 5 words |
| 0x02 | u16 | sequence | |
| 0x04 | u32 | UniqueNoCas | Server id of the caster |
| 0x08 | u32 | UniqueNoTar | Server id of the target |
| 0x0C | u16 | ActIndexCast | Entity-table index of the caster |
| 0x0E | u16 | ActIndexTar | Entity-table index of the target |
| 0x10 | u16 | fileNum | Animation number, zero-extended |
| 0x12 | u8 | type | Action type, 0..12 |
| 0x13 | u8 | padding | Not read |

The fixture `magic-sched-0x03a-cast` (`scripts/synthetic-provider/registry.json`) uses these offsets. The handler does not check the packet size.

## Rule 1: drop gates (handler `0x1009D9D0`)

Registration: `f_10094190` registers the handler for id 0x3A at `0x10094507`.

The handler drops the packet silently when any of these is true. The order is as in the code:

1. Caster or target index fails the entity-table bounds check (`0x10086FC0`).
2. Caster or target entity-table slot (`0x10481CA0`) is empty.
3. Caster server id (actor +0x78) is not packet +0x04, or target server id is not packet +0x08.
4. Caster or target lacks actor word +0x120 bit 9 ("model exists", see `docs/s2c-038-routine-lookup-research-20261206.md` Rule 1).
5. Global word (`0x10481AAC` OR `0x10480CF0`) bit 11 (0x800) is set and byte `0x10488FF8` is nonzero.
6. That global word has bit 5 (0x20) and caster or target has actor word +0x120 bit 7.
7. Caster or target has actor word +0x124 bit 31.
   0x038 tests bit 29 here, and 0x039 tests bit 30.
8. `type` is greater than 12. The handler returns without a call.

There is no actor-kind test (PC, NPC, or mob), and no distance, visibility, or `hov1` gate.

After the gates, the handler reads the caster model and the target model (actor +0xA0). It dispatches on `type` through the jump table at `0x1009DCE0`. Each case calls one caster-model vtable slot with (fileNum, target model, name `main`). Type 0 also passes two zero words. The handler ignores the result.

Later gates, inside the start path (Rule 3):

9. The effect DAT does not finish loading. The context is freed and nothing starts.
10. The target model is not ready. Model vtable +0x1E4 is called on the target when the DAT has loaded.
    - Standard and equipped models (vtable `0x10331F40`, slot `0x100D12D0`): not ready while model +0x8A4 is nonzero, or while a part resource, the model root resource, or the +0x400 resource is missing or unloaded.
    - Look types 2..4 (`0x10330D58`, `0x10331288`, `0x10331AA0`, slot `0x100AC9E0`): always ready.
    - The caster has no readiness check here.
11. The loaded DAT holds no kind-7 routine named `main`. The search (`0x10072290`) covers only that DAT. Nothing starts and there is no message.

## Rule 2: type to vtable slot to DAT file id

Slots +0x2C4..+0x2F4 have the same function in all four model classes. Only +0x2F8 differs. `n` is fileNum.

| type | Slot | Function | DAT file id | Sample n = 1 (root dir, `main` present) |
| --- | --- | --- | --- | --- |
| 0 | +0x2C4 | `0x100A9700` | 0xAF0 + n (2800 + n) | 2801 `care`, yes |
| 1 | +0x2D0 | `0x100A97D0` | n < 100: 0x1330 + n (4912 + n); n >= 100: 0xDCA5 + n (56485 + n) | 4913 `doku`, yes |
| 2 | +0x2CC | `0x100A97B0` | 0x113C + n (4412 + n) | 4413 `defe`, yes |
| 3 | +0x2D4 | `0x100A97F0` | 0x1394 + n (5012 + n) | 5013 `wp00`, yes |
| 4 | +0x2D8 | `0x100A9810` | 0xC7EF + n (51183 + n) | 51184 `cgr_`, yes |
| 5 | +0x2DC | `0x100A9830` | 0xDD6D + n (56685 + n) | 56686 `gal_`, yes |
| 6 | +0x2F0 | `0x100A9A30` | request kind 3: 0xD48 + n (3400 + n) | 3401 `fen_`, yes |
| 7 | +0x2F8 | `0x100D67B0` (look 0/1), `0x10082620` (look 2..4) | no DAT; see below | - |
| 8 | +0x2E0 | `0x100A9850` | 0x1071B + n (67355 + n) | 67356 `gal_`, no |
| 9 | +0x2F4 | `0x100A9A90` | request kind 0xB: n < 0x200: 0xF3C + n; n < 0x600: 0xC1EF + n; n < 0x800: 0xE739 + n; else 0x14B07 + n | 3901 `usa_`, yes |
| 10 | +0x2E4 | `0x100A9870` | 0x11323 + n (70435 + n) | 70436 `war_`, yes |
| 11 | +0x2E8 | `0x100A9890` | 0x11423 + n (70691 + n) | 70692 `nnwa`, no |
| 12 | +0x2EC | `0x100A98B0` | 0x19031 + n (102449 + n) | 102450 `maga`, no |

Notes:

- Type 0 first calls the chat-add routine (`0x10129090`) with a null text pointer. That call adds no chat line. Type 0 file 1 is therefore file 2801 (`SPELL_FILE_TABLE_OFFSET` 0xAF0 + 1), the Cure effect.
- Types 0..5, 8, 10, 11, 12 call the common start path `0x100A98D0` directly (Rule 3).
- Types 6 and 9 build an action request through model slot +0x3E4 (kind 3 or 0xB, id n, name `main`). They hand it to slot +0x2C0 (`0x100A9230`). That path maps the kind to a base (table at `0x100A8D2C`), applies the range split for base 0xF3C, and loads the file with the same callback as Rule 3. For kind 3 on a model of class `0x10331EBC`, `0x100A9230` also builds an extra object (`0x100D25E0`). That branch was not studied.
- Type 7 does not use fileNum. Look types 2..4 do nothing. On a standard or equipped model it does nothing while slot +0x2A4 reports a running routine of a given kind. Otherwise it searches the model's own routines (`0x100D6850`) by a key derived from actor +0x124 bits 1..3 (table `0x1035E730`), with fallback key 0x7400. A hit starts on (caster model, target model) and becomes the model's last self-started routine (+0x7C4).
- The type names (spell, item, ability, weapon skill, mob skill) are not proven here. Only type 0 is tied to spells by the 0xAF0 base and the Cure trial. The 0x113C base for type 2 matches the ability base in `docs/party-scheduler-timing-trigger-map-static-research-20261202.md`. The type 9 split matches the mob-skill-style ranges of slot +0x2C8, which 0x03A does not call.

## Rule 3: which routine runs, on which actors

`0x100A98D0` (fileId, target model, name):

1. It allocates a context that holds the caster model, the target model, references to both, and the name `main`.
2. It requests the DAT by file id from the resource manager (`[0x1047E2D8]`, `0x100730E0`). It registers callback `0x100A8FB0` (`0x100710F0`). The load is asynchronous.
3. The callback runs when the file is loaded. It applies gates 9..11. It then starts `main` from the loaded DAT (`0x10056C70`) with the caster model as the routine's source link and the target model as its target link. The scheduler record keeps the caster's server id.

So the host is always the caster, and the routine target is always the packet target. No routine name comes from the packet. The routine is always `main` of the effect DAT.

## Rule 4: the cast motion comes from the caster's skeleton, not the effect DAT

Cure `main` (file 2801, `care/main`, 200 frames):

- Frame 0: blocking child-on-caster stage 0x3C naming `shwh`.
- Authored frame 2: sound `0303` on the caster and on the target.
- Then a per-target loop starts `tgt0` (particles `kr11`, `prn1`, `prn0`, `kr12`, `kr10`, `gr00`, `kr30`, then `mdam`).

The effect DAT has no motion stage and no `shwh`.

The 0x3C handler (`0x1005D9C5`, dispatcher `0x10057FB0`) resolves its name through the routine's source link (`0x10062770`): the caster's root model. It calls the model's resource search (slot +0x1EC). On a standard or equipped model that is `0x100CE9B0`, which searches the model's part list and climbs parents. Look types 2..4 use `0x10082260`, which searches only the model root.

The child starts (`0x10056BB0`) with the same source (caster) and target as the parent. The handler then blocks the parent: the tail at `0x1005DBEA` returns 2. On a miss, the stage returns 0, the dispatcher advances, and `main` continues without a motion.

Note: Bead kuluu-next-dwfc.5.14 says that 0x3C resolves through the parent's target, with source and target swapped. This reading disagrees. The trial agrees with this reading: the caster played the motion.

`shwh` in each PC race skeleton DAT (7072, 10248, 13424, 16600, 19776, 23176, 26352) has the same stages:

- Frame 0: `hwmg` (three model-visibility stages), `stwh` (stops the white cast aura `ner2` and its generators `gn2s`, `gn20`, `gn21`), and `eis4` (particles `ge4s`, `ge40`..`ge43`). These three come from global DAT 0 (`syst/acti`, `syst/effe`).
- Frame 1: non-blocking child `sswh`, and blocking child `wash` (DAT 0: animation lock and movement lock, 60 frames).

`sswh` in each of those skeleton DATs has:

- Frame 0: motion `mw1?`.
- Frame 60: motion `mw2?`.
- End at frame 180.

## Rule 5: the mw10/mw11 and mw20/mw21 timing

- The interval between the two motions is authored data: `sswh` starts `mw2?` 60 ticks after `mw1?`. One tick is 1/60 s (frame pacer). This gives the 1.0 s gap observed in the reference.
- The `?` is a digit slot. The named motion request plays every slot 0..2 that the skeleton holds (`docs/named-motion-request-observations.json`, the `idl0`/`idl1`/`idl2` rows). All seven PC skeleton DATs hold `mw10`, `mw11`, `mw20`, `mw21`, and no `mw12` or `mw22`. So a PC caster plays `mw10`+`mw11`, then `mw20`+`mw21`. The same holds for every race.
- Within the routine, `mw1?` starts 1 tick after `main` starts (shwh frame 1, sswh frame 0).
- The +1.6 s before `mw10` in the trial is not authored. It contains the `!inject` relay and the asynchronous effect-DAT load (Rule 3, step 2). The trial does not separate these. Treat +1.6 s as a latency, not a constant to copy.
- Inference, not traced: because 0x3C blocks `main` until `shwh` ends, and `shwh` waits on `wash` for 60 ticks, the Cure sound `0303` and the `tgt0` sparkle should start about 1 s after `main`, near the start of `mw2?`.

## Rule 6: PC caster against NPC caster

The handler, the DAT mapping, and the start path (Rules 1..3) do not depend on the actor kind. The difference comes from the caster's model class and its resources:

- PC caster, or NPC with look type 1 (equipped, race skeleton): the model is class `0x10331F40`. `shwh` resolves in the race skeleton DAT, so the caster plays `mw10`/`mw11` then `mw20`/`mw21`, as in Rule 5. This is the trial case: caster 17 was a PC.
- NPC with look type 0 (standard model id): also class `0x10331F40`. `shwh` resolves in that model's own DATs.
  - If the model DAT holds `shwh` with no motion (model 50, file 1350 `toum/shwh` is empty), no motion plays.
  - If the model has no `shwh`, the lookup misses: DAT 0 has no `shwh`. No motion plays.
  - In both cases the Cure sound and the target sparkle still play.
- NPC with look types 2..4: the 0x3C search covers only the model root. The result depends on that model's DAT. The target readiness gate always passes for these classes.
- Type 7 is the only type whose slot differs by class (no-op for look types 2..4).
- No NPC caster was tried in either client.

## Differences from Kuluu

| Difference | Reason class |
| --- | --- |
| Kuluu has no s2c 0x03A decode. `ffxi-proto` names 0x03A only as the c2s `ITEM_STACK`. The packet plays nothing. | `needs-fix` |
| Kuluu therefore applies none of the gates in Rule 1, and has no target readiness gate (Rule 1, gate 10). | `needs-fix` |
| Kuluu runs 0x3C `BlockingSubRoutine` against the caster's lookup (dwfc.5.14). This matches Rule 4 for 0x03A. Only the blocking tail needs a paired check. | `undecided` |

## Open evidence

- Type names for types 1, 3..12, the kind 3 extra object for class `0x10331EBC`, and the type 7 key table were not resolved.
- The +1.6 s latency split (relay against DAT load) was not measured.
- The `tgt0` start time under the 0x3C block (Rule 5, last item) is an inference. A paired trace of the target's particles would settle it.
- NPC caster behaviour (Rule 6) is static only.

## Kuluu check

Inject `magic-sched-0x03a-cast` with caster 17, target 18, type 0, fileNum 1.

- Expected in both clients: motion_trace of caster 17 shows `mw10`+`mw11`, then `mw20`+`mw21` 1.0 s (60 ticks) later.
- The Cure sound `0303` and the `tgt0` sparkle play on target 18.
- A packet with a wrong UniqueNoCas, or with type 13, plays nothing.
