# The scene map when an event ends

Scenario: `Event that loaded a scene map ends without a restore: the map drawn afterwards`.

## Question

An event script can replace the zone map with a scene map (opcode `34`). What brings the zone map back?

## Rule

- The end of an event does not change the map. The cleanup step starts no map and removes none.
  This holds for a normal end and for a server release, because both use the same cleanup.
- The scene map stays until one of these happens:
  - A script runs opcode `35`, which starts the map of its own operand.
  - A script runs opcode `34` again.
  - The client enters a zone.
- The player keeps the position that the client had. Only the map around it differs.
- The scene map gives the ground and the walls, so the player walks in the room and stops at its furniture.
- The event end does not give the camera back to the player. The camera follows only while its flag `0x10352220` is 1.
  Opcode `46` case 0 and case 3 and a zone entry set the flag. Opcode `46` case 1 clears it.
  An event that is cut off before its own case 0 leaves the camera in place while the player walks away.

## Seen in a paired run

Western Adoulin (zone 256), event 185, cancelled by s2c `0x052` case 2 on its second page.
The reference draws the event's room 3, 8 and 20 s after the cancel. The player, the NPC and the chest stand in that room.
Kuluu draws the street from the first picture. The player position is the same in both and does not move.
Evidence: `artifacts/implement-2d89/s81/cancelplace/`.

A second run walked after the cancel. The reference player went 3.4, 0.2, 7.8 and 3.6 yalms in four steps and stopped at the furniture.
The reference camera did not move. In Kuluu the player walked the street and the camera followed.
Evidence: `artifacts/implement-2d89/s81/cancelwalk/`.

Three server events were released while the script held the camera: zone 230 events 75 and 523, and zone 246 event 10010.
The reference player then walked 17.5, 17.5 and 20.3 yalms, and the camera moved 0.0 yalms each time.
In Kuluu the camera followed by 13.1, 11.4 and 5.8 yalms. The HUD is drawn in both.
After event 75 the reference draws the street around the player, not the shop: the camera went to the player once and stayed there.
That is the seat of an event whose mode word returns the player.
Evidence: `artifacts/implement-2d89/s81/eventcamera/release/`.

Three events that ended by their own script gave the camera back in both clients: 234/61, 236/70 and 246/10010.
Evidence: `artifacts/implement-2d89/s81/eventcamera/`.

Of 5889 events that take the camera in the event DATs, 110 have no case 0 or 3 of their own.

An event that ends by its own script gives the same map. Ru'Lude Gardens (zone 243), event 10008, ends on the zone 150 map with no opcode `35`.
Both clients keep that map in two frames about 12 s apart after the end. The camera follows in both, because the script runs opcode `46` case 0 itself.
The zone lines are those of the drawn map: the player walked into box `z460` of zone 150, and the reference printed
`You could not enter the next area.` and stopped at the edge of the box. Kuluu printed nothing and walked through.
Evidence: `artifacts/survey-29e5-w1/l1/`.

Of the events that load a scene map, 30 reach no opcode `35`. Many of them load their own zone map again with a second opcode `34`.

## Where it was read

- Event end: `0x100AE960`, which sends c2s `0x05B` and runs the cleanup `0x100AE3F0`.
- Map start: `0x1018C970`. Its callers are opcode `34` (`0x100B5A90`), opcode `35` (`0x100B5B70`), zone entry (`0x10094190`),
  an effect stage (`0x10057FB0`) and three functions in the `0x1023A000` to `0x1024F000` range.
- Map teardown: `0x1018CBF0`. The event cleanup is not among its callers.
- Actor scale at the event end: the actor loop of `0x100AE3F0` resets the scale `+0x204` to -1, except for an actor that the event keeps.

## Unknowns

- Whether the camera stays after an Escape that the script allows. Escape did not end event 75 in either client.
- Whether the zone's own NPCs that the script hid come back in the scene map. The event's NPC and one other player were drawn.
- How the client asks for the zone change from a scene map. The refusal line was seen; the c2s packet was not captured.
- Calls through a pointer would not show in the caller lists.
