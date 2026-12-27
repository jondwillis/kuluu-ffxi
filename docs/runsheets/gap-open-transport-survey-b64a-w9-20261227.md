# Open transport gaps on one `--why transport` hold

Author: survey-b64a-w9, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Beads: `kuluu-next-f6s0.15`, `.30.20`, `.30.21`, `.30.22`, `.30`, `.zm81.12`, `.0cy.48`.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720, `--timing` on both.
Server data: `vendor/server` HEAD `73e01519` (`git show HEAD:<path>`). Every "Expect" line is a prediction, not an observation.

## Setup

1. `synthetic_provider.py local any lock acquire --why transport` (starts every zone and the ships).
2. Pair of characters, `creds`, launch both clients. Start on a host with no build queued (gap T1 measures load time).
3. Keys (offline or GM): `!addkeyitem 101` (Ferry Ticket is bought in T4; give it only for T6), `!addkeyitem 617` (Manaclipper ticket),
   `!addkeyitem AIRSHIP_PASS`, `!setgil 1000`.
4. Both clients run each step together. Restore is the release of the hold; no row restore is needed.

## Schedule

One Vana minute is 2.4 s; one Vana day is 57.6 min. Sources: `scripts/globals/transport.lua` (ferry), `scripts/globals/manaclipper.lua`.

| Vana time | Event |
| --- | --- |
| 00:10 to 00:50 | Sunset Docks boarding, Dhalmel Rock tour departs 00:50, back 04:50 |
| 06:40 to 08:00 | Selbina ferry docked, departs 08:00 (also 14:40 to 16:00 and 22:40 to 24:00) |
| 17:30 | Sunset Docks boat departs; pier door `_04s` closes |

Day 1: T1, T2, T3, T4, T5, T6, lifts in any gap. Day 2: T1 (second boarding), T7, T8.
Read the next departure from the dock timekeeper NPC before you rely on a row. `!addtime` moves the clock on this local server only.

## T1. Dhalmel Rock arrival black load time (`kuluu-next-f6s0.30.22`), 00:10 and next day 00:10
- Start: `!pos 489 -3 700 4` (inside trigger area 1; recorded in an earlier row). Ticket held.
- Inputs: board at the pier, ride the whole tour. 30 FPS burst from the ride exit to 10 s after the first ship shot.
- Compare: black time from the ride exit to the first ship shot frame, per client, 2 boardings each. Event order (`chat`, `zone`).
- Expect (Bead): Kuluu about 16 s on a loaded host; stored reference about 10 s. Matched is within 10 percent.

## T2. Selbina ferry wake after a late zone-in (`kuluu-next-f6s0.30.21`), about 07:10
- Start: be in another zone until 60 s after the ferry docks, then `!zone 248`, `!pos 46 1.04 -47.5 248`, look-rot 121 (implement-c399-w47).
- Inputs: one capture per second from 0 to 40 s after the view reports the zone.
- Compare: white foam under the pier and over the hull, frame by frame.
- Expect: Kuluu draws foam from about 18 to 24 s. Reference unknown.

## T3. Lift map refusal (`kuluu-next-f6s0.30`) and T5. late lift leg (`kuluu-next-0cy.48`), Metalworks (237), any gap
- Lift shafts: `@6l0` at (-55.98, y, -12.02) and `@6l1` at (-56.01, y, 12.01), 5.2 yalms square, read from `ROM/1/37.DAT` in this survey.
- Start: `!zone 237`, walk onto the platform. Unchecked: an exact stand position and floor height.
- T3 inputs: board; during the ride press the map key, then main menu > Map. Repeat at rest on the deck.
- T3 compare: `chat`, `menu`. Golden `lift-map-refusal`. Expect: the DAT line "You cannot view maps while riding on elevators." (`ROM/165/70.DAT`, static). Neither client observed.
- T5 inputs: put both clients behind `scripts/fault_proxy.py` (map zone port to the proxy, as `docs/slow-server-send-gap-paired-implement-d433-w100-20261226.json` did),
  `fault_proxy.py ctl --set s2c.delay_ms=3000`, ride 10 legs, then `ctl --clear`.
- T5 compare: arrival time of each lift status change against its stamp, deck speed per leg (Kuluu `world_input.drawn_self_pose` polling; reference position log).
- T5 expect: Kuluu runs late legs at 2.6 to 5.3 yalm/s (w514). Reference behaviour with a late leg is unknown.
  Unchecked: that a constant delay makes the stamp late, because it also delays the time packets. If legs are not late, use `ctl --blackhole s2c 3` just before a leg.

## T4. Selbina ticket counter (`kuluu-next-f6s0.15`), 07:20
- Start: `!pos 30.55 -2.56 -28.0 248` (outside the dock side, z >= -28.75). Lucia 17793078 at (30.552, -2.558, -30.023). No Ferry Ticket (`!delkeyitem 101`).
- Inputs: target Lucia, Enter; decline; Enter again; accept and walk the path the event takes.
- Compare: `menu`, `cursor.row`, `chat`, gil and key items before and after. Golden `selbina-ticket-fare`.
- Expect (`npcs/Lucia.lua`): event 221 with gil and price 100; ticket added and 100 gil taken only when the character has crossed to z < -28.75 at event end.

## T6. Missed boarding at Selbina, then the crossing (`kuluu-next-f6s0.15`, `.zm81.12`)
- Missed boarding, departure 08:00: with the ticket, stand outside cuboid 485 (x -2.9 to 19.6, z -77.7 to -59.5, `Selbina/Zone.lua`),
  for example at `!pos 17.98 -2.39 -57.0 248`. Then target Humilitie at (17.979, -1.39, -58.8).
- Compare: departure lines, position, `zone`, the attendant's next-trip reply. Golden `selbina-missed-boarding`.
  Expect: you stay in 248; Humilitie reports the time to the next arrival.
- Crossing, departure 16:00: `!pos` into cuboid 485 while the ship is docked, ride to Mhaura (zone 221, then 249).
- Music compare: track id and transitions at dock, boarding, voyage and arrival. Reference needs the sound log build
  (`scripts/reference-patches/silent-sound-diagnostics.patch`); Kuluu `--sound` with `RUST_LOG=info,audio=info`, volume 0.
- Expect: voyage track 106 (matched audio row "Ferry and airship cabin zone music"). Dock, boarding and arrival unknown.

## T7. Manaclipper pier camera at the 17:30 close (`kuluu-next-f6s0.30.20`), day 2
- Start: `!pos 489.76 -3.00 708.85 4`, camera at the default chase distance, no input.
- Inputs: idle from 17:10 to 17:50; capture each second from 17:28 to 17:45.
- Compare: camera-to-player distance (`scripts/camera_view.py`, Kuluu `world_input.camera`) before and after the door closes.
- Expect (Bead): Kuluu reads about 0.15 behind box `_04s` (centre (489.59, -5.24, 707.98)). Reference unknown.

## T8. Airship crossing music (`kuluu-next-zm81.12`), day 2
- Start: the San d'Oria berth in Port Jeuno: `!pos -68 10.45 120 246` (inside cuboid 474, x -84.1 to -51.9, z 113.1 to 141.2; dock (-68, 10.45, 117)).
- Route and method: `docs/port-jeuno-airship-crossing-observations-20261122.json` (246, 223, 232). The pass is enough; no clerk step.
- Compare: track id at dock, boarding, voyage and arrival, as T6.
- Expect: voyage track 128, then the Port San d'Oria day or night track. Departure time: the route runs every 864 Vana minutes
  (`port_jeuno/zone.yaml`); its time base is unchecked, so read the dock timekeeper.

## Not on this sheet

`kuluu-next-f6s0.30.19` (Whitegate berth camera) is held by another session. Chocobo Circuit gaps are on the other sheet.
