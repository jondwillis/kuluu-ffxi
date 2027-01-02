# Event Scheduler lookup chart

Read from game 30261102_0. The full rules are in [the 0x038 lookup research](../s2c-038-routine-lookup-research-20261206.md).
The two search functions were read again on 2026-12-29 and agree with it.

## Global Scheduler search by model class

Scenario: `Event SCHEDULOR (0x2C) and s2c 0x038 on a standard-look NPC search the global Scheduler tree; other model classes do not`.

### Question

A server packet or an event starts a routine by name on an actor. Where does the client look when the actor's own model does not hold it?

### Rule

- The model class of the actor picks the search.
- Look types 0 and 1 (standard and equipped models): the actor's own resources first, then the global Scheduler tree in system DAT 0.
- Look types 2 to 4 (doors, transports and similar): the actor's own resources only.
- A miss plays nothing and prints nothing.
- A door has no model file. Its own resources are the DAT of the map that is drawn, so its search covers that whole DAT
  ([doors of a scene map](npc-event-scene-map-doors.md)).
- For the other classes the map DAT is not searched on this path.

### Where it was read

- Standard and equipped search `f_100cee40`, global root `[0x1047E2D8]+0x40008`.
- Search of the other classes `f_10084c30`.
- Class selection `0x1008F740` from actor byte `+0xEE`.

### Unknowns

- The pairing of Bhaflau Thickets event 148 ran on an unmerged Kuluu build, so no build of `main` has been compared.
- No trial ran a door or transport actor with a routine name that only the global tree holds.
