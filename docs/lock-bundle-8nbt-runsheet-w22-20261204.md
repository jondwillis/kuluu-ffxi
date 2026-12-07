# Lock bundle kuluu-next-8nbt run sheet, refresh: time-of-day lighting and fog

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-runsheet-w22, 2026-12-04. File-only preparation. Nothing here was run. No client, lease or lock was used.
Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock image `3177d4f6` (LSB `73e01519`).
Bundle: `kuluu-next-8nbt`. Scorer: the coordinator. Do not edit the scorecard or the gap file.
Write results to `docs/lock-bundle-8nbt-paired-observations-<date>.json` and comment on each owner Bead.
Method detail (camera, capture, clock helper, expected values, scoring rules) stays in the base sheet
[`docs/lock-bundle-8nbt-runsheet-20261202.md`](lock-bundle-8nbt-runsheet-20261202.md). This sheet fixes the leg order, the server
commands, the current state of each leg after the 2026-12-03 and 2026-12-04 holds, and the prerequisites. Section numbers below
(S4, S16 and so on) are sections of the base sheet.

## 1. Open gaps that name this bundle in `needs` (scenario text, verbatim)

1. Clock-controlled NPCs and props appear by Vana'diel time (owner `kuluu-next-fk50.15.1`)
2. Moon tint across weekdays at a fixed moon phase (owner `kuluu-next-fk50.15.5`)
3. Batched 0x56 ambient cloud with a sec3 0x2C factor (ROM9/0/7.DAT mos1) (owner `kuluu-next-dwfc.5.7`)
4. Weather table 2 selection (fin1..dar1) per zone (owner `kuluu-next-7m8.22`)
5. Cloud layer UV scroll rate, direction and layer identity (residual of cloud drift speed) (owner `kuluu-next-dwfc.8.6`)

Legs 1 to 12 and 14 are Beads or scenarios the bundle tracks. Legs 15 and 16 have no gap. All 16 legs share one hold.

## 2. Prerequisite check (repository state, 2026-12-04)

| Need | Exists | Where or owner |
| --- | --- | --- |
| `!addtime`, `!setweather`, `!time`, `!pos`, `!gotoid`, `!exec` GM commands | yes, in the LSB image | base sheet S3 |
| Local server slot and creds, place, sql | yes | `docs/synthetic-provider.md`, `scripts/synthetic_provider.py` |
| Camera pitch and yaw driver | yes, live check pending | `scripts/camera_view.py`, Bead `kuluu-next-xjqd` (open). Base sheet S2 step 3 does the check first |
| Burst capture at 30 fps | yes | `scripts/capture_windows.py`; Kuluu fallback `scripts/capture_keydrive.py` (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`. |
| Paired motion sheet (visual check only) | yes | `scripts/motion_pair.py` |
| Fog and light draw-log patch for the reference | yes | `scripts/reference-patches/fog-light-drawlog.patch` and `scripts/reference-patches/fog-light-drawlog.json`; Bead `kuluu-next-fk50.108` still open |
| Scene-light record layout | yes | `docs/scene-light-record-20261203.json` |
| Cloud time base trace | yes | `docs/cloud-uv-scroll-time-base-research-20261203.md` |
| Host capacity check | yes | `scripts/host_capacity.py` |
| Open-sky Yahse (zone 260) pose | NO | new Bead `kuluu-next-we3d` (leg 8). Probe in the hold; the leg is `unpaired` until a pose is recorded |
| Time-gated NPC that appears and vanishes | yes, in LSB data, not a fixture | Valkurm Dunes `qm2`, id 17199727, leg 12. No overlay needed |
| Lower Jeuno lamp switching by the server | partial | Vhana walk gave a null observation twice (animation stayed 9). Leg 10 falls back to `setAnimation(8)` |
| Kuluu draw of the Mhaura sign | NO | `kuluu-next-fk50.110` (open bug). Leg 11 stays reference-only |
| Kuluu lit streetlamp draw | NO | `kuluu-next-fk50.98` (open bug). Kuluu half of leg 10 shows dark lamps |
| Weather table 2 caller in the reference | untraced | owner `kuluu-next-7m8.22`. Leg 13 is a log survey, not a pairing |

No overlay or fixture file is needed for this bundle. The only new Bead is `kuluu-next-we3d`.

## 3. Server and client commands (local slot)

Order is fixed. Stop at `held by` or exit code 75. Touch no database before the lock holds.

    export BEADS_ACTOR=<actor>
    python3 scripts/hub_push.py --sync
    python3 scripts/host_capacity.py
    python3 scripts/cargo.py build
    python3 scripts/lease.py acquire --pool pair
    python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-8nbt
    python3 scripts/synthetic_provider.py local <N> creds <login>.json build/synthetic-provider/creds/ref.json
    python3 scripts/synthetic_provider.py local <N> creds <login>.json build/synthetic-provider/creds/nat.json
    python3 scripts/synthetic_provider.py local <N> sql "SELECT charid, charname, gmlevel FROM chars WHERE charname IN ('<ref>','<nat>')"
    mkdir -p "$HOME/Library/Application Support/kuluu"

Raise `gmlevel` to 5 offline when it is lower (`UPDATE chars SET gmlevel=5 WHERE charname IN (...)`). Use the ports that acquire prints.
Check `uptime` first (load under 6). Reference, then Kuluu. `FFXI_MOTIONLOG` lets `camera_view.py` close its loop:

    FFXI_MOTIONLOG=<file> XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --reference-root reference/xi-on-anything --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports <ports>
    KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_AGENT_LISTEN=/tmp/<actor>.sock FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports <ports>

Do not pass `--server` to `run-client.py`. Record both PIDs, the Kuluu commit, and the SHA-256 of `target/debug/kuluu`.
Match 1280x720, Clipping Plane, weather option and 30 FPS in both clients. Record settings that cannot match.
End: `!setweather 0`, `!addtime 0`, stop each client by its own PID, release the leases, `local <N> lock release`.

GM line rules: one command per line, 3 s apart, every line under 130 bytes (all lines below are under 40). After every `!addtime`
send `!time` and read it back. Clients take the time only at zone-in, so send `!pos` after each `!addtime`. `!pos` takes
`x y z zone` and no heading. Clock helper, then arguments T (Vana hour), lead (real s), D (whole days):

    python3 -c 'import time,sys;T,L,D=map(float,sys.argv[1:]);print(int((T*144-(time.time()+L-1009810800))%3456+3456*D))' 11 60 0

## 4. Legs in run order

Launch 1 uses the pinned baseline reference. Launch 2 uses the draw-log clone (needs the patch applied to a copy; keep it out of the pin).
Every leg: set the clock with `!addtime`, `!setweather`, both `!pos`, camera step, wait 5 s, capture. Frame time comes from `timestamps.json`.

| Leg | Launch | Scenario | Zone and pose | GM lines in order | Capture | Evidence file name | Status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1 | G1 fog under cld2 versus cld1 (S4) | `!zone 102`; `!pos 480 69 235 102`; pitch 0, look-rot 0 | `!addtime <T=11>`, `!time`, `!setweather 1`, `!pos 480 69 235 102`; then `!setweather 2`, `!pos 480 69 235 102` | 10 s at 30 fps per weather | `g1-suny/`, `g1-clod/` | open (reference half measured by draw log in survey-a0a0-w18: fog end 396 and 302) |
| 2 | 1 | G11 cloud UV drift speed, gap 5 (S16) | same pose, pitch 0.6 | same clock; `!setweather 1`, `!pos`, probe, capture; `!setweather 2`, `!pos`, probe, capture | 10 s at 30 fps per weather | `g11-suny/`, `g11-clod/` | open. Ratio 0.32 to 0.41 measured on 2026-12-03; direction and layer identity open |
| 3 | 1 | G2 outdoor lighting by Vana hour (S5) | same pose | `!addtime` for T=12, 0, 6, 18 in turn; `!setweather 1`; `!pos` each | 3 frames at 2 fps per hour | `g2-h<HH>/` | open |
| 4 | 1 | G3 dawn light swap (S6) | `!zone 248`; `!pos 46 1.04 -47.5 248`; pitch 0.3, look-rot 128 | `!addtime` for T=5.8 lead 50; `!setweather 1`; `!pos` | 40 s at 30 fps | `g3-dawn/` | open; scene-light read by `xi.memory` per S6 |
| 5 | 1 | G3 dusk light swap (S6) | same | `!addtime` for T=17.8 lead 50; `!setweather 1`; `!pos` | 40 s at 30 fps | `g3-dusk/` | open |
| 6 | 1 | G7 sky colour at every Vana hour (S12) | Selbina 248, same pose | `!addtime` for each half hour 0 to 23.5, rising order | 1 frame per step | `g7-h<HH><MM>/` | open |
| 7 | 1 | G4 sun2 eased colour (S7) | `!zone 61`; zone-in point read with `!pos`; fall back to Selbina | `!addtime` T=5.0 lead 60, `!setweather 1`; later T=16.9 | 300 s at 2 fps each | `g4-dawn/`, `g4-dusk/` | open |
| 8 | 1 | G5 mos1 ambient cloud (S8), gap 3 | `!zone 260`; pose from `kuluu-next-we3d` | `!setweather 1`, `!setweather 2` | per S8 | `g5-w<W>/` | unpaired until `we3d` gives a pose |
| 9 | 1 | G8 lamps at dusk and dawn (S13) | `!zone 231`; pose per S13 | dawn window T=5.7 to 7.8 before dusk window T=17.2 to 19.3 | per S13 | `g8-dawn/`, `g8-dusk/` | open (also gap row of `kuluu-next-45l.1`) |
| 10 | 1 | G9 Lower Jeuno streetlamps (S14), gap 1 | `!zone 245`; `!pos -8.76 0 9.6 245`; pitch 0.15, look-rot 183 | T=0.6 lead 60; T=4.6 lead 60. Null both times: `!exec GetNPCByID(17780892):getAnimation()`, then `!exec GetNPCByID(17780892):setAnimation(8)` | 2 fps 00:50 to 01:15; 04:50 to 05:10 | `g9-on/`, `g9-off/` | still open. Lamps stayed unlit at 00:26-01:41 and 04:26-05:29 in both clients |
| 11 | 1 | G10 Mhaura sign flip (S15), gap 1 | `!zone 249`; `!gotoid 17797183`; pitch 0.1 | T=3.8, 7.8, 11.8, 15.8 each lead 60 | 20 s at 2 fps per boundary | `g10-h<HH>/` | reference done 2026-12-03 (flips at 08, 12, 16). Kuluu draws no sign (`kuluu-next-fk50.110`). Run again only after that fix |
| 12 | 1 | G12 clock-gated NPC: Valkurm Dunes `qm2` | `!zone 103`; `!pos -715.0 -10.75 63.5 103`; look toward actor 17199727 at (-715.882, -10.750, 65.982) | `!addtime` T=4.6 lead 60 (disappears at 05:00); then T=17.6 lead 60 (appears at 18:00). Check `!exec return GetNPCByID(17199727):getStatus()` | 20 s at 2 fps across each boundary, plus one still 30 s after | `g12-h05/`, `g12-h18/` | new, unrun. LSB onGameHour sets DISAPPEAR at 05, NORMAL at 18; init sets by real hour, so read status first |
| 13 | 2 | Weather table 2 selection, gap 4 | zones 102 and 100 | `!setweather N` for N in 3, 6, 10, 12, 14, 18; `!pos` each | log of fog and light per draw for 5 s | `g13-w<N>.log` | open. Caller untraced; any weather that draws from a table other than `suny`/`clod` answers the gap |
| 14 | 1 | G6 moon tint across weekdays (S9), gap 2 | Selbina 248, night | steps of whole days (3456 s each); +84-day cycle keeps the phase; `!time` check | 3 frames per step at 2 fps | `g6-<weekday>/` | last in launch 1 (big jumps drop the reference). Done: Lightning, Lights, Darks at 31 to 36 percent. Open: Fire, Earth, Wind, Water, Ice |
| 15 | 2 | O1 Clipping Plane 0, 12, 25 fog scale (S11) | zone 100 noon | Config change, `!addtime` T=12 | draw log FOGSTART, FOGEND, FOGCOLOR | `o1-clip<N>.log` | reference half done (survey-485f-w22); Kuluu half open |
| 16 | 2 | O2 lamp count (S11) | zone 231 at 22:00 | `!addtime` T=21.9 lead 60 | draw log lights per actor and per chunk | `o2-lights.log` | reference half done; Kuluu half open |

Weather ids for `!setweather`: 0 none, 1 sunshine, 2 clouds, 3 fog, 4 hot spell, 5 heat wave, 6 rain, 7 squall, 8 dust storm, 9 sand storm,
10 wind, 11 gales, 12 snow, 13 blizzard, 14 thunder, 15 thunderstorms, 16 auroras, 17 stellar glare, 18 gloom, 19 darkness.
LSB changes weather by its own table at a later tick, so repeat `!setweather` right before each capture.

## 5. Leg 12 detail

Source: the Valkurm Dunes zone script of the LSB tree (`onInitialize` and `onGameHour`), id from its `IDs` table (`WHM_AF1_QM`),
position from the zone npcs data. At Vana 05:00 `qm2:setStatus(DISAPPEAR)`. At 18:00 `setStatus(NORMAL)`. The actor is a `???` model 50 prop.
This is the only hour-gated appearance found in the local data that needs no fixture. Record in both clients: actor drawn or absent,
targetable or not, frame time of the change relative to the server tick. Matched when both clients change state within 2 s of each other.
A reference that shows no change is a null observation: record the `getStatus()` read and stop. Do not score it matched.
Also pair the same pose for `kuluu-next-f6s0.61` (surf motion), which asks for the Valkurm western beach: note the camera pose used.

## 6. Cleanup and result record

Send `!setweather 0` and `!addtime 0`. The clock offset clears when the map restarts, so `local <N> lock release` restores it.
Per leg record: leg id, both identities (host, Kuluu commit and SHA-256, reference pin, clone hash if any, game hash), effective settings,
zone, `!pos`, camera readbacks, weather and `!time` output, frame range and Vana time, crop boxes, numbers, verdict
(matched, different, unpaired) with a reason class for each difference.

## 7. Blockers and owners

- Leg 8: `kuluu-next-we3d` (new, task, `survey-request`).
- Leg 10 Kuluu half and leg 11 Kuluu half: Kuluu defects `kuluu-next-fk50.98` and `kuluu-next-fk50.110`. Both are `needs-fix` rows already.
- Leg 13: caller trace of the reference table 2 selection, owner `kuluu-next-7m8.22`.
- `kuluu-next-xjqd` live check of `camera_view.py` is the first step of the hold (base sheet S2 step 3).
- `kuluu-next-fk50.108` is open but its deliverable (patch and record) exists. Close it when launch 2 has run once.
