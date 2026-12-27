# Server-triggered routine charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and its DAT files.

## Server routines lc01 and lc02

Scenario: `Server-triggered s2c 0x038 lc01 and lc02 on a player character: sound effect ids played or silence`.

### Question

s2c 0x038 names the routine `lc01` or `lc02` for a player character. Which file holds the routine?
Does it start a sound? Which sound ids, from which directory, and what silences it?

### Rule

- Both names are routines in the race base file of the character. Face, equipment and common files do not hold them.
- Each routine starts one sound generator from the same file. `lc01` uses `sefl`; `lc02` uses `sehp`.
- `sefl` plays sound effect 21001 and `sehp` plays 21002 (`se/se021/se021001.spw` and `se021002.spw`).
- The two sound entries are only in the common file `ROM/0/0.DAT`, directory `syst/acti`. All races share them.
- The routine runs on the first entity of the packet. The second entity is its target.
- Stage order: common routine `hwso`, clip `sf0?` (`lc02`: `sh0?`), the sound generator, then clip `sf1?` (`sh1?`).
- `hwso` holds only stage 0x75, which names no sound generator and no sound entry.
- A name that no searched file holds starts nothing.

The packet starts nothing, so there is no sound and no clip, when one of these holds:

- An entity index is not valid, or an entity slot is empty.
- A server id in the packet differs from the id of the entity in that slot.
- Either entity lacks bit 9 of its flags at `+0x120`, or has bit 29 of `+0x124`.
- Bit 0x800 of the global state words and the byte at `0x10488ff8` are both set.
- Bit 0x20 of the global state words is set, and either entity has bit 7 of `+0x120`.

The effect filter setting (0x92) does not apply to these two names.
The handler tests it only for `hov1`, and the generator stage tests it only for a routine with an action context.
This packet passes no action context.

### Inputs

- s2c 0x038: server ids at `+4` and `+8`, routine name at `+0xC`, entity indices at `+0x10` and `+0x12`.
- The two entity records: server id, flag words `+0x120` and `+0x124`, actor pointer `+0xA0`.

### Where it was read

- Handler `f_1009dee0`, registered for 0x38 in `f_10094190`.
- Actor start: vtable `+0x298`, `f_100cee40`. Lookup `f_100ce480`, then the common directory (`f_100724c0`).
- Lookup order: the actor list at `+0x7E4`, then the resource at `+0x864`, then `+0xB4`, then the common directory.
- Routine start `f_10056c70`, `f_10056ce0`, `f_100573e0` (action context `+0x90` cleared).
- Interpreter `f_10057fb0`: generator stage 0x02 at `0x100598e1`, routine stage 0x03 at `0x1005946d`, stage 0x75 at `0x1005be14`.
- Directory search `f_100722c0`: own directory, its parents, then the common directory.
- Race base files: `ROM/27/82.DAT`, `ROM/32/58.DAT`, `ROM/37/31.DAT`, `ROM/42/4.DAT`, `ROM/46/93.DAT`, `ROM/51/89.DAT`, `ROM/56/59.DAT`
  (file ids 7072, 10248, 13424, 16600, 19776, 23176, 26352).
- Generator chunk type 0x05, 272 bytes; its link holds kind 0x3D and the sound entry name. Sound entry chunk type 0x3D, id `u32` at data `+8`.
- A scan of every DAT file finds `lc01` or `lc02` also in trust, event and one NPC file, none of which a player loads.

### Unknowns

- Which actor field holds the race base file of a player. No other file that a player loads holds the names.
- Whether the generator finds its sound entry by the same directory search. The entry exists only in the common file.
- The path from the generator to the audio output, with its volume and distance rules.
- The meaning of the flag bits and global state words that stop the packet.
- The delay before each stage, and what stages 0x75 and 0x89 change on the actor.
- What the server content is that sends these names.
