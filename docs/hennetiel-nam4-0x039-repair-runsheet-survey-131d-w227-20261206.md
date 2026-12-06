# Hennetiel nam3/nam4 0x039 route: re-pair runsheet (kuluu-next-dwfc.5.13)

Author: survey-131d-w227, 2026-12-06. File-only preparation. No client, server, lease or lock was used. Nothing here was run live.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`. Pins: reference `4cb22de1` baseline, game `30261102_0`.

## What triggers the route

- No server state is needed. The trigger is s2c 0x039 with all four actor fields 0 and fourcc `nam4` or `nam3`.
- The stock LSB GM command `!entityvisual nam4` sends it to the issuing player. It needs gmlevel 1 or more, like `!pos`. `kil4` and `kil3` stop new spawns only.
- No retail trigger is known (`docs/effects-gap-routes-survey-5ef9-20261203.md`, Secondary route).
- No fixture is missing. No overlay or registry entry is needed. The census group for this gap is `effects-particle`.
- Zone 262 (Foret de Hennetiel) must be the character's start zone. Use `local N sql` to set `pos_zone=262` before login. Never use `!pos` to change zone.

## State of the evidence

- Kuluu implements the route (7de6e343, spec `docs/s2c-039-mapschedulor-spec-20261206.md`).
- Matched on slot 2: `docs/paired-0x039-waves-geyser-impl-nam5-w95-20261206.json` cases A_nam4 and A_nam3. Scorecard rows `s2c 0x039 zone 262 !entityvisual nam4` and `... nam3` are matched.
- Contradiction to settle: `docs/hit-phase-readback-survey-131d-w126-20261206.json` read the 0x039 packet on the reference in zone 262, but saw no nam4 or 4bl1 routine in 110 samples. w90 and w95 saw the routine start on the same reference build. The w126 run used a Kuluu build and character set-up that differ from w95. Cause unknown.
- Still different, separate row: the reference runs `nam1..nam4` as an ambient zone loop from zone-in (2 instances each of 4os1, 4bl1, 3os1, 3bl1). Kuluu draws no ambient instance. See `docs/kuluu-check-0x039-fk50111-impl-nam4-w90-20261206.json` case "ambient nam1-4 zone loop".

## Fixture steps

1. Capacity: `python3 scripts/host_capacity.py`. Hold a pair: `lease.py acquire --pool pair --note kuluu-next-dwfc.5.13`, then `synthetic_provider.py local any lock acquire --note kuluu-next-dwfc.5.13`. Record slot N, ports and host.
2. `local N sql "update chars set gmlevel=5,pos_zone=262,pos_x=-487.0,pos_y=2.04,pos_z=-367.88 where charid in (<R>,<K>)"`. Use the pair's character ids.
3. Launch R and K as in `docs/config-chat-filters-1yjl20-runsheet-survey-131d-r22-20261205.md`. Reference port from the launcher. Kuluu uses `--menu-profile baseline`, minimal-ui, key-drive socket.

## What to measure

Run in this order. Take a pre-trigger census on both clients first.

1. Pre-trigger (30 s after zone-in, no command): reference `python3 scripts/reference_particle_census.py --port <P> --routines --elements`. Expect ambient routines nam1..nam4 and 4os1, 4bl1, 3os1, 3bl1 rows (w90). Kuluu `particle_census` with `elements:true` for ids `4bl1`, `4os1`, `3bl1`, `3os1`. Record the ambient difference as the known row.
2. Packet tap: on the reference read the 0x039 record after the command (20 bytes, type 0x39, fourcc `6e616d34` for nam4). On Kuluu read the map-client log line for the same packet.
3. nam4 at the pose above: send `!entityvisual nam4` from the client chat once. Census every 0.4 s for 20 s, `--id 4bl1`. Pick the new element by `age_frames`. Expected x (reference, w95): -479.95 at age 12, -470.5 at 168, -450.95 at 354, -449.2 at about 500. Expected y -0.1, z -380 (world anchored).
4. Repeat on the other client with a fresh `nam4`. Do not send `kil4` before the 20 s census ends.
5. nam3: `!pos 73.52 2.07 -466.49 262`, `!entityvisual nam3`. Track 3bl1 and 3os1 y: 3bl1 -473.9 at 58, -466.0 at 164, -444.2 at 428. x 60, y -0.1.
6. Stop: `!entityvisual kil4` and `kil3`. Expect no removal of live elements (both clients, w90).
7. Frames: two 12 s captures at 30 fps per client, camera pitch 0.1 with `scripts/camera_view.py`. Check with `scripts/frame_scan.py` for blank or white frames. Frames are context only; census values decide. w90 found no visible wave at 2.5 s or 4.5 s.

## Decision rule

- Reference starts nam4 here: w126 was a bad run. Record the cause if the census shows it (stale ambient state, control-port wedge). Keep the matched rows.
- Reference starts no nam4 again: record the zone-in route used, the 0x039 tap, and run one fresh reference restart. If it still fails, compare against w95 launch flags (`--skip-agreement`, `FFXI_MOTIONLOG`) and file a bug Bead `reference-defect` or `undecided` for the human.
- Kuluu x or y differs by more than 0.3 yalm at any sampled age: needs-fix, comment on kuluu-next-dwfc.5.13 (the open Bead names `track_position`).

## Cleanup

`/shutdown` R and K, wait 90 s before relogin, `local N lock release` (record the checksum line), `lease.py release --all`, `host_capacity.py release --actor <actor>`. Scratch under `build/<actor>/`.

## Evidence

Write `docs/hennetiel-nam4-0x039-paired-observations-<actor>-<date>.json`: identity (host, slot, ports, reference pin, Kuluu commit and exe sha256), census tables per step, tap lines, verdicts, cleanup readbacks. The coordinator scores rows.
