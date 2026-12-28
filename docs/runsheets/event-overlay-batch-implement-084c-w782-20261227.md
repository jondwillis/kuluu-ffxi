# Run sheet: one local hold for six event-overlay Beads

Author: implement-084c-w782. Label: `synthetic provider (not LSB-produced behaviour)`.
Local server, `--why overlay`, zones 100, 230, 235, 237, 249. Reference pin 4cb22de1, game 30261102_0, baseline profile.
Kuluu binary `build/implement-084c-stage37b/bin/kuluu-176b6a6db`, `--menu-profile baseline`.
Characters Surveythrr (reference) and Surveythrn (Kuluu). Drive one event at a time in each client.

"Stored" names a half that a committed record already holds. Every case below lacks a stored reference half, so each is paired.
Lines already matched are not rerun; see the scorecard rows for each fixture.

| Id | Bead | Fixture and staging | Inputs | Expected reading (static, unobserved) | Stored |
| --- | --- | --- | --- | --- | --- |
| C1 | f6s0.27.52 | `coordinator-moogle-talk-404`, `!exec GetNPCByID(17797321):setStatus(0)` | `synE` 404, `synP0` 1029; Talk; overall rewards; 10000 EXP; default; then Yes | 8420 warning, 8423 `Receive 10000 EXP?` default No; Yes ends with a result option | none (menu, list matched) |
| C2 | f6s0.27.52 | as C1, `synP0` 1029, `synP6` 7 | exemplar row; No | 8422 confirm | none |
| C3 | f6s0.27.52 | as C1, `synP0` 5 | Talk; read 8408 | Check wording for both reward rows | none |
| B1 | f6s0.27.53 | `mog-cowboy-talk-71-78`, `!exec GetNPCByID(17187573):setStatus(0)` | step 1 (71); Lend a hand > I reckon I will | 8297 query rows | none |
| B2 | f6s0.27.53 | step 7 (71, p2 3) | I reckon I will > help row | 8307, 8308 `Apply the scent?` | none |
| B3 | f6s0.27.53 | step 1 (p2 0) | help row | 8312 no doses | none |
| B4 | f6s0.27.53 | steps 5 (77) and 10 (76, p6 1 p7 2) | read the query | 8326 menu rows | 76 lines matched; menu none |
| E1 | f6s0.27.54 | `elite-training-bastok-markets-694-695`, actor 17740021: setPos, setUntargetable(false), setStatus(0) | `synE` 695, `synP1` 100; Talk | 15245 `Ask about which? (100 pt.)` | none |
| E2 | f6s0.27.54 | as E1 | view or purchase prizes; Back | 15248 prize list | none |
| S1 | f6s0.27.55 | `smithy-moogle-talk-1057` | trade one Fire Crystal (1058, p0 0); advance each line | 11506, then 11507-11524 explanation | first two lines only |
| R1 | f6s0.28.17.1 | `erudite-moogle-talk-3637-3638`, actor 17719720 commands | `synS` 1, 2, 3, 4, 5; Talk | 3637 lines 16732-16745; 16746/16747 | none |
| R2 | f6s0.28.17.1 | as R1 | `synS` 10; Participate | 16767 refusal | chat line row only |
| R3 | f6s0.28.17.1 | as R1 | `synS` 8; purchase row 1 | 16769 not enough points | none |
| R4 | f6s0.28.17.1 | as R1 | `synS` 7; purchase row 1; Yes; reopen list | reply line, new star, lower balance | confirm prompt only |
| T1 | f6s0.28.19 | `curator-moogle-talk-1061`, `!additem 1449`, `!additem 897`, `!additem 4096` | trade Tukuku whiteshell; close; trade Fire Crystal; close; bag | 1061 list; bag unchanged | Talk and arbitrary Trade start 1061 |
