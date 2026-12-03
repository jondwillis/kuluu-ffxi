# Chocobo Hot and Cold field flow research (2026-12-03)

Decoded statically by survey-5ef9-w32 on 2026-12-03 (Bead
`kuluu-next-f6s0.27.4.1`). No client was launched. No step below is
observed. A paired trial must run fixture `hotcold-field-jugner-901`
before any row can move.

This document extends
[chocobo-dig-zone-text-research-20261202.md](chocobo-dig-zone-text-research-20261202.md).
That document lists the zone text ids. This one names the event ids,
the params and the packets of each step.

## Sources

Game 30261102_0 (`build/game-installs/30261102_0`). File ids resolve
through `VTABLE`/`FTABLE`, and through `ROMn/VTABLEn.DAT` and
`ROMn/FTABLEn.DAT` for ROM2 and later.

| File | Path | SHA256 | Use |
| --- | --- | --- | --- |
| 5924 event, zone 104 | `ROM/20/41.DAT` | `f4038adac1fddd86f05457106b8b64b225436e9afe3b624ccad32c2443283a0b` | Marker event 901 |
| 6524 dialog, zone 104 | `ROM/24/41.DAT` | `d2027ef2b84c63e3ac2cababd2eb7a259535acc53e993de3a7a34d8beb57611d` | Lines 8646-8661 |
| 6824 NPC list, zone 104 | `ROM/26/41.DAT` | `58f16961613597e3382a739fa2db785bfdf3639c35595438f0162448e081fe61` | VCS Crate actors |
| 6054 event, zone 234 | `ROM/21/43.DAT` | `abd18df934dc22485ee31f41357e02eeda5a2ccc7834a6f873a87eaef5e17cf0` | Attendant events 546-550 |
| 6654 dialog, zone 234 | `ROM/25/43.DAT` | `61bcf27839f318fc141eea5256c0fc6bb225c8b1efa2af1a221b9c2877a11701` | Attendant lines 14403-14494 |

The other marker event DATs are listed in the zone table below.

Reference recomp: `reference/xi-on-anything` at `4cb22de`,
`generated/FFXiMain.unpacked.dll` SHA256
`5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde`.
It was read as evidence only. The opcode jump table at `0x100bc960` sends
`0x89` to `f_100b9300`, `0x8B` to `f_100b9490` and `0xA8` to
`f_100b9780`. `f_100b9780` resets a mark slot with `0x101f8da0(1, idx)`
and renames it with `0x101f8e30(1, idx, 0x103d3c84)`. The name at
`0x103d3c84` is an empty string in `.data`.

Community server scripts (LSB `73e0151926`) were read as hints only.

## Operand rules

- `0x1002`-`0x1009` are packet params p0-p7 (Work_Zone[2..9]).
- `0x1000` is the menu choice. `0x1001` is the event-end option
  (Work_Zone[1]).
- `0x8000`|i is entry i of the block reference table.
- `0x1700`+n is message param 8+n.
- `0x02` IF is `a(2) b(2) kind(1) target(2)` with an absolute target.
  Kind 0 jumps when a != b. Kind 1 jumps when a == b. The code after the
  IF runs when the stated condition holds.
- `0x89` opens the event map for the zone in its operand.
- `0x8B` sets a marker: map (offset 1), slot (3), east (5), north (7),
  and a 16-byte name (9). East and north are thousandths of a world
  unit. East is the LSB x axis and north is the LSB z axis. Proof: Arva
  in [bastok-opening-map-observations.md](bastok-opening-map-observations.md)
  has operands -40211, -8110 and LSB position x -40.211, z -8.110.
- `0xA8` with sub-op 0 or 1 resets or renames mark slot
  `getworkofs(4)` on map `getworkofs(2)`. Sub-op 0 opens and closes the
  map around the change.
- `0x45` loads an event scheduler: work id, two actors, a 4-byte key and
  a value. Actor `0x7FFFFFF8` is the event entity.
- `0x48` prints a zone dialog line. `0x23` waits for the message prompt.
  `0x1C` waits a number of frames. `0x21` is EXECEND. `0x42` is cancel
  disarm. `0x5D` sets music volume (XiEvents reading, legacy, not
  verified here).

## Step map

| Step | Client artifact | Source of the step | Expected packets |
| --- | --- | --- | --- |
| Rules and wildgrass handout | Attendant events 546-550 | Server `0x032`/`0x034` on the attendant | s2c event start; c2s `0x05B` with the end option |
| Hunt start and map marker | Zone-block event 901 | Server `0x034` with params p0-p5 | s2c `0x034` (UniqueNo = the player); c2s `0x05B` option 0 |
| Dig request | None in event data | Player digs while mounted | c2s `0x01A` action `0x11` (ChocoboDig, `kuluu-session/src/state.rs`) |
| Distance-band reactions | Lines 8647-8651 | Server zone message | s2c zone message (LSB `messageSpecial` sends `0x02A`); retail opcode not observed |
| Chest found and jackpot | Lines 8652 and 8657 | Server zone message, then a server-spawned crate (inference) | s2c zone message; s2c `0x00E` for the crate (inference) |
| Chest cannot be opened or retrieved yet | Lines 8653 and 8656 | Server zone message | s2c zone message |
| Fatigue | Line 8654 | Server zone message | s2c zone message |
| Hunt end | Line 8655 ("refuses to dig any more"), then dismount per attendant line 14454 | Server zone message and server dismount | s2c zone message; dismount through the server status update (inference) |

Every line from 8646 to 8659 ends with the prompt code `7F 31`. Lines
8647, 8648, 8652, 8655 and 8657 have a second line after `0x07`.

## Marker event 901 (zone 104)

Block 0 of `ROM/20/41.DAT`, actor `0x7FFFFFF0` (zone block). Event 901
starts at `0x8c72` and ends at `0x8cf8` (135 bytes). Offsets are into the
block's `EventData`. Reference table entries used: `refs[2]` = 0,
`refs[5]` = 1, `refs[0x21]` = 15, `refs[0x73]` = 60, `refs[0x161]` = 201.

| Offset | Opcode | Meaning |
| --- | --- | --- |
| `0x8c72` | `42` | Cancel disarm |
| `0x8c73` | `5D` | Music volume 0, ease 60 (`refs[2]`, `refs[0x73]`) |
| `0x8c78` | `02` | IF p3 == 0 (kind 0, target `0x8c89`) |
| `0x8c80` | `A8` | Sub-op 0: reset mark slot `refs[5]` = 1 on map p2 |
| `0x8c86` | `1C` | Wait `refs[0x21]` = 15 frames |
| `0x8c89` | `89` | Open the event map for zone p2 |
| `0x8c8c` | `8B` | Marker: map p2, slot p3, east p0, north p1, name `???` |
| `0x8ca5` | `45` | Scheduler: work 201, actors `0x7FFFFFF8` twice, key `chco`, value 0 |
| `0x8cb6` | `48` | Line 8646 "There is treasure somewhere in the vicinity of this marker..." |
| `0x8cb9` | `23` | Wait for the prompt |
| `0x8cba` | `02` | IF p4 == 1 |
| `0x8cc2` | `45` | Scheduler: work 144, key `nak1` |
| `0x8cd3` | `48` | Line 8658 "Your chocobo seems especially sharp today!" |
| `0x8cd6` | `23` | Wait for the prompt |
| `0x8cd7` | `02` | IF p5 == 99 |
| `0x8cdf` | `45` | Scheduler: work 144, key `nak2` |
| `0x8cf0` | `48` | Line 8659 "Your chocobo seems especially energetic today!" |
| `0x8cf3` | `23` | Wait for the prompt |
| `0x8cf4` | `1C` | Wait 1 frame |
| `0x8cf7` | `21` | EXECEND |
| `0x8cf8` | `00` | END |

Event 901 param table:

| Slot | Meaning | Values and gates | Provenance (block offset, opcode) |
| --- | --- | --- | --- |
| p0 | Marker east | Thousandths of a yalm (LSB x x 1000) | `0x8c8c` `8B` offset 5 = `0x1002` |
| p1 | Marker north | Thousandths of a yalm (LSB z x 1000) | `0x8c8c` `8B` offset 7 = `0x1003` |
| p2 | Map zone | Zone id of the event map (104 in Jugner Forest) | `0x8c80` `A8` map, `0x8c89` `89`, `0x8c8c` `8B` offset 1 = `0x1004` |
| p3 | Marker slot | 0: clear slot 1, wait 15 frames, then mark slot 0. Other values mark that slot without the clear | `0x8c78` `02` kind 0 (p3 vs `refs[2]` = 0); `0x8c8c` `8B` offset 3 = `0x1005` |
| p4 | Sharp bonus | 1 adds scheduler `nak1` and line 8658 | `0x8cba` `02` (p4 vs 1) |
| p5 | Energetic bonus | 99 adds scheduler `nak2` and line 8659 | `0x8cd7` `02` (p5 vs 99) |
| p6-p7 | Not read | None | No operand `0x1008` or `0x1009` in event 901 |

The event has no SENDTAG and no end-option write. The server needs no
event update and gets option 0 at the end. It cannot learn anything from
the reply except that the event ended.

The `chco`, `nak1` and `nak2` schedulers run on the event entity. When the
server starts event 901 on the player, that entity is the player. This
suggests the hunt is player-targeted and runs while the player is
mounted (inference from attendant line 14436; not observed).

### Same event in the other Hot and Cold zones

The 135 bytes are identical in all twelve zones. Only the zone block
position and the text ids change. In every zone the sharp line is
marker + 12 and the energetic line is marker + 13.

| Zone | Event DAT | SHA256 | Block actor | Event | Offset | Marker line |
| --- | --- | --- | --- | --- | --- | --- |
| 102 La Theine Plateau | `ROM/20/39.DAT` | `1556c7b6019719b7496c4f5bccc83638fcd96f190efc597fc42fbe952f12ef0b` | `0x7FFFFFF0` | 210 | `0x29db` | 7906 |
| 103 Valkurm Dunes | `ROM/20/40.DAT` | `41a377d18f395124b9ad2888c0d181dfa41e96be4d741a16fcb1d8d93ce5cd8a` | `0x7FFFFFF0` | 44 | `0x857` | 8081 |
| 104 Jugner Forest | `ROM/20/41.DAT` | `f4038adac1fddd86f05457106b8b64b225436e9afe3b624ccad32c2443283a0b` | `0x7FFFFFF0` | 901 | `0x8c72` | 8646 |
| 108 Konschtat Highlands | `ROM/20/45.DAT` | `4a1342c9d77e093e36f938ec2393df214b621a2c036d575e5bac712fb2990f9c` | `0x7FFFFFF0` | 916 | `0xfef` | 7568 |
| 109 Pashhow Marshlands | `ROM/20/46.DAT` | `1f28d7639c8d1bdcaffd09006abe88a48467e2acda03f1f76223d928ac4b9f23` | `0x7FFFFFF0` | 901 | `0x14b2` | 8635 |
| 114 Eastern Altepa Desert | `ROM2/13/6.DAT` | `0bf97aa52f8064119d28995f48d87353dd7e244b0a2708280e817c298b0a49fe` | `0x7FFFFFF0` | 5 | `0x2` | 7754 |
| 117 Tahrongi Canyon | `ROM/20/54.DAT` | `8b89ae5cbba64ad245ecbde294df6bfd1ee43ff3d1ac880491c811f426d6a548` | `0x7FFFFFF0` | 916 | `0xffa` | 7742 |
| 118 Buburimu Peninsula | `ROM/20/55.DAT` | `7f3658c14edf77d70aacf0750a94b17d6d9de22b5ff21ac68896571a24f35c86` | `0x7FFFFFF0` | 50 | `0x4cd` | 8107 |
| 119 Meriphataud Mountains | `ROM/20/56.DAT` | `24313c35cb35f452e04f2a971302c056288c61acaab017b0e3010cd354a7ad71` | `0x7FFFFFF0` | 901 | `0x12aa` | 8515 |
| 123 Yuhtunga Jungle | `ROM2/13/9.DAT` | `66acfdc680ee25520eb7a5b621276ea6fba99a4d49a27b31cfda0a754b4fa748` | `0x0107B277` (block 37) | 209 | `0x2` | 7867 |
| 124 Yhoator Jungle | `ROM2/13/10.DAT` | `d84e816a0f2167404abb7c26a06fa4738e7bf5adf48ec2e8f7d30d1a3f2214f7` | `0x0107C243` (block 19) | 110 | `0x2` | 7806 |
| 125 Western Altepa Desert | `ROM2/13/11.DAT` | `7c0b8f71be3d0aec82d705808acf100fad7ae366b7e42d566f178ed61b76d4b2` | `0x7FFFFFF0` | 217 | `0x101` | 7635 |

Correction to the 2026-12-02 document: zones 114 and 121-125 do have
event and dialog DATs. They live in ROM2 (dialog `ROM2/17/47`, `56`,
`57` and `58` for zones 114, 123, 124 and 125). Zones 123 and 124 file
the event on an NPC block, not on the zone block. On those zones the
server must name that actor, or the client must fall back to the block
that owns the id.

## Server-sent dig lines (zone 104)

No event bytecode in `ROM/20/41.DAT` references lines 8647-8657. The
zone 104 event reference tables hold 8646, 8658 and 8659 only. So the
server sends these lines as zone messages.

| Line | Text | Step |
| --- | --- | --- |
| 8647 | "K-KWEHHH!!!" / "(You're right on top of it!)" | Nearest band |
| 8648 | "Kwehhh!?" / "(The treasure is close!)" | Close band |
| 8649 | "Kweh!?" | Middle band (inference from order) |
| 8650 | "Kweh." | Far band (inference from order) |
| 8651 | "..." | Farthest band (inference from order) |
| 8652 | "Kweh! Kweh! Kwehhh!" / "(You've found a treasure chest!)" | Chest found |
| 8653 | "You cannot open that treasure chest." | Crate refusal |
| 8654 | "Your chocobo seems a little fatigued." | Fatigue warning |
| 8655 | "Your chocobo refuses to dig any more." / "Perhaps you should try another day." | Hunt end |
| 8656 | "You cannot retrieve the treasure chest just yet. Try again in a few moments." | Crate cooldown |
| 8657 | "KWEHHHHHH!!!" / "(You've hit the jackpot!)" | Jackpot |

Lines 8660 and 8661 ("Which item will you obtain?") belong to the
Treasure Casket actors (`0x1068249`-`0x1068258`, events 1000-1063). They
are not part of Hot and Cold.

The distance thresholds, the band order and the dig count before
fatigue are server rules. The client holds none of them. The update
notice gives only the rule shape.

## VCS Crate

Each of the twelve zones has 32 VCS Crate actors in its NPC list (zone
104: 17203702-17203733 in `ROM/26/41.DAT`). LSB gives them model 960 and
status `cutscene_only`. No event block exists for any crate id, or for
ids next to them. So the found chest is a server-spawned entity (s2c
`0x00E`), and the server drives opening it (inference). Lines 8653 and
8656 are its refusals.

## Attendant events (Bastok Mines, Keturah)

Block 140 of `ROM/21/43.DAT`. The block actor field is 17735851. The
bytecode names actor `0x010EA0AC` = 17735852 (Keturah). Block 139
(actor 17735852) holds stubs. Event starts: 546 `0x001`, 547 `0x46f`,
548 `0x83f`, 549 `0x8af`, 550 `0xacc`.

| Event | Role | Gates and end options |
| --- | --- | --- |
| 546 | First meeting | QUERY 14421 at `0x154`. "Not today" goes to `0x460` (14422, option 0). "Let's play" reaches the p7 IF at `0x164`. p7 == 1: 14423, 14427, rules menu 14428 at `0x1c0`; `0x1b1`-`0x1bb` set p1 = 5429, p2 = 851, p3 = 852 as name params. Menu exit at `0x386` (choice 31) prints handout 14457-14464 (`0x3a0`-`0x3ee`) and sets option 1. p7 != 1: `0x16f` GOTO `0x414`, three-map refusal 14424-14426, option 0 |
| 547 | Returning player | Menu 14466 at `0x48b`. Choice 0 calls the rules routine at `0x68a`. Choice 2 goes to `0x460`. Choice 1 goes to `0x4bd`: p7 = 1 Valkurm (14481/14485, option 2), 2 Buburimu (14482/14486, option 3), 3 Altepa (14489/14493, option 4), 4 Yuhtunga (14488/14491, option 5), otherwise new wildgrass (14467/14468, option 1) |
| 548 | Wildgrass already held | 14472-14476 |
| 549 | Hunt running or rest period | 14469-14472 |
| 550 | No chocobo | 14477-14479 |

Rules text that names the field steps: 14435-14436 (wildgrass set out,
chocobo arrives, map shows the place), 14441 (reaction changes with
distance), 14444 (deep chests need several digs), 14448-14450 (Treasure
Finder, Burrow, Bore), 14453-14454 (overwork ends the game and the
player dismounts), 14461-14462 and 14469-14471 (rest period).

The same layout is in Windurst Woods (`ROM/21/50.DAT`, SHA256
`3b2a51c0cb803f5a02efb36c1a239b4ae7e8428b831e3911c29d13dbf8d7c46c`, block
226, Bwi Kaghonsa 17764593, events 768-772, lines 11948-12039) and
Southern San d'Oria (`ROM/21/39.DAT`, SHA256
`9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81`, block
250, Collione 17719603, events 854 and 856-859, lines 12060-12140).

LSB starts 546 with p0 = Vana'diel time, p1 = 0, p2 = 5. p7 is 0, which
matches the three-map refusal in the November trials.

## Fixture `hotcold-field-jugner-901`

Event overlay on Alexius (17203813, Jugner Forest, LSB position
99.912, 5.396, 385.975). The image ships no script for this actor and no
DefaultActions entry. Quests "A Purchase of Arms" and "Sin Hunting" hook
Alexius only in their own quest states.

Event 901 is not in Alexius's block. The overlay starts it from a
500 ms timer. By then LSB has released the Talk and cleared the event
target, so the `0x034` names the player and the client reads the zone
block. LSB refuses Talk while mounted, so the overlay runs unmounted.
For the mounted variant use the GM lines in the recipe.

Selector: `!exec player:setLocalVar('synS', N)`. With synS at 0 each Talk
runs the next step. Values are probes, not retail values.

| synS | Talk runs | Expected client result |
| --- | --- | --- |
| 0 | Step 1: event 901 {120000, 400000, 104, 0, 0, 0} | Slot 1 cleared, map opens, marker `???` about 25 yalms north-east of Alexius, line 8646 |
| 0 | Steps 2-6: lines 8651, 8650, 8649, 8648, 8647 | Far-to-near reactions, one per Talk |
| 0 | Steps 7-9: lines 8652, 8654, 8655 | Chest found, fatigue, hunt end |
| 1 | Event 901 {120000, 400000, 104, 0, 1, 99} | As step 1, then 8658 and 8659 |
| 2 | Event 901 {99912, 385975, 104, 1, 0, 0} | Marker in slot 1 on Alexius, no clear and no 15-frame wait |
| 3 | Lines 8651, 8649, 8648, 8647 | Reaction burst in one Talk |
| 4 | Lines 8654, 8655 | Fatigue, then the ending |
| 5 | Line 8657 | Jackpot |
| 6 | Lines 8653, 8656 | Crate refusal and cooldown |

Run synS 2, then synS 0 step 1, to see the slot 1 clear remove the first
marker.

GM lines for the mounted variant (each under 130 bytes):

- `!chocobo`
- `!exec player:startEvent(901,120000,400000,104,0,1,99)`
- `!exec player:messageSpecial(8648)`

## Not producible or not resolved

1. Distance thresholds, band order and digs before fatigue. These are
   server rules with no client data. The fixture only replays the lines.
2. Retail opcode and log mode of the dig lines. LSB uses `0x02A`. Retail
   is not observed.
3. The crate spawn, the open flow and its rewards. No client event
   exists for the crate. A server provider would need a spawn recipe.
4. Cancellation on zone change, logout or disconnect. The client keeps
   no hunt state, so cleanup is server-side. The marker slot persists
   until another event clears it (`A8` in a later 901 with p3 = 0).
5. Whether retail starts 901 on the player or on another entity. The
   fixture uses the player. Zones 123 and 124 file the event on an NPC
   block, which suggests a per-zone actor there.
6. Whether Kuluu and the reference agree when a server names an actor
   whose block lacks the event. Einherjar fixture presets 8 and 9 probe
   that case. This fixture avoids it.
