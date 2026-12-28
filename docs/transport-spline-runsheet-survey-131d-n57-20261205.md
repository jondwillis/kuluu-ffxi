# Transport ship pose sampling runsheet (kuluu-next-f6s0.30.14)

Goal: time-stamped ship pose (kind 0x3E spline entity) on both clients during a ferry or airship ride.
Tool: `scripts/transport_pose_sampler.py`. Output is JSON lines, flushed per line, on the `time.monotonic()` clock.

## Sources

| Side | Source | Status |
| --- | --- | --- |
| Reference | Control `lua`: `xi.game.entity(index, field path)`. Fields: `ServerId`, `Name`, `Movement.LocalPosition.{X,Y,Z,Yaw}`. | Field paths follow `host/addons/game.h`. This is the server position. It does not follow routine-driven motion (survey-67d9-r4), so it cannot show the spline pose. |
| Reference | `hook` mode: a read-only `frame` listener. Each game frame it records the entity position and the ship actor's path position and facing words. | Offsets from a static reading of the pin (survey-131d-w144). Code signatures guard them. Not yet read live. |
| Reference | `FFXI_MOTIONLOG=<file>` before launch: one line a frame with player position and camera. Player only. | Documented in `host/frame.c`. |
| Kuluu | Key-drive `entities` query (`id`, `name`, `pos`, `anim`). | Per-tick ship updates not verified. |
| Kuluu | No agent command lists entities or reports the rendered ship pose. | Tool request on the Bead. |

## Where the reference keeps the spline pose (static reading, survey-131d-w144)

- A ship entity with look size 4 builds its model through the transport loader. The animation selects routine `seq0`..`seq7`.
- A point-list stage of that routine starts a motion task bound to the entity's actor.
- Each frame the task samples the path with the stage easing and stores the point as the actor position.
- When the stage faces the travel direction, it also stores the facing as the actor rotation angles. The second angle is the yaw.
- The entity record is not written, so the control `entities` list and `Movement.LocalPosition` stay at the server position.
- `scripts/transport_pose_sampler.py` `PINS` holds the two actor word groups for the pin. It also keeps a second candidate position group from the sparkle survey.
- A live run must show which group moves. Record the answer in the Bead and drop the other group.
- Cabin zones (220, 221, 223-228) have no ship entity. Kuluu moves the scenery along a kind 6 voyage route (`c000`..`c003`) around a still ship. The reference cabin source is not found yet.

## Ship server ids (trial server staging data, `vendor/server/data/zones/*/zone.yaml`)

The low 12 bits are the target index. Confirm each id with `discover --all --id N`.

| Berth | Zone | Ship server id | Index |
| --- | --- | --- | --- |
| Mhaura | 249 | 17797182 | 62 |
| Selbina | 248 | 17793088 | 64 |
| Port Jeuno | 246 | 17784936 | 104 |
| Port San d'Oria | 232 | 17727598 | 366 |

## Dock-side recipe (no ride needed)

The 0x3E spline plays while the ship arrives at and leaves the berth. A rider sees it from the dock zone.

1. Stage both characters on the Mhaura dock (zone 249) within about 30 yalms of the berth. An entity without an actor has `hook` rows that hold only the entity position. The reference gives the nearest 50 entities an actor ([record](actor-body-limit-paired-implement-084c-w776-20261226.json)). Use the baseline profile and default camera.
2. Reference: `python3 -u scripts/transport_pose_sampler.py reference --port P discover --all --id 17797182`. Note `index` and `actor`.
3. Reference: `python3 scripts/transport_pose_sampler.py reference --port P --reference-root build/reference-november hook install --ids 17797182`. It fails closed on another build. Pass the same `--reference-root` to `follow`.
4. Reference: `python3 -u scripts/transport_pose_sampler.py reference --port P --reference-root build/reference-november hook follow --seconds 1200 --every 2 --out build/<actor>/ref-frames.jsonl`. 1200 s covers one 1152 s cycle.
5. Kuluu (after `kuluu-next-f6s0.30.15`; switch the `kuluu` mode to its pose query then): `python3 -u scripts/transport_pose_sampler.py kuluu --port K sample --id 17797182 --hz 10 --seconds 1200 --out build/<actor>/kuluu.jsonl`.
6. Take 1 Hz frames on both sides with `scripts/burst_capture.py` around arrival and departure.
7. `hook remove` at the end. Pair rows by `t_mono`.

## Steps (ride)

1. Launch the reference with `FFXI_MOTIONLOG=build/<actor>/ref-motion.log`. Launch Kuluu with `FFXI_KEY_DRIVE` on port K.
2. Stage both characters at the berth as in `docs/ferry-spline-paired-observations-survey-131d-w51-20261205.json`.
3. While docked, find the ship: `python3 scripts/transport_pose_sampler.py reference --port P discover --name-re 'airship|ship|ferry'`. Note its `index`.
4. Start both samplers before boarding, unbuffered, in the background:
   - `python3 -u scripts/transport_pose_sampler.py reference --port P sample --index N --hz 20 --seconds 260 --out build/<actor>/ref.jsonl`
   - `python3 -u scripts/transport_pose_sampler.py kuluu --port K sample --name-re 'airship|ship|ferry' --hz 10 --seconds 260 --out build/<actor>/kuluu.jsonl`
5. Board, ride the full route, keep 1 Hz captures with `scripts/burst_capture.py`. Do not stop a sampler early. Output is already flushed, so a stop loses nothing.
6. Pair rows: `python3 scripts/transport_pose_sampler.py pair --ref ref.jsonl --kuluu kuluu.jsonl --out pair.jsonl` (nearest `t_mono`, gap at most 0.1 s). Use `t_ref_mono` for the reference row clock. Compare position and yaw against ride time from the boarding event.

## Limits

- The reference ship entity may not exist in the entity table in the cabin zone. Then use the player pose from the motion log and record the absence.
- A Kuluu `no_ship` row means no `entities` row matched. Do not score the row.
- The Kuluu `entities` reply has no actor index, heading or rendered pose. Rows hold the wire position, so they cannot show the spline. The missing query is `entity_pose` (rendered pose per frame, `host_s`): `kuluu-next-f6s0.30.15`.

## Kuluu sampler (shared row shape)

`kuluu --port K sample` sends `{"query":"entities"}` at `--hz` on one TCP connection and writes `{"t_mono", "rows":[{index,id,name,x,y,z,yaw}]}`. The reference `sample` writes the same shape plus `t_ref_mono`. `t_mono` is `time.monotonic()`, as in `burst_capture.py`.
