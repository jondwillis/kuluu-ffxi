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

Of 5889 events that take the camera in the event DATs, 110 have no case 0 or 3 of their own.

## Where it was read

- Event end: `0x100AE960`, which sends c2s `0x05B` and runs the cleanup `0x100AE3F0`.
- Map start: `0x1018C970`. Its callers are opcode `34` (`0x100B5A90`), opcode `35` (`0x100B5B70`), zone entry (`0x10094190`),
  an effect stage (`0x10057FB0`) and three functions in the `0x1023A000` to `0x1024F000` range.
- Map teardown: `0x1018CBF0`. The event cleanup is not among its callers.

## Unknowns

- Whether the camera also stays after a normal end or an Escape without a case 0. `g440_eventcamera.py` compares it.
- Whether the zone's own NPCs that the script hid come back in the scene map. The event's NPC and one other player were drawn.
- Whether a normal end differs in a picture. Only the cancel was compared; the normal end is read from the code.
- Calls through a pointer would not show in the caller lists.
