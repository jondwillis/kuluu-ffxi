# Lock hold run sheet: Vana'Bout root row, boundaries, live rebuild and notices (bundle kuluu-next-ak76)

Author: survey-a0a0-w46, 2026-12-04. Owner Bead `kuluu-next-f6s0.21.4.2`. Label `synthetic provider (not LSB-produced behaviour)`.
Base: [row unlock research](vanabout-row-unlock-research-20261202.md), [research](vanabout-research-20261202.md), [w103](lock-bundle-ak76-paired-observations-w103-20261203.json), [w10 c2s](lock-bundle-ak76-c2s-paired-observations-20261204-w10.json), [c2s run sheet](lock-bundle-ak76-c2s-runsheet-20261204.md).
Local lock server, one hold. Reference first, then Kuluu, one GM line per step, 2 s or more apart.

## Already paired (not repeated)

Header Plaudits 789 and Sparks 1234, Deeds 56, the 14-row list, slot 43 detail, the Remove prompt, the hold prompt and an early release (w103). A full hold sends c2s 0x10D with 0x0BAB, and `roe-activelog-0x111-vanabout-removed-slot43` drops the first row (w10). Fixed VBD rows open no prompt (w103). Kuluu has no Quests window (`kuluu-next-f6s0.21.1`).

## Cases run in this hold

| Id | Case | Fixture | Expected (static, unobserved) |
| --- | --- | --- | --- |
| V0 | Root row inactive, caption gate | none (before any inject) | row dim, cursor on Objective List, 520 caption in header |
| V1 | Count-only boundary | render of `roe-activelog-0x111-empty` with slot 43 word 0x1000 | row dim, caption stays |
| V2 | Slot 62 count 0 boundary | render of `roe-activelog-0x111-empty` with slot 62 word 3106 | row enabled, caption gone, one row 0/1 |
| V3 | Root row active, plaudits header and zero | `roe-plaudits-0x110`, `roe-activelog-0x111-slots-43-62`, `roe-plaudits-0x110-zero` | enabled row, header 789 then 0 |
| V4 | List detail of slot 44, 48 and 53 | same | completable and in-log rows, slot 53 no action |
| V5 | Live rebuild with the list open | `roe-activelog-0x111-empty` | list empties, root row state after back out |
| V6 | Short hold sends nothing | slots-43-62 | no c2s 0x10D on early release |
| V7 | Notices 6495, 6496, 6497 in Mhaura (zone 249) | render of `reive-momentum-text-7176` with MesNum and num[0] patched | text lines, answers open question 6 |

Not run (other bundle members): Ballista/Conflict match: Petra, Gate Breach, chevrons and results; s2c 0x00E name variants residual: rule C and B long-name field at 0x44; Network indicator: percentage reset on a zone-line walk.
Not run: personal reward selection (Coordinator Moogle event 404, `kuluu-next-f6s0.27.32`).

## Steps

1. Setup: `python3 scripts/hub_push.py --sync`; `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.21.4.2`; launch both through the gated runners (exit 75 means queued). Stop at the first setup failure.
2. Boundary files: `python3 scripts/synthetic_provider.py render roe-activelog-0x111-empty --set 176:u32=4096 --name vb-countonly43` and `--set 252:u32=3106 --name vb-slot62-count0`. Notice files: `render reive-momentum-text-7176 --set 26:u16=<0x8000+id> --set 8:i32=7 --name vb-notice-<id>` for ids 6495, 6496, 6497.
3. V0 first. Then V1, V2 (each: inject, open Quests, capture, close, inject `roe-activelog-0x111-empty`). Then V3 to V6. Then `!zone 249` for V7.
4. Cleanup: inject `roe-activelog-0x111-empty` and `roe-plaudits-0x110-zero`; `lock release` and check the checksum; release leases; stop clients by PID.
