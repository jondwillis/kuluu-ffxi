# Zone 262 ambient nam1..nam4: DAT findings (Bead kuluu-next-fk50.119, 2026-12-06)

Evidence: `ROM9/0/9.DAT` of install `30261102_0`, parsed with `ffxi_dat` scheduler parsing. Paired census in `docs/kuluu-check-0x039-fk50111-impl-nam4-w90-20261206.json` (case "ambient nam1-4 zone loop"). No client was launched.

## What the zone DAT holds

- Routines `nam1`..`nam4` and `kil1`..`kil4` sit in the zone model file. Each `nam` routine is 700 frames long (header total delay 0x2BC for `nam1`) and ends with an end stage. Its particle stages start generators with 1000-frame life, so one run overlaps the next run if it loops. That fits the reference's 2 live instances per generator.
- `kil1`..`kil4` each carry one StopRoutine stage (0x5F) naming `nam1`..`nam4`.
- No routine in `9.DAT` starts `nam*`: no StartRoutine or StartLoopingRoutine (0x73) stage names them, and the routine headers carry no loop or auto-start flag. The only other `nam1` bytes are the chunk name and the `kil` stop stages.
- The server sources (`vendor/server`) have no `nam1` text. The pre-trigger instances therefore do not come from a server-chosen name.

## Kuluu side

Kuluu starts a zone routine only from `ViewerEvent::ZoneRoutineStarted` (s2c 0x039). No zone-in code starts routines by name, so nothing looks for `nam*` after zone-in. The skip is not an unhandled opcode: the routines parse cleanly and play when 0x039 names them.

## Open evidence

The reference starts and loops `nam1`..`nam4` from engine code at zone-in, and the DAT does not say how. Needed: a reference trace of the routine-start entry with its caller and arguments at zone-in (for example a breakpoint at the map-root routine lookup used by 0x039, filtered to the pre-trigger window). It must also show what selects `nam1`..`nam4` (a per-zone table, or a rule over names) and whether a loop flag or a restart timer drives the repeat. Until that trace exists, adding a zone-in starter would be a guess, so no Kuluu change is made.
