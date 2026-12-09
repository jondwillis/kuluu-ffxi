# s2c 0x038 and 0x03A on Tarutaru NPCs, a door, DAT-only keys and untried fileNum values

Bead `kuluu-next-ypv7` (residual of the world-render gap "Server-triggered scheduler routines"). Worker survey-8d0c-w128, 2026-12-09.
Label: synthetic provider, not LSB-produced behaviour. The packets are injected with `!inject` on each client.

## Identity

| Item | Value |
| --- | --- |
| Reference | pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, baseline profile, game `30261102_0`, control port 54331 |
| Kuluu | `build/survey-8d0c-w99/kuluu` (debug, native-window, built 2026-12-08 20:45 from main `45a2e4901` or near it), `--menu-profile baseline`, `--fps-cap 30` |
| Kuluu build deviation | The requested build of current main into `build/survey-8d0c-shared/target` could not finish. The host had 0 idle cores. The from-scratch build ran with one job and had compiled about 270 of 770 crates after 50 min, so the worker stopped it. The commits after the binary changed event, fishing and despawn code, not `kuluu-render` scheduler routines. Treat the Kuluu half as run on an older main. |
| Server | local slot 0 (synthetic provider), host JonathaMini8044.lan. Chars Surveythrr id 13 (reference) and Surveythrn id 14 (Kuluu), both GM level 5 |
| Zones | Windurst Waters 238 (Tarutaru), Promyvion - Holla 16 (door) |
| Tools | `scripts/pair_drive.py script` (three scripts), `scripts/motion_trace.py` on both clients (read every 60 s with `--clear`), `scripts/reference_particle_census.py` and key-drive `particle_census` polled every 0.5 s (run 1 only), `scripts/synthetic_provider.py local 0 render` for each packet |
| Scratch | `build/survey-8d0c-w128/` (Git-ignored): `run.jsonl`, `run2.jsonl`, `run3.jsonl`, the `*.out` step logs, `r1/`, `r2/` and `tr_*.json` motion traces, `census.jsonl`, `shots/` |

## Actors

Real stock NPCs of zone 238 carry player-race looks and gave the Tarutaru models without a synmob:

| Actor | Server id | Index | Look |
| --- | --- | --- | --- |
| A.M.A.N. Liaison (caster, Tarutaru male) | 17752590 | 526 | race 5, equipped look |
| Zelala (Tarutaru female, target; caster in the female runs) | 17752335 | 271 | race 6, equipped look |
| Door `_0g1` "warp 01", zone 16 | 16843054 | 302 | door look, animation 9 at arrival |

The Tarutaru synmob (`synmob --zone 238 --race 5`) spawned and was removed before the trial. Its look is all zero, so it was not used.
Fixture `magic-sched-0x03a-cast` and `sched-0x038-routine` were rendered with `--set 4:u32=CASTER 8:u32=TARGET` and the index fields.

## Method

Each inject was one chat step, `!inject synthetic/NAME.bin`, sent to both clients from one `pair_drive` script.
Clip starts come from `motion_trace.py` on both clients (slots 0 to 2 of the caster and target). A start flagged `seen_at_start` and the idle, eye, walk and run clips are dropped.
The server round trip adds 0 to 7 s of latency on each side, and the two sides differ, so clips are paired by order within each side, not by time after the inject. Relative gaps inside one chain (for example mw10 to mw20 +1.0 s) agree to 0.1 s on both sides.
Particle census ids were not scored. The reference world holds about 250 live generators in Windurst Waters and Promyvion - Holla, and zone loading moves the lists.
Three scripts ran: `run.jsonl` (236 steps: all groups), `run2.jsonl` (repeats and the door captures) and `run3.jsonl` (repeats of the three Kuluu-only keys and fileNum 2).
The first run lost the reference trace for its first 25 steps (an install with an out-of-range `--max` removed the old trace). The second and third runs cover those injects.
`pair_drive` goldens were recorded with the reference attached (`docs/trial-goldens/sched-ypv7-zone238-staging.json`, `-zone238-end.json`, `-zone16-staging.json`). They hold `zone.id` only: the Kuluu `zone.id` path is not published, so the Kuluu check returns `missing kuluu` and the goldens are reference-side zone records.

## Results

Same = the same clip names, slots and order in both clients, with chain gaps within 0.1 s.

### Tarutaru male NPC caster (Liaison), target Zelala

| Inject | Reference | Kuluu | Verdict |
| --- | --- | --- | --- |
| 0x03A type 0 fileNum 1 (control), 2 (3 runs), 3 | mw10/11/12 then mw20/21/22 +1.0 s | same | matched |
| type 1 fileNum 1, 2, 3 | mi20/21/22 then mi30/31/32 +0.6 s | same | matched |
| type 4 fileNum 1, 2 | po00 then po10 +2.0 s | same | matched |
| type 4 fileNum 3 | pop0, pop1, btl0 | same | matched |
| type 2 fileNum 1 (3 runs) | cm00/01/02 | same | matched |
| types 3 and 5 fileNum 1 | no clip | no clip | matched |
| type 6 fileNum 1 | b000/001/002, b020/021/022 | pp30 | different (existing row, kuluu-next-f6s0.66.6) |
| type 9 fileNum 1 | wz20 | pp40, wz20, and dfi6 on the target | different (existing row, kuluu-next-f6s0.66.6) |
| 0x038 sswh | mw10/11/12, mw20/21/22 | same | matched |
| 0x038 hits, hitl, main, init, zzzz | no clip | no clip | matched |
| 0x038 dead (1 run) | ded0/1/2 then cor0/1/2 +1.3 s, corpse held | ded0/1/2 then idle | different (existing row, kuluu-next-f6s0.66.10) |

### Tarutaru female NPC (Zelala) as caster, target Liaison

| Inject | Reference | Kuluu | Verdict |
| --- | --- | --- | --- |
| 0x03A type 0 fileNum 1 | mw10/11, mw20/21 (slots 0 and 1) | mw10/11/12, mw20/21/22 | different |
| 0x03A type 1 fileNum 1 | mi20/21, mi30/31 | mi20/21/22, mi30/31/32 | different |
| 0x038 sswh | mw10/11, mw20/21 | mw10/11/12, mw20/21/22 | different |
| 0x038 hits | no clip | no clip | matched |
| 0x03A type 4 fileNum 1 | po00, po10 | same | matched |

The slot 2 gap matches the Elvaan female NPC (Fulchia) of w397 (`kuluu-next-f6s0.66.9`). The Tarutaru male NPC plays all three slots in the reference, so the slot 2 rule is model-dependent: Kuluu plays slot 2 whatever the model holds.

### DAT-only keys (0x038 on Liaison; names from the scheduler chunks of `ROM/32/*.DAT` and the zone 16 door DAT)

Silent in both clients: sdam, vded, vswy, vatk, vdam, ksng, vsng, selg, eflg, lgin, lgot, kalg, atk0, cnt0, em00, em03, em07, sit0, wk0s (door DAT key sent to the NPC).
Same clips in both: sit1 (si00/01/02), cafa (ms00/01/02), ls01 (sf20/21/22), lc01 (sf00/01/02 then sf10/11/12 +1.0 s), ls10 (gh20/21/22), lc11 (gc00/01/02, gc10/11/12 +0.6 s).
Different, 3 of 3 runs: reference silent, Kuluu plays a clip.

| Key | Kuluu clip |
| --- | --- |
| atb0 | amb1 on slot 1 |
| ati0 | at00/01/02 |
| out0 | ota0/ota1 |

### Untried fileNum (0x03A type 0, Liaison caster, Zelala target)

| fileNum | Reference caster clips | Kuluu caster clips | Target clips |
| --- | --- | --- | --- |
| 11, 12, 20, 50, 99, 101, 300, 499, 501 | mw10/11/12, mw20/21/22 | same | none in either |
| 200 (3 runs) | mb10/11/12, mb20/21/22 | same | reference none; Kuluu dfi6 twice on Zelala |
| 1000 (3 runs) | ma10/11/12, ma20/21/22 | same | reference bf00/01/10/11 on Zelala; Kuluu dfi6 |
| 65535 (4 runs) | no clip | no clip | none in either |

### Door `_0g1` (zone 16, caster and target the door)

0x038 open, clos, wk0s, hits, sswh and 0x03A types 0, 1, 4 fileNum 1: no motion clip in either client. The door has no motion layer in the trace of either side.
The door leaf and effect response to open and clos was not observed. The census is dominated by the zone's ambient generators. The paired captures (`shots/door_*`) frame the player, not the door, and differ in camera pose. That branch is split to a residual gap.

## Scorecard rows

See `docs/parity-scorecard/world-render.2.json`, rows citing this file. Different rows carry a reason class and a Bead.

## Cleanup

Characters 13 and 14 restored to zone 103 (60.989, -2.796 and -2.801, -151.001, rot 198). No `accounts_sessions` row remains. Both clients shut down on their own PIDs (reference 13595 through `reference_stop.py`, Kuluu through `/shutdown`). The local slot lock was released, which resets the database.
