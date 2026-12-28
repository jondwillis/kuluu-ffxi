# Mog Garden gathering node models

## Depleted model after the last harvest and on zone entry

Gap: content, Mog Garden node model when no harvests remain, and on zone entry with depleted words set.
Bead: `kuluu-next-f6s0.24.15`. Game build 2026-11-02 (`30261102_0`). Static reading, no trial.

### Question

Does the client itself change a gathering node's model, animation or visibility after the last harvest or on zone entry?
Or does it only show what the server sends for that NPC?

### Rule

The client changes node visibility itself, but only inside a server-started event script.
The state comes from event parameters, not from a field of the NPC entity update.

Each node is a pair of NPC actors with the same name. The script shows one of the pair. It changes no model or animation.

| Node | Actors (first, second) | Unlock bit | State bit |
| --- | --- | --- | --- |
| Arboreal Grove 1 to 4 | 17924131/2, /3/4, /5/6, 17924137/8 | 18 to 21 | 0 to 3 |
| Mineral Vein 1 to 4 | 17924139/40, /1/2, /3/4, /5/6 | 22 to 25 | 4 to 7 |

Unlock bits are in script word `0x1100`. State bits are in script word `0x1108`.
Both words are client memory that only event scripts write.

For each pair, the script:

1. Marks both actors as script-owned, opcode `0xAC` sub 2.
2. With the unlock bit clear, writes value 1 to both actors, opcode `0x4E`.
3. With the unlock bit set and the state bit clear, writes 0 to the first actor and 1 to the second.
4. With both bits set, writes 1 to the first and 0 to the second.

Value 1 is read as hidden: a locked node gets 1 on both actors.

When the scripts run it:

- Harvest event (server event 1023 for actor 17924137, 1041 for 17924139). After a harvest the script sends c2s `0x05B`
  and waits for the release. When result parameter 1 is 1, it copies result parameter 0 into the state bits and
  redraws the four pairs of that node kind. s2c `0x05C` supplies the parameters.
  So the server's reply, not a client count, shows a depleted node during the event.
- Second node event (1039 and 1057 for the same actors). It copies event parameter 0 into the state bits and redraws.
- Player-block events such as 1000 (actor `0x7FFFFFF0`). Event 1000 sends `0x05B`, takes result parameter 1
  as the whole state word, derives the unlock bits from other parameters, and redraws groves and veins.
  It then fades the screen in.

No client code outside the event VM reads either word, apart from a copy for message text.
So a zone entry with no such event leaves each node as the server sent it, whatever the words held.

### The server field

The depleted state is a bit mask in the event parameters:

- harvest event: s2c `0x05C` parameter 1 = 1, parameter 0 = mask
- second node event: event parameter 0 = mask
- event 1000: s2c `0x05C` parameter 1 = mask

A set bit selects the second actor of the pair. Groves use bits 0 to 3, veins bits 4 to 7.

### Entity updates after the script takes a node

s2c `0x00E` handler: while an actor is script-owned, it skips the status-driven hide bit
and the whole visual block of the update. The routines read here set ownership (`0xAC` sub 2) and do not clear it.

### After the event

The event teardown (`0x100bd1a0`, call at `0x100bd317`) rewrites bit `0x20000` of an event object's entity.
The new value comes from that entity's `+0x120` bits `0x4000` and `0x8000`, which do not come from the script.
So an event hide can end with the event. Which node actors the teardown covers was not traced.

The recorded trial `docs/chest-garden-node-paired-observations-survey-b64a-w91-20261227.json` compared frames
before the harvest and after the events, and saw no change. It did not compare frames during the event.

### Where read

- Event DAT `ROM/303/28.DAT` (zone 280). Block 13 (actor 17924137) events 1023, 1031, 1039; block 15 (actor 17924139)
  events 1041, 1049, 1057. Pair routine at offset 1112 of block 13. Block 0 event 1000, routine at offset 1603.
- Actor names: `ROM/303/36.DAT`.
- Opcode handlers: `0x4E` `0x100b3580` (setter `0x1008e4b0`, entity `+0x120` bit `0x20000`), `0xAC` `0x100bb180`,
  `0x3E` `0x100b0250`, `0x40` `0x100b61e0`, send and release wait `0x100b63a0`, operand read `0x100af4c0`.
- s2c `0x05C` handler `0x100a00f0`; s2c `0x00E` handler `0x1009b550`; script word array `0x10489bb0`.

### Unknowns

- Whether a node stays hidden after the event ends, and so what a player sees once no harvests remain.
- The visible effect of entity `+0x120` bit `0x20000`. No renderer read of it was followed; "hidden" comes from the script's use.
- Which actor of a pair looks depleted. The models come from the server's entity updates.
- Which events the retail server starts, at zone entry and after the last harvest, and with which parameters.
  Vendored LSB starts none and hides the node NPCs.
- When the two script words are cleared (function `0x1009f410`; its trigger was not traced).
- The event `1031`/`1049` script was not followed; it has no show or hide opcode.
- Whether anything releases script ownership later, outside these routines.
