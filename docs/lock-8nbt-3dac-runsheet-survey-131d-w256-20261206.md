# Run sheet: 8nbt clock NPC and weather table 2 legs, and the 3dac 30 fps rerun

Author: survey-131d-w256, 2026-12-06. File-only. Nothing here was run. No client, server, lease or lock was used.
Label for every 8nbt result: `synthetic provider (not LSB-produced behaviour)`.
Scorer: the coordinator. The runner writes an evidence JSON and comments on the owner Beads. It does not edit the scorecard or the census.

Part A refreshes the 8nbt gaps 1 and 3. Part B is the 3dac rerun recipe.
Run Part B first and alone. Run Part A in a later, separate hold. 3dac needs a quiet host, and Part A needs a pair, a server slot and a draw-log launch.

## Currency check (2026-12-06)

The full 16-leg sheet [r18 sheet](lock-bundle-survey-131d-r18-runsheet-8nbt-20261205.md) is still the method source. Its run order, clock rules and camera calls stand.
Corrections to it:

| Item | r18 sheet says | Now |
| --- | --- | --- |
| `kuluu-next-fk50.98` (lit streetlamp) | open defect, blocks Kuluu half of leg 10 | CLOSED. Paired 2c0120e6: anim 8 glass within 10 percent, halo matches, anim 9 dark. Leg 10 Kuluu half is runnable. |
| Gap 1 `needs` | `fk50.98` | `kuluu-next-fk50.110` (Mhaura sign, leg 11). In progress, claim `implement-cc5-w3` expired. Kuluu half of leg 11 stays `unpaired` until it lands. |
| `kuluu-next-fk50.95` (per-area fog) | open | Code landed: df7d75d3 and 5a6d2b84 (FogClass landscape and entity, per-area `fog_range` uniform). Not live-checked. Add a WGSL-compiles check at the first Kuluu launch. |
| Leg 12 and the hour-gated NPC rows | candidate drawn actor | w165 found every LSB hour-gated NPC uses invisible qm models 50 or 52. Leg 12 scores state only (`compare --path ...anim` and `getStatus`), not a drawn actor. |
| Leg 13 Kuluu half | none | None still. Kuluu has no fog log. Use a haze pixel comparison, and the fk50.95 fog range if `world_input` exposes it (check once with a query). |

Gap 3 (`Weather table 2 selection`) is owned by `kuluu-next-7m8.22` (caller trace). Its Kuluu half cannot score until Kuluu selects a second table. The reference half is already known (w45: ids 3 and 6 gave 151.4 and 153.5; ids 10, 12, 14, 18 gave 396). New reference value needed: other zones (see leg W2).

## Part A: consolidated 8nbt legs (one local-server hold)

Use the r18 sections "Clock rules", "Before the hold", "Camera call", "Scoring steps" and "Cleanup" unchanged.
Server: one ephemeral local slot (`python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-8nbt`). Never the shared lock.
Launch 1: pinned baseline reference plus Kuluu `--graphics-profile saved`. Launch 2: draw-log reference clone, one Kuluu client for the frame check.
Hold time: about 90 minutes for the legs below. Forward-only clock.

Legs (r18 numbering kept; stage order is the r18 run order restricted to these legs):

| Order | r18 leg | Zone | Gap | Run |
| --- | --- | --- | --- | --- |
| A1 | 10 | 245 Lower Jeuno | 1 | `!pos -8.76 0 9.6 245`; T=0.6 lead 60, then T=4.6 next day; `compare --path 'entities[id=17780892].anim' --require-match`; golden `world-render-lamp-anim-lj`. Kuluu half now runnable (fk50.98 closed). Also force anim 8 by `!exec GetNPCByID(17780892):setAnimation(8)` if the hour trigger does not fire after the jump. |
| A2 | 11 | 249 Mhaura | 1 | `!gotoid 17797183`; T=3.8, 7.8, 11.8, 15.8; golden `world-render-mhaura-sub`. Reference flip 2.6 to 4 s after 08, 12, 16 is known. Kuluu draws no sign: record `unpaired`, cause fk50.110. If fk50.110 has landed, score the face per sub (0 blue tiles, 1 beige knot). |
| A3 | 12 | 103 Valkurm Dunes | 1 | `!pos -715.0 -10.75 63.5 103`; T=4.6 and T=17.6; state only: golden `world-render-valkurm-qm2`, `getStatus` read. Model is invisible, so expect nothing drawn on both sides. |
| A4 | 13 | 102 La Theine, then 100 W. Ronfaure | 3 | Launch 2. T=12. `!setweather` 3, 6, 10, 12, 14, 18, then `!pos` each. Record fog end per id from the draw log. |
| W2 | new | 3 more zones with outdoor weather (pick 2 of 106, 107, 108; probe, then record the zone) | 3 | Same as A4. Aim: find a weather id that selects a table other than suny and clod, and one zone where ids 10 to 18 differ. Record each fog end, start and colour. Zone-in per weather. |
| A5 | 13 Kuluu half | 102 | 3 | Launch 2 Kuluu client. Same `!setweather` ids, `capture` of the far cliff crop; mean luminance ratio against sunshine. Also read the fk50.95 fog range if exposed. Verdict `unpaired` for the id-to-record mapping if Kuluu has no second table. |

Order in one hold: A1, A2, A3 (launch 1, zones 245, 249, 103; clock moves forward), then restart for launch 2 and run A4, W2, A5 at T=12 on a fresh day offset.

Per leg checks: `!time` readback on both clients, camera sign probe at the first pose, `config.shadows` once, frames from `pair_drive.py capture`.
Evidence file: `docs/lock-bundle-8nbt-paired-observations-<actor>-<date>.json` with the identity block of the r18 sheet.
Comments go to `kuluu-next-fk50.15.1`, `kuluu-next-fk50.110`, `kuluu-next-7m8.22`, `kuluu-next-fk50.95` and the bundle `kuluu-next-8nbt`.
Close nothing on a run. Only a paired comparison moves a row.

## Part A2: legs for the two gaps added 2026-12-07 (survey-8d0c-w3)

File-only. Same hold, server slot, label and clock rules as Part A. Both legs run in launch 1 (pinned baseline reference plus Kuluu `--menu-profile baseline`), after A3 and before the restart for launch 2.
Currency: `kuluu-next-f6s0.30.6.2` (opcode 0x83) is CLOSED, so the `needs` on the chocobo gap names a finished Bead. `kuluu-next-f6s0.27.7.12` (Kuluu clock-hold readout) is still open and decides how the Kuluu half is read.

### Leg C1: Chocobo raising: report scene clock hour (event 823)

Owner `kuluu-next-f6s0.27.7.9`; opcode `kuluu-next-f6s0.27.7.4` (0xAA, landed e09a2611). Method source: section 4 of [the chocobo runsheet](chocobo-raising-retrial-runsheet-survey-131d-w250-20261206.md). Fixture group `chocobo-raising`.

| Item | Value |
| --- | --- |
| Fixture | Recipe `chocobo-raising-forget` in [trial-staging-recipes](trial-staging-recipes-20261201.json). Hatched chocobo as in section 1 of the chocobo sheet: egg 2312 traded to Hantileon, then `UPDATE char_chocobos SET created = created - interval 4 day`. One leased character per side, same server row |
| Zone and place | Zone 230. `!gotoid 17719570` (Hantileon). Wait for the reference `Area:` chat line before the next step |
| Hours | H1 = 06:00 and H2 = 18:00 Vana'diel. Set each with an absolute `!addtime` per the r18 clock rules, lead 60 s, forward only. Run H1, then H2 |

Ordered inputs, per hour H:
1. `!addtime` to H minus the lead. Read `!time` on both clients. Zone hop to settle (`!pos` with the zone id, then `!gotoid 17719570`).
2. Talk to Hantileon. Choose the detailed report (event 823). Do not skip.
3. At the first scene line read the hold. Reference: `python3 scripts/reference_readback.py --port <ref port> --sun` gives `clock_override_ticks`. Kuluu: `pair_drive.py state` path `clock_hold` (needs `.27.7.12`; without it record `unpaired` with that cause).
4. Capture frames at +1, +3 and +6 s with `pair_drive.py capture` on both sides.
5. Skip the report. After the scene ends read the hold again on both sides.

Compare paths: reference `clock_override_ticks`; Kuluu `clock_hold.active` and `clock_hold.hour`; frames by mean luminance of the scene crop.
Expected output:
- During the scene both sides hold hour H (reference override ticks equal the tick count of H; Kuluu `clock_hold.hour` equals H). After the scene the reference reads -1 and Kuluu `clock_hold` is none.
- Scene mean luminance differs between H1 and H2 on both sides with the same sign. The w240 reading (26.2 against 26.1 at one hour) is the only prior value and is not an hour check.
- Fail: Kuluu holds the authored hour or a stale hour. File `needs-fix` against `.27.7.4` or `.30.6.2`.
Scored by the coordinator on the gap `Chocobo raising: report scene clock hour (event 823)`. Comments go to `kuluu-next-f6s0.27.7.9`, `kuluu-next-f6s0.27.7.12` and `kuluu-next-8nbt`.

### Leg W3: Weather table 2 selection (fin1..dar1) per zone

Owner `kuluu-next-7m8.22` (id-to-record caller trace); Kuluu fog `kuluu-next-fk50.95` (code landed df7d75d3 and 5a6d2b84, not live-checked). Complements W2 and A4/A5 in Part A. Fixture group `solo-field`, provider xi-trial.

| Item | Value |
| --- | --- |
| Zones | 102 La Theine (known: ids 1 396, 2 302, 3 151.4, 6 153.5, 10 12 14 18 all 396), then 100 W. Ronfaure and the two W2 zones |
| Clock | T=12, weather staged after the zone-in, forward only |
| Stage | `!setweather N` immediately before each `!pos <x y z zone>` (LSB moves weather at a later tick) |

Ordered inputs, per zone:
1. Set T=12. For N in 1, 2, 3, 6, 10, 12, 14, 18: `!setweather N`, `!pos` with the zone id on both clients, camera call from the r18 sheet, wait 5 s.
2. Reference: read the active weather record and fog with `python3 scripts/reference_readback.py --port <ref port> --weather` and the draw-log fog end, start and colour (launch 2 clone). Record the weather list entry per N, to name which record (suny, clod, fin1, dar1 and others) each id selects.
3. Kuluu: `capture` of the far-cliff crop per N (10 s at 2 fps), plus the fk50.95 per-area fog range if `world_input` exposes it (query once).
4. Repeat for each zone. Per N record the zone-in pair, not the `!setweather` pair alone.

Compare paths: reference weather list and fog end per N; Kuluu fog range per N when exposed, otherwise haze mean-luminance ratio against N=1.
Expected output: reference table `id -> record -> fog end` per zone; at least one zone where an id selects a record other than suny and clod (known: 3 and 6 in La Theine); ids 10 to 18 equal to sunshine in La Theine. Kuluu: ids 3 and 6 show more haze than N=1 by about the reference ratio (396 / 151.4) when a second table is selected; if Kuluu shows no change, record `different` with `needs-fix` against `kuluu-next-7m8.22` and score the id-to-record mapping `unpaired`.
Scored by the coordinator on the gap `Weather table 2 selection (fin1..dar1) per zone`. Comments go to `kuluu-next-7m8.22`, `kuluu-next-fk50.95` and `kuluu-next-8nbt`.

## Part B: kuluu-next-3dac rerun recipe

History: w237 failed on load 14 to 19 (max gap 123 to 128 ms). w242 failed on sibling windows (all 300 frames zero and stale at load 10.8, then blank frames at load 18 to 19).
w237 review: `achieved_fps=(n-1)/span` and the burst asks for exactly 30 fps, so `>=30` cannot be met. Criterion for this rerun: mean fps >= 29.5 over 300 of 300 frames, max gap <= 50 ms, frame 0 non-zero, `frame_scan.py scan` stale=False blank=0 dup=0.
The Bead acceptance text still says `>= 30`. Do not edit it in the run. The coordinator decides.

### Preconditions

1. Run alone. No sibling pair, no other Kuluu or reference window on the host. Check with `python3 scripts/host_capacity.py status`; every other actor reservation absent.
2. Load under 8: `uptime` (1-minute value). Re-check right before the burst. If the load is 8 or more, wait. Do not run the burst above 8.
3. `python3 scripts/host_capacity.py reserve --actor $BEADS_ACTOR --pair` and release at the end. Use `python3 scripts/hub_push.py --sync` before the build. Build once; record commit and SHA-256 of `target/debug/kuluu`.
4. Python with numpy and Pillow for `frame_scan.py` (a venv, not the system Python on the MacBookPro).
5. One pair on a free local slot or the pair fixture; the target is a Shell and Blink self-cast character with the spell known. Use the same zone and fixture for both clients.

### Launch

Kuluu visible, not hidden, with the focus lease:

    FFXI_KEY_DRIVE=127.0.0.1:<kp> python3 scripts/run-client.py --focus --fps-cap 60 --graphics-profile saved --credentials <creds> --character <nat> --server-ports <ports>

Reference: `python3 scripts/run-reference.py --reference-profile baseline ...` as in the r18 sheet, launched after Kuluu is stable and not focused.
The `--fps-cap 60` is mandatory (30 fps default cap gave 28.9 fps).

### Capture stages

Each burst is a focus-sensitive span. Wrap the whole stage, not only the burst:

    python3 scripts/focus_cue.py hold --note kuluu-next-3dac -- python3 scripts/capture_keydrive.py --port <kp> --out <abs dir> --burst --fps 30 --seconds 10

1. Gate: `uptime` under 8, `python3 scripts/pointer_window.py check --pid <kuluu pid>` topmost at every grid point, `--no-raise` allowed for the check only. The hands-off cue shows HANDS OFF. Do not touch the machine.
2. Raise the Kuluu window just before the burst (inside the hold). After the burst, open frame 0 and confirm it is non-zero. A zero frame 0 means occlusion: discard the run, do not trust max gap.
3. Read `timestamps.json`: complete=True, 300/300, fps >= 29.5, max gap <= 50 ms. If fps passes but gap fails, read the request, readback and written stamps to name the lagging stage and record it.
4. `python3 scripts/frame_scan.py scan <dir>` and keep the sheet.
5. Up to three bursts. Stop at the first pass. If all three fail with load under 8 and a topmost window, record the stage stamps and file a Kuluu handoff Bead (readback or PNG encode lag); do not retry further.
6. Distance: `python3 scripts/camera_view.py kuluu --port <kp> --distance 4.0` (distance only, avoids the wceb pitch rewrite). Read `chase_distance` back. Reference distance is read-only (4.0 at zone-in; wheel changes focal length). One still pair, avatar height difference under 10 percent of frame height (past runs gave 35 versus 39 percent, about 4 points).

### Blink and Stoneskin UV re-trials after a pass

Gaps: `UV scroll rate and direction of a single Blink or Stoneskin element at 30 fps or faster on a quiet host` (needs 3dac, owner `kuluu-next-dwfc.4.6`) and the residual of `UV scroll motion across frames for multi-element generators (Blink 0x27, Stoneskin 0x28)`.
Gap 694 and 775 are the Shell and Blink retrial gaps named in the Bead.

1. Same hold, same quiet host, same pair. Use `/ma "Blink" <me>` then `/ma "Stoneskin" <me>`, each twice (cast, wait out recast, `!reset` or wait for the effect to wear). Face the character the same way on both sides: set heading by a `!pos` with the same rot, check by `pair_drive.py compare --path entities[self].rot`. Different heading was the w9 failure.
2. Both sides at 30 fps or faster: reference with `burst_capture.py` or `capture_windows.py` (ScreenCaptureKit window grab, inside `focus_cue.py hold`); Kuluu with `capture_keydrive.py --burst`. Never window capture for Kuluu (stale frames).
3. Start each burst 1 s before the cast, run 10 s. The cast animation is about 3 s.
4. Per-element crop: use `frame_scan.py sheet` to find one ring or slab and crop it. Measure the UV scroll as texture-feature shift per second on that crop, direction by sign. Report ratio Kuluu over reference. Use equal avatar height (step 6).
5. Score both gaps from the crop numbers. If headings or distance still differ, say so and record `unpaired` with the cause. Record a difference with its reason class.
6. Comments to `kuluu-next-3dac`, `kuluu-next-dwfc.4.6`, `kuluu-next-dwfc.5.12`. Evidence JSON `docs/effects-particle-paired-observations-<actor>-<date>.json`.

### Cleanup

Both clients shut down by `/shutdown`; SIGTERM an owned pid only after 45 s. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`. Confirm no process remains and the focus lease is gone.
