# Remote actor grounding

Bead: kuluu-next-fk50.55. Researched 2026-11-28 by implement-6500-r5.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de`, November reference root `build/reference-november`.
- Game: `30261102_0`, `FFXiMain.dll` sha256 `d809ebe3...7d48fb`, image base 0x10000000.
- Method: static reading of the recomp disassembly comments, constants read from the DLL, and one live baseline trial.
- Live trial: profile `baseline-v4urvnj4`, 1280x720, Surveytwor in Bastok Mines (234) and North Gustaberg (106).
- Evidence: the trial captures and memory readings are listed in Bead kuluu-next-fk50.55.

## Observable rule

FFXI Y grows downward. "Snap" means the drawn Y becomes the zone collision floor from the ground query.

1. Packet time. A `0x00E` position update stores the raw server position.
   The client then snaps Y only when the entity id top byte is 0x01, Flags0 bit 15 is clear, and the model type is not door (2) or elevator (3).
2. Every frame. The actor update snaps each remote actor at its current position.
   It skips actors under event or cutscene control, actors with Flags0 bit 15 latched, and models whose ground predicate is false.
   This covers other PCs and moving mobs. The local player uses a separate query.
3. Ground query. Segment 1 runs from 2 yalms above the point to 50 below. The hit nearest its start wins.
   If it misses, segment 2 runs from 2 below to 13 above. If both miss, Y is unchanged.
   Segment 2 always has length 15, so it ends 13 above with the default start offset.
   The start offset is 0.5 in zone 149 and 2 elsewhere.
   The down length is 50, except zone 42 (3), 185 (7), 186 (7), 187 (3) and 188 (4.8).

No CIB movement-type test and no death test exist in these paths.
Flags0 bit 15 is latched from every position-bearing `0x00E`.

## Event placement

Static reading of the same pin and game for kuluu-next-f6s0.67.29 (survey-131d-i4, 2026-12-08).

4. The event VM handlers 0x1F (each walk step), 0x31, 0x36, 0x37 and 0xBA write the actor position.
   Then each tests a hold predicate. When the hold is clear, the ground query of rule 3 runs at the new x/z.
   The written height is its reference. A hit replaces the height; a miss keeps it.
   The local player uses the self query instead. 0x35 and 0x5A run no ground query.
5. The hold is +0x120 bit 0x200000 (set by event opcode 0x33), +0x120 bit 0x100000, or +0x128 bit 0x4000.
   The event task setup routine clears the 0x33 bit.
   +0x120 bit 0x100000 is the Flags0 bit 15 latch of rule 1: the `0x00E` handler copies bit 15 there (write at 0x1009BC2B).
   So an event NPC whose `0x00E` sets bit 15 keeps every placed and walked height. No event opcode sets this bit.
   The writer of +0x128 bit 0x4000 is not yet known.

Provenance: handlers 0x100B2EA0 (0x1F), 0x100B5630 (0x31), 0x100B5C50 (0x36), 0x100B5DD0 (0x37),
0x100B5F70 (0xBA), 0x100B31F0 (0x5A, no query); hold predicate 0x10084640; task setup 0x100BD1A0.
Paired check (survey-131d-w486, 2026-12-08): zone 102 event 205 actor 644 holds its set height -57;
zone 87 event 164 actor 465, hold clear, sits on the floor at -4.425 in both clients.

## Data contract

`0x00E` Flags0 is the dword at packet offset 0x18 (Kuluu header-stripped body offset 0x14).
Bit 15 (mask 0x8000) suppresses both snaps. Bits 0-12 are the move-time counter; bits 17-31 are the face target.
The model type is the low three bits of the word at packet offset 0x30.

Provenance: translated original code at VAs 0x1009B550 (`0x00E` handler, gate 0x1009BA3A-0x1009BAA5, latch 0x1009BB99-0x1009BC2B),
0x1008F740 (actor update, branch 0x10090623-0x10090910), 0x100929D0 (re-place), 0x101828D0 (remote query),
0x10182860 (self query), 0x1016A980 (segment cast), 0x1017A3C0 (start offset), 0x1018C970 (down length).
The down lengths are floats in the table at 0x10378BB4 that 0x1018C970 indexes by zone id.
They were read from the unpacked DLL (sha256 `9ffe724c...`) on 2026-11-28 for kuluu-next-fk50.61.

## Verification

| Actor | Raw Y | Drawn Y | Bit 15 |
| --- | --- | --- | --- |
| Mandragora Assistant 17735951 (zone 234) | -0.85 | -0.85 | set |
| Crate NPC 17735952, model 2331 (zone 234) | 0 | 7.45e-08 | clear |
| Survival Guide 17736037 (zone 234) | 0 | 7.45e-08 | clear |
| Wobke 17735813 (zone 234) | 0.874 | 0.872 | clear |
| Goblin Footprint 17212086 (zone 106) | 0.336 | 0.377 | clear |
| Field Manual 17212110 (zone 106) | -1.045 | -1.020 | clear |

The Bastok Mines guide crate is an NPC model, not zone collision.
The Mandragora sits on it because the server sets Flags0 bit 15 (`moving: 32769`).

### Event walk held by the Flags0 latch

Live baseline trial, 2026-12-20, implement-3471-w123, Bead kuluu-next-f6s0.18.11.8.7.
Pin `4cb22de`, game `30261102_0`, 30 fps, Shadecheck in Mog Garden (280), GM `!exec player:startEvent(2045)`, three runs.
A frame hook read the entity table words +0x120 and +0x128, the event exec offset, and the drawn height of actor 83 (0x1118053).

- The event's `0x00E` for actors 83 and 84 carries Flags0 0x8000 (bit 15 set, update mask 0x0F).
- +0x120 bit 0x100000 is set on every frame of the event, and before and after it. +0x128 bit 0x4000 is never set.
- +0x120 bit 0x200000 (opcode 0x33) is set only during a later task, about 2.5 s, after the walk ends.
- In the walk task, three 0x5A legs follow the ground ramp (no ground query). The first 0x1F step sets height 0.408.
  The height stays 0.408 for the whole 0x1F leg, over collision that ramps from -0.21 to 0.41.
- The three runs agree frame for frame in order and height.

### Remote player on a slope too steep to walk

Paired trial, 2026-12-23, Bead kuluu-next-0cy.40, zone 103 at x -752, z 216.
The record is `docs/two-players-slope-grounding-observations-20261223.json`.

- The server sends a remote player height of -11.634. The reference draws that player at -11.290.
- The zone collision holds one triangle over the point (read 2026-12-24, game `30261102_0`).
  Its plane gives -11.290 there. Its Bevy normal is (-0.100, 0.617, 0.780).
- So the query of rule 3 accepts a face that the walker's 0.708 floor limit rejects.

## Open questions

- A walking mob on a slope was not observed live.
- Whether the segment cast rejects down-facing triangles.
- Whether the `0x00D` handler snaps other PCs at packet time.
- Which entities use model classes whose ground predicate is false.
- How flying mobs keep their hover height in the reference.
