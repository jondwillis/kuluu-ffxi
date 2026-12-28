# Remote player appear chart

Read from game 30261102_0 (`build/reference-november/generated`).
The load, fade and first clip of a new actor are in [the first pose chart](movement-actor-first-pose.md).
"Full packet" below means an s2c 0x00D whose update flags (byte `+0x0A`) have all of bits `0x01` to `0x10` set.

## Remote player appear

Scenario: `Delay from the first 0x00D of a player who re-enters the zone to the first frame that draws that player`.

### Question

Which update flags must s2c 0x00D carry before the client draws a remote player?
Does the client ask for missing data, wait for model files, fade in, or wait a fixed time?
What does a leave clear?

### Rule

Which packet creates the player

- The handler acts only on entity indexes `0x400` to `0x6FF`.
- A player with no accepted data needs a full packet: position (`0x01`), claim (`0x02`), general state (`0x04`), name (`0x08`) and look (`0x10`).
- Without all five bits the client discards the packet. It deletes any actor, resets the entity, and stores nothing from the packet.
- So four of the five bits, sent across several packets, do not add up. One packet must carry all five.
- After one full packet, later partial packets update only their own blocks.

Request for missing data (not settled)

- On the discard path the client marks the entity to request data with c2s `0x016`.
- The reset in the same step clears the entity id, and the sender skips an entity with id 0.
- So static reading alone finds no `0x016` for a discarded player.
- A recorded s2c 0x00E trial did see a `0x016` for a discarded static NPC and none for a dynamic one
  (`docs/despawn-partial-update-paired-observations-20261226.md`). The path that restores that request was not found.
- A full packet from the server draws the player in either case.

Delay after the full packet

- The handler has no timer or fixed wait. The next entity pass creates the actor.
- The actor is not drawn while its files load. The wait is the load time, with no fixed frame count.
- The ready test needs an idle load state and all pending files, including the resources for drawing and motion.
- From the ready update the actor fades in by 1/32 for each 1/60 s step: 32 steps, about 0.53 s.
  The first visible frame is the ready frame, at 1/32 opacity. There is no pop at full opacity.

Actor limit

- The entity pass keeps actors for a limited number of entities: 50 by default, 130 in one mode.
- Players are taken after the priority entities, nearest first. A player past the limit gets no actor until room exists.

Leave

- A 0x00D with flag `0x20` clears the accepted-data mark. The next frame deletes the actor, with no fade found.
- The entity id stays. The return therefore needs a full packet again; a partial packet is discarded as above.
- A packet with another id at the same index deletes and resets the old entity first. A full packet then creates the new one.
- A full packet also removes any other entity that holds the same id.
- No rule was found that removes a player because no packet arrived for some time.

### Inputs

- s2c 0x00D: id (`+0x04`), index (`+0x08`), update flags (`+0x0A`), name (`+0x5A`), look (`+0x48`), status (`+0x1F`).
- Entity accepted-data mark (entity `+0x145`), load state of the new actor, distance order, actor count, frame time.

### Where it was read

- s2c 0x00D handler `0x10099AE0`, registered in `0x10094190`. Index range test `0x1009AAD0`. Entity reset `0x1008A350`.
- Duplicate-id removal `0x10099A40`. Look copy `0x1009AFE0`.
- Per-frame entity loop `0x10096640`: delete of a left entity, then entity update `0x1008E9A0`.
- c2s `0x016` sender `0x100AEC70` and its request mark in `0x1008E9A0` (entity `+0x12C` bit `0x8000`).
- Entity pass `0x10095900`, actor limit `0x10095D80` (value at `0x1035BF30`), actor creation `0x1008F740`.
- Ready test `0x100D12D0`, fade step at `0x1032C088`.

### Unknowns

- How long the file load takes, in frames or seconds.
- Whether the client sends c2s `0x016` for a discarded player, and after what delay.
  The other two callers of the sender (`0x100AEEA0`, `0x100BB180`) appear to serve events; they were not followed fully.
- The order of packet handling and the entity pass within one frame.
- What the mode with a limit of 130 is.
- One zone setting adds a height and distance cull (`0x10096040`); it was not charted.
- Whether the name plate appears before the body.
- Whether deleting an actor leaves a separate fading effect.
- That one frame-time unit is 1/60 s is inferred from the constants.
