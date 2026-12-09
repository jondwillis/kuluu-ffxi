# Despawn re-trial fixture runsheet (kuluu-next-w7r7.38)

Actor survey-131d-n521, 2026-12-09. Written from records only: no client was launched.
Label for every result: synthetic provider (local slot, not LSB-produced behaviour).

## Evidence base

- w519 failure: `docs/despawn-retrial-survey-131d-w519-20261209.json`. Akbaba 17195021 roamed, was held only by `clearPath`, then neither client drew it.
- w178 (commit c984defbe, `docs/world-zones-paired-observations-20261206-survey-131d-w178.json`): Akbaba drawn in both clients at 3.9 yalms and killed. Scripts were in `build/survey-131d-w178` (git-ignored, gone).
- w177 fixture (kuluu-next-w7r7.11, closed): the staging w178 reused. Order from `docs/world-zones-paired-observations-20261206-survey-131d-w177.json`.
- w178 death line: `setUnkillable(false)` first, then one GM line with `NO_DESPAWN 0` and `setHP 0`. A separate `NO_DESPAWN 0` line despawns a live Akbaba at once.
- Synmob: `docs/synthetic-provider.md` section "Dynamic mob with a chosen model". Death windows: w190 (zone 270), w202 (zone 266), p140 (zones 270 and 254).

## Why w519 failed (hypotheses, not verified)

- w519 ran `clearPath` after the last `setPos`. w177 ran `clearPath` before the final `setPos`.
- w519 did not wait for the draw. The reference needs 6 to 8 s after a `setPos` before a mob draws (a Downloading data bar shows).
- Each Kuluu `setPos` re-dispatches the actor. Do not issue another `setPos` once the mob is drawn.
- Akbaba is a roamer: it ignores `NO_MOVE` until `clearPath`. Treat it as the fragile scenario.

## Order of scenarios

Run C first (static synmob, no roaming), then B, then A last. A failed fixture on A never blocks C and B.
Run each scenario in a fresh capture. Re-zone both clients between scenarios.

## Common setup

1. `python3 scripts/hub_push.py --sync`, build, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-w7r7.38`.
2. Launch both clients on the slot pair (reference with `scripts/run-reference.py`, Kuluu with `--fps-cap 60`). Window raised, not occluded.
3. Both characters: `!togglegm`, then `!exec player:setMod(xi.mod.HP,30000)` so melee cannot kill them.
4. Seed synmob once, with one map restart, for both zones (one `--model` per run, restart each time):
   - `python3 scripts/synthetic_provider.py local N synmob --zone 270 --model 2824`
   - `python3 scripts/synthetic_provider.py local N synmob --zone 266 --model 2805`
   - Relog both clients after each restart. A mob spawned before a zone-in is not drawn (w202).

## Scenario C: synmob 2824, Cirdas Caverns (270)

Covers the trap (2824) row and the sculptures row (sculptures was scored in zone 254, so C is a substitute zone; see Rows).

1. Both clients zone to 270. `!exec player:setPos(-180,-314,30,203)` on both (zone-in point of p140).
2. `!synmob off`, wait 3 s, then `!synmob` on one client only. The mob appears 4 yalms east, aggressive.
3. Hold it. Line 1: `!exec local m=GetMobByID(<id>) m:setMobMod(xi.mobMod.NO_MOVE,1) m:setMobMod(xi.mobMod.NO_DESPAWN,1)`.
   Read `<id>` from `pair_drive.py state --side both --scene` (entity named Synmob).
4. Line 2: `!exec local m=GetMobByID(<id>) m:setStatus(0) m:setUnkillable(true) m:setPos(x,y,z+5,0)`. Use the player x,y,z.
5. Zone-out and back is not needed when the mob was spawned after the zone-in. If a client shows no mob, zone that client to 230 and back (w202), then redo step 4.
6. Draw check, both clients, before the kill: `pair_drive.py state --side both --scene` lists the mob id, and `pair_drive.py capture` shows a grey sculpture body. Open both frames. If either is empty, stop and record "fixture failed".
7. Kill and capture in one command (below). Kill line: `!exec local m=GetMobByID(<id>) m:setUnkillable(false) m:setMobMod(xi.mobMod.NO_DESPAWN,0) m:setHP(0)`.
8. Cleanup: `!synmob off`; keep `NO_DESPAWN 1` lines out of later scenarios.

## Scenario B: synmob 2805, Marjami Ravine (266)

Covers Avian_Roost (2805) model and death rows.

1. Both clients zone to 266. `!exec player:setPos(194,-20.2,-246,0)` on both (open field of w202).
2. `!synmob` on one client. Mob 5 yalms east. Same hold lines as C steps 3 and 4 with `setPos(199,-20.2,-246,0)`.
3. Draw check as C step 6: the reference draws a low grey mound, Kuluu a brown twig nest (known difference, w7r7.37). Both must show something at the mob.
4. Kill with the C step 7 line and the same capture command.
5. Cleanup as C.

## Scenario A: Akbaba 17195021, La Theine Plateau (102), best effort

Roaming bird. Use the w177 order exactly. Do not spawn it before both characters are placed.

1. Both clients in 102. `!exec player:setPos(-833.4,15.77,480.8,64)` on both. Wait 8 s.
2. `!spawnmob 17195021`.
3. `!exec local m=GetMobByID(17195021) m:setMobMod(xi.mobMod.NO_MOVE,1) m:setUnkillable(true) m:setStatus(0)`
4. `!exec local m=GetMobByID(17195021) m:clearPath() m:setAnimationSub(0)`
5. `!exec local m=GetMobByID(17195021) m:setPos(-830.9,15.8,477.8,0)`. This is the only `setPos`.
6. Wait 8 s for the reference download bar. Read back with `!exec local p=GetMobByID(17195021):getPos() player:printToPlayer(p.x..' '..p.z)`.
   Two reads 3 s apart must be equal (held). Reference entity y is server z.
7. Draw check, both clients: both entity lists have 17195021 near (-830.9,477.8) and both frames show the bird (small at 3.9 yalms; crop to the centre). Camera: Kuluu `camera_view` pitch -0.1 look-rot 64; reference `camera_view` then a raw drag -60.
8. If either client fails the draw check after 20 s: stop. Record "Akbaba not staged" and use the substitute below. Do not retry more than once.
9. Kill from within 8 s of the draw check, so the bird has not flown off: `!exec local m=GetMobByID(17195021) m:setUnkillable(false) m:setMobMod(xi.mobMod.NO_DESPAWN,0) m:setHP(0)`.

### Substitute if Akbaba cannot be held without roaming

Seed synmob in zone 270 with the Akbaba model: `python3 scripts/synthetic_provider.py local N synmob --zone 270 --model 444`. Then run Scenario C with it (static, `NO_MOVE`, same despawn path as the w178 death). It matches the model and corpse path but not the row identity (La Theine 102 Akbaba 17195021). Record it as a substitute row with model 444 and zone 270 in the evidence. Do not move the Akbaba row on a substitute: add a new row and leave the Akbaba row unmatched. The bird death row stays the La Theine row until Scenario A succeeds. Unverified: the synmob mob with model 444 has not been staged; first check it draws (flyer, may sit above the frame; use pitch -0.1 and 7 yalms as in w177).

## Kill and capture command (all scenarios)

Capture is 0.1 s frames (10 fps) for 28 s. Death is sent 2 s after the first frame, so the corpse hold and dissolve (16 to 18 s) sit mid-window.

```
python3 scripts/burst_capture.py --out build/survey-131d-n521/<scn> --seconds 28 --lead 2 \
  --fps 10 --ref ref=pid:<R> --ref-port <P> --kuluu kul=pid:<K> --agent-socket <SOCK> \
  --line '<kill line>'
```

- Add `--kuluu-keydrive <KD>` for the Kuluu key-drive stream (10 to 16 fps). Check `freshness.stale` false on both windows.
- Check the verdict and that the first frames show the body upright and the last show no body. Offsets are frame `t_mono` minus the send stamp.
- Record per side: body fall end, first dissolve or removal frame, last frame with body, nameplate gone, glow gone. Use one clock.
- The w178 reference dissolve was 16.4 to 17.4 s after the line. Kuluu with 3216f5fa3 should dissolve about 1 s. Synmob timings were 8 to 24 s in w190 and w7r7.18 notes.
- Raw frames stay in git-ignored `build/`. Commit only the JSON record and the scorecard edits.

## Rows each scenario covers (`docs/parity-scorecard/world-render.json`, match by scenario text)

| Scenario | Row scenario text | Status now | Bead |
| --- | --- | --- | --- |
| A | "Monster family bird (Akbaba): death reaction and despawn (setHP 0, dense 30 fps, 28 s)" | different | w7r7.12 |
| C | "Monster family trap (model 2824) (group 722): death reaction, body removal and nameplate (Cirdas Caverns synmob stand-in ...)" | different | w7r7.18 |
| C | "Monster family trap (model 2824) (group 722): model, idle, melee and motion clips ..." (stays matched; check nothing regresses) | matched | none |
| C | "Monster family sculptures (Outer Ra'Kaznar Suspended_Sculpture 17899639, model 2824): ... death (synmob zone 254 stand-in ...)" | different | w7r7.36 |
| B | "Monster family unclassified (Avian_Roost model 2805): model, idle and melee (Marjami Ravine ...)" | different | w7r7.37 |
| B | "Monster family unclassified (Avian_Roost model 2805): death reaction and body removal (setHP 0 ...)" | different | w7r7.12, .18, .37 |
| B, C | synmob death rows citing w7r7.18 (nameplate stays after corpse), same pair of observations on the nameplate | different | w7r7.18 |

- w7r7.36 acceptance names zone 254 at 10 fps for 16 s. Scenario C in 270 is a zone substitute for the same model. To score the sculptures row itself, seed synmob `--zone 254 --model 2824` and run C there (add step: Abyssea Grauberg, 12 yalms). Zone 254 is an extra run, not in the 3-scenario plan.
- Rows .20 (Memory Receptacle glow) and .26 (attached effects) need other models and are not covered here.
- A row moves to matched only after a paired comparison under the 0.9 tolerance. A closed fixture, a passing test or one side's capture does not move it.
- Record the result in a new `docs/despawn-retrial-<actor>-<date>.json` with identity, per-scenario draw check result, timings per side and the verdict per row.

## Open risks

- Akbaba hold is unproven after w519. The substitute is untested at model 444.
- Synmob is level 1 and aggressive; hold lines must land before it reaches the character (4 yalms east). Send lines 3 and 4 without delay, or start `NO_MOVE` in the same line as `!synmob` follow-up.
- Reference Downloading bar and Kuluu actor dispatch timing vary under host load (w177 saw 8.9 fps). Reject any run with achieved fps below 9.
- `NO_DESPAWN 1` held on a synmob is wanted for staging; `NO_DESPAWN 0` must ride the kill line. If the mob despawns before the capture, the run is void.
- The lock release restores the database baseline and removes the synmob pool rows.

## Corrections from the w522 run (2026-12-09)

Record: `docs/despawn-retrial-survey-131d-w522-20261209.json`. Scenarios C and B ran; A was not paired.

- Pass `--window 27` to `burst_capture.py`. The Kuluu key-drive leg lasts `lead + window + 1` s, so the default gives 4 s.
- Launch the reference with `--reference-profile baseline --skip-agreement`. The reference window pid for `burst_capture.py` is the one in `capture_windows.py --list`.
- A killed reference launch leaves an `accounts_sessions` row (FFXI-3201). Delete it with `local N sql` before relogin.
- Seed both synmob zones back to back (`--no-restart` on the first), then relog once.
- In zone 270 `setPos(...,z+5)` lifts the mob 5 above the player. It still draws. Use x+5 for a flat offset.
- Scenario C is matched and B differs (Avian_Roost nest kept 16.5 s). Result of A: Akbaba leaves both clients' view after about 20 to 60 s.
- For A, chain stage, `pair_drive capture` and `burst_capture.py --lead 1` in one shell command. Read frames afterwards. Kill within about 25 s of `setPos`.
- Camera for A: the default view puts the bird behind a tree trunk in the reference. Arrow left held 0.35 s turns about 70 degrees.
