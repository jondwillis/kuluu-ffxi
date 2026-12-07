# Lock hold run sheet: sun disk and lens flare residual (kuluu-next-fk50.101, group outdoor-daytime-sky)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-131d-r25, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: clock and weather are GM-staged.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock` or `xi-trial`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/sun-flare-residual-paired-observations-<actor>-<date>.json` and comments on `kuluu-next-fk50.101`. It does not edit the scorecard or the census.
Bundle: `kuluu-next-8nbt`. Owners: `kuluu-next-67jg` (flare, fade), `kuluu-next-fk50.94` (sun-side glow), `kuluu-next-fk50.101` (this trial).
Gap quoted: "Sun disk and lens flare: elements, visibility and occlusion by scenery" (`docs/feature-census-gaps/world-render.json`).

Read first: [static rule](sun-lens-flare-research-20261202.md), [w42](sun-lens-flare-paired-observations-20261204-w42.json),
[w11](lock-bundle-survey-131d-r3-paired-observations-20261204-survey-131d-w11.json), [w14](lock-bundle-survey-131d-r3-paired-observations-20261205-survey-131d-w14.json),
[sun direction](sun-direction-observations-20261129.json), [r3 block S](lock-bundle-survey-131d-r3-runsheet-20261205.md), [r18 clock and camera rules](lock-bundle-survey-131d-r18-runsheet-8nbt-20261205.md).

## Branches left

| Branch | Research scenario | Already paired | Left |
| --- | --- | --- | --- |
| B1 | 3, occluder over 25, 50, 100 percent of the box | w14: disc matches at the ridge; fractions not isolated | fraction per frame, both clients |
| B2 | 6, sun on the sea horizon, half disc | none | horizon gate (row e), sea occlusion (question 6) |
| B3 | 9, window 1024x768 | none | box scaling on both axes (row b) |
| B4 | 10, zone 291 Reisenjima | none | tilt 36 degrees (row i); Kuluu has no tilt, expect different |
| B5 | 11, clear to clouds at matched delays | w14: qualitative, needs-fix 67jg | delay-by-delay level in both clients |

The user brief names "scenarios 9-11, occluder coverage fractions, horizon half-disc". That is B3, B4, B5, B1, B2.

## Sun geometry (why each time is what it is)

- Sun direction: `S = (sin t, cos t cos phi, cos t sin phi)`, t = 2 pi hour/24, phi = zone tilt (0 at Selbina, 36 at zone 291). Elevation = asin(-S_y). Rise due +x at 06:00, set due -x at 18:00.
- Pitch cap: reference about 0.24 rad (13.6 degrees); w14 reached 0.02 to 0.2 with hand drags. A sun above about 15 degrees cannot be framed. The player is always at screen centre, so a sun at pitch 0 and azimuth of the camera sits behind the body.
- Selbina, camera due west (look-rot 128): elevation 13.5 degrees (0.236 rad) at 17.10; 7.5 degrees at 17.50; 0 at 18.00. The clear window is 17.0 to 18.1, about 160 real seconds. Sun moves 0.104 degrees per real second, so it crosses the 80x45 px box (6.4 degrees) in about 60 s.
- Zone 291 at 16.90: S = (-0.9585, -0.2305, -0.1675). Elevation 13.3 degrees (0.232 rad), look-rot 121. Kuluu untilted gives elevation 16.5 at the same time, azimuth 128; the 3 degree difference is the expected tilt finding.
- Box maths at 1280x720 (vertical fov 57.5): 1 px = 0.08 degrees. Box 80x45 px = W/16 by H/16. At 1024x768 the box is 64x48 px: width ratio 0.8, height ratio 1.067. Kuluu scales by height only (`SUN_BOX_HALF_PX`, `lens_flare.wesl`), so Kuluu keeps 80 x 48 at 1024x768, while the reference gives 64 x 48.

## Clock rules

- `!addtime N` sets an absolute offset N real seconds from the natural clock. It is not a delta. 1 Vana hour = 144 s; 1 Vana day = 3456 s.
- Clients read the clock only at zone-in. After every `!addtime`, hop zones before capturing: `!pos <same x y z> <other zone id>` then back. Selbina 248 to Mhaura 249 and back; zone 291 to 292 and back (or `!zone 291`, `!pos`).
- Helper (T = target Vana hour, L = real seconds until the capture starts, D = whole days to add; choose D so the offset only grows):

        python3 -c 'import time,sys;T,L,D=map(float,sys.argv[1:]);print(int((T*144-(time.time()+L-1009810800))%3456+3456*D))' 17.0 90 0

- After each hop send `!time`, read it in both clients (Kuluu `chat_line` events, reference chat log), and compare the HUD clocks. Go on only when they agree within one Vana minute (2.4 s, 0.25 degrees, about 3 px of sun travel). Else hop again. Record both readings.
- `!setweather` right before each `!pos`. Ids: 0 none, 1 sunshine, 2 clouds, 6 rain. w14 used weather 0 for the clear sun; w8 saw the disc at weather 0. Use 0 first; if no disc shows in the reference, record the id and try 1.
- GM lines: one at a time, 3 s apart, under 130 bytes. Send with `python3 scripts/pair_drive.py --ref-port <P> --key-drive <KP> chat '<line>'`. The clock lines go from the Kuluu side only when the reference stays connected; `!pos` goes to both.

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6); `python3 scripts/host_capacity.py`; reserve a pair with `host_capacity.py reserve --actor <actor> --pair --ttl 90m`.
2. `python3 scripts/cargo.py build` once. Record the commit and SHA-256 of `target/debug/kuluu`. Never rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note survey-131d-r25-fk50.101`, plus a reference control port and a key-drive port. Renew each stage with `--ttl 30m`.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note kuluu-next-fk50.101`. Note slot N, ports and the baseline checksum line.
5. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/ref.json`, and `nat.json`. Save chars-before with `local N sql "SELECT charid,charname,gmlevel,pos_zone,pos_x,pos_y,pos_z,rot FROM chars WHERE charname IN ('<ref>','<nat>')"`. `!addtime` needs `gmlevel` 5; raise it offline when lower.
6. Optional offline pre-check for B4 (no account, no server): `KULUU_CAPTURE_HOUR=17 python3 scripts/cargo.py run --example zone-render-capture -- 291 /abs/out.png <x> <y> <z> <lx> <ly> <lz>` with Bevy axes (x, -y, -z) of the FFXI pose. It shows only whether the west sky is open from the chosen pose. Set `KULUU_CAPTURE_MARKER` at eye + 1000 x S (Bevy axes) to see whether the static mesh hides the sun anchor. The hour is an integer; it does not measure flare strength. The player body and lamps that are actors are not in this render.
7. Launch 1, 1280x720 (B1, B2, B5, B4):
   - Reference: `FFXI_MOTIONLOG=<abs file> XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports <ports>`
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports <ports>` (private HOME). Attach only one client to the agent socket. `FFXI_AGENT_LISTEN` is mandatory for GM lines.
8. Match 1280x720, Clipping Plane, weather option and 30 FPS on both sides. After an unclean exit wait 90 s before login. Record settings that cannot match.

## Camera call and sign probe

After each zone-in wait for the reference `Area:` chat line plus 12 s, then:

    python3 scripts/camera_view.py reference --port <ref port> --pitch <P> --look-rot <R> --distance 4 --motionlog <abs file>
    python3 scripts/camera_view.py kuluu --port <key-drive port> --pitch <P> --look-rot <R> --distance 4

- The reference pitch loop did not converge in w11 and w14, and the two runs disagree on the drag sign. Probe once per launch: `camera_view.py drag --port <P> --dy -20`, read the pitch from the motion log, then `--dy +20`. Learn the sign from the first move.
- If the loop stalls, run a hand loop: dy = -(target - pitch)/gain, gain 0.004 first, then the learned value (about 0.011 rad per px). w14 reached the target in 3 drags. Yaw by arrow keys converges.
- Read both poses back. Go on when pitch and yaw agree within 0.03 rad. If the reference clamps, use its achieved pitch on both sides.
- `!pos` resets the camera: repeat the call after every hop. Frame check: the horizon row and the pier or hill edge must sit within 5 px in both frames before any number counts.

## Branch B1: occluder coverage fractions (25, 50, 100 percent)

- Zone and pose: Selbina 248, dock `!pos 44.5 1.04 -44.5 248` (the w14 pose; hill ridge, pier lamps and palms west). Camera look-rot 145 as w14, or 128 when the sun must meet a clean edge. Pitch 0.02 to 0.1, distance 4.
- Time: sweep 16.9 to 17.5 (w14 saw the disc reach the ridge near 17.5 at look-rot 145). Weather 0. Offset helper `T=16.7 L=90 D=0`, so the capture starts at 16.7 and ends before 17.7.
- Method (natural sweep, no camera change): the sun crosses the ridge by itself in under 2 real minutes, so one fixed camera yields every fraction. Run a 2 fps burst on both sides at once:

        python3 scripts/pair_drive.py --ref-port <P> --key-drive <KP> windows --help
        python3 scripts/pair_drive.py --ref-port <P> --key-drive <KP> capture --out /abs/dir/b1 --name f<NN> --settle 0

  Use `windows` for the burst (60 s per run, repeat). Use `capture` for single freshness-checked pairs. Frame time comes from `timestamps.json`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
- Fallback if the sun misses the ridge at the chosen look-rot: yaw by one arrow-key step per frame pair (the sun then moves by 1 box in about 6 steps); keep the clock fixed by working in a 20 s block.
- Occluder fraction measurement (per frame, same on both sides, run offline on the frame PNGs):
  1. Find the disc centre in the last fully unoccluded frame: centroid of pixels above 240 in all channels in the sky crop. Extrapolate the centre in later frames from the sun's travel: 0.104 degrees per real second, 12.9 px per 10 s at 1280x720, along the arc (down and left of west). Confirm on frames where the disc is still visible.
  2. Box = 80x45 px centred on that point (1024x768: 64x48 reference, 80x48 Kuluu). Clip to the frame.
  3. Occluder mask = box pixels that are not sky. Sky is the mean RGB of a 20x20 crop of unoccluded sky 100 px above the box, plus or minus 25 per channel, or brighter than it (glow). Scenery, character and lamp bodies fall below that.
  4. Sample the mask on the 16x16 grid by integer division, then every other pixel of every other row: 64 samples (the reference rule). Visible count = 4 x samples not masked. Fraction occluded = 1 - count/256.
  5. Pick the frames nearest 25, 50 and 100 percent in the reference. Take the Kuluu frame at the same time stamp (+/- 1 frame). Kuluu taps a 16x9 cell-centre grid; compute its fraction the same way and note the quantisation.
  6. Flare level check: mean luminance of the flare ring crops (opposite-line anchors) over their value in the unoccluded frame. Expect ratio about 1 - fraction. Compare client to client; within 0.1 is matched.
- Expected: reference flare level scales linearly with the visible count in steps of 4/256; Kuluu follows within the sampling difference (row c, d). The disc may stay while the flare dims (the disc is a depth-tested generator, the flare uses the box).
- Reference readback (optional, if the `present` listener works): flare vertex alpha each frame via `xi.memory`, count = alpha x 256/authored. The overlay is `[0x104568FC]+0x324`; in the w8 launch the object read null, so record that and score from frames.
- Record per frame: HUD time, fraction both sides, flare ring luminance ratio, disc visible yes/no.

## Branch B2: sea horizon, half disc (row e, question 6)

- Zone and pose: Selbina 248, shore or dock facing the sea, `!pos 46 1.04 -47.5 248`, look-rot 128 (due west), distance 4, pitch 0 (reference clamps; record the achieved). Avoid the hill ridge: w14 found the ridge at look-rot 145; at 128 the horizon line must read as open sea in the reference frame. If a ridge or lamp still blocks, use look-rot 112.
- Time: new window (next day): T=17.6 lead 90, D=1 (offset larger than B1). The sun is at 6.5 degrees at 17.6 and reaches 0 at 18.0, 58 real seconds later. Capture a 2 fps burst from 17.6 to 18.15 (80 s), weather 0.
- Method: per frame, locate the horizon row (sea/sky boundary) and the disc centre. Half-disc frame = the one where the disc centre sits on the horizon row (+/- 2 px). Record disc visible fraction above the horizon in both clients: disc crop above the row over the disc area.
- Expected: reference has no altitude gate. The disc, glow and flare track the sun to 0 degrees and below, until the sea or terrain depth hides the box; flare count falls to zero as the box sinks behind the sea depth. Kuluu gates on `sky.sun_altitude > 0.0`, so the Kuluu flare must vanish at 18:00 sharply. Score: horizon gate difference (undecided until the frames show the reference flare persisting past 18:00), box fraction at the half-disc frame, and whether the sea writes depth (question 6).
- Record: HUD time at flare vanishing in each client, frame stamp difference, half-disc frame pair, flare luminance at that frame over the 17.6 level.
- Fallback: if the horizon is not clean, run the same at 06:00 dawn eastward (sun rises due +x, look-rot 0) in a zone with an east sea view, and say so.

## Branch B3: window 1024x768 (scenario 9, row b)

- Needs relaunch of both clients (launch 2): reference `--window 1024x768 --ui 1024x768`, Kuluu `FFXI_WINDOW_SIZE=1024x768`. Wait 90 s after the launch 1 exit. Everything else as launch 1. Wait for the settings to read back (frame size 1024x768 in both captures).
- Zone and pose: Selbina 248, `!pos 46 1.04 -47.5 248`, look-rot 128, pitch 0.236 rad (reference clamp 0.24). Weather 0.
- Time: T=17.1 lead 90 on a new day. Sun at elevation 13.5 degrees: centred vertically at pitch 0.236, clear of the character body at look-rot 128 only if the camera yaw offset puts the sun beside the body: use look-rot 138 so the sun sits about 8 degrees left (100 px) of the body line. Note the aim chosen.
- Capture: 2 fps burst, 30 s, around 17.1 to 17.3 (sun moves 3 degrees, 37 px). Control capture at 1280x720 from launch 1 (B1 frames or `capture --name s9-1280`) at the same hour for the width ratio.
- Measure: flare quad sizes (a ring quad at offset 0.5: its width and height in px) in both clients at 1024x768 and at 1280x720. Reference expected: width x 0.8 and height x 1.067 (W/16 by H/16 units). Kuluu expected: both scale by height only (x 1.067 each), so Kuluu width is 1.33 times the reference at 1024x768. Box size from the occluder test at a fixed edge is optional.
- Record: quad width and height in px per client per window, ratios, frame size readback. Verdict: different, needs-fix (low) when the Kuluu width ratio is not 0.8 +/- 0.05.

## Branch B4: zone 291 Reisenjima (scenario 10, row i)

- Stage: launch 1, after B2 (clock forward), or launch 2 after B3. `!setweather 0`, `!addtime` to T=16.9 lead 90 on a new day, then `!pos -250 -85 430 291` (`!pos` takes x y z zone only; set heading with look-rot 121 in the camera step). This open-sky pose replaces the grove poses (-502 -19.4 -484) and (-537.85 -23.15 -481.5), which sit under bamboo canopy and showed no disc in either client (kuluu-next-800w, survey-131d-r27). Offline pre-check at hour 17 (eye 1.6 above the floor, aimed along the sun direction at pitch 0.232): no static mesh on the 3000 yalm ray to the sun, distant hills sit about 4 degrees below the sun, bamboo foliage fills only the bottom third of the frame. Frame: `/tmp/r27/B4-pose-291-q.png` on the survey host (not in Git). Fallback pose with a similar result: `!pos -370 -64 -20 291`. Grove poses are not usable; do not probe them again. Confirm the west-south-west sky is open in the pre-check frame before the hold. `python3 scripts/emitter_sightlines.py 291 --at <x y z> --prefer-sky` ranks standing poses with a clear line to a target point. Give a point 60 yalms from the pose area along the sun direction (-0.9585, -0.2305, -0.1675 in zone axes, y negative is up), so a returned pose sees open sky toward the sun.
- Camera: look-rot 121, pitch 0.232 rad, distance 4, both clients. Read back.
- Capture: 2 fps burst 30 s from 16.9 to 17.1 (sun 2 degrees). Record the disc centre in px per client. Predicted reference elevation 13.3 to 12.4 degrees at azimuth rot byte 121; Kuluu untilted 16.5 to 15.6 degrees at rot 128: the Kuluu disc sits about 3 degrees (37 px) higher and 7 bytes (9 degrees) to the left, if drawn at all.
- Scoring: disc position difference against the tilt formula, flare present in both or not. Verdict: different, `needs-fix`, already named in `sun-direction-observations-20261129.json` (row i). The new result is the on-screen evidence.
- Zone 292 is the same tilt; hopping through it is the clock hop. Zone-in resets the tilt; read the disc after the second zone-in.

## Branch B5: clear to clouds at matched delays (scenario 11, row m)

- Zone and pose: Selbina 248 `!pos 44.5 1.04 -44.5 248`, look-rot 138, pitch 0.2 (w14 pose, pitch 0.056 saw the disc). Sun at 16.9 to 17.0, elevation about 14 degrees; frame the sun about 5 degrees above the body line.
- Clock: T=16.9 lead 90, new day. Weather 0 until the camera is set and the disc is on screen in both clients.
- Step: at frame t0 send `!setweather 2` once to both with `pair_drive.py chat '!setweather 2'` (do not send twice). Record the send time on both sides. Use `windows` for a 2 fps burst for 40 s covering t0 -5 s to t0 +35 s. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
- Measure: per frame disc luminance peak (max RGB mean in a 40 px crop), ray length (pixels over 128 on the longest ray) and flare ring luminance, against time since t0. The reference faded the rays over 3 frames and kept a soft glow to 25 s (w14); Kuluu faded in the first frame to a dimmer level.
- Expected output: fade curves for both clients; 67jg compares the generator fade +0x134 with Kuluu's crossfade. A second pass with `!setweather 6` (rain) after `!setweather 0` repeated on the next day is optional.
- Record: send times, first frame where the peak falls under 50 percent, end level over start level, both clients.

## Run order and clock plan

Clock rises only. Each window takes one Vana day; cost per window about 60 s of hop plus 160 s capture.

| Stage | Launch | Branch | Zone | T (Vana hour) | Day offset | Weather |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 1 | B1 | 248 | 16.7 to 17.7 | D=0 | 0 |
| 2 | 1 | B2 | 248 | 17.6 to 18.15 | D=1 | 0 |
| 3 | 1 | B5 | 248 | 16.9 to 17.1 | D=2 | 0 then 2 |
| 4 | 1 | B4 | 291 | 16.9 to 17.1 | D=3 | 0 |
| 5 | 2 | B3 | 248 | 17.1 to 17.3 | D=4 | 0 |

If a window is missed (no disc in the reference in 10 min of sweeps), record weather ids and the HUD time and move on with the next day offset. Keep the first jump under one Vana day; the day steps run last.

## Scoring steps in `pair_drive.py`

- `capture --out <abs dir> --name <leg>`: matched, freshness-checked frame pair (absolute `--out`; a relative path failed the reference capture in w42).
- `windows` for the bursts; `motion` sheets for the sun travel. `keydrive` is the Kuluu fallback.
- `compare --path config.window` once per launch as a settings parity check; no state path covers sun, weather or clock (`pair_state.py`), so the clock is checked by `!time` text and the HUD.
- `golden`: none. The values are image measurements; they stay in the JSON.
- Rows (coordinator): world-render sun flare occlusion by scenery, sun flare horizon gate, sun flare box aspect scaling, sun flare tilt (zone 291), sun flare weather fade. Each takes verdict matched, different or unpaired, with reason class.

## Evidence JSON

`docs/sun-flare-residual-paired-observations-<actor>-<date>.json`. Identity: host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair.
Per branch: pose, `!addtime` offset, `!time` and HUD readings both sides, weather id, camera readbacks and sign probe, frame range, crop boxes, per-frame fractions and luminance, verdict and reason class, causes for anything not run, overlay reads, cleanup readbacks and the lock release checksum line.

## Cleanup

1. `!setweather 0`, `!addtime 0`; both clients `/shutdown` (SIGTERM an owned pid only after 45 s, record it). Restore chars-before with `!pos`.
2. `python3 scripts/synthetic_provider.py local N lock release`. Paste the checksum line.
3. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`.
4. Comment results on `kuluu-next-fk50.101`, with `kuluu-next-67jg` and `kuluu-next-fk50.94` for fade and glow rows.

## Not runnable yet

- Kuluu has no glare overlay, tilt, aspect scaling or generator fade. Those halves are expected to differ; the run records them.
- Reference overlay readback at `[0x104568FC]+0x324` read null in w8. Without it, glare strength is scored from frames only.
