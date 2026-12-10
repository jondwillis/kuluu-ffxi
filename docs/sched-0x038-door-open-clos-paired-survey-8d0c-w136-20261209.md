# s2c 0x038 open and clos on door _0g1: leaf and effect response

Bead `kuluu-next-s1pb` (residual of the world-render gap on scheduler routines). Worker survey-8d0c-w136, 2026-12-09.
Label: synthetic provider, not LSB-produced behaviour. Packets injected with `!inject` on each client.

## Identity

| Item | Value |
| --- | --- |
| Reference | pin 4cb22de1, baseline profile, game 30261102_0, control port 54373, PID 47438 |
| Kuluu | `build/survey-8d0c-shared/target/release/kuluu` (built 2026-12-09 14:39; no `.rs` commit after it on main 135b99c23), `--menu-profile baseline --fps-cap 30`, PID 47439 |
| Server | local slot 1 (synthetic provider), JonathaMini8044.lan; chars Surveythrr 13 (reference) and Surveythrn 14 (Kuluu) |
| Fixture | zone 16, door `_0g1` id 16843054 index 302 at (-279.97, 0.54, 280.03). Fixtures `sched-0x038-routine` keys `open`, `clos` and `magic-sched-0x03a-cast` type 0 fileNum 1, caster and target the door |
| Driver | one `pair_drive.py script` (`build/survey-8d0c-w136/run.jsonl`, clients kept logged in): compare, golden, five injects, four frame pairs after each and one 5 s later |
| Goldens | `docs/trial-goldens/sched-s1pb-zone16-door-staging.json` (reference side; the Kuluu door `anim` reads 9, the reference `idl`) |

## Framing

Both clients stand at (-276.5, 0.54, 277.7) with the camera looking along -x toward the doorway. The reference view was turned with arrow keys; the Kuluu view with `camera_view.py kuluu --look-rot 128`. The doorway holds the Memory Receptacle glow and the door at the same spot, and fills the right half of both frames. Pitch differs a little (the reference looks up more). `!pos` has no rotation argument on this server.

## Results

Frame mean luma, reference then Kuluu, from the frame pairs (about 1 s apart):

| Inject | Reference | Kuluu |
| --- | --- | --- |
| open (2 runs) | 70 to 73 at once, 80, 86, then 87 to 92 after 5 s; a cyan shimmer sheet with streaks fills the doorway | 66 to 69, no change |
| clos (2 runs) | 86 to 88 at once, falls to 70 within 3 frames; the sheet fades | 67 to 71, no change |
| 0x03A type 0 fileNum 1 | 71 to 73, no change | 68 to 70, no change |

Reference sheet and fade are visible in `build/survey-8d0c-w136/sheet1.png` rows open1_1, open1_late and clos1_0. Kuluu draws only the static glow before and after every inject.

## Scorecard

- open and clos leaf and effect response: different, needs-fix, Bead `kuluu-next-z8nz`.
- 0x03A on the door: matched, no response in either client.

## Cleanup

Both clients shut down (Kuluu `/shutdown`, reference `reference_stop.py`). The local slot lock was released and reset the database, which restores both characters. All leases released.
