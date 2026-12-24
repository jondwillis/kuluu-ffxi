# s2c 0x039 MAPSCHEDULOR specification (Bead kuluu-next-fk50.111, 2026-12-06)

Evidence: `docs/effects-gap-routes-survey-5ef9-20261203.md` Gap A and section P1 (reference pin `4cb22de`, game `30261102_0`), and `docs/s2c-038-schedulor-spec-20261205.md`. No client was launched for this change.

## Layout

The body is the 0x038 layout: UniqueNoCas +4, UniqueNoTar +8, routine FourCC +0xC, ActIndexCast +0x10, ActIndexTar +0x12 (packet offsets). `ffxi_proto::decode::MapSchedulor` decodes it. Build-time pins check the LSB offsets.

## Semantics (reference handler 0x1009DD20)

- Both actor ids and both indices 0: the handler takes the nil-actor branch (0x1018B770). It looks the FourCC up in the current map root and starts that routine.
- Any actor field set: the handler validates both actors as 0x038 does, except that it tests +0x124 bit 30 instead of bit 29 and has no `hov1` gate. It then searches the current map root with the caster as host and the target as target. It never searches the caster's model (`docs/s2c-038-routine-lookup-research-20261206.md`).

## Kuluu implementation

- Nil-actor form: `AgentEvent::ZoneRoutineStart` becomes `ViewerEvent::ZoneRoutineStarted` (protocol v110). `ZoneAmbientRoutinePlugin` resolves the file with `ffxi_dat::scheduler::zone_scene_file_id` and starts the routine from the zone file.
- Actor-set form: emitted as `AgentEvent::ActorRoutineStart` with `zone_dat` true (protocol v111). The plugin searches the zone DAT only, with the caster as host and the target as target. The actor gates match 0x038, and the bit 30 gate is not modeled.
- A nil-actor routine runs on the zone ambient host at the zone origin, one instance per trigger (kuluu-next-dwfc.5.13.1). It loops when its DAT marks it looping. An actor-set routine runs on its caster. Zone-DAT generators place in zone coordinates (`zone_space_unattached`), so the host only matters for routines with actor-relative tracks.
- Zone change: the host entity and its schedulers go with the zone's entities.

## Open evidence

- What the reference anchors a nil-actor routine to (world origin or player) is not observed. The zone-origin host is an assumption.
- AC2 and AC3 need a paired check.

## Kuluu check

Zone 262, `!pos -487.0 2.04 -367.88 262 rot 43`, `!entityvisual nam4`: expect 4os1 and 4bl1, with the 4bl1 wave mesh x moving from -480 toward about -449 over 7.1 s. `!entityvisual kil4` stops them. Repeat with nam3 at `!pos 73.52 2.07 -466.49 rot 117` for 3os1, stop with kil3. Compare with the reference.
