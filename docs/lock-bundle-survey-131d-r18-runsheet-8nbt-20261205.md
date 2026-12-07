# Lock hold run sheet: kuluu-next-8nbt world-render time-of-day lighting and fog (16 legs, zone and clock ordered)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-131d-r18, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: clock and weather are GM-staged.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock` or `xi-trial`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/lock-bundle-8nbt-paired-observations-<actor>-<date>.json` and comments on each owner Bead. It does not edit the scorecard or the census.
Method detail (recipes, expected values, scoring rules) stays in the base sheet [base sheet](lock-bundle-8nbt-runsheet-20261202.md) (sections S4 to S16) and in the
[w22 refresh](lock-bundle-8nbt-runsheet-w22-20261204.md) (prerequisites, blockers). This sheet fixes the run order, the absolute clock offsets,
the camera calls and the scoring steps. Earlier records: [w45](lock-bundle-8nbt-paired-observations-w45-20261204.json), [w39](lock-bundle-8nbt-paired-observations-w39-20261204.json),
[w18](lock-bundle-8nbt-paired-observations-w18-20261203.json), [w90](lock-bundle-8nbt-paired-observations-w90-20261203.json).

## Members and gaps

The 16 legs are the w22 legs. Bundle Beads: `kuluu-next-45l.1`, `kuluu-next-fk50.15.1`, `kuluu-next-fk50.15.2`, `kuluu-next-fk50.15.5`, `kuluu-next-dwfc.8.6`, `kuluu-next-dwfc.5.7`,
`kuluu-next-dwfc.5.12`, `kuluu-next-7m8.22`, `kuluu-next-fk50.39`, `kuluu-next-fk50.95`, `kuluu-next-fk50.101`, `kuluu-next-f6s0.61`, `kuluu-next-vxne.6`, `kuluu-next-we3d`.
The bundle has no child Beads (`bd children` is empty); the legs come from the `tracks` links and the gap file `docs/feature-census-gaps/world-render.json` (bundle `kuluu-next-8nbt`).
Gaps that name the bundle (scenario text):

1. Clock-controlled NPCs and props appear by Vana'diel time (needs `kuluu-next-fk50.98`; legs 10, 11, 12)
2. Batched 0x56 ambient cloud with a sec3 0x2C factor (ROM9/0/7.DAT mos1) (needs `kuluu-next-we3d`; leg 8)
3. Weather table 2 selection (fin1..dar1) per zone (needs `kuluu-next-fk50.95`; leg 13)

## Clock rules

- `!addtime N` sets an absolute offset N seconds from the natural clock. It is not a delta. One Vana hour is 144 s. One Vana day is 3456 s. w13: `!addtime 2367` gave 18:32, not 23:45.
- The clients read the clock only at zone-in. After every `!addtime`, hop zones: send `!pos <same x y z> <zone id>` on both sides (zone argument present, no rot argument). A `!pos` without the zone id does not re-read the clock.
- Helper (T = target Vana hour, L = real seconds until the capture starts, D = whole days to add). Pick D so that the offset is larger than the previous one: the clock only moves forward in this sheet.

        python3 -c 'import time,sys;T,L,D=map(float,sys.argv[1:]);print(int((T*144-(time.time()+L-1009810800))%3456+3456*D))' 11 60 0

- After each `!addtime` send `!time` and read it back in both clients (Kuluu from `chat_line` events, reference from its chat log). Record the Vana time.
- `!setweather N` right before each `!pos` (LSB moves weather at a later tick). Ids: 0 none, 1 sunshine, 2 clouds, 3 fog, 6 rain, 10 wind, 12 snow, 14 thunder, 18 gloom.
- Big forward jumps dropped the reference in earlier holds. The sheet keeps every jump under one Vana day except the day steps of leg 14, which run last in launch 1.

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6); `python3 scripts/host_capacity.py`.
2. `python3 scripts/cargo.py build` once. Record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note survey-131d-r18-8nbt`, plus a reference control port and a key-drive port. Renew each stage.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-8nbt`. Note slot N, ports and the baseline checksum line.
5. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/ref.json`, and the same for `nat.json` (logins carry the `xs` prefix).
6. `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,gmlevel,pos_zone,pos_x,pos_y,pos_z,rot FROM chars WHERE charname IN ('<ref>','<nat>')"`. Save as chars-before. Raise `gmlevel` to 5 offline when lower.
7. Launch 1 (pinned baseline reference):
   - `FFXI_MOTIONLOG=<abs file> XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports <ports>`
   - `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports <ports>` (private HOME). `FFXI_AGENT_LISTEN` is mandatory for GM lines.
8. Match 1280x720, Clipping Plane, weather option and 30 FPS on both sides. Record settings that cannot match. After an unclean exit wait 90 s before login.

GM lines: one at a time, 3 s apart, under 130 bytes. Send with `python3 scripts/pair_drive.py --ref-port <P> --key-drive <KP> chat '<line>'` (or `python3 scripts/slash_line.py reference --port <P> '<line>'` and `... kuluu --key-drive <KP> '<line>'`).
Send clock and weather lines from the Kuluu side only when the reference stays connected (w45 did this through 8 zone-ins); `!pos` goes to both.

## Camera call (every stage)

After each zone-in wait for the reference `Area:` chat line (3 to 4 s) plus 12 s, then:

    python3 scripts/camera_view.py reference --port <ref port> --pitch <P> --look-rot <R> --distance <D> --motionlog <file>
    python3 scripts/camera_view.py kuluu --port <key-drive port> --pitch <P> --look-rot <R> --distance <D>

- Convention: pitch 0 is the horizon, negative looks down. Look-rot 0 is +x, 64 is -z, 128 is -x, 192 is +z. Kuluu clamps the distance to 3..6.
- Sign probe, once at the first pose of the hold: run the reference call with `--pitch 0.3`, read the achieved pitch from the motion log, then `--pitch -0.3`. If the achieved sign is opposite (w13: positive dy lowered pitch, the loop diverged), stop using the loop. Use `python3 scripts/camera_view.py drag --help` and raw drags with a motion-log readback. Record the sign and the achieved pitch.
- Read both poses back. Go on when pitch and yaw agree within 0.03 rad. If the reference clamps, use its achieved pitch on both sides. Record the clamp.
- Wait 5 s after the camera, then capture. Camera, weather and clock lines are repeated after every zone hop, because `!pos` resets the camera.

## Scoring steps in `pair_drive.py`

- `capture --out <abs dir> --name <leg>` takes a matched, freshness-checked frame pair. Burst legs (30 fps) use `python3 scripts/pair_drive.py windows ...` or `motion`, and `keydrive` for the Kuluu fallback. All appearance rows are scored from frames: crop box, mean RGB of the crop, frame time from `timestamps.json`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
- `compare --path` scores state: legs 10, 11, 12 use `--path 'entities[id=<npc id>].anim' --require-match` at each boundary; every leg uses `--path config.shadows` once as a settings parity check.
- `golden NAME --path ...` records the reference value, then checks Kuluu: `golden world-render-lamp-anim-lj --path 'entities[id=17780892].anim'` (leg 10), `golden world-render-mhaura-sub --path 'entities[id=17797183].anim'` (leg 11), `golden world-render-valkurm-qm2 --path 'entities[id=17199727].anim'` (leg 12). Record the reference first (reference attached), then check Kuluu with only Kuluu attached. Goldens hold state only; the frames score the appearance.
- No time, weather or fog path exists in `pair_state.py`. Clock is checked by `!time` text, fog by the draw log (launch 2). Unscored legs record an `unpaired` verdict with the cause.

## Run order

Clock sequence: forward only, each stage a later offset than the one before. Zone hops: one per stage change plus one per clock step. Legs in the table are the w22 leg numbers.

| Stage | Launch | Zone | Legs | Clock steps (Vana T, day offset) | Weather |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 | 102 La Theine | 1, 2, 3 | T=11 (D=0); then 12, 18, 0, 6 in order (D=0 then roll to next day at 0) | 1 then 2 at T=11; 1 for leg 3 |
| 2 | 1 | 260 Yahse | 8 | T=11 next day | 1, then 2 |
| 3 | 1 | 61 | 7 | T=5.0 next day; T=16.9 same day | 1 |
| 4 | 1 | 231 N. San d'Oria | 9 | dusk window T=17.2 to 19.3 same day, then dawn window T=5.7 to 7.8 next day | 1 |
| 5 | 1 | 245 Lower Jeuno | 10 | T=0.6, then T=4.6 next day | 1 |
| 6 | 1 | 249 Mhaura | 11 | T=3.8, 7.8, 11.8, 15.8 same day | 1 |
| 7 | 1 | 103 Valkurm Dunes | 12 | T=4.6, then T=17.6 | 1 |
| 8 | 1 | 248 Selbina | 4, 6, 5, 14 | sweep T=0 to 23.5 by 0.5 with T=5.8 (leg 4) and T=17.8 (leg 5) inserted; then T=3.83 plus whole days | 1 (legs 4, 5), 0 (legs 6, 14) |
| 9 | 2 | 100 W. Ronfaure | 15, 13 | T=12 | 1; then 3, 6, 10, 12, 14, 18 |
| 10 | 2 | 102 La Theine | 13 | T=12 | 3, 6, 10, 12, 14, 18 |
| 11 | 2 | 231 N. San d'Oria | 16 | T=21.9 | 1 |

Why this order: legs 1, 2, 3 share one zone and the daytime offset; leg 8 needs daytime and only a zone change from there. Legs 7 and 9 want dawn and dusk windows in one day, so 61 dawn, 61 dusk and 231 dusk are consecutive, then 231 dawn is the next morning. Legs 10, 11, 12 are one zone each, short, and clock-gated. Selbina is last in launch 1 because leg 14 takes whole-day jumps. Launch 2 runs noon (stages 9, 10) before 21.9 (stage 11), still forward. Stage 9 and 10 start on a natural-plus offset that gives T=12 on a later day than stage 8.

## Legs

Every leg: set clock, `!setweather`, `!pos` with the zone id on both sides, camera call, wait 5 s, capture. Pitch values are the base sheet poses; confirm the sign with the probe first.

| Leg | Scenario | `!pos` (zone id, no rot) | Camera (`--pitch`, `--look-rot`) | Clock and weather | Expected output | Scored by |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Fog under suny versus clod (S4); owner `kuluu-next-fk50.95` | `!pos 480 69 235 102` | 0, 0 | T=11, `!setweather 1` then `!setweather 2` | clods show more far haze than sunshine in both clients; reference draw log (launch 2 stage 10) gave fog end 396 and 302 | `capture` 10 s per weather, crop of far cliff; mean luminance ratio |
| 2 | Cloud UV drift speed (S16); owner `kuluu-next-dwfc.8.6` | `!pos 480 69 235 102` | 0.6, 0 (check clamp) | same clock as leg 1, weather 1 then 2 | drift ratio against the 0.32 to 0.41 measured on 2026-12-03; direction and layer identity read | `windows` burst 10 s per weather, `motion` sheet; sky crop shift per second |
| 3 | Outdoor lighting by hour (S5), owner `kuluu-next-fk50.15.1` row | `!pos 480 69 235 102` | 0, 0 | T=12, 18, 0, 6; `!setweather 1` each | both vary with the hour; per-hour mean RGB of the ground crop in both clients | `capture` 3 frames at 2 fps per hour; crop ratio Kuluu over reference |
| 8 | mos1 ambient cloud (S8), gap 2; owner `kuluu-next-we3d` | probe in the hold; start `!pos -449 -2 363 260` (canopy, no sky in w90) | 0.5, 0 | T=11, weather 1 then 2 | needs an open-sky pose: record the pose and the verdict; without it the leg is `unpaired` | `capture` 60 s at 2 fps per weather |
| 7 | Sun2 eased colour (S7); owner `kuluu-next-dwfc.5.12` | zone-in point read with `!pos` at stage start; fallback Selbina `!pos 46 1.04 -47.5 248` | 0.25, 0 at dawn; 0.25, 128 at dusk | T=5.0 lead 60, then T=16.9; weather 1 | dawn and dusk sun colour trajectory in both clients | `capture` 300 s at 2 fps each; colour per frame |
| 9 | Lamps at dusk and dawn (S13); owner `kuluu-next-45l.1` | `!pos 152.1 -0.2 -16.9 231` (fallback `!pos 152.1 -0.2 -12.9 231`) | 0.25, 64 | dusk window T=17.2 to 19.3, then dawn T=5.7 to 7.8 next day; weather 1 | lamp lit state at dusk and dark at dawn match, Kuluu lit-glass brightness and halo are separate rows | `capture` per window at 2 fps; lamp crop luminance |
| 10 | Lower Jeuno streetlamps (S14), gap 1; owner `kuluu-next-fk50.15.1` | `!pos -8.76 0 9.6 245` | 0.15, 183 | T=0.6 lead 60, then T=4.6; weather 1 | lamp lit from 01:00 and off by 05:00; w22 saw dark lamps for both; fallback `!exec GetNPCByID(17780892):setAnimation(8)` | `capture` at 2 fps 00:50 to 01:15 and 04:50 to 05:10; `compare --path 'entities[id=17780892].anim'`; golden `world-render-lamp-anim-lj`. Kuluu lit lamp is `kuluu-next-fk50.98` |
| 11 | Mhaura sign flip (S15), gap 1 | `!gotoid 17797183` (zone 249; no `!pos` zone argument needed, use `!pos` readback) | 0.1, toward the NPC | T=3.8, 7.8, 11.8, 15.8 each lead 60; weather 1 | reference sub flips at 08, 12, 16 (done 2026-12-03); Kuluu draws no sign (`kuluu-next-fk50.110`) so the Kuluu half is `unpaired` | `capture` 20 s at 2 fps per boundary; `compare --path 'entities[id=17797183].anim'`; golden `world-render-mhaura-sub` |
| 12 | Clock-gated NPC Valkurm `qm2`; owner `kuluu-next-f6s0.61` (same pose pairs the surf) | `!pos -715.0 -10.75 63.5 103` | 0, toward (-715.882, -10.750, 65.982) | T=4.6 lead 60 (disappears 05:00), T=17.6 lead 60 (appears 18:00); weather 1 | actor drawn before 05:00 and after 18:00, absent between; matched within 2 s; `!exec return GetNPCByID(17199727):getStatus()` read first | `capture` 20 s at 2 fps across each boundary plus a still at 30 s after; `compare --path 'entities[id=17199727].anim'`; golden `world-render-valkurm-qm2` |
| 4 | Dawn light swap (S6); owner `kuluu-next-fk50.15.5` | `!pos 46 1.04 -47.5 248` | 0.3, 128 | T=5.8 lead 50; weather 1 | actor light steps near 06:00 in the reference, eases in Kuluu (w90 scored different, needs-fix) | `capture` 40 s at 30 fps; scene-light read by `xi.memory` per S6 |
| 6 | Sky colour at each Vana half hour (S12); owner `kuluu-next-fk50.15.2` | `!pos 46 1.04 -47.5 248` | 0.45, 0 | T=0, 0.5 ... 23.5 rising; weather 0 | smooth sky level across 17:30 to 18:30 and 05:30 to 06:30 in the reference | `capture` 1 frame per step (50 frames); sky-band mean RGB per step both sides |
| 5 | Dusk light swap (S6) | `!pos 46 1.04 -47.5 248` | 0.3, 128 | T=17.8 lead 50 (inside the leg 6 sweep); weather 1 | same as leg 4 at 18:00 | `capture` 40 s at 30 fps |
| 14 | Moon tint across weekdays (S9); owner `kuluu-next-fk50.15.5` | `!pos 46 1.04 -47.5 248` | 0.45, 0 (w45 used 0.238 achieved, look-rot 128) | T=3.83, day steps of 3456 s; weather 0 | open: Fire, Earth, Wind, Water, Ice (w45 paired all eight at one phase; use it as the baseline); hue order and channel ratios within 0.88 to 1.08 | `capture` 3 frames at 2 fps per step; inner 40 percent of the moon disc mean RGB |
| 15 | Clipping Plane 0, 12, 25 fog scale (S11); owners `kuluu-next-fk50.39`, `kuluu-next-vxne.6` | `!pos 147 -49.7 116 100` | 0, 0 | T=12, weather 1; Config > Misc. 2 > Clipping Plane set 25, 12, 0 in turn, re-zone after each | FOGEND scale 1.0, 0.74, 0.50, start 0, colour unchanged (reference); Kuluu half is a haze pixel comparison, no fog readback | draw log `FFXI_DRAWLOG` lines FOGSTART, FOGEND, FOGCOLOR; `capture` per setting |
| 13 | Weather table 2 selection, gap 3; owner `kuluu-next-7m8.22` | zone 100 `!pos 147 -49.7 116 100`, zone 102 `!pos 480 69 235 102` | 0, 0 | T=12; `!setweather` 3, 6, 10, 12, 14, 18, `!pos` each | draw log fog end per weather id (w45 La Theine: 3 gave 151.4, 6 gave 153.5, others 396); any record outside suny and clod answers the gap | draw log 5 s per weather; no Kuluu fog log, so the Kuluu half is `unpaired` |
| 16 | Lamp count per draw (S11); owner `kuluu-next-fk50.39` | `!pos 152.1 -0.2 -16.9 231` (a lamp-framing pose; `-207.5 -7.2 102.4 231` frames no lamp) | 0.25, 64 | T=21.9 lead 60; weather 1 | at most one point light per actor draw, at most four per zone chunk; Kuluu `model_light_count` by code value | draw log `lights` lines; `capture` |

Launch 2 uses the draw-log clone of the reference pin (patch `scripts/reference-patches/fog-light-drawlog.patch`, see the base sheet S11). Record the patch hash and treat it as a labelled local modification. Create `<log>.go` to capture one frame.
Legs 13, 15 and 16 need only the reference side for numbers; run one Kuluu client for the frame check.

## Evidence JSON

`docs/lock-bundle-8nbt-paired-observations-<actor>-<date>.json`. Identity: host, slot, ports, game, reference pin and app SHA, clone hash, Kuluu commit and executable SHA, effective settings, characters.
Per leg: leg id and bead, zone, `!pos`, `!addtime` offset and `!time` readback in both clients, weather id, camera readbacks and the probe sign, frame range, crop boxes, numbers, verdict (matched, different, unpaired) and reason class for each difference.

## Cleanup

1. `!setweather 0`, `!addtime 0`, then both clients `/shutdown` (SIGTERM an owned pid only after 45 s; record it). Confirm both sessions are gone.
2. `python3 scripts/synthetic_provider.py local N lock release`. Paste the checksum line.
3. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`.
4. Comment results on each owner Bead named above.

## Not runnable yet

- Kuluu halves of legs 10 and 11: `kuluu-next-fk50.98` (lit lamp) and `kuluu-next-fk50.110` (Mhaura sign) are open defects.
- Leg 8 needs an open-sky Yahse pose (`kuluu-next-we3d`). Probe poses during stage 2 and record each frame.
- Leg 13 caller trace is `kuluu-next-7m8.22`. Leg 15 Kuluu binding is `kuluu-next-vxne.6`.
