# Event map query (opcode 0xD4) observations

This file is an observable specification of event opcode 0xD4. It also covers the menu query that 0xD4 extends and its map preview.
It comes from binary research only. Implement from it in a later session.

## Status markers

- **[bin]** Confirmed in the binary through static disassembly.
- **[data]** Confirmed in game DAT data.
- **[ref]** Observed in the reference client by the coordinator. These observations are listed under "Reference observations used".
- **[inf]** Inferred from consistent evidence. Not proven directly.
- **[open]** Unresolved. See "Unresolved questions".

## Identities

| Item | Value |
|---|---|
| Game build | `30261006_0` (reference metadata key `2026-10-05`) |
| Packed `FFXiMain.dll` sha256 (reference `meta/builds.json`) | `042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872` |
| Unpacked image analyzed, sha256 | `e53eb32def76ed80d73629e04bcca7702f026c51cf93b25aedce33de6cc7d2cf` |
| Reference commit for the analyzed build tree | `feca21f0ad3393a44d6b87f328949f805cecd60e` (`build/reference-october`) |
| Submodule pin at analysis time | `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, not used for addresses |
| Reference observations pin | `feca21f0`, baseline profile, one registered home point |
| Zone 235 event DAT | file id 6055 |
| Zone 235 dialog DAT | file id 6655 (6420 + zone) |
| English zone-name string table (string table selector 0x14) | file id 55465 |
| Map marker records | item-range ids 0xF600..0xF613 in English resource 0x34 = file id 55504 = `ROM/320/26.DAT`, 102400 bytes |

Method: x86 disassembly of the unpacked image (capstone), using the reference metadata for function ranges.
The opcode handler was found through the VM dispatch switch (217 targets, index = opcode).
Scratch parsers decoded the DAT files. No reference source, community notes, or `research/*` text is an authority here.
A community opcode note for 0xD4 was a lead only. Each statement below was checked in the binary or in data.

## Rules

### R1. Instruction layout [bin]

The byte after the opcode selects the sub-case. Operand words follow at +2, +4, and so on. Each word is a work operand.

| Sub-case | Width (bytes) | Operands |
|---|---|---|
| 0 | 8 | +2 message id, +4 default option, +6 hide mask |
| 1 | 8 | +2 row slot, +4 marker category, +6 marker id |
| 2 | 8 | +2 message id, +4 default option, +6 hide mask |
| 3 | 6 | +2 row slot, +4 value |
| 4 | 12 | +2 row slot, +4, +6, +8, +10 values |
| 5 | 12 | +2 row slot, +4, +6, +8, +10 values |
| above 5 | none | ExecPointer stays unchanged and the VM does not yield. The same instruction runs again (stall). |

### R2. Query sub-cases 0 and 2 [bin]

- Sub-cases 0 and 2 run the same menu query as opcode 0x24. Their operands are shifted by one byte because of the sub-case byte.
- Sub-case 0 first tests if a map window of type 6 is open. If it is, the instruction yields and runs again on a later tick.
- When the query is ready, sub-case 0 opens the map window in type 6 for the current zone. Then it sets the map row-hover callback (R6) on the query window.
- Sub-case 2 does not open a map. It sets a different row-hover callback (R7).
- While the message is not formatted yet, the instruction yields and runs again.
- On success the instruction advances by 8 bytes. ExecPointer advances by 1 before the shared query code, then by 7 in the query code.
- 0xD4 does not write the answer. The event reads the answer after the following opcode 0x25. Event 8700 compares work 0x1000 (G0) after each 0x25 [data].

### R3. Row-slot sub-cases 1, 3, 4, and 5 [bin]

- Each sub-case writes one 32-byte descriptor into the query window. The slot index comes from the +2 operand.
- Slots at index 32 or above are ignored.
- The slot index is the 0-based option index in the original message text. Row 0 is the first option after the question. The hide mask does not change it.
- An empty slot holds 0xFF bytes. The query window fills all 32 slots with 0xFF when it is created or reset.

| Sub-case | Descriptor contents |
|---|---|
| 1 | Starts as all 0xFF. Word 0 = operand +4, word 1 = operand +6. |
| 3 | Word 0 = operand +4. Bytes 2 and 3 = 0. Bytes 4..31 = 0. |
| 4 | Word 0 = operand +4. Byte 2 = 1. Byte 3 = 0. Dwords 1..3 = operands +6, +8, +10. Dwords 4..7 = 0. |
| 5 | Same as sub-case 4, but byte 3 = 2. |

### R4. Option rows and the hide mask [bin]

- The query formats the message, then splits it into lines.
- Lines before the choice marker form the question title. Each line after it is one option.
- Options get row ids 1, 2, 3, ... in text order. Hidden options keep their row ids.
- Mask bit 0 applies to the first option. A set bit hides the option.
- The default operand is a 0-based original option index. If that option is visible, the cursor starts on it.
- The query does not treat "Previous page." and "Next page." as special. They are ordinary options in the dialog text (messages 6508 and 6514) [data]. The event shows or hides them with the mask [data].
- The query has no page-size rule. Paging is an event-level loop over masks and parameters [inf].
- On selection, the window maps the cursor row back to its row id. The slot is row id minus 1 [bin].

### R5. Message parameters and inline tags [bin]

- A message format job snapshots 8 event parameters, then 32 extension dwords, as one contiguous array.
- Parameter N, N = 0..7, is event parameter N. Its work operand is 0x1002 + N.
- Parameter N, N = 8..39, is extension entry N − 8. Its work operand is 0x1700 + (N − 8).
- Work operands 0x1200..0x16FF are invalid. Reads log an error and return 0.
- Event bytecode stores to these work operands before the query. A server packet (s2c 0x031 mode 2) also writes the event parameters and the first 8 extension entries.
- Inline tag `01 LL <LL bytes>`: the first content byte is the tag kind. The value bytes follow.
- Value decoding: if the first value byte has 0x40 set, the value is a pointer slot (low 6 bits). If its low 6 bits equal 2, the value is a 3-byte literal: `(b1 & 0x7F) | (b2 & 0x7F) << 7 | b3 << 14`. Otherwise the value is 0xFFFF.
- English tag kind 0x38: the literal is a parameter index. The text is the zone-name entry (resource 0x14) for that parameter's value.
- Example: `01 05 38 82 8N 80 80` shows the zone name of parameter N.
- Control `0x0A N`: parameter N in signed decimal ("%d"). N is the raw byte, with no 0x80 bias.
- The English handler is selected by the language index. Index 2 and 3 with the language flag map to the English set. This mapping is [inf], but it agrees with [ref] row text.

### R6. Map preview on hover (sub-case 0 callback) [bin]

- The callback reads word 0 as the marker category and word 1 as the marker id. It ignores the call if the map window is absent.
- Nothing happens until both marker buffers exist and all 20 marker groups are loaded.
- Nothing happens if the hovered category and id equal the last values shown.
- If word 1 = 0xFFFF, the preview hides. The last hover becomes `(category, 0xFFFF)`. An empty slot (all 0xFF) gives this result, so non-destination rows show no map [ref agrees].
- Otherwise the callback searches the marker table for an entry with the same category and id.
- Marker table: 20 groups of 32 entries, 20 bytes each. Group g is record id 0xF600 + g (see "Marker records" below).

| Entry offset | Meaning |
|---|---|
| +0 (u16) | marker id |
| +2 (u16) | marker category |
| +4 (u16) | zone id; 0 = unused entry |
| +6 (u8) | map sub-index within the zone |
| +7 (u8) | registration bit index |
| +8 (i32) | map x, scaled by a constant |
| +12 (i32) | map y, scaled by a constant |

- If the marker is on the map now shown, the view moves to the marker position. The markers are drawn, and the hover is stored.
- If the marker is on another map, the callback requests that map. Its completion handler reopens the map window.
- After the search, if the map window's zoom flag is set, the title becomes the zone name (resource 0x14) of the shown map [inf: flag meaning].
- The menu keeps input focus. The callback only changes the map window [ref agrees].

#### Marker records

- 0xF600 + g is not a DAT file id. It is a record id in the client's item-style range table [bin]. A raw file id lookup of 0xF600 gives an unrelated map texture.
- The range table maps ids 0xF600..0xF613 to resource number 0x34 [bin]. The language resource table maps 0x34 to file id 55504 for English [bin]. VTABLE/FTABLE resolve 55504 to `ROM/320/26.DAT` [data].
- The file holds 20 records of 0x1400 bytes. Record g starts at byte g × 0x1400 [bin, data].
- Each byte is rotated right by 5 bits when the record is read (`(b >> 5) | (b << 3)`) [bin].
- After decoding, the record starts with a u32 record id (0xF600 + g). The 32 marker entries follow at record offset 4 [bin, data].
- Entry layout matches the table above [bin]. The id at +0 is the home point index for category 0 [data].
- x and y are multiplied by 0.001 (float) before use [bin]. The result goes through a map projection to map-window coordinates [bin].
- The values look like world X and Z in thousandths of a unit [inf]. Example: id 0 gives (-85.468, -66.454).

Decoded Home Point entries (record 0xF600) [data]:

| Id | Group, slot | Category | Zone | Sub-map | Registration bit | Raw x | Raw y |
|---|---|---|---|---|---|---|---|
| 0 | 0, 0 | 0 | 230 | 0 | 0 | -85468 | -66454 |
| 1 | 0, 1 | 0 | 230 | 0 | 1 | 45000 | -35000 |
| 9 | 0, 9 | 0 | 234 | 0 | 9 | 39189 | -42618 |
| 10 | 0, 10 | 0 | 234 | 0 | 10 | 118000 | -58000 |
| 11 | 0, 11 | 0 | 235 | 0 | 11 | -344000 | -155000 |
| 12 | 0, 12 | 0 | 235 | 0 | 12 | -328000 | -33000 |

- For ids 0..19, home point id equals the registration bit index [data]. 121 Home Point entries exist across the 20 records [data].
- Id 17 (zone 238) uses sub-map 1. This shows that the sub-map byte is in use [data].

#### November Eschan Portal map ownership

The November install's `ROM/320/26.DAT` has SHA-256
`d60289184b31f10a2d1aae732a65b8a25f6af15ef714fa0e67d99d7834421422`.
The same decoding rule gives these destination entries in record `0xF613`.

| Destination | Marker ID | Category | Zone | Sub-map | Registration bit |
|---|---:|---:|---:|---:|---:|
| Zi’Tah Portal #2 | 609 | 10 | 288 | 0 | 1 |
| Ru’Aun Portal #2 | 617 | 10 | 289 | 0 | 9 |

In each November pair, Portal #2 was registered and both characters lacked the zone map key item.
After the 49-silt refusal, the reference kept the destination list and reported the missing map.
Kuluu displayed the map sheet while its state probe still published Dialog.
Portal registration and map entitlement are distinct in this scenario.
With the map key item owned (paired 2026-12-24), the reference draws the zone sheet while the cursor is on the Portal #2 row.
The fare prompt, the Nowhere row, Escape and zoning remove it, and the refusal returns to the list with the sheet.
The sheet carries a pulsing marker for every portal of the map and an `Eschan Portal` label on the hovered one.
The map of the sheet lets about a twentieth of the scene through in linear light; the black beside the map image does not.
That figure is a least-squares fit of the frame with the sheet against the same frame without it.
The exact original denial branch remains open.

### R7. Secondary preview (sub-case 2 callback) [bin]

- The callback passes word 0, flag byte 3, and an optional data pointer to another window. The pointer is descriptor bytes 4..31 when byte 2 is nonzero.
- Word 0 = 0xFFFF hides that window.
- The window kind is [open].

### R8. Marker drawing and registration masks [bin]

- The map draws the hovered marker with its category name label.

| Category | Label | Registration source (offset in the 64-byte mask block) |
|---|---|---|
| 0 | Home Point | +0x00 (128 bits) |
| 1 | Telepoint | +0x30 (32 bits) |
| 2 | Survival Guide | +0x10 (128 bits) |
| 3 | Waypoint | +0x20 (128 bits) |
| 4 | Beginner | always registered |
| 5 | ZoneChange | always registered |
| 6 | Atmos | always registered |
| 7 | Up | always registered |
| 8 | Down | always registered |
| 9 | Atmos(S) | +0x34 (32 bits) |
| 10 | Eschan Portal | +0x38 (32 bits) |
| 11 | Ethereal Ingress | always registered |

- Bit k of a mask region is bit (k mod 32) of dword (k div 32). k is the entry's registration bit index.
- A registered marker gets full alpha. An unregistered marker gets the table alpha. That alpha is 0 for every listed category [bin], so unregistered markers are invisible [inf].
- [ref] The inference above does not hold for Home Point crystals on the favorite preview. An unregistered crystal pulses (1.85 s period), and a registered one is steady. See `docs/home-point-preview-crystal-rule-implement-084c-w27-20261224.json` (kuluu-next-zdd.126).
- The pass draws only markers on the shown zone and sub-map.

### R9. c2s 0x114 and s2c 0x063 type 6 [bin]

The coordinator hypothesis is **confirmed**.

- c2s 0x114 has no payload fields. The client sends it only from the marker reset routine. That routine clears both marker buffers and the "mask received" flag.
- The marker reset runs after each map load in the map window state handler. A hover that changes the shown map therefore sends one 0x114.
- s2c 0x063 has a u16 type at +4. Type 6 copies 64 bytes from +8 into the mask block and sets the "mask received" flag.
- The marker loader runs each map update. It copies marker groups only while the "mask received" flag is set.
- So 0x114 requests the registration masks. The map waits for the 0x063 type 6 reply before it loads and filters markers.
- Event 8700 data puts home point index 11 at zone 235 #1 (Bastok Markets #1) [data]. This agrees with the [ref] mask bit 11.
- Other s2c 0x063 types (2, 3, 4, 5, 7, 9, 10) fill other client state. They are out of scope.

## Event 8700 (zone 235) [data]

Event 8700 is in the zone 235 event DAT. It is the fourth event in its actor block. Its bytecode is 8750 bytes with 449 immediates.
A linear sweep is reliable up to offset 4861. Data tables start there.

### Menu queries

| Offset | Opcode | Message | Default | Mask |
|---|---|---|---|---|
| 110 | 0x24 | 6505 "What will you do?" | L7 | #0 |
| 416 | 0x24 | 6517 "Which setting would you like?" | L31 | L32 |
| 534 | 0x24 | 6502 "Set this as current home point?" | #1 | #0 |
| 646 | 0x24 | 6514 "Teleport to which region?" | L22 | L21 |
| 886 | 0x24 | 6515 expansion choice | L22 | L21 |
| 965 | 0xD4.0 | 6519 favorites | L13 | L12 |
| 1190 | 0x24 | 6513 "Teleport? (Current gil: ...)" | L76 | #0 |
| 1658 | 0xD4.0 | 6522 "Delete which?" | #0 | L12 |
| 2152 | 0x24 | 6508 "Teleport where?" | L10 | L9 |
| 2869 | 0x24 | 6508 | L10 | L9 |
| 3135 | 0xD4.0 | 6509 zone-level home point list | L13 | L12 |
| 3322 | 0x24 | 6513 | L76 | #0 |

### Row-slot writes

| Offset | Sub-case | Slot | Category | Id |
|---|---|---|---|---|
| 1896 | 1 | L57 | #0 (Home Point) | L65 |
| 2050 | 1 | L57 | #0 (Home Point) | L65 |
| 3746 | 1 | L59 | #0 (Home Point) | L61 |

Event 8700 uses no 0xD4 sub-cases 2, 3, 4, or 5.

### Favorites setup (subroutine at offset 1819)

- The subroutine loops over favorite index i = 0..8.
- It reads the home point index h from local L(47 + i) through an operand table.
- It skips the entry if a range check against L4 fails, or if h is negative. The exact comparison codes are [open].
- It sets parameter i + 1 to the zone of h, and parameter i + 17 to the number of h. It uses two operand tables indexed by h.
- It writes slot i + 1 = (Home Point, h). Slot 0 is the "None of these." row.
- Message 6519 row k shows `<zone name of param k> #<param 16 + k>`. This matches the setup.
- The home point tables begin: 0 = zone 230 #1, 1 = 230 #2, 2 = 230 #3, 3..5 = 231 #1..#3, 6..8 = 232 #1..#3, 9 = 234 #1, 10 = 234 #2, 11 = 235 #1, 12 = 235 #2, 13 = 235 #3.
- An empty favorite holds index 0, so it renders as "Southern San d'Oria #1." [ref agrees]. Zone-name entry 230 is assumed to be Southern San d'Oria [inf].
- Locals L0..L3, L18, L20, and L29 copy parameters 1..7 at event start. The fill of L47..L55 from these values is [open].

### Dialog rows used (zone 235 dialog DAT)

- 6508: "Never mind.", 16 zone-name rows (params 1..16), "Previous page.", "Next page.".
- 6509: the title has the zone name of param 33. The rows are "Nowhere." and five "Home Point #k" rows with optional suffixes.
- 6514: "none", "favorites", "current region", 24 region rows, "Previous page.", "Next page.".
- 6517: "My current setting.", "Select by region.", "Select by expansion.". The [ref] menu hides the first row through mask L32.
- 6519 and 6522: a first row, then 9 favorite rows (params 1..9 and 17..25).

## Opcode 0x9D (indexed work access)

### General rules [bin]

- The byte after the opcode selects the sub-case. Sub-cases above 0x10 do nothing: ExecPointer does not change and the VM does not yield (stall).
- A "table" operand is a raw u16, not a work operand. It is a byte offset from the start of the current event data, the same base as ExecPointer.
- In event 8700 the table offsets 0x12FE, 0x132E, 0x152E, and 0x172E point into the data tables after offset 4861 [data].
- Work entries in a table are u16 work operands. They go through the normal work decoder. So immediates (bit 15), locals, 0x1000 globals, 0x1700 parameter extensions, and other ranges all work.
- Entry address = table + index × 2 for work entries. For string entries it is table + index × 16.
- The index is a work operand. It is used as a signed 16-bit value.
- Unbounded sub-cases (0..9) do not range-check the index. An out-of-range index reads or writes whatever bytes are at that offset.
- Bounded sub-cases 0x0A..0x10 behave like sub-cases 0..6. They add a bound operand at +8, and the width grows by 2. If the bound is nonzero and index ≥ bound, the index becomes 0.
- Writes to an immediate operand, or to locals 0x50..0x7FF, are rejected by the work decoder (logged).

### Sub-cases

| Sub | Width | Operands | Effect |
|---|---|---|---|
| 0 | 8 | +2 table, +4 dst, +6 index | dst = value of the work operand stored at table[index]. |
| 1 | 8 | +2 table, +4 dst string, +6 index | Copies 16 raw bytes at table + index × 16 into the string work operand dst. Byte 15 is forced to 0. |
| 2 | 6 | +2 table, +4 slot | Registers a shared table: slot (0..63) = (this event data + table, this event's immediate table). Slot ≥ 64 logs an error. |
| 3 | 8 | +2 slot, +4 dst, +6 index | Like sub 0, but reads from the shared table in slot. Its entries are decoded with that table's event data and immediates. An empty or invalid slot logs an error and skips. |
| 4 | 8 | +2 slot, +4 dst string, +6 index | Like sub 1, but from the shared table in slot. Empty or invalid slots log and skip. |
| 5 | 8 | +2 table, +4 value, +6 index | The work operand stored at table[index] = value. |
| 6 | 8 | +2 table, +4 src string, +6 index | Stores the string src (byte 15 forced to 0) into the string work operand whose u16 is at table + index × 16. |
| 7 | 6 | +2 table, +4 index | Subroutine call to the raw u16 offset at table[index]. The return address is the instruction end. The call stack holds 8 entries. On overflow it logs, yields, and does not advance. |
| 8 | 23 | +2 string operand, +4 condition byte, +5 16-byte literal, +21 target | String compare with the inline literal. Condition 0: continue if equal, else jump. Condition 1: continue if not equal, else jump. Other conditions always jump. |
| 9 | 9 | +2 string, +4 string, +6 condition byte, +7 target | Same as sub 8, but compares two string work operands. |
| 0x0A..0x10 | 10 (sub 0x0C: 8) | as sub 0..6, plus +8 bound (sub 0x0C: +6) | Bounded versions of sub 0..6. Sub 0x0C (bounded sub 2) applies the bound to the slot. |

- In every sub-case the table or index lookup restores ExecPointer before the store. Then ExecPointer advances by the width. Sub 7 jumps, and subs 8 and 9 continue or jump.
- The condition is the low 4 bits of the condition byte.

### Event 8700 table dumps (first 12 entries) [data]

| Table | Entries (raw u16 → decoded operand) |
|---|---|
| 0x12FE | 0x002F..0x0037 = L47..L55, then 0x8013 ×3 = immediate 0xFFFFFFFF |
| 0x132E | 0x1003..0x1009 = event params 1..7, then 0x1700..0x1704 = params 8..12 |
| 0x152E | 0x8041 ×3 = #230, 0x8042 ×3 = #231, 0x8043 ×3 = #232, 0x8044 ×2 = #234, 0x8045 = #235 |
| 0x172E | 0x800A, 0x800B, 0x8008 repeated = #1, #2, #3. Entry 9 = 0x800A (#1), entry 10 = 0x800B (#2), entry 11 = 0x800A (#1) |

- Table 0x132E maps index k to message parameter k + 1. It has 7 + 32 = 39 parameter slots.
- At offset 4529 the event loops `9d 05 2e 13 00 80 3d 00` over L61 while L61 < #40. This clears every parameter slot to immediate 0 (#imm[0] = 0).

### Region-list mask (query at offset 646) [data]

- Before the query, the event calls the subroutine at offset 3888. That subroutine builds two region bit sets in L35 and L36.
- After the loop, L21 is copied from L35 or L36, chosen by the page selector L34. Then `10 15 00 08 80` (opcode 0x10, operand #3) applies.
- `3c 15 00 0b 80 0a 80` (opcode 0x3C, #2, #1) is conditional on L59.
- `3d 15 00 1d 80 0a 80` or `3d 15 00 1c 80 0a 80` (opcode 0x3D, #28 or #27, #1) are chosen by L34. Option rows 27 and 28 of message 6514 are "Previous page." and "Next page.".
- Opcodes used in that path: 0x01, 0x02, 0x03, 0x05, 0x06, 0x08, 0x0B, 0x10, 0x15, 0x1A, 0x1B, 0x3C, 0x3D, 0x3E, 0x3F, and 0x9D sub 0.
- See the next section for 0x10 and 0x3C..0x3F.

## Bit array opcodes 0x3C..0x3F

All rules in this section are [bin]. Operand offsets count from the opcode byte.

### Word selection

- The bit index is a decoded work operand. Word offset = index >> 5 (arithmetic shift, signed). Bit = index & 31.
- The word offset is added to the raw u16 operand number before decoding. It is not added to a decoded value or an address.
- Example: destination L12 with word offset 1 accesses L13. Destination 0x1700 with offset 2 accesses 0x1702.
- The decoder then applies its normal range rules to the adjusted operand number.

### Opcodes

| Op | Width | Operands | Effect |
|---|---|---|---|
| 0x3C | 7 | +1 base, +3 bit index, +5 word count | If word offset < count (signed), base[offset] \|= 1 << bit. Otherwise nothing is written. |
| 0x3D | 7 | +1 base, +3 bit index, +5 word count | If word offset < count (signed), base[offset] &= ~(1 << bit). Otherwise nothing is written. |
| 0x3E | 7 | +1 base, +3 bit index, +5 raw jump target | If base[offset] has the bit set, continue. If it is clear, jump to the raw u16 offset at +5. No count operand and no bound check. |
| 0x3F | 7 | +1 dst, +3 a, +5 b | Not a bit operation. dst = a mod b (signed remainder). dst = 0 if a = 0 or b = 0. |
| 0x10 | 5 | +1 dst, +3 shift | dst = dst << shift. Listed because the region-mask path uses it. |

- 0x3C, 0x3D, 0x3F, and 0x10 always advance by their width. 0x3E advances by 7 or jumps.
- The count is the decoded +5 operand. The check is only `offset < count`. A negative bit index gives a negative offset, which passes the check [bin]. Such a write goes to an operand number below the base.
- The 0x3D hypothesis is confirmed: 0x3D is 0x3C with the bit cleared.
- In event 8700, `3d 0c 00 3d 00 0a 80` clears bit L61 of L12 (count #1). `3d 0c 00 22 80 0a 80` clears bit #imm[0x22] of L12 (count #1).
- Region mask path: `10 15 00 08 80` is L21 <<= 3. `3c 15 00 0b 80 0a 80` sets bit 2 of L21. `3d 15 00 1d 80 0a 80` and `3d 15 00 1c 80 0a 80` clear bit 28 or bit 27 of L21.
- So the event starts from hidden rows and clears bits to show "Next page." (bit 28) or "Previous page." (bit 27) [data]. The source of the initial set bits in L35 and L36 was not traced [open].

## Bit field opcodes 0x40 and 0x41

All rules in this section are [bin], except the event example, which is [data].

| Op | Width | Operands | Effect |
|---|---|---|---|
| 0x40 | 9 | +1 first bit, +3 last bit, +5 destination (read and written), +7 value | dst = (dst & ~mask) \| ((value << first) & mask) |
| 0x41 | 9 | +1 first bit, +3 last bit, +5 source, +7 destination | dst = (src & mask) >> first |

- Both opcodes always advance ExecPointer by 9.
- Mask construction: mask starts at 0. For x = 0..31: mask is shifted right by 1 with a **logical** shift (x86 `shr`). Then if first ≤ x and last ≥ x (signed compares), bit 31 is set.
- The result has bits first..last set. A field [0, 15] gives 0x0000FFFF.
- The 0x41 result shift is a **logical** right shift (`shr`). The 0x40 value shift is a left shift (`shl`). The x86 shift count is first & 31.
- Event 8700 offset 38: `41 00 80 01 80 1d 00 04 00` uses #imm[0] = 0 and #imm[1] = 15. It stores bits 0..15 of L29 into L4.
- For a parameter value of 0x1000B, L4 = 11.

## Answers to the requested items

1. Sub-case operands, widths, and state: R1, R2, R3. 0xD4 never writes the answer. The answer path is the query result read after opcode 0x25.
2. Row hiding: R4. Mask bit 0 = first option. Paging rows are ordinary options. No query-level visible-row limit was found [open].
3. Parameters above 7 come from work operands 0x1700..0x171F. Kind 0x38 uses the resource 0x14 zone-name table. `0x0A N` is signed decimal (R5).
4. Map preview: R6, R8. c2s 0x114 is sent after each map load (R9).
5. Event 8700: see its section above.

## Location evidence

These addresses are build-specific. No rule above depends on them.

- VM dispatch: switch at `0x100bc290`, table `0x100bc960`. Handler for 0xD4: `0x100b2280`. Query helper: `0x100b25f0`.
- Work decoder: `0x100af4c0`. Event params `0x10488800`. Extension table `0x10488980`.
- Format job constructor: `0x100c2e20`. Formatter loop: `0x100c1650`. English tag handler: `0x100be760`.
- Query window: getter `0x1015ea30`, constructor `0x1014dd30`, slot reset `0x1014e020`, cursor slot `0x1014e0a0`.
- Map row-hover callback: `0x101f9510` → `0x101f9530`. Secondary callback: `0x1013e6a0` → `0x1013e6d0`.
- Marker table: `+0x6bc` in the map window. Loaded-group bits: `+0x6b8`. Loader: `0x101f9420`. Reset: `0x101f93d0`. Draw filter: `0x101f97a0`.
- Category label table: `0x10382190`. Registration bit tests: `0x101cbc70`..`0x101cbdb0`.
- c2s 0x114 send: `0x100fd5b0`. s2c 0x063 handler: `0x10099270` (registered with id 0x63). Mask block `0x104858c4`. Flag byte `0x10485824` bit 0x08.
- s2c 0x031 mode handler writing params: `0x1009f7c0`.
- Opcode 0x9D handler: `0x100ba190`, sub-case table `0x100ba858`. Raw operand read `0x100afa90`. Work store `0x100af330`. Shared table slots `0x104897f8` (data) and `0x104896e8` (immediates). Call push `0x100b0510`.
- Opcode handlers: 0x3C `0x100b02a0`, 0x3D `0x100b02f0`, 0x3E `0x100b0250`, 0x3F `0x100b61a0`, 0x10 `0x100b0460`, 0x40 `0x100b61e0`, 0x41 `0x100b6250`. Work read with operand adjustment `0x100af4c0`.
- Item-style range table: `0x10372150` (entry for 0xF600..0xF614 at `0x10372268`, parser `0x1015d080`). Range lookup `0x10159eb0`. Record reader `0x1015b9e0`. Byte rotation `0x1015d7f0`. Resource-to-file `0x1025b580`. Coordinate scale constant `0x1032a22c` (0.001).

## Reference observations used

These come from the coordinator: pin `feca21f0`, build `30261006_0`, baseline profile, one registered home point.

- The region menu shows 3 rows per page: "On second thought, none.", "Select from favorites.", then "Next page.". Page 2 has "Previous page.".
- "Which setting" shows only "Select by region." and "Select by expansion.".
- Favorites render "Southern San d'Oria #1." when favorites are zero.
- Hovering a favorite draws a full-screen zoomed destination map. It has a "Home Point" marker and an area-name title. The menu keeps input.
- Each hover sends c2s 0x114 and receives s2c 0x063 type 6, length 0x44. The first data word equals the home point registration mask (bit 11 for Bastok Markets #1).
- Non-destination rows show no map.
- The zone-level list hides the crystal in use.
- Event start: c2s 0x05B option 8 after s2c 0x034, answered by an all-zero s2c 0x05C.

## Survival Guide preview ticks and the registration masks (kuluu-next-f6s0.20.23)

Question: does the Survival Guide destination preview draw every Home Point of the map, or only the registered ones?

Observation (reference pin 4cb22de1, build 30261102_0, local server slot 3, 2026-12-14):

- Fixture: character with `homepoints` first byte 0x13 (bits 0, 1 and 4 set) and every `survivals` bit set, at zone 234.
- Northern San d'Oria has three Home Point markers (ids 4, 5 and 98). Only id 4 has a registration bit here.
- The reference preview of Northern San d'Oria draws one blue tick plus the Survival Guide label.
- Kuluu before the change drew four blue ticks. Kuluu after the change draws one blue tick at the same place.
- So the reference draws only registered Home Points. A Home Point's registration bit index equals its marker id, matching the region layout in R8 and R9 above.
- The reference also draws one small yellow-green tick near Parade Ground (kuluu-next-f6s0.20.25).

#### The yellow-green tick is a Beginner marker (category 4) [ref, data]

- The marker table (record 0xF600 + g, `ROM/320/26.DAT`) holds these entries for zone 231 sub-map 0: Home Points 3, 4, 5, 98, one Survival Guide (id 152), and one category 4 entry (id 578, raw x 8109, y 64477).
- Category 4 is "Beginner". R8 lists it as always registered, so no mask bit gates it.
- The tick sits 30.5 world units south of Home Point 4 (raw y 95000). On the reference frame the tick is 63 px below the blue tick at 1280x720, which matches the sheet scale of about 2.07 px per unit.
- The fixture of the observation had Home Point bits 0, 1 and 4, and all Survival Guide bits. The tick follows the table position and no registration bit, so the class is read from the table position match and from R8, not from a mask toggle.
- Colour: yellow-green, drawn as the CSS yellow-green (154, 205, 50). Condition: every Beginner entry of the shown map, at all times.
- Kuluu draws it in the Survival Guide preview after the registered Home Point ticks (`sheet_ticks` in `kuluu-render-windows/src/hud/event_map_preview.rs`).
- Categories 5 to 8 and 11 (always registered) are settled in the next subsection.

#### Categories 5, 6, 7, 8 and 11 on Survival Guide sheets [ref, data]

- Table survey (`ROM/320/26.DAT`): category 7 (Up) and 8 (Down) entries and category 6 (Atmos) entries sit on Survival Guide destination maps. Category 5 (ZoneChange) occurs only on maps that have Home Points and no guide. Category 11 (Ethereal Ingress) occurs on neither.
- Reference capture, Tavnazian Safehold (zone 26, sub-map 2), guide id 211, Beginner id 562, Up id 287:
  - The sheet draws two ticks besides the guide label. A yellow-green tick (226, 214, 15) is the Beginner marker, 63 px below the label at 1280x720.
  - A teal tick (18, 133, 183) is 169 px further south and 33 px east. The table gives Up id 287 as 86 units south and 18 units east of the Beginner marker. At the sheet scale of about 1.97 px per unit that is 169 px and 36 px, so the teal tick is the Up marker.
  - Both ticks are the same size, about 6 px wide at 1280x720.
  - Draw order against Home Point ticks is not observed on a map that has both.
- Categories 6 and 8 are settled in the next subsection.
- Kuluu draws the Up tick (`UP_CATEGORY`, `TICK_TEAL`) after the Beginner ticks.
- The sheet-image defect seen in this capture is explained below (kuluu-next-f6s0.20.29).

#### Which map a marker's sub-map names (kuluu-next-f6s0.20.29) [ref, data]

- Kuluu picked the sheet as the Nth entry of the zone's map list, where N is the marker's sub-map byte. Zone 26 lists three maps with sub-zone ids 1, 2 and 3. Sub-map 2 therefore took the third map (the Phomiuna Aqueducts art) instead of the second.
- The reference shows the Tavnazian Safehold sheet for sub-map 2. The sub-map byte is the map's sub-zone id: zone 157 has maps 4 to 9 and markers on sub-maps 4 to 9, zone 34 lists its maps as 15, 16, 1 and has markers on sub-maps 1, 15 and 16, and zone 9 has maps 1 to 16 with markers on sub-map 0 and 1 to 16 [data].
- Rule now in `MainDll::zone_map_of_marker`: the record whose sub-zone id equals the byte. Sub-map 0 of a zone that numbers its maps from 1 takes the first record, as before.
- Markers on a non-zero sub-map in the table that carry a Survival Guide (category 2): zones 2, 4, 26 (sub-map 2), 27, 28, 54, 62, 65, 68 (2), 79 (2), 94, 96, 138, 147, 151, 159, 161, 164, 167 (16), 169, 171, 173 (2), 174-176, 184, 190-193, 195-198, 200, 205 (4), 212. Only Tavnazian Safehold sits in a region list that was reachable in this trial; the other guides name dungeon or field maps.
- Live check, reference and Kuluu, Tavnazian Safehold: both show the Safehold sheet with the guide label, a Home Point tick, the Beginner tick and the Up tick at matching offsets from the label.

#### Categories 6 and 8 and the tick shapes (kuluu-next-f6s0.20.30) [ref, data]

- The reference draws ticks as small icons: a pale grey-blue crystal for a Home Point (107, 135, 165 to 125, 159, 182), a yellow-green leaf for Beginner (225, 214, 15), a teal upward arrow for Up (18, 133, 183). Each is about 6 px wide and 14 px tall at 1280x720.
- Fort Ghelsba (zone 141, sub-map 0): Up id 376 at (0.8, 98) and Down id 375 at (19.5, 98) draw as two teal arrows (18, 133, 183), Up pointing up and Down pointing down, the same size and colour. They sit 144 and 163 px right of the guide label at 1280x720 and 92 px above it, which matches the table offsets from the guide at (-143, 7).
- Valkurm Dunes (zone 103, sub-map 0): Atmos id 470 at (368.98, -119.874) draws as a pale grey-white figure with a dark outline, about (190, 176, 162), 117 px right of and 107 px below the guide label (the guide is at (137, 98)). The sheet scale is about 0.5 px per unit.
- Draw order: no sheet that was reachable puts two ticks on one spot. Tavnazian Safehold has both a Home Point (id 64, 5 units north of the guide) and an Up marker, but 125 units apart. The order stays unobserved and Kuluu keeps the table order (Home Point, Beginner, Up, Down, Atmos).
- Kuluu draws Down in the Up teal and Atmos in tan (`TICK_TAN`), as the same upright tick as the others. The icon shapes are not copied.

Kuluu behavior now:

- c2s 0x114 (MAP_MARKERS, header only) is sent when a marker row first appears in a dialog and no masks are known.
- s2c 0x063 type 6 carries the mask block at body offset 4. `ffxi_proto::map_marker_masks` decodes it, and the session publishes it as `SceneSnapshot.map_marker_masks`.
- Until the block arrives, every region reads as all clear. The preview reloads its ticks when the masks change.

Frames (not committed): `j0_ref.png` and `j0_kuluu.png` (before), `k11_kuluu` (after), under the worker scratch directory `build/implement-6f5f-w17/f/`.

Golden: none recorded. The raw type 6 payload is not exposed by either side's state dump, so there is no shared state to compare. The database bytes are the only readback.

## Unresolved questions

1. The window's visible-row limit. The cursor setter keeps a 3-row margin, but the display height rule (question plus 3 rows, or plus 2) was not traced.
2. The answer and cancel values that opcode 0x25 writes to work 0x1000. This includes the value for a cancel key. Opcode 0x25 was not analyzed.
3. The meaning of descriptor bytes 2 and 3 and dwords 1..3 for sub-cases 3, 4, and 5. The kind of window that sub-case 2 drives.
4. Why each hover sends 0x114 when the target map does not change. The reset routine does not clear the loaded-group bits, so marker reload after a reset was not fully traced.
5. The zoom flag that controls the area-name title, and the exact zoom level and centering.
6. How event 8700 fills L47..L55, L9, L12, L21, and L32 from the start parameters. Opcodes 0x3C..0x3F, 0x40, and 0x41 are now described in their own sections. The data flow through them was not traced end to end.
7. The comparison codes in the favorites range check.
8. Event 8700 bytecode after offset 4861 is data tables and is not disassembled. Code beyond those tables was not swept.
9. The source of the zone-level "crystal in use" hide bit. It is probably part of L12, but it was not traced.
10. Zone-name entry 230 was not printed from file 55465. Its value is inferred from the reference row text.
