# s2c 0x039 MAPSCHEDULOR specification (Bead kuluu-next-fk50.111, 2026-12-06)

Evidence: `docs/effects-gap-routes-survey-5ef9-20261203.md` Gap A and section P1 (reference pin `4cb22de`, game `30261102_0`), and `docs/s2c-038-schedulor-spec-20261205.md`. No client was launched for this change.

## Layout

The body is the 0x038 layout: UniqueNoCas +4, UniqueNoTar +8, routine FourCC +0xC, ActIndexCast +0x10, ActIndexTar +0x12 (packet offsets). `ffxi_proto::decode::MapSchedulor` decodes it. Build-time pins check the LSB offsets.

## Semantics (reference handler 0x1009DD20)

- Both actor ids and both indices 0: the handler takes the nil-actor branch (0x1018B770). It looks the FourCC up in the current map root and starts that routine.
- Any actor field set: the handler validates both actors as 0x038 does.

## Kuluu implementation

- Nil-actor form: `AgentEvent::ZoneRoutineStart` becomes `ViewerEvent::ZoneRoutineStarted` (protocol v110). `ServerActorRoutinePlugin` resolves the file with `ffxi_dat::scheduler::zone_scene_file_id` and starts the routine through the 0x038 path.
- Actor-set form: emitted as `AgentEvent::ActorRoutineStart`, the 0x038 path.
- The routine host is the local player. Zone-DAT generators place in zone coordinates (`zone_space_unattached`), so the host only matters for routines with actor-relative tracks.
- Zone change: the host entity and its schedulers go with the zone's entities.

## Open evidence

- What the reference anchors a nil-actor routine to (world origin or player) is not observed. The player host is an assumption.
- AC2 and AC3 need a paired check.

## Kuluu check

Zone 262, `!pos -487.0 2.04 -367.88 262 rot 43`, `!entityvisual nam4`: expect 4os1 and 4bl1, with the 4bl1 wave mesh x moving from -480 toward about -449 over 7.1 s. `!entityvisual kil4` stops them. Repeat with nam3 at `!pos 73.52 2.07 -466.49 rot 117` for 3os1, stop with kil3. Compare with the reference.
