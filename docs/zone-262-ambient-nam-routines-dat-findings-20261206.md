# Zone 262 ambient nam1..nam4: DAT findings (Bead kuluu-next-fk50.119, 2026-12-06)

Evidence: `ROM9/0/9.DAT` of install `30261102_0`, parsed with `ffxi_dat` scheduler parsing. Paired census in `docs/kuluu-check-0x039-fk50111-impl-nam4-w90-20261206.json` (case "ambient nam1-4 zone loop"). No client was launched.

## What the zone DAT holds

- Routines `nam1`..`nam4` and `kil1`..`kil4` sit in the zone model file. Each `nam` routine is 700 frames long (header total delay 0x2BC for `nam1`) and ends with an end stage. Its particle stages start generators with 1000-frame life, so one run overlaps the next run if it loops. That fits the reference's 2 live instances per generator.
- `kil1`..`kil4` each carry one StopRoutine stage (0x5F) naming `nam1`..`nam4`.
- No routine in `9.DAT` starts `nam*`: no StartRoutine or StartLoopingRoutine (0x73) stage names them. The only other `nam1` bytes are the chunk name and the `kil` stop stages.
- Correction: an earlier version of this note said the routines carry no loop or auto-start flag. That is wrong. Each `nam` routine has a 0x01 stage in its section 3 list, the third section offset of the routine header. That stage is the loop flag. Section 2 has no 0xA2 stage, so the routine also auto-starts at zone load. `kil1`..`kil4` have neither. See `docs/zone-ambient-routine-autostart-research-20261206.md` for the rule.
- The server sources (`vendor/server`) have no `nam1` text. The pre-trigger instances therefore do not come from a server-chosen name.

## Kuluu side

Before this Bead, Kuluu started a zone routine only from `ViewerEvent::ZoneRoutineStarted` (s2c 0x039). Now `ZoneAmbientRoutinePlugin` (`kuluu-render/src/scheduler_runtime/zone_ambient.rs`) starts each auto-start routine of the zone model DAT at zone load. It restarts each routine at the end of every pass, and stops it on a matching StopRoutine stage or at zone change.

## Open evidence

Resolved: `docs/zone-ambient-routine-autostart-research-20261206.md` gives the auto-start and loop rule from the reference.
