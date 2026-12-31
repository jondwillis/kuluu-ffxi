# Event opcodes and cases that Kuluu steps over

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran.

## Question

Which event opcodes or cases does Kuluu's event VM only advance past, or hand to no consumer, while the reference does something?
How many events use each one?

## Where it was read

- Dispatcher 0x100bc280 with one table entry per opcode at 0x100bc960. Each table below names its handler.
- Kuluu: `ffxi-event/src/vm.rs`, `ffxi-event/src/vm/scene.rs`, `kuluu-session/src/event_dialog.rs` and the readers of `EventActorFlags`.
- Counts: `scripts/event_dat_opcode_scan.py --all`, saved as `artifacts/implement-2d89-w275/opcode-event-counts.json`.
  The scan walked 217392 entries in 334 event files. 47 walks were cut short, so a count can be low.
- An event is one (actor block, event id) pair. Id 65535 marks the shared request entries of a block and counts once per block.
- A second static pass read the reads of each written state. Its uses are in `artifacts/implement-2d89-w279/opcode-uses.json`.
- A walk covers every branch. A count says that a branch holds the case, not that a player reaches it.

## Rule: cases with a visible effect

Sorted by events. Kuluu state is from source at commit cf7d64107.

| Case | Events | Reference effect | Handler | Kuluu | Bead |
|---|---|---|---|---|---|
| 0xA4 | 389 | Holds the draw fade factor of the event actor at 1.0 (bit 26 of +0x12C, read at 0x100c63d0) | 0x100ba8d0 | Stores the bit; no renderer reads it | kuluu-next-dwfc.3.29 |
| 0x61 | 187 | Operand 0 stops the footmark and ripple routine of the event actor (bit 0 of +0x128, read at 0x100d4bc0) | 0x100b74e0 | Stores the bit; no renderer reads it | kuluu-next-dwfc.3.30 |
| 0xB6 case 0x0A | 130 | Writes the ranged look word of the event actor | 0x100b1150 | Stepped over | kuluu-next-dwfc.3.32 |
| 0x46 case 2 | 104 | Gives the script 1 or 0 from the camera state byte 0x10352220; the script can branch on it | 0x100b6440 | Operand not written | kuluu-next-dwfc.3.33 |
| 0x59 case 1, case 0 | 102, 10 | Percentage at +0xDC, normally 100, scales a per-frame step in 0x100c63d0 | 0x100b6a60 | Stepped over | kuluu-next-dwfc.3.31 |
| 0xAB case 8, case 7 | 65, 58 | Sets or clears bit 1 of +0x128, which forces the footmark routine past a model condition | 0x100bac90 | Stepped over | kuluu-next-dwfc.3.30 |
| 0x59 case 3, case 2 | 53, 8 | Percentage at +0xE0, normally 100, scales a step in 0x100d5b10 | 0x100b6a60 | Stepped over | kuluu-next-dwfc.3.31 |
| 0xB6 case 0x0E | 47 | Writes a longer look of the event actor; the word order was not read | 0x100b1150 | Stepped over | kuluu-next-dwfc.3.32 |
| 0xB6 cases 8, 9, 3, 5, 7, 0x0C | 22, 10, 8, 1, 1, 2 | Main, sub, head, hands and feet word; 0x0C sets another actor kind | 0x100b1150 | Stepped over | kuluu-next-dwfc.3.32 |
| 0x75 case 1 | 278 of 1038 | Holds the script while an interior loads, so the fade-in starts after the load | 0x100b8660, 0x1018d030 | Passes at once | kuluu-next-dwfc.3.39 |
| 0x7A case 2, case 3 | 50, 5 | One actor's script acts as another actor, then as itself again | 0x100b3a50 | Stepped over | kuluu-next-dwfc.3.37 |
| 0xD4 case 4, case 5 | 13, 13 | Gives a menu row an item with item data; the item card shows it | 0x100b2280, 0x1013faa0 | Row kept, no card | kuluu-next-dwfc.3.38 |
| 0x60 case 2 | 29 | Starts a zone routine by its key, through the call that 0x2D uses | 0x100b73f0 | Fixed, uncompiled | kuluu-next-dwfc.3.35 |
| 0xCC case 0x20 | 15 | Opens (nonzero) or closes (zero) a window that is not identified | 0x100b9d90 | Stepped over | kuluu-next-dwfc.3.34 |
| 0x9D case 8 | 10 | Compares a work string with 16 inline bytes and branches | 0x100ba190 | Fixed, uncompiled | kuluu-next-dwfc.3.36 |

### The borrowed actor of 0x7A cases 2 and 3

- Case 2 names a target. The event entity and the work values of the script become those of the target.
- The target must be loaded and must have event data. Until then the script yields and runs the case again.
- Case 3 gives the script its own identity back. The state lasts from one request to the next.
- The request slots and the program counter stay with the script's own actor.
- In most uses a helper actor takes over the player at the event start. Its later requests then walk and turn the player.
- 10 events send such requests: zone 50 events 3110, 3111, 3131, 3220, 5071, 889 and 890, zone 51 events 16 and 19, and zone 241 event 838.
- In zone 241 event 838 the script takes over five dolls in turn and gives each one a look (0xB6 case 0x0B).
- Example: zone 51 `!cs 16`. The player walks about 2.3 yalms at the first fade-in (offset 604). In Kuluu the helper walks and the player stands still.

### The item rows of 0xD4 cases 4 and 5

- Operands: row slot, item id, then three 32-bit words of item data. Case 3 has the item id only.
- With the cursor on the row, the item card opens with this data. A first half-word of 0xFFFF means no data.
- Case 5 gives the card the value 2, and case 4 gives 0. The effect of the value was not read.
- Example: zone 230 `!cs 3530` with parameter 3 = 4. Parameter 1 is the item and parameters 4 to 6 are the data (offset 17803).

### The interior wait of 0x75 case 1

- Case 0 starts the load of an interior. Case 1 yields until no load runs.
- In 278 events a fade-in follows a new interior after at most 15 frames of script waits. In 227 of them the script has no wait.
- Kuluu starts the fade-in at once and loads the interior in the background. A slow load shows the place without its interior.
- The load time in Kuluu was not measured, so the visible part is open.
- Examples: zone 230 `!cs 523` (interior 332, offsets 4 to 20) and `!cs 75` (interior 329 to 360, offsets 20775 to 20825).

### The look words of 0xB6

Case 1 writes the race. Case n from 2 to 0x0A writes look word n - 2: face, head, body, hands, legs, feet, main, sub, ranged.
The word order comes from the whole-look case 0x0B. A word that changes also marks its slot for a model update.

### The string compare of 0x9D case 8

The low four bits of the mode byte select the test. Mode 0 runs on when the strings are equal, mode 1 when they differ.
Every other mode jumps. The compare stops at the first zero byte.

## Rule: cases with no visible effect found

| Case | Events | Reference effect | Handler |
|---|---|---|---|
| 0x2F | 4975 | Pauses the event script of a named actor (bit 19 of +0x120) | 0x100b35e0, 0x1008e9a0 |
| 0x94 | 4029 | Exempts a named actor from the visibility tests (bit 17 of +0x12C) | 0x100b9cb0, 0x100c63d0, 0x100ac5a0, 0x100cbde0 |
| 0xAB case 0x11 | 1118 | Deletes every actor model but the player's on the first frame after the event; the normal actor pass builds them again | 0x100bac90, 0x10095900, 0x10092900 |
| 0x5F case 1, case 0 | 18, 15 | Refuses or allows routines that the server starts on the event actor (bit 29 of +0x124) | 0x100b72c0, 0x1009dee0 |
| 0x7A case 5 | 13 | Drops the pending request that case 4 stored on a named actor | 0x100b3a50, 0x100b3820 |
| 0xAB case 3, case 4 | 310, 291 | Sets or clears the bit that blocks later status writes; excluded earlier on kuluu-next-dwfc.8.5 | 0x100bac90 |
| 0xD3 | 94 | Blends out the current motions of an actor; its scorecard row is matched | 0x100b7140 |
| 0x84 | 84 | Asks for a model rebuild; its flag row is matched | 0x100b9100 |
| 0x59 case 6 | 29 | Ends the update when the actor model reports a running motion, then steps past in any case | 0x100b6a60 |
| 0x9E | 4 | Writes a word that no reached code reads | 0x100ba8a0 |
| 0x04, 0x6D | 1, 0 | None | 0x100b0120, 0x100b7850 |

### 0x2F: script pause

- The only read is in the actor frame step 0x1008e9a0. A set bit skips all 16 request slots of that actor's script until another actor clears the bit.
- The bit does not change drawing, shadow, name, collision, targeting, turning or sound. The event start clears it.
- Kuluu stores the bit and does not pause the script. This is a hidden difference.
- 23 events pause an actor whose requested script has a loop. In each one the actor is hidden, its requests are cancelled, or a fade ends the event.
- No installed event was found where a player can see or hear the difference.

### 0x94: no visibility tests

- The bit gives an actor the treatment of the player's own model. It changes drawing only, and it stays after the event.
- A set bit skips the view-box test, the draw range test and the occlusion test. The model also sorts as the nearest one.
- The draw range is the zone far distance times the actor distance scale. It is measured as depth from the view camera.
- This answers the open point of `docs/event-distant-participant-actors-20261225.json`. A participant without the bit is not drawn past the range.
- Kuluu exempts all participants from the distance test and has no occlusion test, so the marked actors are drawn too.
- 44 events name an actor that is not a participant. Only zone 179 event 14 names one that is far away, and that actor is hidden.
- Kuluu can draw a distant participant that has no 0x94. No event was searched for that opposite case.

### 0xAB case 0x11: model release

- The operand is 0 in all 1104 places. The value is not used; any value but -1 is a request.
- One model class can be exempt through a flag at +0x778. The class was not identified.
- The same pass starts to build the models again, with a limit per frame. So the idle motion of each actor starts again at the event end.
- Kuluu keeps the models. If an actor is missing for some frames in the reference, that is a visible difference.

### 0x5F cases 0 and 1 and 0x7A case 5

- 0x5F case 1 has an effect only if the server starts a routine on that actor during the event. The event start and end clear the bit.
- Kuluu does not keep this bit. The difference shows only with such a server packet.
- 0x7A case 5: the installed pending requests drop themselves first, or the script has already run the same request. No visible difference was found.
  Kuluu steps over the case, so in zone 245 event 10126 the pending request also runs after the event.

0x85 (0 events), 0xAF (0) and 0xBE (0) are stepped over and no installed event reaches them.

## Unknowns

- 0xAB case 0x11: whether actors are missing for some frames after the event end. A frame capture of the reference at the event end can show it.
- 0x75 case 1: the interior load time in Kuluu.
- 0xD4 case 5: the effect of the value 2 on the item card.
- 0xB6 case 0x11 (76 events) passes a value to the model at 0x1008a750. Cases 0x14 (18) and 0x15 (20) write bit 4 of +0x128 of a named actor.
  Case 0x10 (8) yields until the player actor is ready.
- 0xAB cases 5 and 6 (9 and 9) write bit 3 of +0x120, which stops the status motion change at 0x1008c6c0.
- 0xAB cases 0x0F and 0x10 (7 and 9), 0x12 (9), 0x1B and 0x1C (3 and 1), 1 and 2 (3 and 3), 0x0D (2): written state is known, effect is not.
- 0xB4 cases 2, 3, 0x0D and 0x0E (3, 3, 2 and 2),
  0x9D case 0x0C (4), 0xB7 case 2 (2), 0x74 (2) and 0x59 case 8 (1): Kuluu steps over them and their handlers were not read to the end.
- Which steps the two percentages of 0x59 drive, and what the draw fade factor depends on.
