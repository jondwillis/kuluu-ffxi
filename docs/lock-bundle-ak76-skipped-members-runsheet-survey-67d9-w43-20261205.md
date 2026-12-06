# Lock hold run sheet: four skipped ak76 members (bundle kuluu-next-ak76)

Author: survey-67d9-w43, 2026-12-05. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock image `3177d4f6` (LSB `73e01519`).
Base: [p103 hold](lock-ak76-survey-67d9-p103-20261205.json), [20261203 sheet](lock-bundle-ak76-runsheet-20261203.md), [c2s sheet](lock-bundle-ak76-c2s-runsheet-20261204.md).
The coordinator scores. Do not edit the scorecard or the gap file. Comment on each Bead.

## 0. Finding

p103 skipped four members "because their fixtures do not exist". Registry and `encode` show three fixtures already exist (built by survey-4ce9-w17). Only `kuluu-next-vxne.20.1` lacked one; this sheet adds it. No [tool] Bead is needed.

| Member | Fixture ids | State |
| --- | --- | --- |
| `kuluu-next-0ott` | `trust-ascension-celestite-0x08f-after-register` | Fixture exists; run in the c2s sheet T1 (w10), reference c2s 0x0C5 recorded |
| `kuluu-next-n3wy` | `roe-activelog-0x111-vanabout-removed-slot43` | Fixture exists; run in the Vana'Bout sheet (w10, w46) |
| `kuluu-next-okwg` | `breakga-0x028-mob-cast` | Fixture exists; the real-mob route ran in obdg.2 w17; the injected route is not run |
| `kuluu-next-vxne.20.1` | `alliance-group-tbl-0x0c8-two-peers`, `alliance-group-list-0x0dd-self`, `-peer-a`, `-peer-b`, `alliance-group-effects-0x076-peer-a` | Fixture built 2026-12-05; not run |

Not-run members need a fresh hold. Run order below takes about 70 min; request `--ttl 2h`.

## 1. Setup (all sections)

1. `python3 scripts/hub_push.py --sync`; `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-ak76`; launch both clients through the gated runners (exit 75 means queued). Stop at the first setup failure.
2. Both characters in Southern San d'Oria (`!zone 230`, `!pos -86 2 -31 230`). Reference first, then Kuluu, one GM line per step, 2 s or more apart.
3. Cleanup at the end: `lock release`, check the checksum; `!setallegiance 1` is not needed here.

## 2. vxne.20.1: Party Icon Display with injected alliance peers

Gap: "Party Icon Display: alliance peer status-effect icons with injected alliance list" (owner `kuluu-next-vxne.20`).
Provenance: field layout from LSB headers `0x0c8_group_tbl.h`, `0x0dd_group_list.h`, `0x076_group_effects.h` (wire contract). No reference handler trace exists for these packets; whether the reference accepts every field is part of the trial. Alliance Kind 5 matches the Kuluu decoder comment in `ffxi-proto/src/decode/party.rs`.

| Id | Input (each client) | Expected reference observation |
| --- | --- | --- |
| P0 | Read own ServerId and targid (`sql` offline read of `chars.charid`; targid from the agent or control state) | Ids noted |
| P1 | `render alliance-group-tbl-0x0c8-two-peers --set 8:u32=<own ServerId> --set 12:u16=<own targid> --name alliance-tbl-<character>`; `render alliance-group-list-0x0dd-self --set 4:u32=<own ServerId> --set 24:u16=<own targid> --name alliance-self-<character>`; type the printed `!inject` lines | Alliance block appears in the party list. Unobserved: record rows |
| P2 | Inject `alliance-group-list-0x0dd-peer-a`, then `-peer-b` | Two peer rows named Surveyalla and Surveyallb with bars and jobs. Unobserved |
| P3 | Config > Misc. 3 Party Icon Display ON; inject `alliance-group-effects-0x076-peer-a`; capture | Either no icons for an alliance peer or two icons (Protect, Shell). Record which |
| P4 | Party Icon Display OFF, re-inject the 0x076 packet, capture; then ON, re-inject, capture | ON, OFF, ON captures of the peer rows |
| P5 | Cleanup: `!zone 230` again or relog | Injected peers gone |

Capture frames after each step. Kuluu leg: record the party list and whether peer rows draw; Kuluu draws a name label only for a held own-party member (`kuluu-next-vxne.31`). Comment the result on `kuluu-next-vxne.20.1` and `kuluu-next-vxne.20`.

## 3. 0ott: Celestite registration reply

Already run: [c2s sheet](lock-bundle-ak76-c2s-runsheet-20261204.md) T1 and `docs/lock-bundle-ak76-c2s-paired-observations-20261204-w10.json` (reference sends c2s 0x0C5, 16 bytes; Kuluu has no window). Remaining use of the fixture: Faith Points staging.

1. Offline, before launch: `python3 scripts/synthetic_provider.py sql "UPDATE char_points SET alter_ego_points=50 WHERE charid IN (<ref charid>,<nat charid>)"`; read back with SELECT.
2. Mog House, level 99, `!addkeyitem 3361`, `!addkeyitem 3375`. Inject `trust-ascension-celestite-0x08f`, pick a Celestite for tank slot 0, then inject `trust-ascension-celestite-0x08f-after-register`.
3. Expected reference: Celestite (Evasion) and Celestite (Defense) drawn as equipped after the reply; Faith Points 50 on Alter Ego Points. Unverified: the Kind byte meaning.
4. Cleanup: `trust-ascension-equipment-0x08f-zero`, `!delkeyitem 3375`, `!delkeyitem 3361`.

## 4. n3wy: Vana'Bout removal reply

Already run: [Vana'Bout sheet](lock-bundle-ak76-runsheet-vanabout-20261204-w46.md). Steps: inject `roe-plaudits-0x110` and `roe-activelog-0x111-slots-43-62`; Quests > Records of Eminence > Vana'Bout; hold Yes on the first row; record the c2s 0x10D; inject `roe-activelog-0x111-vanabout-removed-slot43` and `vanabout-plaudits-0x110`.
Expected reference: list rebuilds with 13 rows, without 'Thanks and Come Again! (VB)'. Kuluu has no Quests window (`kuluu-next-f6s0.21.1`); record one frame. Cleanup: `roe-activelog-0x111-empty`, `roe-plaudits-0x110-zero`.

## 5. okwg: injected mob-cast Breakga

Gap: "Breakga (spell 365) effect, cast by a monster" (owner `kuluu-next-dwfc.4.7`). The real-mob route is scored (obdg.2 w17); this injected route checks the 0x028 packet itself.

1. Stand near a spawned mob in any zone; note its ServerId and the own ServerId.
2. `render breakga-0x028-mob-cast --field 40:32=<mob ServerId> --field 150:32=<own ServerId> --name breakga-<character>`; type the printed `!inject` line in each client.
3. Expected reference: animation 271 (effect file 0xAF0+271) on the player and message 236 line with value 7. Unobserved: the Kuluu result. A caster not in view drops the packet; re-find the mob first.
4. Cleanup: none; lock release resets the baseline.
