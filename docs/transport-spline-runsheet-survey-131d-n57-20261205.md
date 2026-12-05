# Transport ship pose sampling runsheet (kuluu-next-f6s0.30.14)

Goal: time-stamped ship pose (kind 0x3E spline entity) on both clients during a ferry or airship ride.
Tool: `scripts/transport_pose_sampler.py`. Output is JSON lines, flushed per line, on the `time.monotonic()` clock.

## Sources

| Side | Source | Status |
| --- | --- | --- |
| Reference | Control `lua`: `xi.game.entity(index, field path)`. Fields: `ServerId`, `Name`, `Movement.LocalPosition.{X,Y,Z,Yaw}`. | Field paths follow `host/addons/game.h`. Not yet read live. |
| Reference | `FFXI_MOTIONLOG=<file>` before launch: one line a frame with player position and camera. Player only. | Documented in `host/frame.c`. |
| Kuluu | Agent socket `entity_upserted` events (`id`, `act_index`, `name`, `pos`). | Per-tick ship updates not verified. |
| Kuluu | No agent command lists entities or reports the rendered ship pose. | Tool request on the Bead. |

## Steps

1. Launch the reference with `FFXI_MOTIONLOG=build/<actor>/ref-motion.log`. Launch Kuluu with `FFXI_AGENT_LISTEN=/tmp/<actor>.sock`.
2. Stage both characters at the berth as in `docs/ferry-spline-paired-observations-survey-131d-w51-20261205.json`.
3. While docked, find the ship: `python3 scripts/transport_pose_sampler.py reference --port P discover --name-re 'airship|ship|ferry'`. Note its `index`.
4. Start both samplers before boarding, unbuffered, in the background:
   - `python3 -u scripts/transport_pose_sampler.py reference --port P sample --index N --hz 20 --seconds 260 --out build/<actor>/ref.jsonl`
   - `python3 -u scripts/transport_pose_sampler.py kuluu --socket /tmp/<actor>.sock sample --name-re 'airship|ship|ferry' --hz 10 --seconds 260 --out build/<actor>/kuluu.jsonl`
5. Board, ride the full route, keep 1 Hz captures with `scripts/burst_capture.py`. Do not stop a sampler early. Output is already flushed, so a stop loses nothing.
6. Pair rows by `t_mono`. Use `t_ref_mono` for the reference row clock. Compare position and yaw against ride time from the boarding event.

## Limits

- The reference ship entity may not exist in the entity table in the cabin zone. Then use the player pose from the motion log and record the absence.
- A Kuluu `no_ship` row means no ship event arrived. Do not score the row. It evidences the request for an `entities` query or a `transport_pose` agent command.
