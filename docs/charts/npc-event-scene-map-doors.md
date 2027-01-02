# The doors of a scene map

Read from game 30261102_0. No client ran for this chart.

## Question

An event replaces the zone map with a scene map (opcode `34`), then names a routine on a door actor (opcode `2C`).
Which routine runs, and which leaves does it move?

## Rule

- A door actor has no model file. Its resources are the DAT of the map that is drawn.
- The start of a map change drops the model of every actor. The next actor update builds each model again.
  So each door binds to the scene map, and after opcode `35` to the zone map again.
- A door that is built takes its arrival pose from the server status: open for the open statuses, else shut. It does not swing.
- Opcode `2C` takes the first routine of that name in the map DAT, in file order. It does not prefer the door's own directory.
  There is no search of the global Scheduler tree.
- The routine moves the leaves of the door that the script names: the placement group with the FourCC of the actor.

## Where it was read

- Opcode `2C`: handler `0x100B4C20`, through vtable slot `+0x298` of the model. The door class (`0x10330D58`) has `0x10084C30` there.
- Resource root `+0xB4` of the door model: constructor `0x100AC8E0`.
- Binding to the placement group: `0x100ACBA0`. Model build: `0x1008F740`, door branch `0x100902FB`.
- Arrival poses: open `0x100AD060`, shut `0x100AD130`.

## Where Kuluu differed

The door directories and the leaves of the scene map were loaded. Opcode `2C` looked only at the routines of an actor model.
A door has none, so the cue reported its end at once and moved nothing. This held in a zone map too.
An open door was also drawn shut after a map change.

## Events that use it

A scan of the event DATs finds 36 events that send `2C` to a door after opcode `34`, all in zones 256 and 257.
They name `open` or `clos`, on maps 593 and 584.

- Western Adoulin event 185 names `_gh1` (17826040) in map 593. Each of its two doors has its own directory with the same routines.
- In map 584 the doors `_gi1` and `_gi2` have leaves but no directory. Only `_gi0` has routines, and they move the named door.
  Five Eastern Adoulin events use this: 1500, 1534, 1535, 1549 and 1552.

## Unknowns

- A door without its own directory in the scene map that the server holds open: Kuluu draws it shut on arrival.
- A lamp (a door type without leaves) is built again too, so its light routine starts again. Kuluu keeps the routine that runs.
- A `2C` in the same frame as opcode `34`. No event in the scan was checked for it.
