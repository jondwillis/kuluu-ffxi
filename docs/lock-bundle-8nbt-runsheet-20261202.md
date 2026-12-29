# Lock bundle kuluu-next-8nbt run sheet: time-of-day lighting and fog

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-f8a8-w70, 2026-12-02. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result from this hold carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard. Write results to
`docs/lock-bundle-8nbt-paired-observations-<date>.json` and comment on each owner Bead.

## Gaps covered

| Id | Gap (needs = kuluu-next-8nbt) | Owner | Section |
| --- | --- | --- | --- |
| G1 | Distant fog under overcast cld2 versus clear cld1 | fk50.95 | 4 |
| G2 | Outdoor zone lighting follows the Vana hour (La Theine, indoor bit clear) | fk50.53 | 5 |
| G3 | Scene light at 06:00 Vana: moon-to-sun swap (also the 18:00 swap) | fk50.15.5 | 6 |
| G4 | Sun and sky generator eased colour at dawn and dusk (ROM4/0/14.DAT sun2) | dwfc.5.12 | 7 |
| G5 | Batched 0x56 ambient cloud, sec3 0x2C factor (ROM9/0/7.DAT mos1) | dwfc.5.7 | 8 |
| G6 | Moon tint across weekdays at a fixed moon phase | fk50.15.5 | 9 |
| G7 | Day/night full cycle: sky colour at every Vana hour (Selbina 248) | fk50.15.2 | 12 |
| G8 | Scheduled lamp switching at dusk and dawn (Northern San d'Oria 231) | 45l.1 | 13 |
| G9 | Clock-controlled props: Lower Jeuno streetlamps lit at 01:00, off at 05:00 (245) | fk50.15.1 | 14 |
| G10 | Clock-controlled props: Mhaura Laughing Bison ferry sign flips at hours 0 mod 4 (249) | fk50.15.1 | 15 |
| G11 | Cloud canopy UV drift speed per layer at a fixed Vana time and weather (La Theine 102, `suny`/`clod` cld1 and cld2) | dwfc.8.6 | 16 |
| O1 | Optional: Clipping Plane 0/12/25 fog scale, zone 100 at noon | fk50.39 | 11 |
| O2 | Optional: lamp count, zone 231 at 22:00 | fk50.39 | 11 |

G7 to G10 were added by survey-f8a8-w84 (2026-12-03) for the three census gaps of group `vana-time-gm` that had no `needs`.
They fit this hold: each needs `!addtime`, `!setweather` or a fresh server restart, and each reuses a zone, the clock formula and the
capture helpers of G1 to G6. They are in sections 12 to 15.

G11 was added by survey-f8a8-w88 (2026-12-03) for bead dwfc.8.6, which this bundle tracks. It reuses the G1 zone, pose and clock.
Its time base is traced in `docs/cloud-uv-scroll-time-base-research-20261203.md`.

G5 was not in the task list. It carries the same `needs` and the same weather gate, so it is included.
O1 and O2 are the recipes in the 8nbt description. The census has no `needs` gap for them. Their reference halves
were measured in survey-485f-w22. Only the Kuluu halves are open.

Open census gaps with `needs` = kuluu-next-8nbt, scenario text copied verbatim from `docs/feature-census-gaps.json`:

- Clock-controlled NPCs and props appear by Vana'diel time (owner kuluu-next-fk50.15.1)
- Batched 0x56 ambient cloud with a sec3 0x2C factor (ROM9/0/7.DAT mos1) (owner kuluu-next-dwfc.5.7)
- Weather table 2 selection (fin1..dar1) per zone (owner kuluu-next-7m8.22)
- Cloud layer UV scroll rate, direction and layer identity (residual of cloud drift speed) (owner kuluu-next-dwfc.8.6)

The Moon tint gap (G6) is the fifth. The LSB paths above live in the LSB tree `build/lsb-server` (commit 73e01519).

## Findings that shape the plan

1. `!addtime <seconds>` is absolute. It resets the offset, then adds it to the earth clock (LSB `build/lsb-server/scripts/commands/addtime.lua`,
   permission 5). Repeated calls do not accumulate. Stopping the map server clears the offset, so `lock release` restores it.
2. Moon phase can be fixed. The moon depends only on the Vana day, and the cycle is 84 Vana days (290304 s).
   Add `K x 290304` s to an offset and the phase stays the same. The weekday then moves by 4 per cycle (84 mod 8).
   Add whole days (3456 s) for the other weekdays. `!time` prints the weekday, the moon name and the moon percent. Use it as the check.
   No new tool or fixture is needed. See section 9 for the exact steps.
3. Clients take the server time only at zone-in. Run `!pos` after each `!addtime`.
4. Clock formula, from w15, w22 and w30 (confirmed by the `!addtime` echo):
   `offset = (T*144 - (now + lead - 1009810800)) mod 3456`, with T in Vana hours and lead in real seconds.
   Add `3456 x D` for D whole Vana days. One Vana minute is 2.4 s real. One Vana hour is 144 s real.
5. Chat lines sent closer than about 2 s apart garble ("A command error occurred"). Space them by 3 s.
6. A large time jump dropped the reference connection (FFXI-4201) in w30. Do moon steps last in a launch. Relaunch after a drop.
7. `!pos` here takes `x y z zone` and sets no rotation. `!pos` resets the camera. Run `scripts/camera_view.py` after each `!pos`.
8. The reference camera could not pitch before kuluu-next-xjqd. `scripts/camera_view.py` now exists. Its live check was still pending
   when this sheet was written. Step 3 of section 2 does that check first.
9. Capture on a lightly loaded host. w15 ran at load 17-25 and got 5-20 s per screenshot. Check `uptime` before the hold.
   Use `scripts/capture_windows.py` at 30 fps for the swap. It needs Screen Recording permission for the agent host (w15 saw TCC -3801). (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
   If it returns white Kuluu frames, use `scripts/capture_keydrive.py` for Kuluu (kuluu-next-qjb7).
10. The fog and light draw-log patch is `scripts/reference-patches/fog-light-drawlog.patch` (kuluu-next-fk50.108).
    The scene-light record is at `[0x1065DCBC] + 0x14C` (`docs/scene-light-record-20261203.json`). Neither blocks a pixel pairing.

## Order of work

Two launches. Group by the draw-log need.

| Launch | Reference build | Scenarios in order |
| --- | --- | --- |
| 1 | pinned baseline, no draw log | G1 (pixels), G11, G2, G3, G4, G5, G6 |
| 2 (optional) | clone with the draw-log patch | G1 (FOGEND numbers), O1, O2 |

Zone order inside launch 1: La Theine 102 (G1, G11, G2), Selbina 248 (G3, then G7), Mount Zhayolm 61 (G4), Yahse 260 (G5),
Northern San d'Oria 231 (G8), Lower Jeuno 245 (G9), Mhaura 249 (G10), Selbina 248 again (G6).
Inside each zone the steps run in rising Vana time, so one forward pass covers them: G7 goes 00:00 to 23:30, G8 runs the dawn window
(05:45 to 07:45) before the dusk window (17:15 to 19:20), G9 runs 01:00 then 05:00, and G10 runs 04:00, 08:00, 12:00, 16:00.
`!addtime` is absolute, so a clock step never needs the previous one.
G6 is last in launch 1 because its 7-day jumps can drop the reference connection. G7 to G10 use jumps under one Vana day only.
The clock is global, so each scenario sets its own time with `!addtime` and a `!pos`.

## 1. Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; check `uptime` (load under 6).
2. Build Kuluu once at current main: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Lease one pair: `python3 scripts/lease.py acquire --pool pair`. Use `sv*` pairs. Also lease one reference port and one key-drive port.
4. Take the lock: `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-8nbt`.
   Restart the map once: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1` for `Cannot open file`.
5. Write credentials for both clients (`synthetic_provider.py creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`).
6. Launch the reference (baseline) and Kuluu (see launch lines in the 4y3c run sheet, step 8, `docs/lock-bundle-4y3c-runsheet-20261202.md`).
   Kuluu: `--menu-profile baseline --graphics-profile saved` with `KULUU_UNFOCUSED_CONTINUOUS=1`.
   Reference: add `FFXI_MOTIONLOG=<file>` so `camera_view.py` can close its loop.
7. Verify and record the effective settings once: baseline profile, no texture pack, no addon, no overlay. Match Kuluu saved settings to
   the reference where a setting exists (1280x720, same Clipping Plane, same weather option). Record unmatched ones. w22 Kuluu frames were
   not matched, so do not reuse that setup.
8. GM level is set by the seed. Write `!time` output at the start to the evidence file.

Clock helper (prints the `!addtime` argument; arguments are T in Vana hours, lead in real seconds, D whole days):

    python3 -c 'import time,sys;T,L,D=map(float,sys.argv[1:]);print(int((T*144-(time.time()+L-1009810800))%3456+3456*D))' 11 60 0

Pick lead at 45-60 s. That is the time to type `!addtime`, run both `!pos` lines and start capture.
The frame Vana time is read back from `timestamps.json` and the `!addtime` echo. Do not trust the target.

## 2. Camera and capture method (all scenarios)

1. After every `!pos`, wait 3 s, then set the camera on both clients:
   `python3 scripts/camera_view.py reference --port <ref port> --pitch <P> --look-rot <R> --motionlog <file>`
   `python3 scripts/camera_view.py kuluu --port <key-drive port> --pitch <P> --look-rot <R>`
   Convention: pitch 0 is the horizon, positive looks up. Look-rot 0 is +x, 64 is -z, 128 is -x.
2. Read back both poses. If the reference clamps pitch, set Kuluu to the reference value and record that. This closes the w67 mismatch
   (reference clamped at -0.30, Kuluu at +0.05).
3. Live-check `camera_view.py` once at the first pose with a `--pitch 0` run. Record the achieved pitch and yaw. If the reference
   cannot reach 0, use the lowest absolute pitch it reaches for every scenario in this hold.
4. Burst capture, both clients in one helper process:
   `python3 scripts/capture_windows.py --out <dir> ref="Final Fantasy XI" kul=kuluu --fps 30 --seconds <S> --scale 0.5` (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
   Slow scenarios use `--fps 2` (G2, G4, G5, G6 steps). Keep `timestamps.json`.
5. Keep HUD clock, chat and menus out of the sample regions. Record crop boxes in the evidence file.

## 3. Weather and time commands

- Weather ids for `!setweather`: 0 none, 1 sunshine, 2 clouds (see `xi.weather`). LSB changes weather by its own table at a later
  tick, so repeat `!setweather` right before each capture and note the weather HUD or a still frame at the end.
- `!setweather` affects the current zone. Clients show it after zone-in. Run `!setweather`, then `!pos`.
- Restore at the end: `!setweather 0`, `!addtime 0`. `lock release` then resets everything.

## 4. G1: fog under cld2 versus cld1 (La Theine 102, day)

Zone and pose: `!zone 102`, then `!pos 480 69 235 102` (w15 pose). Camera pitch 0 (or the reference minimum), look-rot 0.
Reason: the earlier run saw sky and cliff here in Kuluu. A horizon is needed for fog.

Order (both clients):
1. `!addtime <offset for T=11>` with `!time` echo check. Wait 3 s.
2. `!setweather 1`. Wait 3 s. Both `!pos` lines. Camera step. Wait 5 s for weather to settle.
3. Capture 10 s at 30 fps (Kuluu fallback: key-drive screenshots). Keep the first and last frame of the window and record Vana time.
4. `!setweather 2`. Wait 3 s. Both `!pos` lines. Camera step. Wait 5 s. Capture 10 s again. Same camera readbacks.
5. Optional third pair: `!pos 470 69 235 102`, as in w15.

Expected: weather 2 shows more fog or haze on the far cliff than weather 1 in both clients, with the weather record per area
(`fog_landscape` times Clipping Plane factor). The gap asks whether the fog delta between 1 and 2 matches within tolerance.
Measure the mean RGB on the far cliff band and on the sky band, and the cliff-to-sky contrast, for each weather and client.
Launch 2 repeats this with the draw log for FOGEND and FOGCOLOR numbers (section 11).
Restore: `!setweather 0`.

## 5. G2: outdoor lighting follows the Vana hour (La Theine 102)

Same zone, same pose and camera as G1, so no re-zone. Weather fixed at `!setweather 1` in both clients before every capture.
Zone 102 has environment records at 00:00, 05:00, 06:00, 12:00, 17:00 and 18:00 (`docs/lod-indoor-static-routes-20261202.md`, section 2).

Order: Vana 12:00, 00:00, 06:00 (the w67 order, plus 18:00 if time allows).
For each hour: `!addtime`, wait 3 s, `!setweather 1`, wait 3 s, both `!pos`, camera step, wait 5 s, capture 3 frames at 2 fps.
Check `!time` for the hour and the HUD clock in a frame.
Expected: both clients vary with the hour as in w67. Record whether the weather icon shows in the reference
(w67 showed Rain in Kuluu and no icon in the reference). A scene with different weather is not comparable. Discard it.
Measure mean luminance and mean RGB of the ground band and of the sky band per hour. Compare the ratios between hours.
The indoor bit is clear in zone 102. Record that the control (Zeruhn Mines 172, matched in w67) is not repeated.

## 6. G3: 06:00 and 18:00 light swap (Selbina 248)

Zone and pose: `!zone 248`, `!pos 46 1.04 -47.5 248` (w30 pose). Weather: `!setweather 1` (sunshine, as the bead asks for suny).
Camera: pitch 0.3, look-rot 128, the matched view of w58. The actor must stand still in sunlight. Do not move after `!pos`.

Dawn run:
1. `!addtime` so that Vana 05:48 arrives about 50 s after typing (T=5.8, lead 50). Run `!setweather 1`, then both `!pos` lines, then camera.
2. Start capture before 05:50. Capture 40 s at 30 fps. That covers about 05:50 to 06:07. The Kuluu linear mix runs 05:55 to 06:05 (about 24 s).
3. Record the frame time of the first and last frame and the Vana time at both.

Dusk run: same with T=17.8 (17:48 start). It covers 17:50 to 18:07.

Expected: the reference light direction swings by a 0.1-per-update blend. It trails the body and moves over a short interval.
Kuluu mixes linearly over about 24 s. From w30, Kuluu shows a luminance step of about +25 percent within 4 real seconds at 18:01,
and the reference stays smooth. Measure per-frame mean luminance of the actor (crop on the character) and of the sunlit ground.
Plot the time series for both clients. State which light still steps (direction or colour).
Optional reference read: the scene-light record by `xi.memory` at each sample (the pinned build is enough, no patch).
`env = read_uint32(0x1065DCBC)`. Direction: three f32 at `env + 0x14C`. Colour: three f32 at `env + 0x16C`.
Mode word: `read_uint32(read_uint32(0x10457BD8))`, 0x60 in normal play. Layout and update rule: `docs/scene-light-record-20261203.json`.
The colour is multiplied by 0.7 per update while the direction still swings (|dot(delta, dir)| > 0.5). That can show as a dim dip at the swap.
Record the direction and colour per sample with the frame time. This is the fk50.15.5 trajectory.

Between runs: no restore is needed. The next `!addtime` is absolute.

## 7. G4: sun and sky eased colour at dawn and dusk (ROM4/0/14.DAT sun2)

File mapping, static check: file id 161 in `ROM4/FTABLE4.DAT` and `VTABLE4.DAT` is `ROM4/0/14.DAT`, so it is zone 61 (Mount Zhayolm)
under the rule file id = zone + 100. Record this mapping as unconfirmed until the zone-in log names the file.

Zone and pose: `!zone 61`. Use the zone-in point. Read it with `!pos` first, then keep it for both clients.
If zone 61 cannot be entered or has no sky view, use Selbina 248 `!pos 46 1.04 -47.5 248`, which has its own `sun2`
(w58 pair `sun2/f000004`). Then note that the file differs from ROM4/0/14.DAT.

Camera: the sun travels along the x axis. At dawn look-rot 0 (east). At dusk look-rot 128 (west). Pitch 0.25. The sun then climbs
through the frame during the run. Weather: `!setweather 1`.

Dawn run: T=5.0 (05:00), lead 60, capture 300 s at 2 fps. That is 05:00 to 07:05 Vana.
Dusk run: T=16.9, look-rot 128, capture 300 s at 2 fps. That is 16:55 to 19:00 Vana.
Both clients in one helper process. Check the first frame shows the sun or its glow. Adjust pitch by 0.1 and repeat if it does not.

Measure per frame: mean RGB in a fixed box at the sun disc, and in two fixed sky boxes (one near the horizon, one high).
Compare the curve shape against the rule in dwfc.5.12: eased tracks sit at 0.125 of the span at f=0.25 and 0.875 at f=0.75.
Linear tracks sit at 0.25 and 0.75. Use the key times of the tracks as span ends. Expected difference: Kuluu moves at a constant rate,
the reference levels off at each key.
Keep the draw log off here. No numeric read is needed.

## 8. G5: batched 0x56 cloud, mos1 (Yahse Hunting Grounds 260)

Pose: `!zone 260`, `!pos -449 -2 363 260`. Time: daytime (T=12). Camera pitch 0.5 (clouds above), look-rot 0.
Weather: `!setweather 2` (clouds), then `!setweather 1` (sunshine) as a control. mos1 is gated on clouds or sunshine (w45, w26).
Capture 60 s at 2 fps per weather in both clients. Expected: clouds drift in both at the sec3 0x2C factor.
Measure drift: cross-correlate cloud-band crops between frames 20 s apart. Compare speed in pixels per second.
If no cloud draws in either client under either weather, record that as the observation and stop.

## 9. G6: moon tint across weekdays at a fixed moon phase (Selbina 248, night)

Zone and pose: `!zone 248`, `!pos 46 1.04 -47.5 248`. Weather: `!setweather 0` (none). Vana time 03:00 at each capture (T=3).
Camera: pitch 0.45, look-rot 0 on the first frame. If the moon is outside the frame, adjust once and keep that camera for all steps.
The moon centre moves with the phase, so allow a crop around its track. In w30 the moon was visible at 03:00 for most phases
(no disc at N=2, so some phases hide it).

Step A, find a stage window with `!time`:
1. At T=3, D=0, run `!time`. Record the day count, the weekday, the moon name and the moon percent. Call this day d0.
2. Step the day by `!addtime <offset + 3456*j>` for j = 1..7, run `!time` each time. Find the day where the moon name changes.
   Choose the first day of a stage as the start. Do this before any capture. It needs no clients; use one chat session.

Step B, exact fixed phase (same percent, two weekdays):
1. Capture at the start day: weekday w0.
2. Capture at the start day plus 84 Vana days: `!addtime <offset + 290304>`. `!time` must show the same name and percent.
   The weekday is w0+4 (mod 8). If the percent differs, stop and record it. Then the 84-day cycle assumption fails.

Step C, same stage, all weekdays:
1. Capture at start day +j for j = 0..6 (weekdays w0 to w0+6). `!time` must show one moon name. Record each percent.
2. Capture start day +3 +84 days. That gives weekday w0+7 inside the same stage.
3. That is eight weekdays at one stage. The moon percent moves by about 1.2 per day inside a stage.
   Record whether the client moon frame (12 frames) stays constant. Score only the frames whose frame index matches.

Each step: `!addtime`, wait 3 s, `!setweather 0`, wait 3 s, both `!pos`, wait 3 s, capture 3 frames at 2 fps. Do not move the camera.
Do the 84-day step last. Relaunch the reference if it drops (FFXI-4201) and zone in again.
Measure: mean RGB at the moon disc centre (inner 40 percent of the radius), per weekday and per client.
Expected: the disc colour is the phase tint (table 0x4F) times the weekday tint (table 0x4E) with 2x modulate.
Kuluu uses the zone tables when it has them and its fallback weekday tint otherwise. Report which path ran.
Order of colours by weekday must match. Absolute colour is within tolerance when each channel is within about 10 percent.
Restore: `!addtime 0`.

## 10. Restore and cleanup

1. `!setweather 0` and `!addtime 0`. Zone out and in once.
2. Exit both clients (`/shutdown` for the reference, key-drive close for Kuluu). Check the pids.
3. `python3 scripts/synthetic_provider.py lock release`. Verify the database checksum line.
4. Release leases one by one with `python3 scripts/lease.py release <resource>`. Never use `release --all`.
5. Comment on kuluu-next-8nbt and on each owner Bead with the evidence file, the frame directories, the identities and the verdicts.

## 11. Launch 2 (optional): draw-log recipes

The patch is `scripts/reference-patches/fog-light-drawlog.patch` (sha256 `675252c7...5faeb2fd`). Its README section gives the output format.
The scene-light record address and field layout are in `docs/scene-light-record-20261203.json`.
Pair the light lines with Kuluu through `scripts/pair_draw_lights.py`.
On the Mac mini the built clone is `/Volumes/Kuluu/src/xi-ref-fog` (pin plus commit `c99668e`). Lease `build:/Volumes/Kuluu/src/xi-ref-fog`.
Elsewhere, rebuild first (pre-hold task): isolated clone of the pin, `git apply` the patch, copy `build/` and `generated/`, build the app.
Launch with `FFXI_DRAWLOG=<private absolute path> scripts/run-reference.py --reference-root <clone> --reference-profile baseline`.
Create `<path>.go` to capture one frame. Read the `fogrs`, `lightpos` and `lights` lines of each draw.
Record the patch hash. Treat this reference as a labelled local modification.

Config pages remember their last page. Use Config > Misc. 2 > Clipping Plane. Drive the slider with Left and Right (w22 method).

1. G1 numbers: La Theine pose of section 4, weather 1 then 2. Log FOGEND and FOGCOLOR for fogged 3D draws. Expect the ratio to follow
   the area record. Record chunk and actor values.
2. O1: `!zone 100`, `!pos 147 -49.7 116 100`, Vana noon (T=12), weather 1. Set Clipping Plane 25, 12, 0 in turn.
   Log FOGSTART and FOGEND. Expected: FOGEND scale 1.0, 0.74, 0.50, start 0, colour unchanged. The same slider values in Kuluu need a pixel
   comparison of far-hill haze (Kuluu has no fog readback). The Kuluu binding is kuluu-next-vxne.6.
3. O2: `!zone 231`, `!pos -207.5 -7.2 102.4 231`, Vana 22:00. w30 found that this pose frames no lamp. Look for a pose between two lamps first,
   with a short walk and a `!pos` readback. Log the enabled light count per actor draw (expect at most one point light) and per zone
   chunk (expect at most four). Read Kuluu with `{"query":"draw_lights"}` and pair both with `scripts/pair_draw_lights.py`.

## 12. G7: sky colour at every Vana hour (Selbina 248, fk50.15.2)

Zone, pose and camera: as G6. `!zone 248`, `!pos 46 1.04 -47.5 248`, `!setweather 0` (clear). Camera pitch 0.45, look-rot 0.
Look-rot 0 faces east. At 15:00 the sun is behind the camera, which removes the glare that withheld 15:00 in w30.
If the reference clamps pitch, use its achieved pitch for every stop (section 2, step 2). The w30 sky band used a level frame
with an arrow-up hold, so w30 luminances are not comparable with this camera. Take new numbers in both clients.
Do not move after `!pos`.

Stops, in rising Vana time, one `!addtime` each (T in Vana hours): 0, 1, 2, 3, 4, 5, 5.5, 6, 6.5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
17.5, 18, 18.5, 19, 20, 21, 22, 23. That is 28 stops. The half hours add density around sunrise and sunset. Section 6 adds the 30 fps
bursts across 05:50 to 06:07 and 17:50 to 18:07. Do not repeat them here.

Per stop (same recipe as sections 5 and 9): `!addtime <offset for T, lead 45>`, wait 3 s, `!setweather 0`, wait 3 s, both `!pos` lines,
wait 3 s, camera step, wait 3 s, capture 3 frames at 2 fps. Read the Vana time of each frame from `timestamps.json` and the `!addtime` echo.
A stop whose frame Vana time is more than 6 Vana minutes (14 s) away from T is retaken, with T moved by the drift.
End of pass: `!time` once to check the clock is still absolute.

Capture in both clients: the frame, with HUD clock, chat and menus outside the sample boxes. Record three fixed crop boxes
as fractions of the frame: sky high (top 15 percent, centre 50 percent width), sky horizon (the 10 percent band above the sea line),
and sea. Record mean RGB and mean luminance (Rec. 709) per box and per stop. Record whether the sun or moon disc is in the frame.

Expected reference behaviour (provenance):
- Sky, fog and ambient colours interpolate keyframes of the zone's weather records by Vana time.
  Zone records and the interpolation contract are in `docs/reference-citation-weather-zone-contracts.json` and
  `docs/reference-citation-environment-weather-contracts.json` (batch EN-C2, citations of `kuluu-render/src/weather.rs` and `vana_time.rs` against the pinned build).
  The Northern San d'Oria fog keyframes at 18:00, 21:00 and 00:00 and the linear fog end are in
  `docs/sandoria-lamp-draw-observations-20261129.json` (item q4). Selbina records are not yet read. This run supplies them as pixels.
- The scene light swaps between sun and moon at 06:00 and 18:00 with a 0.1-per-update blend, and the colour is multiplied by 0.7 per update
  while the direction swings: `docs/sun-direction-observations-20261129.json` and `docs/scene-light-record-20261203.json`.
  Expect a smooth level in the reference across 17:30 to 18:30 and 05:30 to 06:30.
- Prior paired pixels (w30, other camera): 06:00 to 12:00 within about 0.9 of the reference, 19:00 to 03:00 Kuluu darker
  (`docs/vanatime-lamps-moon-sky-paired-observations-20261201.json`, case D; kuluu-next-rq2o). Treat these as a prediction, not a result.
- No recomp function was read for this sheet. The expectations are measured prior observations, not new research. The hold produces the reference trajectory.

Scoring rule (proposal; the coordinator can change the numbers): per stop, per box, Kuluu mean RGB over reference mean RGB. A stop is matched when
each channel ratio is within 0.90 to 1.10 for the sky boxes. A transition is matched when the stop where the horizon box crosses the midpoint
between its night and day luminance differs by at most 0.5 Vana hour. The row "sky colour at every hour" is matched only when all 28 stops and both
transitions match. Otherwise score per hour band: dawn (04:00 to 07:00), day (07:30 to 16:30), dusk (17:00 to 20:00), night (20:30 to 03:30).
Record each failing band as `different` and leave the reason class `undecided` unless the ratio is below 0.85 in the night band,
which is the open `needs-fix` rq2o. Stops whose scene weather was not clear in either client are `unpaired`.
Restore: section 10, after G6.

## 13. G8: lamp switching at dusk and dawn (Northern San d'Oria 231, 45l.1)

Zone and pose: `!zone 231`, `!pos 152.1 -0.2 -16.9 231`. This is 8 yalms south of the lamp cluster at DAT position (152.1, -4.58, -24.9).
The floor is at y -0.2 and the lamp is 4.4 yalms above it. If the chase camera hits a wall behind, use `!pos 152.1 -0.2 -12.9 231`.
`!pos` sets no rotation, so face the lamp with the camera: pitch 0.25, look-rot 64 (toward -z).
The earlier pose `!pos -207.5 -7.2 102.4 231` frames no lamp (w30, vt1). Do not use it.
Weather: `!setweather 1` before each window. Weather changes the fog but not the lamp tracks.
First take one still in each client and check the lamp glass and halo are in frame. Adjust pitch by 0.05 and repeat if not. Keep the camera for both windows.

Dawn window first (rising clock): `!addtime` for T=5.5 with lead 60. Capture 05:45 to 07:45 Vana (288 s real) at one frame per 6 s
(2.5 Vana minutes) in both clients. Then dusk window: T=17.0 with lead 60, capture 17:15 to 19:20 (about 300 s) at the same rate.
Between the windows `!addtime`, `!setweather 1`, both `!pos`, camera step. If both clients zone in lit or unlit state the lit state must match the time
(lit before 06:23 and after 18:35).

Capture: the frame. Record separate crops for the lamp glass, the halo around it, and a wall or floor patch near the lamp (illumination).
Record the first and last frame time of each series and the frame Vana time for each sample.

Expected reference behaviour (provenance, static, from the game DATs; the Northern San d'Oria tracks are in `ROM/1/32.DAT` (file id 331), generators with alpha op 0x63,
sampled by op 0x3F, and the point-light op 0x6C, per `docs/sandoria-lamp-draw-observations-20261129.json`; the pinned reference drew the same path for the tunnel lamps):
- Halo and glass alpha (optm) is 1.0 until 06:23, falls to 0.02 at 07:38, is 0.0 at 17:31 and returns to 1.0 at 18:35. The alpha tracks fade, they do not toggle.
- Glass texture and rptm: 06:59 to 07:38 off, on from 18:11.
- Point light (pttm, value 3.0): off between 06:00 and 07:36, on between 17:48 and 19:12.
- The Southern lamp (230) was scored in w30: switch-on timing agreed within a few Vana minutes, lit-glass brightness differs (kuluu-next-ycuz).
  This run adds the Northern set. Kuluu mechanism: `kuluu-render/src/particle_sim.rs` alpha op and `zone_point_lights.rs` `build_active_scene_lights`.

Scoring rule (proposal): per series and client, the lamp-region luminance curve against Vana time. The switch moments are the times where the halo crop
crosses 50 percent of its range. A row is matched when both moments (dusk-on and dawn-off) differ by at most 10 Vana minutes between clients and the lit and
unlit end states have the same lit or dark appearance. Lit-glass brightness, halo size and wall or floor wash are scored as separate rows. Their expected
state is `different`, reason class `needs-fix` for glass brightness (ycuz) and `undecided` for the rest until measured. A series in which the lamp is out of frame in either client is `unpaired`.

## 14. G9: Lower Jeuno streetlamps, lit at 01:00 and off at 05:00 (zone 245, fk50.15.1)

Concrete instances (server image `3177d4f6`, LSB `73e01519`): the lamps are door-type NPCs `_l00` to `_l11`, ids 17780881 to 17780892
(`build/lsb-server/scripts/zones/Lower_Jeuno/IDs.lua` `STREETLAMP_OFFSET = GetFirstID('_l00')`, `data/zones/lower_jeuno/npcs.yaml`, look type door, animation `close_door`).
Schedule (`build/lsb-server/scripts/zones/Lower_Jeuno/Zone.lua`, `onGameHour`): at Vana 01:00, if zone variable `commServiceComp` is 0 (nobody has finished Community Service),
`xi.quest.communityServiceStartVhana` is true and NPC Vhana Ehgaklywha (`ID.npc.VHANA_EHGAKLYWHA`) walks `lowerJeunoGlobal.lampPath`
and sets `OPEN_DOOR` on lamp `STREETLAMP_OFFSET + (12 - path)`, so lamp `_l11` (17780892) first and `_l00` (17780881) last, with a 5 s wait at each lamp.
At 05:00 `xi.quest.communityServiceCleanup` sets `CLOSE_DOOR` on `_l00` to `_l11`. At 18:00 the script only sends a message, so there is no lamp change at dusk.
Correct the census staging text on this point: lamps do not light at 18:00 in this server.
A fresh map restart (section 1, step 4) leaves `commServiceComp` 0, so Vhana starts. Do not run Community Service.

Zone and pose: `!zone 245`, then `!pos -8.76 0 9.6 245`. That point is on Vhana's own path (`lampPath[2]`), so it is on walkable ground, unlike the w30 pose.
It is 3.8 yalms from lamp `_l11` at (-9.631, -1.2, 13.43) and about 14 yalms from `_l10` at (-19.784, -1.2, -3.878), the second lamp lit.
Camera pitch 0.15, look-rot 183 (toward +z, a little to -x). Read both poses back (section 2). Fallback: `!gotoid 17780892`, then camera toward the lamp.
If the lamp is not framed, adjust pitch by 0.05 and keep it for both clients.
Weather: `!setweather 1`.

Run 1, the on edge (01:00): `!addtime` for T=0.6 with lead 60, so 01:00 arrives about 58 s after the lead. Both clients are in position and the camera is set before 00:50.
Capture 00:50 to 01:15 Vana (60 s) at 2 fps in both clients, then 1 fps for 120 s more to see the second lamp. Record the real time of the first lit frame of `_l11`
in each client and of `_l10`. Vhana appears walking at the start; keep her in frame, it is part of the scene.
Run 2, the off edge (05:00): the lamps are lit. `!addtime` for T=4.6 with lead 60 (this keeps the lit state, since `onGameHour` runs only at hours 1, 5 and 18).
Capture 04:50 to 05:10 at 2 fps. Record the frame where `_l11` goes dark.
Between runs, if a client shows the lamps dark after the second `!addtime`, check `!time` and wait for the next hour boundary.

Expected reference behaviour (provenance): the client draws the server's 0x00E animation (8 open, 9 closed) for a door-type object. The reference lights the lamp when
the animation is set to open (survey-e1c4-ya, 2026-12-01, `!exec setAnimation(8)`, in `docs/feature-census-gaps.json` gap fk50.15.1). Kuluu does not (kuluu-next-fk50.98).
Kuluu maps animation 8 and 9 to the zone data's open and close routines in `kuluu-render/src/zone_doors.rs`. This run observes the server-driven switch, not the GM command.
Expected: dark until 01:00, `_l11` lit about 15 to 40 s after the 01:00 tick (an estimate from the path length, not measured), `_l10` about 15 s after that,
all dark again after 05:00.

Scoring rule (proposal): the lamp state per frame (lit or dark) and the switch time relative to the server tick. Matched when both clients show the same state
sequence for `_l11` and `_l10`, and the switch frames differ by at most 2 s. A client that never lights the lamp is `different`, reason class `needs-fix`
(already filed as fk50.98), and the row "Lower Jeuno door-type streetlamp NPC lights when its animation is set to open" stays `different` with that reason.
If neither client shows a lit lamp, check `!exec GetNPCByID(17780892):getAnimation()`, record it, and stop. Do not score that as matched.
Optional after run 2, if time allows and only in the reference: `!exec GetNPCByID(17780892):setAnimation(8)` (Option A) to confirm the lit look.

## 15. G10: Mhaura ferry sign flips on the hour (zone 249, fk50.15.1)

Concrete instance (`build/lsb-server/scripts/zones/Mhaura/Zone.lua` `onGameHour`, `data/zones/mhaura/npcs.yaml`): NPC Laughing Bison, id 17797183, at (51.000, -8.000, 41.700, rot 128),
model 1315, `animation_sub` 4 in the seed. At each Vana hour with `hour % 8 == 0` the script calls `setAnimationSub(1)` (next ferry is Al Zhabi).
At `hour % 8 == 4` it calls `setAnimationSub(0)` (next ferry is Selbina). Other hours leave the sign alone.
This is a clock-controlled prop whose look changes by sub-animation, not by presence. Nothing else in the local zone data has an hour gate on an NPC. Say so in the evidence file.

Pose: `!zone 249`, then `!gotoid 17797183`. Camera toward the NPC at pitch 0.1. Weather: `!setweather 1`.
Stops in rising clock: T=3.8 with lead 60 (crosses 04:00, expects sub 0), T=7.8 (crosses 08:00, sub 1), T=11.8 (12:00, sub 0), T=15.8 (16:00, sub 1).
Capture 20 s at 2 fps across each boundary, plus one still 30 s after it. Do not use 24:00. After 08:00 the sub is already 1, so 00:00 gives no change.
Record the sign look before and after each boundary in both clients.

Expected reference behaviour (provenance): the client draws the NPC's animation sub from the 0x00E update. Which look sub 0 and sub 1 give is unobserved.
Kuluu uses `kuluu-render/src/zone_doors.rs` and `scene::sync_entities_system` for entity state. Whether the Kuluu sub-animation path draws a different sign face is unobserved.
The reference look per sub is the observation to record.

Scoring rule (proposal): matched when both clients show the same look for sub 0 and sub 1, and the look changes within 2 s of the server tick. If a client shows no change,
the row is `different` and the reason class is `undecided` until a look of the standard model 1315 per sub is known. If the reference shows no change either, record that, mark the stops `unpaired`,
and keep the Mhaura sign out of the scorecard as a null observation. Then run G6 (section 9, last) and section 10 (restore).

## 16. G11: cloud canopy UV drift speed (La Theine 102, dwfc.8.6)

Run it in launch 1 right after G1 and before G2: same zone, pose and clock, so no re-zone.
Static trace (`docs/cloud-uv-scroll-time-base-research-20261203.md`): the reference adds `payload x delta` to the canopy U offset once per frame.
`delta` is 2.0 at the 30 FPS baseline, so U moves `payload x 60` per second. Kuluu moves `payload x 30` per second today.

DAT `ROM/0/115.DAT` (file 202) tick payloads, op `0x27` (U only):

| LSB weather | Set | cld1 payload, base y | cld2 payload, base y | Reference cld1 / cld2 (texels/s, 256 px texture) |
| --- | --- | --- | --- | --- |
| 1 Sunshine | `suny` | 0.0002, 30 | 0.0001, 0 | 3.07 / 1.54 |
| 2 Clouds | `clod` | 0.0002, 0 | 0.0003, 20 | 3.07 / 4.61 |

Kuluu today gives half of each value. Predicted Kuluu/reference screen-shift ratio: 0.50 for every layer.

Order (both clients):
1. Keep the G1 clock (`!addtime` for T=11, lead 60). Check `!time`. The canopy colour tracks follow Vana time, so stay inside 11:00 to 12:00.
2. `!setweather 1`. Wait 3 s. Both `!pos 480 69 235 102` lines. Do not move either character during the capture: the canopy follows the camera.
3. Camera: `camera_view.py` on both clients with `--pitch 0.6 --look-rot 0`. If the reference clamps lower, use its highest reached pitch on both.
   Record both readbacks. Go on only if pitch and yaw agree within 0.03 rad. Record the Kuluu and reference vertical field of view.
4. Reference only, read-only probe before and after the capture (control `lua`):
   `xi.memory.read_float(xi.memory.read_uint32(0x1047D158) + 0xEB0)` and `xi.memory.read_float(xi.memory.read_uint32(0x10457AAC) + 0x28)`.
   Both must read 2.0. Read `xi.memory.read_uint32(xi.memory.read_uint32(0x10457AAC) + 0x34)` at start and end: expect a rise of about 300 in 10 s.
   A value above 2.0 or a short frame count means the reference fell below 30 FPS. Then repeat the capture on a quieter host.
5. Wait 5 s. Capture 10 s at 30 fps, both clients in one helper process:
   `python3 scripts/capture_windows.py --out <dir>/g11-suny ref="Final Fantasy XI" kul=kuluu --fps 30 --seconds 10 --scale 0.5`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
6. `!setweather 2`. Wait 3 s. Both `!pos` lines. Camera step again. Probe again. Wait 5 s. Capture 10 s to `<dir>/g11-clod`.
7. Restore: `!setweather 0` before G2 sets its own weather.

Measurement (no new tool needed):
- `scripts/motion_pair.py` builds the side-by-side sheet for a visual check. Its blob trace measures particles, not texture flow (kuluu-next-jabk), so do not score from it.
- For each client, take one sky crop above the terrain line, free of HUD, sun and moon (record the box). Use the same fractional box in both clients.
- Phase-correlate the crop between frames at lags 1, 2, 4 and 8 s (frame times from `timestamps.json`), for every start frame that has a partner.
  Take the median dx, dy per lag. This is the w58 Selbina method (`docs/client-local-paired-observations-w58-20261202.json`).
- Two layers move at different rates. A dominant peak that does not grow linearly with lag means layer mixing. Then report both peaks and use the stronger.
- Camera limit (kuluu-next-jabk): framing differences change pixels per texel. Scale the Kuluu shift by the ratio of `1/tan(vfov/2)` of the two clients,
  and use the same output size. A remaining framing mismatch beyond the readback check makes the step `unpaired`, not `different`.

Expected: both clients scroll the same way (w58 saw rightward in both). The reference shift grows linearly with lag. Kuluu shows about half of it.

Scoring rule (proposal): per weather, ratio = Kuluu shift / reference shift at 4 s and 8 s lag.
Matched when the direction agrees and the ratio is within 0.9 to 1.11 at both lags. Otherwise `different`, reason class `needs-fix`, owner dwfc.8.6.
Score the existing rows "Cloud canopy UV flow rate and direction at a matched sky view (Selbina, 40 s phase correlation)" and
"Cloud layer drift speed at a matched sky view (West Ronfaure, 4 s decorrelation)" only through the coordinator. Propose a new row for
"Cloud canopy UV drift ratio at a matched sky view (La Theine 102, suny and clod, 10 s)" with this evidence.

## Result record per scenario

For each step record: scenario id, clients, both identities (host, Kuluu commit and SHA-256, reference pin and any clone hash, game hash),
effective settings, zone, `!pos`, camera readbacks, weather and `!time` output, frame range and Vana time, crop boxes, measured numbers,
verdict (matched, different, unpaired) with a reason class for any difference.

## Tool gaps

- Closed by kuluu-next-fk50.108: the draw-log patch is `scripts/reference-patches/fog-light-drawlog.patch`,
  and the scene-light record is in `docs/scene-light-record-20261203.json`. The blend call rate is still unmeasured.
- `camera_view.py` is not yet live-checked (kuluu-next-xjqd). Section 2, step 3 does that check at the start of the hold.
- No moon-phase tool is missing. `!addtime` with 84-day multiples fixes the phase (section 9).
