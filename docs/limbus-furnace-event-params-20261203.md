# Limbus furnace events 1033-1039: parameter layout (static research, 2026-12-03)

Actor: survey-4ce9-w20. Static research only. No client launch, no lease, no server lock.
Beads: `kuluu-next-f6s0.27.40` (owner), `kuluu-next-4y3c` (lock bundle).
Fixture: `limbus-furnace-temenos-1033-1039` in `scripts/synthetic-provider/registry.json`.

This file gives the start parameters, update options, update replies and finish options of the Temenos Furnace events.
It is an interoperability contract for the synthetic provider. It is not a paired observation, and it closes no gap.

## Identity and provenance

| Item | Value |
|---|---|
| Host | Kuluu Mac (`/Volumes/Kuluu/src/kuluu`), HEAD `99024eb2` |
| Game build | `30261102_0` |
| Event DAT, Temenos (zone 37) | `ROM3/0/103.DAT`, SHA-256 `6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf` |
| Event DAT, Apollyon (zone 38) | `ROM3/0/104.DAT`, SHA-256 `8d20cc8a59092ed59bf7a9328e412ac4c5ee8dfca530c999fb837c077cc5cf04` |
| Temenos zone text | `ROM3/2/47.DAT`, SHA-256 `21dda16c50203694d1da94aab68c0db6e0bb02f3c93f76c3dfeb7121ff132bcc` |
| Item names | `ROM/286/73.DAT` (armor expansion) SHA-256 `6c786e4d…07fa86`; `ROM/301/115.DAT` (items expansion) SHA-256 `20a06303…f5860d` |
| Reference pin | `reference/xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean |
| Reference image | `generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869` |
| LSB | `build/lsb-server` `73e01519`: no Limbus furnace script (only the Synergy and Newton furnaces) |

Method:

- Block 3 of `103.DAT` is actor `16929280` (Temenos Furnace). It holds events 65535, 1033-1039, 34 immediate refs and 1705 bytes of code.
- Event offsets in the block code: 1033 `0x0001`, 1034 `0x00AA`, 1035 `0x0218`, 1036 `0x02BA`, 1037 `0x0364`, 1038 `0x03FF`, 1039 `0x04A4`.
- The scratch disassembler is `artifacts/zz76/dis.py` with opcode widths from `ffxi-event/src/opcode_meta.rs`. Opcode 0xD4 widths were added from `docs/event-map-query-observations.md` R1.
- Opcode meanings come from Kuluu's VM (`ffxi-event/src/vm.rs`) and the docs named below. Opcodes 0x93, 0xCC and 0x71 subs 0x12/0x13 were confirmed in the reference image (see "Opcode notes").
- Item names were read from the pinned item DATs (0x1400-byte records, bytes rotated right by 5). LSB `item_basic.sql` agrees on every id used here.

Work operand notation (as in `docs/archanne-event-10007-static-research-20261202.md`):
`0x80NN` is immediate ref NN. Below `0x50` is event-local work (`L0`, `L1`, ...).
`0x1000` is the query result. `0x1001` is EndPara (the option sent to the server). `0x1002`-`0x1009` are p0-p7.

Immediate refs used below: ref0 7278, ref1 0, ref2 7279, ref3 1, ref4 60, ref5 9999, ref6 7283, ref7 26119, ref8 26275, ref9 7284, ref10 2, ref11 7285, ref12 7297, ref13 7327, ref14 7298, ref15 7299, ref16 7300, ref17 7301, ref18-ref24 10006, 10007, 10008, 3, 10009, 4, 10010, ref25 7305, ref26 15, ref27 5, ref28 99, ref29 7306, ref30 7260, ref31 7307, ref32 16, ref33 31.

## Shared settlement pattern (all seven events)

Each event ends its confirmed branch with the same sequence:

1. Disarm ESC-cancel (0x42). Store the option in EndPara.
2. SENDTAG send (`43 00`): the client sends c2s `0x05B` update-pending with EndPara as the option. LSB calls `onEventUpdate(player, csid, option)`.
3. SENDTAG wait (`43 01`): the event waits for the server's reply. s2c `0x05C` writes its eight numbers into p0-p7.
4. If the reply's **p0 != 0**: the furnace (event entity `0x7FFFFFF8`) plays scheduler `ids2`, waits 60 units (1 s), `ids3`, waits 1 s, `ids4`, waits 1 s, then plays `sp21` and waits for it to end (0x53). EndPara becomes 1.
5. If the reply's **p0 = 0**: no animation. EndPara becomes 0.
6. Epilogue: re-arm cancel (0x2E), player control (`20 00`), EXECEND. The client sends the finish with EndPara.

So the finish option is 1 after a success reply and 0 after a failure reply, whatever option the update carried.
A "No", "Do not create", "None of these" or "Do nothing" choice stores EndPara 0 and ends with no update.

No furnace event prints a failure line. Text 7286 "You do not have enough Temenos Units." and 7276 "You are not authorized to use the Temenos Furnace." are not referenced by events 1033-1039.
The server must send them itself (for example LSB `messageSpecial`). The retail timing of that line is unobserved.

## Per-event layout

### 1033: fuse (create from one item with units)

| Param | Meaning | Read by |
|---|---|---|
| p0 | Source item id | 7278 item tag p0 |
| p1 | Temenos Units cost | 7278 decimal p1 |
| p2 | Result item id | 7278 item tag p2; item card |
| p3, p4, p5 | Three extra dwords for the result item's card | 0xCC sub 1 |
| p6, p7 | Unused | |

Flow:

1. `0x0001` 0xCC sub 1: open the item card for item p2 with the three dwords p3, p4, p5 (card mode 0).
2. `0x000B` message 7278 "Fusing your {item p0} with {p1} Temenos Units to create {item p2}." MESWAIT.
3. `0x000F` 0xCC sub 1 with item 0: close the card.
4. `0x0019` QUERY 7279 "Proceed?" Yes / No, default 1 (No), no hide mask.
5. Yes (result 0): settlement with update option **1**.
6. No (result 1): EndPara 0, end.

### 1034: alabaster matter detected, choose a creation

The event ignores its start parameters. It overwrites p0 and p1 before it reads them.

1. `0x00AA` p0 := 9999 (Alabaster Matter). Message 7283 "{item p0} detected. Several equipment items can now be created." MESWAIT.
2. `0x00B3` 0xD4 sub 3 row slot 0 := 26119 (Alabaster Earring); row slot 1 := 26275 (Alabaster Mantle). These rows feed the hover preview of the next query.
3. `0x00BF` p0 := 26119, p1 := 26275.
4. `0x00C9` 0xD4 sub 2 query 7284 "Which?" with rows "Create {item p0}." / "Create {item p1}." / "None of these.", default 2, no hide mask.
5. Row 0: QUERY 7279 "Proceed?" (default No). Yes: settlement with update option **1**.
6. Row 1: QUERY 7279. Yes: settlement with update option **2**. No: close any item card (0x93 with 0), EndPara 0.
7. Row 2 ("None of these."): EndPara 0, end.

### 1035: reinforce (enhancement with matter and units)

| Param | Meaning | Read by |
|---|---|---|
| p0 | Equipment item id to enhance | 7285 item tag p0; item card |
| p1, p2, p3 | Three extra dwords for that item's card | 0xCC sub 3 |
| p4 | Temenos Units cost | 7285 decimal p4 |
| p5 | Required material item id (matter) | 7285 item tag p5 |
| p6 | Required material count | 7285 decimal p6 |
| p7 | Unused | |

Flow:

1. `0x0218` 0xCC sub 3: item card for p0 with dwords p1, p2, p3 (card mode 2).
2. `0x0222` message 7285 "Commencing enhancement of {item p0}. / To proceed, {p6} units of {item p5} are required. / {p4} Temenos Units shall be expended in the process." MESWAIT.
3. `0x0226` 0x93 with 0: close the card.
4. QUERY 7279 "Proceed?" (default No). Yes: settlement with update option **1**. No: EndPara 0.

### 1036: create from three items (or two items and all five shards)

| Param | Meaning |
|---|---|
| p0, p1 | First and second input item ids |
| p2 | Third input item id (shown only when p4 = 0) |
| p3 | Result item id (also shown as an item card) |
| p4 | Variant selector: 0 = three named inputs (7297); nonzero = "all five types of shards" (7327) |

Flow:

1. `0x02BA` 0x93 p3: item card for the result item.
2. `0x02BD` if p4 = 0: message 7297 "Confirming {item p0}, {item p1}, and {item p2}. / Able to create {item p3}."
   Otherwise: message 7327 "{item p0}, {item p1}, and all five types of shards confirmed. / Able to create {item p3}." MESWAIT.
3. `0x02D0` 0x93 with 0: close the card.
4. `0x02D3` QUERY 7298 "What will you do?" Create. / Do not create., default 1.
5. Create: settlement with update option **1**. Do not create: EndPara 0.

### 1037: create from two items

| Param | Meaning |
|---|---|
| p0, p1 | Input item ids |
| p2 | Result item id (also shown as an item card) |

Flow: `0x0364` 0x93 p2 (card). Message 7299 "Confirming {item p0}, {item p1}... / Able to create {item p2}." MESWAIT.
Close the card. QUERY 7298 Create / Do not create, default 1. Create: update option **1**. Do not create: EndPara 0.

### 1038: carry over attributes (source consumed)

| Param | Meaning |
|---|---|
| p0 | Source equipment item id (consumed) |
| p1, p2, p3 | Three extra dwords for the target item's card |
| p4 | Target equipment item id |

Flow:

1. `0x03FF` 0xCC sub 3: item card for p4 with dwords p1, p2, p3 (card mode 2).
2. Message 7300 "Carrying over attributes from the {item p0} to the {item p4}." MESWAIT.
3. `0x040D` 0x48 (no speaker) message 7301 "Your {item p0} will be consumed." in the system colour.
4. Close the card. QUERY 7279 "Proceed?" (default No). Yes: update option **1**. No: EndPara 0.

### 1039: shard exchange (trade outcome)

| Param | Meaning |
|---|---|
| p0 | Item id of the held shard (source), one of 10006-10010 |
| p1 | Count of that shard held |
| p2 | 1-based index of the held shard type: 1 Hope, 2 Trust, 3 Bravery, 4 Justice, 5 Mercy |
| p3-p7 | Overwritten by the event |

Flow:

1. `0x04A4` L1 := p0, L2 := p1, L0 := 0. p2 := p2 - 1. Set bit p2 of L0. L0 is the hide mask, so the held type is not offered.
2. `0x04BD` 0xD4 sub 3 row slots 0-4 := 10006, 10007, 10008, 10009, 10010 (hover previews).
3. `0x04DB` (menu loop head) p0..p4 := 10006 Shard of Hope, 10007 Shard of Trust, 10008 Shard of Bravery, 10009 Shard of Justice, 10010 Shard of Mercy. p5 := L1, p6 := L2. EndPara := 0.
4. `0x0503` 0xD4 sub 2 query 7305 "Do what? ({item p5}: {p6}.)" with "Change to {item p0}." ... "Change to {item p4}." / "Do nothing.", default 0, hide mask L0.
5. Row r (0-4): EndPara bits 0-15 := r + 1. L5 := the chosen shard id. Row 5 ("Do nothing."): EndPara 0, end. A cancel leaves EndPara 0 and ends.
6. `0x05A4` L3 := min(L2 / 2, 99). p0 := L3. Message 7306 "Able to change up to {p0}." MESWAIT.
7. `0x05C4` 0x48 message 7260 "Enter 0 to cancel."
8. `0x05C7` 0x71 sub 0x12: open the numeric text-input window, type 2 (operand 1 + 1), maximum length 2 characters.
   `0x05CD` 0x71 sub 0x13: wait for the entry, then p0 := the entered text as a decimal integer.
9. Entry 0: EndPara 0, end. Entry above L3: back to step 3 (the menu).
10. Otherwise, with n the entry: p0 := L1 (source shard), p1 := 2n, p2 := L5 (target shard), p3 := n.
    Message 7307 "Changing {p1} {item p0, counted by p1} into {p3} {item p2, counted by p3}." MESWAIT.
11. `0x0610` QUERY 7298 Create / Do not create, default 1.
12. Create: EndPara bits 16-31 := p3 (n). Settlement with update option **(r + 1) | (n << 16)**.
    Do not create: back to step 3 (the menu). A cancel ends with the row value still in EndPara bits 0-15.

The exchange rate is fixed in the bytecode: 2 source shards for 1 target shard. The entry limit is half the held count, capped at 99.

## Concrete parameter sets for the fixture

Item ids are real names from the pinned item DATs. **The pairings and costs are probes**, not observed retail recipes.
The success and failure behaviour of each reply follows from the bytecode above.

| Outcome | Event | Start params p0..p7 | Client input | Update option the server receives | Server reply (updateEvent p0..p7) | Expected client result | Finish option |
|---|---|---|---|---|---|---|---|
| Fuse success | 1033 | 26624, 50, 26625, 0, 0, 0, 0, 0 (Agoge Mask, 50 units, Agoge Mask +1) | Yes | 1 | 1, 0, 0, 0, 0, 0, 0, 0 | Card of Agoge Mask +1, 7278, Proceed?, furnace `ids2-ids4`, `sp21` | 1 |
| Fuse insufficient | 1033 | same | Yes | 1 | 0, 0, 0, 0, 0, 0, 0, 0 | No animation; server sends 7286 | 0 |
| Fuse declined | 1033 | same | No | none | none | Event ends | 0 |
| Create earring | 1034 | 0 x8 | Row 0, Yes | 1 | 1, 0 x7 | 7283 "Alabaster Matter detected", 7284, animation | 1 |
| Create mantle | 1034 | 0 x8 | Row 1, Yes | 2 | 1, 0 x7 | Same, mantle row | 1 |
| Create refused | 1034 | 0 x8 | Row 0 or 1, Yes | 1 or 2 | 0, 0 x7 | No animation; server message (7286 if units are short) | 0 |
| Reinforce success | 1035 | 23063, 0, 0, 0, 30, 9999, 5, 0 (Agoge Mask +2, 30 units, 5 Alabaster Matter) | Yes | 1 | 1, 0 x7 | Card, 7285, animation | 1 |
| Reinforce insufficient | 1035 | same | Yes | 1 | 0, 0 x7 | No animation; server sends 7286 | 0 |
| Create from three | 1036 | 10018, 10019, 10020, 10022, 0, 0, 0, 0 (Ala. Part I, II, III to Ala. Core) | Create | 1 | 1, 0 x7 | Card of p3, 7297, 7298, animation | 1 |
| Create with shards | 1036 | 10018, 10019, 0, 10022, 1, 0, 0, 0 | Create | 1 | 1, 0 x7 | 7327 text variant | 1 |
| Create from two | 1037 | 10018, 10019, 10022, 0, 0, 0, 0, 0 | Create | 1 | 1, 0 x7 | Card of p2, 7299, 7298, animation | 1 |
| Carry over | 1038 | 26625, 0, 0, 0, 23063, 0, 0, 0 (Agoge Mask +1 to Agoge Mask +2) | Yes | 1 | 1, 0 x7 | Card of p4, 7300, 7301, animation | 1 |
| Shard exchange | 1039 | 10006, 10, 1, 0, 0, 0, 0, 0 (10 Shards of Hope) | Row 1 (Trust), entry 3, Create | 196610 (2 + 3 x 65536) | 1, 0 x7 | Menu without Hope, "up to 5", 7307 "Changing 6 ... into 3 ...", animation | 1 |
| Shard over limit | 1039 | same | Row 1, entry 7 | none | none | Back to the menu | (continues) |
| Shard cancel | 1039 | same | Row 1, entry 0 | none | none | Event ends | 0 |

Settlement on the server for a success reply: 1033 removes p0 and p1 units, gives p2. 1034 removes 9999 and gives 26119 or 26275 (units cost unobserved).
1035 removes p6 of item p5 and p4 units. 1036/1037 remove the inputs and give the result. 1038 removes p0.
1039 removes 2n of p0 and gives n of the target shard. These server rules are inferences from the text, not observations.

## Consequences for the current fixture

- The fixture's `onEventUpdate` is empty. Every confirmed branch waits at SENDTAG for the server's reply.
  LSB always sends s2c `0x052` (EventRecvPending) after `onEventUpdate`. Kuluu's VM releases the wait on either `0x052` or `0x05C`. Which packet releases the reference wait is not confirmed here.
- If only `0x052` arrives, p0 keeps its last value. In every event that value is nonzero at the wait (an item id), so the success animation would run without settlement.
- The fixture should therefore decide in `onEventUpdate`. It should call `player:updateEvent(1, ...)` on success or `player:updateEvent(0, ...)` on failure, then settle or send 7286.
- The "real Yes option value" that the Bead notes list as unknown is now known from the bytecode: Yes sends update option 1 (1034 row 1 sends 2; 1039 sends the packed value). The finish option is 1 only after a success reply.

## Opcode notes (confirmation in the reference image)

Handlers were found through the VM jump table at `0x100bc960` (dispatcher `0x100bc280`).

- 0x93 (3 bytes, handler `0x100b9d30`): reads one work operand. 0 closes the item-information card (global iteminfo menu slot `[0x105793bc]`, see `docs/item-badge-research-20261202.md`). A nonzero value opens that card for the item id.
- 0xCC subs 0, 1 and 3 (10 bytes, handler `0x100b9d90`): operand +2 is the item id; 0 closes the card. Otherwise operands +4, +6 and +8 fill a three-dword buffer that the card receives with the item id. Sub 3 passes card mode 2; subs 0 and 1 pass mode 0. What the three dwords and mode 2 show is open.
- 0x71 sub 0x12 (6 bytes, handler `0x100b7e10`): opens the same text-input window as sub 0x10 (`docs/chocobet-research-20261202.md`). The window type is operand +2 plus 1. The maximum length is operand +4, not the fixed 8 of sub 0x10.
- 0x71 sub 0x13 (4 bytes): the same handler path as sub 0x11. It waits for the entry, converts it with `atoi`, and stores the number in operand +2.
- 0xD4 subs 2 and 3: as R1-R3 and R7 of `docs/event-map-query-observations.md`. Here sub 3 rows carry item ids for the secondary hover preview.
- 0x02 IF kind 0 jumps when the operands differ; kind 4 jumps when operand 1 < operand 2; kind 5 when operand 1 > operand 2 (`ffxi-event/src/vm.rs` `op_if`, confirmed against the Archanne observations).
- 0x40 SETBITWORK: `[first, last]` field of the destination := value (`vm.rs` `op_bitwork`). 0x3C sets one bit of a bit array (`op_bitarray_write`).

## Apollyon

`104.DAT` actors `16933569` (events 132, 134, ... 144) and `16933570` (133, 135, ... 145) carry the same structure with the same refs, except:
message ids are 8 higher (7286 base in the Apollyon text), matter is 10000 (Murky Matter), and the 134/135 choices are 26234 (Murky Ring) and 26276 (Murky Mantle).
In 132/133 the item card opens with 0x93 p2 (no extra dwords), not 0xCC sub 1. Event k of Temenos maps to Apollyon 132 + 2(k - 1033) and 133 + 2(k - 1033).
The Apollyon text DAT was not read for this note.

## Open questions

1. Which packet releases the reference SENDTAG wait: `0x05C` only, or also `0x052`. A lock-hold trial with a reply-less `onEventUpdate` answers it.
2. The meaning of the three card dwords (p3-p5 in 1033, p1-p3 in 1035/1038) and of card mode 2. Likely the item's extended data (reforge rank or augments). Send 0 until observed.
3. The query result value for an ESC cancel. Kuluu uses 254; the reference value was not analyzed. Every event treats an unknown value as "end".
4. The retail server's failure messaging and the real recipes, unit costs and material counts. These need a retail capture.
5. Whether p2 = 0 in 1039 is ever sent. It would set bit -1 of the mask. Send 1-5.
