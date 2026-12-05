# Lock hold run sheet: Kazham window glow distance fade and La Theine waterfall spray

Author: survey-131d-r6, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: only the night clock is GM-staged.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock` or `xi-trial`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/effects-particle-paired-observations-<actor>-<date>.json` and comments on each Bead. It does not edit the scorecard or the census.
Earlier records (read first): [w2 record](effects-particle-paired-observations-survey-131d-w2-20261205.json) (setup lessons and the next pose),
[w20 record](effects-particle-paired-observations-survey-0a90-w20-20261204.json), [w16 record](effects-particle-paired-observations-survey-0a90-w16-20261204.json),
[w36 La Theine record](effects-la-theine-spray-paired-observations-20261203-w36.json), [kuluu-agent-socket](kuluu-agent-socket.md) (`camera_pose`, `particle_census`).

## Members

| Block | Bead | Gap quoted | Clock | Zone |
| --- | --- | --- | --- | --- |
| K | kuluu-next-dwfc.5.5 | "Particles: sec3 0x2E kill bit is dropped; 103 shipped records end the element beyond the far distance" | `!addtime 2367` (Vana 23:45) | 250 Kazham |
| L | kuluu-next-dwfc.4.4 | "Particles: sec3 0x29..0x2B oscillation appliers use a different amplitude, frequency and direction than the reference" | natural, then daytime | 102 La Theine Plateau |

Acceptance of the hold: K, one paired frame pair of the br00 window glow at three eye distances (inside near, in the fade band, past far) with census live counts for br00/br01 against br02/br03 in both clients. L, a bright-sky frame pair of the wata spray plus a census read of the newest element in both clients.

## Why the earlier tries failed (w2)

- Both cameras faced cliff rock (yaw persisted from San d'Oria) and the characters overlapped. Fix: set the yaw explicitly on both sides and put the characters on different z.
- Kuluu chase pitch clamp is about 0.18. Use `camera_pose` with pitch above 0.5 (a diagnostic pose; it bypasses the clamp and collision).
- Local slot accounts carry the `xs` prefix. Use `local N creds`. The shared-server credential files fail.
- Kuluu GM lines need `FFXI_AGENT_LISTEN` at launch.
- After an unclean client exit, wait 90 s before the next login ("select refused 201" before that).

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py`.
   If the host is busy: `python3 scripts/host_capacity.py reserve --actor <actor> --pair --ttl 90m`; exit 75 means wait.
2. Build once with `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note survey-131d-r6-effects`, plus `reference-port:<port>` and a key-drive port. Renew with `--ttl 30m` at each block.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note survey-131d-r6-effects`. Note slot N, the ports and the baseline checksum line.
5. Local slot credentials: `python3 scripts/synthetic_provider.py local N creds <login>.json build/survey-131d-r6/creds/ref.json`, and the same for `nat.json`. Logins carry the `xs` prefix; take them from the pair lease and `local N creds`.
6. Read the two characters: `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,rot FROM chars WHERE charname IN (...)"`. Save as chars-before.
7. Launch (use `--server-ports` as printed):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/survey-131d-r6/creds/ref.json --character <ref char> --server-ports <ports>`.
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/survey-131d-r6/creds/nat.json --character <nat char> --server-ports <ports>`. Private HOME per Kuluu client.
   `FFXI_AGENT_LISTEN` is mandatory: without it `pair_drive` GM lines fail on the Kuluu side.
8. Record effective settings of both sides.

GM line rules: one line at a time, 3 s apart, send with `python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`. `!pos` with a zone argument reloads the zone; omit it on the same zone.

## Run order

K first (night clock), then L. L needs daytime for a bright sky. No `lock release` between blocks: set the clock with a second `!addtime` (absolute offset; pick a value that gives about 12:00 and read it with `!time`).

## Block K: Kazham window glow (kuluu-next-dwfc.5.5)

Facts (w23 static DAT read, ROM2/0/25.DAT): 405 generators, 2 carry the kill flag (value 1): `br00` origin (-3,-8,-99.5) and `br01` origin (-3,-8,-104.5), both near 30 far 40. `br02` (-3,-8,-109.5) and `br03` (-3,-8,-114.5) are near 30 far 40 with the flag clear. So br00/br01 against br02/br03 is a clean flag contrast at identical distances.
Expected visual result: identical (alpha 0 beyond far in both). The difference is the element state: the reference ends the element (age -1, remaining 1 in census elements) and restarts; Kuluu holds it at alpha 0.

1. Night: `!addtime 2367` from the reference GM line, once. Read `!time` in both clients; they should show Vana 23:45 to within a minute.
2. Pose, reference: `!pos -37 -22 -99.5 250` (same zone, no zone argument; w2 got height about -13.2). Key `left` on the reference until the camera faces the huts (+x, east). Record the camera yaw by `python3 scripts/camera_view.py` or the control port readback, and the pitch. Hold `up` arrow until the window area is in frame (pitch above 0.5 is the target).
3. Pose, Kuluu: `!pos -37 -22 -92 250` (z -92, so the two characters do not overlap). Then `{"camera_pose":{"yaw":4.71,"pitch":0.6,"distance":<reference chase distance>}}` on the agent socket. Read back `world_input` `camera.pose_override`.
   If the Kuluu frame shows rock, change yaw by 0.2 steps until br00 is in view; record the final yaw.
4. Eye distance. Compute eye to window origin: reference eye from the control port camera readback; Kuluu eye from `world_input`. Target 38 to 42 yalms (edge of far 40). Adjust by `!pos` x in steps of 2 on both sides and re-aim. Record eye and window positions and the distance for each sample.
5. Samples at eye distance D (each: frame pair with `python3 scripts/pair_drive.py capture --out <abs dir>`, plus `particle_census` with `elements:true` for ids br00, br01, br02, br03 in both clients):
   - D about 25 (inside near 30): window fully lit.
   - D about 36 (fade band): half glow.
   - D about 40 (edge) and D about 44 (past far): glow zero in both.
   - Return to D about 25: the reference restarts from a fresh emission; Kuluu resumes the held element.
   Record per sample the live count, newest element age and remaining life, for br00 against br02. The isolating observation is br00 count and element age past far against br02.
6. Evidence: eye distances, census tables, frame paths and crop boxes, the verdict per sample. If the window still cannot be framed, record the yaw, pitch, eye and what the frame shows, and stop K (do not guess).
7. Cleanup: both characters back to chars-before pose with a zone-argument-free `!pos` only if still in zone 250. Natural clock returns at `lock release`.

## Block L: La Theine waterfall spray (kuluu-next-dwfc.4.4)

Facts (w36, w81): wata sprites are small (0.08 to 0.24 yalm), dark (colour 0x4C3E50), alpha at most 0.28, rising from the pool; they did not show against a dark background. Counts read 16 (reference) against 8 (Kuluu, deduplicated generators). Reference census `first_particle_local` is world space and its head element is the newest. The w81 Kuluu head was an older element, so use `particle_census` with `elements:true` (newest first, every live element) on both sides.
Poses: wta4 ledge, zone 102, `!pos 379.45 51.86 294.24 102`, rot 139 (emitter about 10 yalms west, near 369.79 51.37 296.83); emitter pose `!pos 369.8 51.4 296.8` and `369.8 51.4 299.8`.

1. Clock: daytime with a bright sky behind the rising mist. Set `!addtime` so `!time` reads about 12:00; if it rains, record the weather (rain hid the mist in w36; prefer `!setweather 0` on the lock server).
2. Zone both characters with a zone argument once (`!pos 379.45 51.86 294.24 102`). Wait for both clients in zone. Later poses use no zone argument... note a same-zone `!pos` on this zone re-zoned in w36; allow 60 s for each.
3. Camera: point both toward the emitter pool with the sky behind the rising mist (pitch about 0.3 on the reference). Kuluu `camera_pose` with the same pitch, `distance` as the reference chase distance. Record both pitches by readback.
4. Capture a lossless pair: key-drive PNG on Kuluu, reference capture through `scripts/pair_drive.py capture --out <abs dir>`; tight crop on the mist column; 10 s of frames.
5. Census read at 7 Hz for 40 s in both clients: `particle_census` id `wata` with `elements:true`. Record per element age, remaining life, world position and its offset from the origin (sway = offset against age). Compare newest element dy and the horizontal sway period and amplitude (rule: d = sin(age x p4 x 1/60 + p8) x A x frames).
6. Evidence: counts (16 against 8), sway amplitude and period per client, frames, and what the sky and weather were. If neither frame shows mist again, the census table is the result; verdict stays `undecided` (acceptance 4 needs a visible capture).
7. Cleanup: characters back to chars-before pose; both clients `/shutdown`.

## Evidence JSON

`docs/effects-particle-paired-observations-survey-131d-r6-<date>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair), per block the poses and readbacks, eye distances, census tables, frame paths and crops, verdicts and causes for anything not run, cleanup readbacks and the `lock release` checksum line.

## Cleanup

1. Both clients `/shutdown` (SIGTERM an owned pid only after 45 s, record it). Confirm both sessions are gone.
2. `python3 scripts/synthetic_provider.py local N lock release`. Paste the checksum line.
3. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`.
4. Comment results on `kuluu-next-dwfc.5.5` and `kuluu-next-dwfc.4.4`.

## Not runnable yet

- The Kuluu fix for the kill flag is not landed (`kuluu-next-dwfc.5.5` is the ready implementation); K records the difference, not a fix.
- L acceptance 1 to 3 (theta formula, unit tests, one shipped generator) are static or code work, not a trial.

## Poses run by survey-131d-w13 (2026-12-05, local slot 1)

- Kazham br00: both characters at `!pos -5.75 -17.87 -72.6 250`, camera `--pitch -0.344 --look-rot 53 --distance 4` (eye 32.9). It frames the window in both clients. `!pos` takes no rot argument; set rot in the database before login. `!addtime` is an absolute offset from natural time: 2367 gave dusk 18:32, not 23:45.
- La Theine wta4: `!pos 372.26 52.62 296.39 102`, `--pitch -0.05 --look-rot 113`, reference standoff read 3.0, Kuluu `--distance 3`. Puff-flower fluff shows in both. `!addtime 1428` with `!setweather 0` gave 13:57; Kuluu still showed Rain.
- `camera_view.py reference` pitch loop diverged on this reference (positive dy lowers pitch). Use raw `drag` with readback from the motion log until fixed.
- Record: docs/effects-particle-paired-observations-survey-131d-w13-20261205.json.
