# Moon phase residual: N=1,3,5,7,9,10,11 and apparent size (Selbina)

Author: survey-131d-w399, 2026-12-08. File-only preparation. No client, server or lease was used.
Bead: `kuluu-next-f6s0.39.4`. Gap: "world-render: Moon phase in the night sky: remaining 7-day steps (N=1,3,5,7,9,10,11) and apparent moon size".
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline --graphics-profile saved`, 1280x720.
Lines marked `unchecked` were not seen live. Check them in the first minutes and note the result.

## 0. The missing heading

The moon at Selbina 03:00 is due west, rot byte 128, at 45 degrees elevation. It sits on the world X axis at every hour.
w395 never used rot 128. Its views were rot 247, 212 and 64 (east-ish and north-ish), so they could not see the moon.

Evidence, in order of strength:

1. Paired frames: `docs/parity-scorecard/world-render.json` row "Night sky: moon at the full step ... N=8", from `survey-485f-w30`.
   Pose was `!exec player:setPos(46,1.04,-47.5,128,248)`, the zone-in view, then Arrow-up held 600 ms.
   Both clients drew the full moon at the top centre: (639.7, 25.2) reference, (639.5, 24.6) Kuluu, at 1280x720.
   Diameters were 65.6 and 63.0 px. Centre x = 640 means the camera looked exactly along the moon azimuth, rot 128.
2. Reference direction: `docs/sun-direction-observations-20261129.json` (pinned executable, live reads). To-moon = -(to-sun) = (-sin t, -cos t, 0) in FFXI axes (Y down), t = 2 pi hour/24.
   At 03:00 that is (-0.707, -0.707, 0): west (-X), 45 degrees up. The moon rises at +X at 18:00, is overhead at 00:00 and sets at -X at 06:00.
3. Kuluu: `kuluu-render-gfx/src/sun_moon.rs` places the moon at `(cos a, sin a, 0)` with `a = hour/24 * 2 pi + pi/2`, that is `(-sin t, cos t, 0)` in Bevy axes. Same line, same elevation. Source read only.
4. Compass: `scripts/camera_view.py` look-rot 0 = +X (east), 128 = -X (west). `docs/lock-bundle-8nbt-runsheet-20261202.md` also uses look-rot 128 for dusk west.
5. Cross-check: the 03:58 frames in `docs/moon-phase-sheet-observations.md` (yaw -77.2, pitch 17.92) show the moon about 135 px left of centre and 149 px above it.
   At 657 px focal (57.5 degree vertical FOV on 720 rows) that is 11.6 degrees left and 12.8 degrees up. Elevation 17.9 + 12.8 = 30.7 degrees, and the formula gives 30.5 at 03:58. It agrees.

The earlier frames `moon_*.jpg` and `moonb_*.jpg` are inside the 59 GB archive `artifacts/survey-485f` (`artifacts/.store/survey-485f.tar.zst` on the Kuluu volume).
I did not unpack it: a stream scan exceeded 2 minutes and the pose is already recorded in the JSON above.
To read them: `python3 scripts/artifact_store.py fetch survey-485f` (large; expect a long run) and look in `w30/{ref,kuluu}/moon_*.jpg`, `moonb_*.jpg`, `moon.json`, `moonb.json`.

## 1. Pose and clock per step

| Item | Value |
| --- | --- |
| Zone, stand | Selbina dock, zone 248, `46 1.04 -47.5`. Do not move after zone-in |
| Heading | rot 128 (west), set by the zone-in view and by `camera_view.py --look-rot 128` |
| Pitch | reference 0.3128, Kuluu chase pitch -0.3128. Kuluu clamps at -0.3139 rad (17.98 degrees); the reference stalls at the same value. Do not ask for more |
| Window | 1280x720 for both, Kuluu downscaled from 2560x1440. Same FOV 57.5 degrees at the saved profile (see `kuluu-next-fk50.90`) |
| Weather | `!setweather 0` before the first step. Selbina clod weather ships no moon generator. Cloud persisted at w30; note the weather code in each frame record. `unchecked`: a clear code (1) may be needed |
| Target hour T | 03:20 Vana, at the second zone-in |
| Moon at T | elevation 40 degrees. Centre is 22.1 degrees above the camera axis, so about 93 px from the frame top. The disc (radius about 32 px) is fully inside. At 03:00 it sits at y 25 and is clipped, so use 03:20 for size |
| Drift | the clock runs 25x after zone-in. The moon falls 0.25 degree per Vana minute, about 3 px per Vana minute, 1.2 px per real second. Capture within 60 s real time of zone-in and record the HUD time |
| Phase | read `/clock` in both clients at each step and record the moon text and percent |

Offset formula (from the gap staging): `offset = (T*144 - (now + lead - 1009810800)) mod 3456 + 24192*N`, with T in Vana hours (3.333...), `now` in Unix seconds, `lead` in real seconds.
24192 s = 7 Vana days, so each step keeps the hour and moves the phase 7 days. `!addtime` is absolute: never add to the previous step. `!addtime` takes int32.
Use `lead = 53` real seconds, which is about 22 Vana minutes. The clock must read T at the second zone-in, so lead is the time from sending `!addtime` to the end of the hop. Adjust after the first step using the `!addtime` chat echo.

## 2. Phase table for the chosen N

Kuluu's phase is `daysmod = (vana_day + 886*360 + 26) mod 84`. Below 42 the moon wanes with illumination `1 - daysmod/42`. From 42 it waxes with `(daysmod - 42)/42`.
Step N adds 7N days. Take `d0` from the `/clock` percent at N=0 on the day of the run, then `d(N) = (d0 + 7N) mod 84`.
Worked example from w30, whose N=0 was waning 38%, so d0 = 26:

| N | d | Phase | Illumination | w30 result |
| --- | --- | --- | --- | --- |
| 0 | 26 | waning crescent | 38% | matched |
| 1 | 33 | waning crescent | 21% | open |
| 2 | 40 | new | 5% | no disc, matched |
| 3 | 47 | waxing crescent | 12% | open |
| 4 | 54 | waxing | 29% | matched |
| 5 | 61 | waxing | 45% | open |
| 6 | 68 | waxing | 62% | matched |
| 7 | 75 | waxing gibbous | 79% | open |
| 8 | 82 | full | 95% | matched |
| 9 | 5 | waning gibbous | 88% | open |
| 10 | 12 | waning | 71% | withheld |
| 11 | 19 | waning | 55% | open |

The day of the run sets d0, so expect different percentages. w395 saw a waning 17% at N=3, so its d0 was different. Record the real values; the table only shows the order.
Kuluu draws no disc below 2% illumination (`moon_visible`). The reference drew none at 5%. Expect a blank sky at the new-moon step; that is a result, not a failure.

## 3. Setup

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`. Take the server-clock lease and a pair as in `docs/lock-bundle-8nbt-runsheet-20261202.md` section 1. Fixture group `vana-time-gm`.
2. Launch the reference with `FFXI_MOTIONLOG=<file>` so `camera_view.py` can close its loop. Kuluu with the key-drive port. Record SHA-256 of both and the Kuluu commit.
3. Both characters in zone 248: `!exec player:setPos(46,1.04,-47.5,128,248)` from each. `unchecked`: exec from the reference character. If it errors, send `!pos 46 1.04 -47.5 248 Surveyref` from the Kuluu GM; `!pos` has no rotation argument, so rely on step 4.
4. Camera, both clients:
   ```
   python3 scripts/camera_view.py reference --port <ref> --pitch 0.3128 --look-rot 128 --start-pitch -0.359 --motionlog <file>
   python3 scripts/camera_view.py kuluu --port <key-drive> --pitch 0.3128 --look-rot 128
   ```
   Read the camera back from both. Accept pitch within 0.03 and yaw within 0.05 rad. Save the readbacks. w395 found the `--start-pitch -0.359` flag is needed.
5. Close chat input in Kuluu (numpad8 types into chat). Do not use reference numpad keys to aim: they walk the character.

## 4. Per step loop (N = 1, 3, 5, 7, 9, 10, 11)

Clock command only from the Kuluu character. From the reference character it returns "A command error" and drops the connection (FFXI-4001, w395). The reference follows the server clock.

1. From the Kuluu GM: `!addtime <offset for N>` (section 1). Note the echo and the real time.
2. Zone-in refresh, both characters, within about 25 s: `!pos 0 0 0 249` then `!pos 46 1.04 -47.5 248`. The client takes sky time only at zone-in, so the second hop sets the hour. Zone 249 is the hop target.
3. Re-run the camera lines of setup step 4 (the zone-in resets pitch to -0.359).
4. Capture reference and Kuluu in the same 10 s: 3 frames each, 5 s apart, at 1280x720. Record HUD time and `/clock` moon text and percent for each.
5. For N=9, 10 and 11, jumps of 7N days can drop the reference connection (FFXI-4201 after a large jump, w30). Keep N=10 and N=11 last. If it drops, relaunch the reference and repeat that step. Do not use frames from before the drop.
6. Do not reuse w30 pairs: the Kuluu 03:00 N=10 frame was inconsistent between runs. Capture N=10 in two runs and compare.
7. After N=11: `!addtime 0`, then release the lease.

## 5. Measurement

For each frame, at 1280x720 source scale:

1. Crop 160x160 px around the disc centre. Save the crop beside the full frame.
2. Fit a circle to the positive radial luminance gradient (the method in `docs/moon-phase-sheet-observations.md`). Record centre (x, y) and diameter in px.
3. Size ratio = diameter / 720. Reference at 03:58 was 60.0 px (8.3%), Kuluu 58.9 px. N=8 at 03:00 was 65.6 and 63.0 px (the top of the disc was clipped there).
4. Record the lit-limb direction, frame index and tint (cyan waxing, pink or violet near full, per w30). Phase atlas frame index: reference and Kuluu both used frame 3 at first quarter and 6 at full moon.
5. Match tolerance is the 0.9 band: centres within about 15 px, diameters within 10%, same lit side, similar tint. Interior luminance within about 10% under equal cloud.
6. Apparent size is the second half of the gap. Use the full-phase steps (N=8 not in this list; N=7 and N=9 at 79% and 88%) for the best edge, and N=1 and N=11 for the thin and half disc.

## 6. Pitfalls

- Elevation 45 degrees at 03:00 against a 17.98 degree pitch limit leaves under 2 degrees of margin on the top edge. Capture at 03:20 or later, not before 03:00.
- Weather change after the zone-in can remove the moon. Set weather once, before the first `!addtime`.
- Clocks: the reference and Kuluu both read the same server offset, but each takes it at its own zone-in. Zone the two within a few seconds and compare the HUD time in the frames before judging position.
- A mismatch in moon height at the full step is real data (w30 first run showed it; the re-trial matched). Do not tune the pose to make frames agree.
