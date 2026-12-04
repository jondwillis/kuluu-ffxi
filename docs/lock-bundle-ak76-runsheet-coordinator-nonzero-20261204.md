# Run sheet: Vana'Bout personal rewards with nonzero plaudits, Coordinator Moogle event 404 (Bead kuluu-next-f6s0.21.4)

Author: survey-a0a0-w55, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`.
Base: [w52 run sheet](lock-bundle-ak76-runsheet-coordinator-20261204-w52.md) (zero plaudits, paired), [research](vanabout-research-20261202.md), fixture `coordinator-moogle-talk-404` staged variant `synPreset`.
Local server slot 1, characters Surveythrr (reference) and Surveythrn (Kuluu), one GM line per step, 2 s or more apart.
Scored gap: quests-roe: Vana’Bout: personal rewards with nonzero plaudit tiers, Gold and Silver lists, Yes claim and item rows.

## Decoded event 404 start parameters (static, unobserved)

Source: zone 249 event file `ROM/21/58.DAT` (game 30261102_0), actor 17797321, event 404 at code offset 0x0001, read with `scripts/event_dat_blocks.py` and a scratch disassembler (opcode widths from `ffxi-event/src/opcode_meta.rs`). Text from `ROM/25/58.DAT`. Operands `0x1002 + n` are p(n); `0x1700 + n` is message parameter 8 + n.

| Parameter | Meaning |
| --- | --- |
| p0 bits 0-7 | round number (text 8405 `<0a 00>`) |
| p0 bits 8-10 | phase flags: bit 0 underway line 8405; bit 1 personal wording Receive; bit 2 overall wording Receive; bits 1 and 2 also pick 8407 |
| p0 bits 16-31 | plaudit total (8416 `<0a 06>`; compared with each tier threshold; scales the reward amounts) |
| p1 bits 0-5 | received tier bits: bit 0 Limit, bit 1 Gold, bit 2 Silver (bits 3-5 gate the overall path). A set bit prints `(rcvd.)` |
| p2 bits 0-15 / 16-31 | Limit threshold / Gold threshold (8416 `<0a 03>`, `<0a 04>`) |
| p3 bits 0-15 | Silver threshold (8416 `<0a 05>`) |
| p6 bit 0..3 | bit 0 event on; bit 1 shows the exemplar row; bit 2 shows the job point row; bit 3 hides both ranking rows |
| p1 = 499 | not a start parameter: the script writes 499 itself before line 8406 |

Tier list 8416 marks: plaudits at or above the threshold gives an open list, below it `(unav.)` (param 27 = 1), a set received bit `(rcvd.)` (param 27 = 2).
Amounts in the 8418 list are computed by the script from the plaudit total P and the tier threshold T: exemplar and EXP = min(max(10 P, 10 T), 30000), job points = min(max(P / 13, T / 13), 200). The deeds row and the three key-item rows stay hidden: the script never clears their hide bits and never sets a key item id.
Item row, hard-coded in the script: Limit item 6615 x1, Gold item 9089 x1, Silver item 9168 x3 (w52 saw Old case +1 for Limit).
Claim: rows deeds, exemplar, EXP, job points send a c2s 0x05B update before the Yes or No, option bits 0-5 = 3, 2, 1, 4. The item row finish option is row index (5 for the first item row) | tier (1 Limit, 2 Gold, 3 Silver) << 6 | 1 << 16.
Provenance: every row is Method "DAT bytecode and text read, not executed". The claim option bits are unverified against the earlier note (2 exemplar, 3 EXP), which came from a different, overall-reward branch.

## Cases

| Id | Case | Fixture | Expected (static, unobserved) |
| --- | --- | --- | --- |
| N0 | Talk with `synPreset` 1, choose Check or Receive personal rewards | `coordinator-moogle-talk-404` preset 1 | 8416 `Personal Rewards: (30 pl.)`, Limit 40+, Gold 30+, Silver 10+ |
| N1 | Limit list | same | `(unav.)`, EXP 400, exemplar 400, job points 3, Old case +1, Back |
| N2 | Gold list, pick EXP and No, then Yes | same | amounts 300, 300, 2, item 9089; confirm `Receive 300 EXP?`; the Yes sends the update |
| N3 | Silver list, item row | same | item 9168 x3 confirm 8426; then the Yes |
| N5 | Preset 3 (p0 3277573: 50 plaudits, p2 1966120, p3 10, p6 7), open the Limit list | `synPreset` 3 | Limit available: exemplar 500, EXP 500, job points 3 or more, Old case +1 row; claim a row, read `xi.packets.last(true,0x5b)`. Kuluu: launch with `KULUU_TRACE_OUT_IDS=0x05B` |
| N4 | Preset 2, open Silver list | `synPreset` 2 | Silver heading shows `(rcvd.)` and the claim refuses with 8420 |

Not run: overall reward claim (paired, `kuluu-next-f6s0.27.32`), plaudit rankings, key-item and deed rows (hidden by the script).

## Steps

1. Setup: `python3 scripts/hub_push.py --sync`; `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.21.4`. Launch both through the gated runners (exit 75 means queued). Stop at the first setup failure.
2. `local 1 place Surveythrr coordinator-moogle-talk-404` and the same for Surveythrn, both offline.
3. Reference: `run-reference.py --reference-profile baseline --accept-agreement` with `--server-ports 57441,57440,57011`. Kuluu: `run-client.py --menu-profile baseline --graphics-profile saved` with `--server-ports 57441,57440,57011,57012`.
4. `!exec GetNPCByID(17797321):setStatus(0)`, then `!exec player:setLocalVar('synPreset', 1)` on both. Talk. Run N0 to N3. For N4 set `synPreset` 2 and Talk again. Capture screenshots through the control port and key-drive. Read the option with `xi.packets.last(true,0x5b)` after each Yes.
5. N5: `!exec player:setLocalVar('synPreset', 3)` on both, Talk, Personal rewards, Limit. Pick each exemplar, EXP and job point row with Yes, then No, and compare option bits 0-5 (3, 2, 1, 4 predicted) and the Limit rows.
6. Cleanup: `!exec player:setLocalVar('synPreset', 0)`, stop clients by PID, `local 1 lock release`, release leases.
