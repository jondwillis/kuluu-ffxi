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
| 0x75 case 1 | 278 of 1038 | Holds the script while an interior loads, so the fade-in starts after the load | 0x100b8660, 0x1018d030 | Passes at once; a film shows the same first frame | kuluu-next-dwfc.3.39 |
| 0xA4 | 389 | Holds the draw fade factor of the event actor at 1.0 (bit 26 of +0x12C, read at 0x100c63d0) | 0x100ba8d0 | Fixed, uncompiled | kuluu-next-dwfc.3.29 |
| 0x61 | 187 | Operand 0 stops the footstep routine of the event actor: sounds, footmarks and water rings (bit 0 of +0x128, read at 0x100d4bc0) | 0x100b74e0 | Fixed, uncompiled | kuluu-next-dwfc.3.30 |
| 0xB6 case 0x0A | 130 | Writes the ranged look word of the event actor | 0x100b1150 | Fixed, uncompiled | kuluu-next-dwfc.3.32 |
| 0x46 case 2 | 104 | Gives the script 1 while the camera follows the player, else 0 (byte 0x10352220) | 0x100b6440 | Fixed, uncompiled | kuluu-next-dwfc.3.33 |
| 0x59 case 1, case 0 | 102, 10 | Percent of the usual body turn rate, at +0xDC, read at 0x100c63d0 | 0x100b6a60 | Fixed, uncompiled | kuluu-next-dwfc.3.31 |
| 0xAB case 8, case 7 | 65, 58 | Sets or clears bit 1 of +0x128, which lifts the idle-motion test of the footstep routine | 0x100bac90 | Fixed, uncompiled | kuluu-next-dwfc.3.30 |
| 0x59 case 3, case 2 | 53, 8 | Percent of the usual head look rate, at +0xE0, read at 0x100d5b10 | 0x100b6a60 | Fixed, uncompiled | kuluu-next-dwfc.3.31 |
| 0xB6 case 0x0E | 47 | The chocobo look of case 0x0D, with a legs word | 0x100b1150 | Fixed, uncompiled | kuluu-next-dwfc.3.32 |
| 0xB6 cases 8, 9, 3, 5, 7 | 22, 10, 8, 1, 1 | Main, sub, head, hands and feet word | 0x100b1150 | Fixed, uncompiled | kuluu-next-dwfc.3.32 |
| 0xB6 case 0x0C | 2 | Gives the event actor the look that a spawn with model kind 6 carries | 0x100b1150, 0x1009cda2 | Fixed, uncompiled | kuluu-next-dwfc.3.58 |
| 0xB6 cases 0x14 and 0x15 | 18, 20 | Accepts or refuses a named actor as a target | 0x100b1150, 0x10083430 | Fixed, uncompiled | kuluu-next-dwfc.3.58 |
| 0xB6 case 0x11 | 76 | Gives a furnishing prop another model | 0x100b1150, 0x100c4380 | Fixed, uncompiled | kuluu-next-dwfc.3.40 |
| 0x7A case 2, case 3 | 50, 5 | One actor's script acts as another actor, then as itself again | 0x100b3a50 | Fixed, uncompiled | kuluu-next-dwfc.3.37 |
| 0xD4 case 4, case 5 | 13, 13 | Gives a menu row an item with item data; the item card shows it | 0x100b2280, 0x1013faa0 | Fixed, uncompiled | kuluu-next-dwfc.3.38 |
| 0x60 case 2 | 29 | Starts a zone routine by its key, through the call that 0x2D uses | 0x100b73f0 | Fixed, uncompiled | kuluu-next-dwfc.3.35 |
| 0xCC case 0x20 | 15 | Shows the page of a key item in the Key Items window, or closes it (zero) | 0x100b9d90, 0x1022bc50 | Fixed, uncompiled | kuluu-next-dwfc.3.34 |
| 0x9D case 8 | 10 | Compares a work string with 16 inline bytes and branches | 0x100ba190 | Fixed, uncompiled | kuluu-next-dwfc.3.36 |
| 0x9D case 0x0C | 4 | Registers an operand table, with a bound for the table index | 0x100ba190 | Fixed, uncompiled | kuluu-next-dwfc.3.27 |
| 0xB4 cases 2, 3 | 3 | Shows a name and a gauge in the target window, or closes it | 0x100b0a00, 0x10151770 | Fixed, uncompiled | kuluu-next-dwfc.3.27 |
| 0xAB cases 0x1B, 0x1C | 3, 1 | Holds or frees the light area of a named actor (bit 19 of +0x13C) | 0x100bac90, 0x100a4ed0 | Fixed, uncompiled | kuluu-next-dwfc.3.27 |
| 0xAE case 7, case 8 | 1, 1 | Names the light area of an actor, or gives the floor area back (+0x20C) | 0x100bb620, 0x100a4ed0 | Fixed, uncompiled | kuluu-next-dwfc.3.27 |
| 0xAB case 0x12 | 9 | Lets the fishing sequence of the own player run in the event (bit 24 of +0x128) | 0x100bac90, 0x100883e0 | Steps over | kuluu-next-dwfc.3.27 |
| 0xB7 case 2 | 1 | Gives a script the server id of an actor, or 0 | 0x100afee0 | Steps over | kuluu-next-dwfc.3.27 |

### The key item page of 0xCC case 0x20

- The window object at 0x1066838c is the menu `evitem`: the Key Items window. Its other two modes are the pages of Currencies.
- The operand is a key item id. 0x1022bc50 opens the window with that id and marks it as opened by an event (byte +0x89).
- State 3 of 0x1022bec0 draws the page: picture, name and description. It is the page that Examine shows. The id comes from the
  operand, not from the list, so the player does not need to hold the key item.
- While the mark is set, Enter and Escape do nothing in state 3 (0x1022c0b0). The window also gets bit 0 of +0x34.
  0x1015fdb0, which finds a window to close, passes over such a window.
- Zero closes it through 0x1022bce0. The event end calls the same function (0x100ae926).
- Two scripts have a fixed id: event 5227 of zone 257 shows 2842 (Weathered haverton hat) and event 5212 shows 2614 (Imprint device S).
  The other scripts take the id from a work value. Most show a message, wait for it, and close the page.
- Not read: whether the page stays while 0x67 hides the HUD. Kuluu keeps it, as it keeps the message window.

### The draw fade factor that 0xA4 holds

The actor frame 0x100c63d0 gets the factor from 0x100cd040, stores it at model +0x664, and then writes 1.0 over it while the bit is set.
0x100cd040 builds the factor in this order:

1. The alpha byte of the actor colour (model +0x663) divided by 128. 0x6C TRANSPAR writes this byte through 0x100b7630.
   The routine colour stages write the same colour word.
2. The near-camera fade, by the horizontal distance from the eye: 0 at 0.2 yalms and 1 at 0.5 yalms.
   A large model has a wider range. The fade needs the eye to be at most the far distance above the axis point.
3. 0 while model byte +0x8AC bit 0 is set. What sets it was not read.
4. In first person, 0 for one record that the record of the camera actor names at +0x2A2.
5. For a record with a flag of +0x1D0 other than bits 5 to 7, while the own player is in status 6, 0x26 to 0x2B, 0x32 to 0x35
   or 0x38 to 0x3E: 0 within 1 yalm of the player and 1 from 2.5 yalms.
6. 0.5 while +0x130 bit 18 is set.
7. At most 1.0.

So a player sees a difference in these cases only: the script or a routine set a colour alpha below 0x80,
or the camera stands within about 0.5 yalms of the actor axis. At any other time the factor is 1 without the bit.
The draw 0x100cbde0 multiplies the factor by the new-model and zone-in ramp at +0x59C, which 0xA4 does not touch.
It takes the RGB bytes of the colour apart from the factor, so a tint stays.

Consequence: a 0x6C fade to 0 on an actor that holds 0xA4 leaves the actor visible.
Zone 238 event 884 does this. Actors 0x10EE0FF and 0x10EE100 set 0xA4 in their own entries.
The main script then fades both to 0 in one frame, and brings both back to 128 later.
No trial has checked this reading.

### Steps under 0x61 and 0xAB cases 7 and 8

The actor frame calls the footstep routine 0x100d4bc0 for statuses 0, 1, 4, 0x1C and 0x1F.
Bit 0 of +0x128 is set at actor creation, and event end sets it again.
While 0x61 holds it clear, the routine returns before any work:
no step sound, footmark or ground effect, and a water ring neither starts nor stops.
The stored foot heights also stay as they were.

With bit 0 set, a foot that lands makes a step only if the current motion (+0x7D8) is not the idle motion (+0x7C8).
Bit 1 of +0x128 lifts that test, so an actor also steps in its idle motion.
Movement type 3 and two other counters lift it too.
0xAB case 8 sets bit 1 and case 7 clears it. Event end leaves it; actor creation clears it.

Zone 26 event 569 clears bit 0 on actor 0x101A00D before it walks.
Zone 235 event 434 sets bit 1 on actor 0x10EB097, which then plays one scheduled motion three times while it stands.
No trial has checked this reading. An event NPC leaves footmarks as a player does (effects-footmark-lifetime.md).

### The borrowed actor of 0x7A cases 2 and 3

- Case 2 names a target. The event entity and the work values of the script become those of the target.
- The target must be loaded and must have event data. Until then the script yields and runs the case again.
  The case has no limit on the number of tries.
- Case 3 gives the script its own identity back. The state lasts from one request to the next.
- Both cases yield, also when they advance.
- Every opcode handler reads the borrowed identity (+0x02, +0x08) and work values (+0x260).
  A search of 0x100ae000 to 0x100bd000 found only case 3 as a reader of the own identity (+0x00, +0x04, +0x25C).
  A request to the event entity thus goes to the borrowed actor.
- The request slots, the program counter and the return stack of 0x1A stay with the script's own actor.
- The script object sets the identity at its creation (0x100bd1a0) and restores it at its removal (0x100bd5f0), so the event end drops a borrow.
- In most uses a helper actor takes over the player at the event start. Its later requests then walk and turn the player.
- 10 events send such requests: zone 50 events 3110, 3111, 3131, 3220, 5071, 889 and 890, zone 51 events 16 and 19, and zone 241 event 838.
- In zone 241 event 838 the script takes over five dolls in turn and gives each one a look (0xB6 case 0x0B).
- Example: zone 51 `!cs 16`. The player walks about 2.3 yalms at the first fade-in (offset 604). Without the borrow the helper walks and the player stands still.
- Zone 50 events 889 and 890 also borrow the player to read the player's race (0x7F07) and branch on it.
- Events 3111, 3220, 5071, 889 and 890 read no event parameter. Events 3110, 3131, 16 and 19 read one or two, and 0 is a valid value.
  Zone 241 event 838 needs its parameters.

### The item rows of 0xD4 cases 4 and 5

- Operands: row slot, item id, then three 32-bit words of item data. Case 3 has the item id only.
- With the cursor on the row, the item card opens with this data. A first half-word of 0xFFFF means no data.
- Case 5 gives the card the value 2, and case 4 gives 0. The value selects the first page that shows.
  With 2, the card opens once at its page of augment lines, if it has one (0x1013ded0, 0x1013de90). With 0 it opens at page 1.
- The page key of the held-item card turns this card too, while the query has the keys (0x1013dfa0, action 0x18).
  "The page key of the item card" below gives its keys.
- The card opens anew for another item or for other item data (0x1013fad0). Each row holds its own data.
  Two rows with one item and no data thus keep the page. A row without an item, an answer and a cancel reset it (0x100b2940).
- Example: zone 230 `!cs 3530` with parameter 3 = 4. Parameter 1 is the item and parameters 4 to 6 are the data (offset 17803).

### The interior wait of 0x75 case 1

- Case 0 starts the load of an interior. Case 1 yields until no load runs.
- In 278 events a fade-in follows a new interior after at most 15 frames of script waits. In 227 of them the script has no wait.
- Kuluu starts the fade-in at once and loads the interior in the background. A slow load shows the place without its interior.
- A film of `!cs 75` on 2026-12-30 shows the interior from the first visible frame in both clients.
  So Kuluu has no wait. Branch commit db9984749 holds one, for the case that a slow host shows a missing interior.
- Examples: zone 230 `!cs 523` (interior 332, offsets 4 to 20) and `!cs 75` (interior 329 to 360, offsets 20775 to 20825).

### The look words of 0xB6

Case 1 writes the race. Case n from 2 to 0x0A writes look word n - 2: face, head, body, hands, legs, feet, main, sub, ranged.
The word order comes from the whole-look case 0x0B. A word that changes also marks its slot for a model update.
Each of these cases asks for the same model update as case 0. The operand is a model number without its slot bits.

- An actor drawn with an NPC model shows only the model word, so an equipment word changes nothing there.
- The ranged model stays hidden until a ranged or instrument routine shows it. Case 0x0A is thus a weak visual witness.
- Case 0x0E takes, from +2: a variant, the colour, then body, head, feet, hands and legs. Case 0x0D is the same without legs.
- Case 0x11 acts only when the actor has the model class at 0x10331684. Its type name is `XiFurnitureActor`.
  An actor of kind 5 (look size 4 on the wire) gets this class at 0x1008f740. Lifts (kind 4) and doors (kind 3) do not.
  Animation 55 selects the furnishing files, and any other animation selects a ship file from base 31004.
- The operand is a furnishing model number, through the same file map (0x101ce3d0) as the server's word with animation 55.
  The case releases the drawn model and builds the new one in place. It does not change the server's word at +0xF8.
- No event-end write was found. A look packet (0x1009b550) asks for a rebuild only when its word differs from +0xF8.
  The event's model thus stays until the server names another word or the actor goes.
- All 76 uses are furnishing props: zone 245 event 20089 (64, with the shared resets to 0) and the Mog Garden pots of zone 280 (12).
  In zone 280 event 1000 parameter 0 gives a pot its state (bits 0 and 1) and its model (bits 2 to 17).
- The prop must come from the server. Its row has look size 4 and animation 55, and most rows are hidden outside events.
  The local server keeps these rows in its zone data files, not in its SQL table. No event opcode makes a prop.
  In zone 245 the server ids are one higher than the event blocks: 17781030 is a dressed NPC there, so case 0x11 skips it.

### Where an event stands a furnishing prop

All of this is a static read, except the height rule, which event 20089 also shows in pictures.

- Opcode 0x37 (0x100b5dd0) writes the event position (+0x140) and the y angle (+0x154) of an actor of any class.
  It then puts the height on the floor below. Bits 20 and 21 of +0x120 and bit 14 of +0x128 each stop that step.
  In event 20089 the props without a stop bit stand on the floor, and the latched wall pictures keep their authored height.
- Opcode 0xD8 (0x100bc060) writes the x, y and z angles of the same event rotation (+0x150). Its sub 2 replaces the heading.
  A later 0x37 replaces the y angle again and keeps the x and z angles.
- While the actor takes part in the event, 0x1008f740 copies the event position and all three angles to the drawn actor.
- The furnishing draw (0x100c4b50) turns the model about z, then y, then x, and then moves it. Its scale is 1.
- The model bind (0x100c4410) starts the auto-run generators of the model file, as for a Mog House furnishing.
- 0x4E shows a prop. At the event end, a prop that the server hides goes away again.
- A scan of the zone event files, without overlays, finds 21 event entries that place such a prop. The largest is zone 245 event 20089.
  The others are in zones 13, 79, 105, 111, 112, 172, 173, 208, 233, 239, 243, 274, 280 and 291.
- The drawn position never eases. Each update copies the actor position to the model as it is (0x100a57f0, 0x100c47f0).
- A prop also turns at once. Only a model file with a mesh named `fune` or `_fun` eases its angles (0x100c4410).
  Such a ship closes 1/8 of the angle that is left on each frame tick. Its first angles, and those of a new path, apply at once.
- The draw asks for the light and the fog of area 0, which is the zone's own record, on each frame (0x100c4c20, 0x10185a90).
  A prop or a ship thus takes no light area from its floor, and a move changes nothing. A paired picture of this is still open.
  Only a furnishing in a Mog House takes a lamp ([Lights of each class of draw](world-render-light-by-draw-class.md)).

### Where an event stands a ship

A ship has the same actor class as a furnishing prop, and the rules above hold for it. One more rule applies.

- The path stages 0x26 and 0x27 of a ship's sequence make a path task (0x1005e890). It claims bit 0 of +0x88 while it lives.
- While the bit is set, the actor update starts from the last drawn position and angles (0x100a57f0).
  It does not read the actor position, so the place and turn of an event change nothing on screen.
- The task ends with its stage and clears the bit (0x1005f2c0). From then on the ship stands at the event pose.
  An actor outside the event takes the server pose instead. All of this is a static read.
- A path stage without flag 2 writes no angles (0x1005e9c0), so the ship keeps the last drawn ones. At a berth that is the server heading.
- Files that place a ship: zone 2 event 10, zone 31 event 32000, zone 32 events 0 and 2, and zone 246 events 10010 to 10013.
  Entries without an event id do so in zones 31 and 32.

#### Where a ship stands after its path

Outside an event the ship goes from the path end to the server place and heading in one update. It does not wait there.

- Recorded: at the Mhaura and Port Jeuno berths the reference rests at the server heading, 4.5 to 7.5 degrees from the end of the path
  ([record](../transport-spline-paired-observations-survey-8d0c-w11-20261207.json), `rest-yaw`).
  Before an arrival it rests at the server place (-391, -205), and not at the end of the last departure (403, -202) (`parked-pose`).
- A docked ship does not jump. The server moves its place to the dock 0 to 20 s into the arrival, and the path ends after 25 s or more.
  The recorded path ends are at most 0.3 yalms from the dock.
- A departed ship does not jump in view. Each departure path ends with the sequence or 1 s before it, at 30 to 53 s.
  LSB hides the ship some seconds earlier, at 29 to 49 s. The barge has no hide: its place goes to height 100, under the land, before its path ends.
- The barge returns to service with two paths and 15 s between them. In that time it stands at the dock, which is its server place.
- Kuluu (`pose_transports`), built, not compiled: the same, with two additions. It draws a hidden ship until its sequence ends
  ([record](../manaclipper-departure-camera-paired-implement-084c-w376-20261225.json)), so that ship stays at the path end.
  And it takes two path stages with at most two frames between them as one path. Only file 31018 has such a pair.
- The path times were read from files 31004 to 31021, and the server times from the zone data of LSB.

- Cases 0x12 and 0x13 clear and set bit 4 of +0x128 of the event actor. Cases 0x14 and 0x15 do so for a named actor.
  Entity updates write the same bit. 0x100cbde0 (model draw) and 0x10083430 (a target filter) read it through 0x10084580.
  0x10159330 skips an actor with the bit when it looks for an actor by its owner word.

### The server status of an actor

The status byte of s2c `0x00E` is the low byte of the word at offset 0x20. Bit 1 goes to bit 14 of +0x120, and bit 2 to bit 18.
Outside an event the visibility step (0x1008e4d0) reads both. This is a static read.

| Status | Bits | A body (look sizes 0, 1, 5 and later) | A door, lift or ship (look sizes 2, 3, 4) |
| --- | --- | --- | --- |
| 0, 1 | none | Drawn | Drawn |
| 4, 5 | 18 | No model | Drawn |
| 7 | 14, 18 | No model | Hidden by the hide byte of its model |

- Either bit sets hide bit 23 of +0x120. The actor pass (0x10095900) then frees the model of a body (0x10092900).
  The same bit hides an alter ego ([record](trust-hidden-alter-ego-effects.md)).
- The actor pass builds a door, lift or ship without a look at bit 23 (0x10096200). Only bits 14 and 15 reach the hide byte
  of the model (0x10085a50), so bit 18 alone leaves the model on screen.
- An actor that takes part in the running event is exempt (0x100961d0 and the step itself). Only bit 17 hides it.
- The Compass (0x102219c0) asks 0x10098210, which rejects bits 14, 15 and 18 and each door, lift and ship. So status 4, 5 and 7 have no dot.
- A live reading of 2026-12-28 found no target at status 4, 5 and 7.
- Kuluu: `Entity::hidden_unless_shown`, built, not compiled. Kuluu draws an actor in an event only on a show cue,
  and not each actor that takes part. LSB sends NPCs only at status 0 and 1.

### Which actors 0x4E hides

Opcode 0x4E writes bit 17 of +0x120 of a named actor (0x100b3580, 0x1008e4b0). The visibility step 0x1008e4d0 reads it.

- The step reads the bit only for an actor that takes part in the running event (bit 7 of +0x120).
  For any other actor 0x4E changes nothing. Such an actor follows the server's hide bits (14, 15, 18) and the mode word alone.
- An actor takes part when its block in the event file lists the event id or 65534 (0x100bd130, 0x100bd1a0).
- 0xAC case 2 (bit 31 of +0x138) also exempts an actor from the server's hide bit 18 and from the mode word.
  Only zone 280 uses it, and every actor that it names there takes part. It needs no code.
- 139 events name an actor that takes no part, with 0x4E or 0x94. In all but 27 of them mode bit 0x10 hides that actor in any case.
- Five of the 27 hide such an actor: zone 234 event 63, zone 238 event 849, zone 240 event 305, zone 242 events 257 and 362.
  Kuluu hid it. Now the session drops the cue (`kuluu-session/src/event_dialog/hide_targets.rs`), uncompiled.
- The other 22 only show such an actor. Kuluu then drew it although the server keeps it hidden.
- Actor 0x102407A of zone 36 event 14 is Altana. Her block has the id 65534, so she takes part in each event of the zone.
  Kuluu reads that id too, so 0x4E and the mode word act on her as in the reference. No difference was found.

### The two rates of 0x59

- Cases 0 and 1 set the body turn rate. In each 1/60 s step the drawn body closes a share of the angle to its heading.
  The share is 1/8, or percent / 800 while an event runs. It applies to a standing turn and to the turn to the walk direction.
- Cases 2 and 3 set the head look rate. The look-at blend opens and closes by 0.04 for each pose update, times percent / 100.
- Cases 0 and 2 act on the event actor, and cases 1 and 3 on a named actor.
- Both are 100 at spawn and at the event end. A value of 0 keeps the usual rate.
- Kuluu faces the walk direction and turns the player in an event at once, so the body rate changes nothing there.

### The camera state of 0x46

- The byte 0x10352220 is 1 in the image. Cases 0 and 3 set it, as the zone entry 0x10094190 does. Case 1 clears it.
  0x1019da10 also clears it, and 0x101d6360 writes both values. No event-end pass was found that writes it.
- Case 2 only reads it. All cases need the player actor.
- The scripts read it before a case 0, and run case 0 only on 0: zone 6 event 32000, zone 182 event 1600, zone 222 event 0.
  Case 0 also seats the camera behind the player, so a wrong 0 moves a camera that the player had turned.

### The target window of 0xB4 cases 2 and 3

- Case 2 takes a work string and a percent. The window is `targetwi`, the target window. A percent outside 0 to 100 changes nothing.
- The window then draws the string in white and the gauge at that percent (0x10151770). It draws nothing of the selected target:
  no icon, no lock mark, no second name. A second case 2 replaces both values in the open window.
- While the event owns the window, a new selection does not change it (0x1015a690). Case 3 closes it.
- The three events are the chocobo raising trainers: zone 230 event 823, zone 234 event 509 and zone 241 event 742.
  The script opens the window before the menu "What will you do?". The menu lists the care actions, and they use the energy of the chocobo.
  The percent is work word 0x1003, and the name is string slot 0.
- Kuluu showed no window. Not read: whether the window stays while 0x67 hides the HUD. In Kuluu it hides with the HUD.

### The operand tables of 0x9D case 0x0C

- Case 0x0C is case 2 with a bound at +6. A table index at or over the bound becomes 0. A bound of 0 sets no limit.
- Zone 230 event 3610, zone 235 event 669 and zone 241 event 976 are the Deeds of Heroism exchange. Zone 249 event 390 is the fourth.
- They register their tables with case 0x0C, and read them with case 0x0D. Kuluu stepped over the registration, so each read left its word as it was.

### The light area of an actor

- An actor takes the light of the area of its floor: the id at model +0x5E4, which the floor step 0x100a4ed0 writes.
  The draw step looks up the weather records of that id (0x1018cf70).
- 0xAE case 7 names another id at +0x20C. The floor step then writes that id. Case 8 clears it.
- Bit 19 of +0x13C stops the write, so the actor keeps the id that it has on any floor.
  0xAB case 0x19 sets the bit and case 0x1A clears it for the event actor. No event uses those two. Cases 0x1B and 0x1C do so for a named actor.
- The event end clears the bit and the named id (0x100ae3f0).
- Zone 72 event 124 holds seven actors, the player among them, just before it places them. Zone 36 events 14 and 17 hold three each.
  Zone 290 event 100 is the only user of 0xAE cases 7 and 8.
- Difference left: a standing actor of the reference takes a named area at its next floor step, up to 120 frames later. Kuluu takes it at once.

### The fishing sequence of 0xAB case 0x12

- The step 0x100883e0 moves the own player through cast, wait and reel, and starts the fishing motions `fsh0` to `fsh9`.
  It runs only for a player with fishing state from the server, or with bit 24 of +0x128. The end of the sequence clears the bit.
- Zone 48 events 5 to 13 set the bit. Event 5 does so in its first instructions.
- Kuluu steps over the case. What the player sees there was not observed, so nothing is built.

### The server id of 0xB7 case 2

- The case writes the server id of the actor at +4 to the work word at +2, or 0 when the actor is not loaded.
- Overlay 1003 event 10 reads the ids of party members 1 and 2 this way. It compares each one with a list and keeps a bit for each match.
- Kuluu leaves the word as it was. Its event VM holds no ids of party members.

### The string compare of 0x9D case 8

The low four bits of the mode byte select the test. Mode 0 runs on when the strings are equal, mode 1 when they differ.
Every other mode jumps. The compare stops at the first zero byte.

## Rule: cases with no visible effect found

| Case | Events | Reference effect | Handler |
|---|---|---|---|
| 0x2F | 4975 | Pauses the event script of a named actor (bit 19 of +0x120) | 0x100b35e0, 0x1008e9a0 |
| 0x94 | 4029 | Exempts a named actor from the visibility tests (bit 17 of +0x12C) | 0x100b9cb0, 0x100c63d0, 0x100ac5a0, 0x100cbde0 |
| 0xAB case 0x11 | 1118 | Rebuilds every actor model but the player's on the first frame after the event, so each one fades in. Fixed, uncompiled | 0x100bac90, 0x10095900, 0x10092900 |
| 0x5F case 1, case 0 | 18, 15 | Refuses or allows routines that the server starts on the event actor (bit 29 of +0x124) | 0x100b72c0, 0x1009dee0 |
| 0x7A case 5 | 13 | Drops the pending request that case 4 stored on a named actor | 0x100b3a50, 0x100b3820 |
| 0xAB case 3, case 4 | 310, 291 | Sets or clears the bit that blocks later status writes; excluded earlier on kuluu-next-dwfc.8.5 | 0x100bac90 |
| 0xD3 | 94 | Blends out the current motions of an actor; its scorecard row is matched | 0x100b7140 |
| 0x84 | 84 | Asks for a model rebuild; its flag row is matched | 0x100b9100 |
| 0x59 case 6 | 29 | Ends the update when the actor model reports a running motion, then steps past in any case | 0x100b6a60 |
| 0x9E | 4 | Writes a word that no reached code reads | 0x100ba8a0 |
| 0x74 | 2 | Refuses or allows two-actor routines (packet handler 0x1009d9d0) that the server starts on the event actor (bit 31 of +0x124) | 0x100b7490 |
| 0xB4 case 0x0D, case 0x0E | 2, 2 | Stops or frees the motion of a voyage scene (0x1047ce3c). Other zones have no route | 0x100b0a00, 0x1017a100 |
| 0xAB case 1, case 2 | 3, 3 | Stops or allows status writes from entity updates to the event actor (bit 1 of +0x120) | 0x100bac90, 0x10099ae0, 0x1009b550, 0x1009d0f0 |
| 0xAB case 5, case 6 | 9, 9 | Stops or allows the motion of a new status (bit 3 of +0x120) | 0x100bac90, 0x1008c6c0 |
| 0xAB case 0x0F, case 0x10 | 7, 9 | On, an actor outside the event takes a server position without the floor search (0x1048aab0) | 0x100bac90, 0x10099ae0 |
| 0xAB case 0x0D | 2 | Stops the self-starting generators of the event actor's model (bit 1 of +0x130) | 0x100bac90, 0x10085060 |
| 0x59 case 8 | 1 | Gives a named actor its usual light set again (model +0xA8) after a routine changed it | 0x100b6a60, 0x10082370, 0x1018a270 |
| 0x04, 0x6D | 1, 0 | None | 0x100b0120, 0x100b7850 |

### The page key of the item card

- The held-item card and the Records of Eminence detail read action 0x18 as a new press (0x1013dfa0, 0x10233cc0). A held key turns one page.
- Action 0x18 is the row `Open Main Menu` of Key Assignment (table 0x1037b358, read at 0x1019e570). So a new menu key is a new page key too.
- The table 0x1036e6e8 gives it `-` with Ctrl or Alt, and Numpad - without both. A pad button turns the page as well.
- Trials of the main menu show bare `-` at the Compact sizes and no bare `-` at Full (docs/key-assignment-commands-chords-observations-20261223.json).
- Kuluu took Numpad - alone, and at the Compact sizes it had no page key. Now the card takes every key of the menu action, uncompiled.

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
- An actor without the bit follows the rule of the next section.

### A distant participant without 0x94

- Taking part in an event gives no exemption. Each actor but the own player and those with the 0x94 bit has the same range test.
- The test compares the depth of the actor along the view axis with the draw range: 0x100ac5a0 and the actor frame at 0x100c7d2b.
  0x1018cec0 gives the range: the far distance of the zone's weather record times the actor factor, with a floor for each zone.
- The player's place takes no part in the test. Distance across the view axis does not count.
- So a staged actor draws when the event camera is near it, and it does not draw in a shot from more than the range away.
- 83 events without a scene map place the player and another actor more than 100 yalms apart, at literal 0xBA places.
  In 27 of them at least one such actor has no 0x94: for example zone 50 event 872, and zone 96 events 101 and 111.
- Kuluu drew every participant at any distance, and it measured other actors from the player. A door beside a distant event camera was thus missing.
  Now Kuluu uses the rule above for every actor (`cull_entities_by_distance`), uncompiled.
- Difference left: Kuluu keeps other player characters at any depth.

### 0xAB case 0x11: model release

- The operand is 0 in all 1104 places. The value is not used; any value but -1 is a request.
- The first frame without an event deletes the models. Furnishing and ship models keep theirs: only their constructor 0x100c4410 sets +0x778.
- The same pass builds the models again, up to 50 in a frame. The limit is a table value (0x1035bf30), or 130 in one mode.
- A new model starts its opacity ramp (+0x59C) at 0 and adds 1/16 for each frame at 30 FPS. So each actor fades in over about half a second.
  A paired job change trial measured the same ramp (docs/job-change-fade-in-trigger-paired-implement-084c-w697-20261226.json).
- In 945 of 1092 events the last screen effect before the end is a fade in (`fdi`) that starts one tick earlier. Then the actors fade in after the scene.
- In 121 events no fade in was found after the request. Some of them end in a black screen, such as one path of zone 51 event 11.
- Kuluu kept the models at full opacity. Now it restarts the arrival fade of every actor but the player at the event end (`event_model_release.rs`), uncompiled.
- Difference left: the idle motion starts again from its first frame in the reference, and it runs on in Kuluu.

### 0x95 and 0x96: the work routine in an event

Question: what ends the resident routine `@scd` of an NPC in an event, what holds it off, and when does it start again?

- An event does not stop `@scd` by itself. Its start, its end, and a talk leave the routine alone.
  Only 0x95 and 0x96 in a script of that actor change it. A guild worker beside an event, or in one, works on.
- `@scd` has one start site, 0x1008f250, which every frame of an actor can reach through 0x100845f0 and 0x100c83c0.
  It starts the routine only while the actor's form (0x10087dc0) is 3. It then also holds off the idle motion.
- The form is the one that 0x95 wrote (+0x12C bit 19 on, value in bits 20 and 21), else the one of the server (+0x124 bits 13 and 14).
- 0x95 (0x100b9c20) writes the form, and 0x96 (0x100b9c70) drops it. Both then delete the body (0x10092900), and a new one is built.
  The deletion ends every routine and motion of the old body.
- So 0x95 with a form other than 3 ends the work. The routine stays off while that form holds, also after the event if no 0x96 runs.
- 0x96 gives the server's form back. A server form of 3 starts `@scd` in the new body at once, also before the event ends.
- 0x95 with form 3 starts `@scd` on an actor that the server keeps idle.
- Every test of 0x1008f250: a body exists (+0x120 bit 9), the form is 3, and +0x128 bit 29 is on. With status 0x22 it starts neither the routine nor an idle motion.
  None of them reads event state. `@scd` is named nowhere else in the image, so no code stops it by name.

Zone 235 event 434 (`!cs 434`) is the witness:

- The puppet Valkeng (0x10EB097) has form 3 from the server. Its model 998 dances in `@scd`.
- The script of Shamarhaan (0x10EB096) requests entry 5 of the puppet at offset 0x59: 0x95 with form 0. It waits for it.
- The dance `dan0` starts at 0x6A as an ordinary event routine, and `6B idl0` ends it at 0xD9.
- Entry 6 at 0x34E is 0x96, after the text and before the last fade-in. The puppet dances in `@scd` again from there.
- The paired trace of 2027-01-01 agrees: the layers of the puppet go empty 6 s into the trace, `idl0` starts, and `dc00` does not come back.
  The trace ends before 0x34E (`artifacts/implement-2d89/s82/puppet/result.txt`).

Uses: 0x95 at 287 places and 0x96 at 179. Of the 267 uses in zone files, 126 write form 0, 48 form 1, 75 form 2 and 18 form 3.

Kuluu kept the server's form, so the dance came back every 13.8 s. Now the work routine follows the form of the event (`work_routine.rs`), uncompiled.
Difference left: Kuluu keeps the body of a standard model, so 0x95 and 0x96 neither fade the actor in again nor run its `init`.

### 0xB6 cases 0x0C, 0x12 to 0x15

- Case 0x0C writes look kind 7 and one model word. The server's model kind 6 arrives at the same two fields (0x1009cda2).
  Kuluu decodes that kind as `InitializedAppearance`, so the event look uses the same form.
- No event lists the two scripts. Requests reach them: zone 112 event 68 gives actor 0x10701B8 model 1710, and later model 52.
  Zone 235 event 441 gives actor 0x10EB09C the model in work word 0x1002, which the server sends.
- Cases 0x14 and 0x15 clear and set bit 4 of +0x128 on the actor that the operand names. Cases 0x12 and 0x13 do so on the event actor. No event uses those two.
- That bit is the untargetable flag of the server's entity update. While it is set, target selection skips the actor (0x10083430), and so does the owner search 0x10159330.
  The draw routine reads it only together with bit 27 of +0x12C. No writer of that bit was found, so no change of the picture is known.
- All uses are in zone 280 and name the Flotsam. Each script starts the marker effect `efon` with case 0x14, and `efof` with case 0x15.
  So a player can select the Flotsam only while it has something to give.
- Event end leaves the bit. The next server update of the actor writes it again.

### 0x5F cases 0 and 1 and 0x7A case 5

- 0x5F case 1 has an effect only if the server starts a routine on that actor during the event. The event start and end clear the bit.
- Kuluu does not keep this bit. The difference shows only with such a server packet.
- 0x7A case 5: the installed pending requests drop themselves first, or the script has already run the same request. No visible difference was found.
  Kuluu steps over the case, so in zone 245 event 10126 the pending request also runs after the event.

0x85 (0 events), 0xAF (0) and 0xBE (0) are stepped over and no installed event reaches them.

## Unknowns

- 0xAB case 0x11: whether actors are missing for some frames after the event end. A frame capture of the reference at the event end can show it.
- 0x75 case 1: whether a slow host shows the place without its interior in Kuluu.
- 0xB6 case 0x10 (8) yields until the player actor is ready.
- 0x74, 0xAB cases 1, 2, 5, 6, 0x0D, 0x0F and 0x10: the rule is read, but no event was checked for a visible result.
  Kuluu keeps none of these bits. 0x74 and 0xAB cases 1, 2, 0x0F and 0x10 show only with a server packet during the event.
- 0xAB case 0x0D: whether the models of zone 70 actor 0x1046032 and zone 280 actor 0x111807F have such generators.
- 0xB4 cases 0x0D and 0x0E: whether zone 51 event 11 or zone 80 event 650 loads a voyage scene.
- 0x59 case 8: which routine command sets the light set, and whether Kuluu runs it.
- 0xAB case 0x12: the picture of zone 48 event 5.
- What sets model byte +0x8AC bit 0 and +0x130 bit 18, and what the +0x1D0 flags name.
