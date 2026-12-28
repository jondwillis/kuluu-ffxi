# Transport arrival black time

Game build 2026-11-02 (`build/reference-november`). Event and routine data from install `30261102_0`.
Times in "units" are 1/60 s of game frame time (see [zone change timing](zone-change-timing.md#frame-rate)).

## Manaclipper arrival black time

Question: the player rides the Manaclipper (zone 3) into Bibiki Bay (zone 4). Which waits keep the screen black from the
ride exit to the first frame of the arrival event's ship shot?

### Rule

The exit is not a zone line. The server (LSB script) starts event 100 in zone 3, and moves the player when it ends.
A ride that toured Dhalmel Rock ends at Sunset Docks: the server starts event 12 in zone 4, then event 10.

| Step | Wait | Depends on |
|---|---|---|
| 1. Event 100 starts routine `fdo1` and waits for it (opcodes `45`, `55`). The picture ramps to black. | Fixed: 60 units (1 s). | Frame time |
| 2. Event 100 ends. The client reports it; the server orders the zone change (s2c 0x00B). | No timed wait. | Server round trip |
| 3. Zone change, steps 4 to 10 of the zone change chart. No zone line timer and no fade run. | Send slots, connect retries. | Server, wall clock, loading |
| 4. s2c 0x00A carries event 12. The client sends c2s 0x00C, then waits for the `SendCount` entity updates. | At most 600 units (10 s). | Server |
| 5. The event waits for its event data and actors to load, before its first instruction. | No timed wait. | Loading |
| 6. Event 12 sets the position (`47 00`, c2s 0x05C) and waits for the server's answer (`47 01`). | No timed wait. | Server round trip |
| 7. Event 12 ends. The server starts event 10 (s2c 0x032). Its load gate runs as in step 5. | No timed wait. | Server round trip, loading |
| 8. Event 10 starts `fdi2` and, in the same frame, `sp00`, the ship shot. | No wait before the shot. | None |

- The black is one stored screen colour. `fdo1` leaves it black, and `fdi2` starts from that colour.
  Event 100's end, the zone change, event 12 and the event start do not write it.
  So zone loading adds no separate black stage: the screen stays black from the end of step 1 to step 8.
- The shot's first frame is still black. `fdi2` ramps to the normal picture over 120 units (2 s) while `sp00` plays.
- `sp00` holds the camera animation `cp00` for 600 units (10 s). Event 10 waits for `sp00` only after it has started.
- Events 12 and 10 have no wait for the ship's model or route. `sp00` names only the camera.
- The only fixed waits between the exit and the shot are the 60 units of step 1. Step 4 has a ceiling, not a fixed length.
- The Purgonorgo Isle arrival (events 13 and 11, shot `sp02`, 1200 units) has the same order and the same fades.

### Inputs

- Server: event 100, the zone change, event 12 in s2c 0x00A, `SendCount`, the position answer, and event 10.
- Client data: event programs and fade routine durations.

### Where read

- Event files: zone 3 `ROM3/0/69.DAT`, event 100 at 0x0002; zone 4 `ROM3/0/70.DAT`, event 12 at 0x0213, event 10 at 0x0020.
  Both are in the player block.
- Routines: `fdo1` and `fdi2` in resource 0x78B8 (`ROM/62/110.DAT`, offsets 0x1880, 0x1700).
  `sp00` and `cp00` in resource 0x782D (`ROM3/4/21.DAT`, offsets 0x19D0, 0x620). `sp02` is at 0x1A60.
- Opcodes (table 0x100BC960): `45` `0x100B44C0`/`0x100B4390`, `55` `0x100B4950`/`0x100B4AF0`, `47` `0x100B62B0`,
  `42` `0x100B5600`, `30` `0x100B5620`, `46` `0x100B6440`.
- Routine start and running test: `0x10062E20`, `0x10062ED0`. Routine clock `0x10057E10`; command table 0x1005DC1C.
- Screen fade: command `0F` `0x10058E96`, update `0x100605E0`, colour writer `0x10014F20`, frame copy in `0x10011A00`.
- Reset of the colour at first player setup, guarded by a counter at 0x10457B2C: `0x10014390`.
- Event load gate: `0x100AEA40`. Zone-in gate: `0x10096640`. Position answer: s2c 0x05B `0x1009EE60`, s2c 0x052 `0x100A2050`.
- LSB: `scripts/zones/Manaclipper/Zone.lua`, `scripts/globals/manaclipper.lua`, `scripts/zones/Bibiki_Bay/Zone.lua`.

### Unknowns

- The counter at 0x10457B2C only rises in the code that names it. A block clear at zone change was not excluded.
  If one exists, the colour is reset to normal during the load, and the black would end before step 8.
- What the client draws while no zone is loaded. The [event fade ramp](content-event-fade-ramp.md) chart reads the draw of the colour.
- The measured lengths of steps 2 to 7, including zone load and event model load.
- Whether the ship is present on the first shot frame. It is a server entity, and the shot does not wait for it.
- Whether step 4's gate counts the ship's update.
- Event opcodes `46 01` and `22 01` run before the shot; neither has a wait, and their visible effect was not followed.
