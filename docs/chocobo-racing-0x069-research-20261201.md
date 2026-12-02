# Chocobo Racing s2c 0x069 and event opcode 0xBF research (2026-12-01)

Static research by survey-e1c4-yb for kuluu-next-f6s0.27.8.1. No client, server or lease was used.
This document gives the layout, the client behaviour and a proposed synthetic fixture.
It describes behaviour in our own words. Wire layouts are stated exactly as interoperability contracts.

## Provenance

| Item | Value |
| --- | --- |
| Reference | `reference/xi-on-anything` pin 4cb22de, no local changes used |
| Build | 2026-11-02, game 30261102_0 (`build/game-installs/30261102_0`) |
| Method | Instruction comments in `generated/all/funcs_*.c`, read as a disassembly. Image base 0x10000000. |
| Zone 70 event DAT | `ROM4/0/75.DAT`, SHA256 8c131c30dedcb8983887c6a80f0b69d6d6b5b0b4a2df3ce48a65f9cf7307b6b4 |
| Zone 70 dialog DAT | `ROM4/1/15.DAT` (file 6490), SHA256 36511a9400d2eef07c88f3c9eb27b031c2991d5096e5ce17566ec683e7990cd9 |
| Race name table (English) | `ROM/187/69.DAT` (file 55688), SHA256 ff1870bc308c941c3f7b4a84e614bc651d1300959a9cf2cebf16a5614be04377 |
| Racecard frames | `ROM/119/51.DAT` (file 39542, "menu    keytops3"), SHA256 e488c2ca6eb41547534faa56ac92ade7b3f7083e68d36aeda383debf7994bb57 |
| Layout lead (not an authority) | `vendor/server/src/map/packets/s2c/0x069_chocobo_racing.{h,cpp}`. It agrees with the pinned handler. LSB has no sender for 0x069. |

## s2c 0x069 wire layout

Handler 0x100f9ce0. The packet table builder 0x100f9c60 registers it for opcode 0x69 at 0x100f9ca8.
The packet is 200 bytes (0xC8). The header word is `0x6469` (opcode 0x69, size 50 dwords).

| Offset | Type | Name | Client use |
| --- | --- | --- | --- |
| 0x00 | u16 | id/size | `69 64` |
| 0x02 | u16 | sequence | not read by the handler |
| 0x04 | u8 | Mode | selects the action below |
| 0x05 | u8 | Index | destination offset, in 12-byte units |
| 0x06 | u8 | Length | number of bytes copied from 0x08 |
| 0x07 | u8 | pad | not read |
| 0x08 | bytes[192] | Data | source of the copy |

The state base is the pointer at 0x104e0f48. Offsets below are relative to that base.

| Mode | Action | Destination |
| --- | --- | --- |
| 1 | Clears the ready flag. Stores u32@0x08 and u32@0x0C. Index and Length are ignored. | RaceParam[0..1] at +0x3be9c |
| 2 | Clears the ready flag. Copies Length bytes. | ChocoboParam at +0x3bea4 + 12*Index (8 records x 3 dwords) |
| 3 | Clears the ready flag. Copies Length bytes. | SectionParam at +0x3bf04 + 12*Index (32 records x 3 dwords) |
| 4 | Clears the ready flag. Copies Length bytes. | ResultParam at +0x3c084 (1 dword) |
| 0 or 5+ | Sets the ready flag (byte at +0x3be98) to 1. | none |

Handler facts:

- There is no bounds check on Index or Length. Mode 4 with Length above 4 writes into the s2c 0x073 board copy at +0x3c088.
- Modes 1-4 never clear the arrays. Old data stays until it is overwritten or the client zones.
- Every mode 1-4 packet clears the ready flag. So the last packet of a set must be mode 5 (or 0).
- The client sends no reply. Nothing waits on the ready flag.

### Record layouts

The record fields come from the event-script readers below, and they agree with the LSB lead.

- RaceParam[0]: bits 0-4 entrant count, bits 5-8 weather. RaceParam[1]: LSB sends 0x80000000 | counter (0-3). No pinned reader of RaceParam[1] was decoded.
- ChocoboParam (12 bytes):
  - Dword 0: bits 0-3 Orders, bits 4-7 Item.
  - Bytes 4-7: STR, END, DSC, RCP stat bytes. Bits 5-7 of each byte are a rank.
  - Dword 2: bits 0-8 DNA (3 x 3 bits), 9-12 Ability1, 13-16 Ability2, 17-19 Temperament, 20-23 Weather, 24 Gender, 25-27 Colour, 28-30 jockey Size.
  - Runner block 65 reads dword 2 bits 28-30 and 25-27, and dword 1. This confirms the Size and Colour positions.
- SectionParam (12 bytes):
  - From[4] and To[4]: eight 4-bit positions. Chocobo n uses nibble n, with the low nibble of byte 0 first.
  - Runner block 65 (first chocobo) extracts bits 0-3 of From and of To. This confirms the nibble order.
  - Trigger: byte 8 User mask, byte 9 Targets mask, byte 10 Param, byte 11 Type.
- ResultParam: eight 4-bit places in the same nibble order.

Trigger types handled by the race task are 0-9, 0x20 and 0x21. That set matches the LSB enum names:

| Type | Name |
| --- | --- |
| 0 | Straining |
| 1 | Speed Apple |
| 2 | Stamina Apple |
| 3 | Shadow Apple |
| 4 | Pepper Biscuit |
| 5 | Fire Biscuit |
| 6 | Gysahl Bomb |
| 7 | Spore Bomb |
| 8 | Fairweather Fetish |
| 9 | Foulweather Frog |
| 0x20 | Race Start |
| 0x21 | Accident |

## State readers

Four getters return a pointer into the arrays. Each returns NULL while the ready flag is 0.

| Getter | Returns |
| --- | --- |
| 0x100f9900 | RaceParam (+0x3be9c) |
| 0x100f9930 | ChocoboParam (+0x3bea4) |
| 0x100f9960 | SectionParam (+0x3bf04) |
| 0x100f9990 | ResultParam (+0x3c084) |

A constant search over the generated code found no other reader or writer of +0x3be98..+0x3c087.
The only caller of the getters is event opcode 0xBF.

### Event opcode 0xBF (0x100bbd80)

Byte 1 selects the sub-operation. The operand at byte 2 is read but not used. Operands are standard event-VM values.

| Sub | Name in debug strings | Operands | Size |
| --- | --- | --- | --- |
| 0x00 | chocoborace_get_raceparam | @4 param index (0-1), @6 destination | 8 |
| 0x20 | get_chocoboparam | @4 chocobo (0-7), @6 param dword (0-2), @8 destination | 10 |
| 0x40 | get_sectionparam | @4 section (0-31), @6 param dword (0-2), @8 destination | 10 |
| 0x60 | get_resultparam | @4 index (must be 0), @6 destination | 8 |

- When data is not ready, the destination gets 0.
- An out-of-range index prints a debug error and writes 0.
- Any other sub value does not advance the program counter, so the script stalls.
- Jump tables: 0x100bbf1c (byte map) and 0x100bbf08. Debug strings: 0x1035e3ac..0x1035e4d8.

### 0xBF users in ROM4/0/75.DAT

| Block (actor) | Events | Reads |
| --- | --- | --- |
| 0 (0x7FFFFFF0, zone/player) | 210 and menu flows | result x2 (tags 11, 13), section x4 |
| 1, 3, 5 (0x01046005/07/09, Alangriche and two other participants) | 420-429/450, 451-461, 462-472 | result x4 |
| 2, 4, 6 (0x01046006/08/0a, Lafaurelle and two others) | 473-481, 482-490, 491-499 | result x1, chocobo x1 |
| 7 (17063947) | 427, 458, 469 | race x1, section x3 |
| 11-25 (0x0104602e-3a, 0x01046045/46) | 479, 488, 497 | chocobo and section |
| 36, 40, 41, 44 | 427/458/469, 473/482/491 | chocobo or section |
| 60 (17064058, blank actor at 0,0,1) | tag 2 (race task) | race x1, section x3 |
| 64 (0x0104600f) | 115, 210 | section x1 |
| 65-72 (0x01046011-18, the eight runners) | 100, 115, 210, 427/458/469 | chocobo x2, section x2, result x1 each |
| 75 (0x01046019) | 115, 210, 100 | section x7, chocobo x2 |
| 86 (0x01046027) | 115, 116, 210, clerk events | chocobo x2 |

Some 0xBF byte matches in blocks 2 and 75 may be data, not code. The per-block counts are byte-pattern counts.

## What the player sees (event 210 path)

Event 210 in block 0 runs when the event actor is the local player. Block 60 also holds an event 210, but that one is a single END.

1. The event closes the chocobor odds board (B4 10) and the racecard (B4 12).
2. It shows dialog 9055: "One moment please while entries are confirmed with CRA headquarters."
3. It sets Work_Zone[9] (p7) to -4. It then polls up to about 30 times. Each poll waits 60 ticks, sets Work_Zone[1] = 5 and runs SENDTAG 0 and 1. SENDTAG sends an event update and parks until the server's s2c 0x05C.
4. The loop ends when p7 becomes -5 or -6.
5. p7 = -5: the event copies the parameters and takes bits 18-23 of p1. It sets up actors 0x0104600c-0f, 0x01046024, 0x01046025 and 0x0104607a. It then starts tag 2 on actor 17064058 (REQSET) and waits for it (REQWAIT). EXECEND follows.
6. p7 = -6, or p7 still -4 after the last poll: dialog 9053, "I'm sorry. Things are a little confusing now with all these entries. Would you mind coming back a little later? Thank you."

The race task (block 60, tag 2) does this:

1. It reads RaceParam[0]. Bits 0-4 go to Work_Zone[0x34] (entrant count). Bits 5-8 are the weather.
2. Weather 1 is replaced by 0. The task then applies STOP_CLOCK with that weather.
3. It places actors 0x01046026, 0x01046019 and 0x0104601f-23.
4. For each section it reads From, To and Trigger, then splits the trigger into Type, User, Targets and Param.
5. Type 0 runs a fade and the 'naks'/'hass' scheduler animations for the straining birds.
6. Types 1-9, 0x20 and 0x21 start actor 0x0104600f tags 6-9 and the task's own tags 3-13 (item cut-ins), then fade in ('fdi0').
7. Each runner (blocks 65-72) reads its own ChocoboParam (colour, size, stats), its nibble of From and To per section, and its place from ResultParam.

Dialog strings are in `ROM4/1/15.DAT`. Other block 0 lines in the race flow:

| ID | Text or meaning |
| --- | --- |
| 9054 | "The other chocobos have not finished resting..." |
| 9039 | not enough gil |
| 9038 | not enough chocobucks |
| 9070 | Enter menu |
| 9509, 9510 | teleport lines |
| 9515 | "★CS Event Race (No. <n>)" (LSB `RACE_NAME_OFFSET`) |

Order constraint: all 0x069 data and the final mode 5 must arrive before the race task reaches its first 0xBF read. Otherwise every read returns 0 and the race uses zero entrants and empty sections.

### Interaction with 0x073 and 0x074

- Event 210 closes both windows that 0x073 (odds board, B4 0F) and 0x074 (racecard, B4 11) feed.
- 0x069 uses separate storage. The only overlap is the mode 4 overflow into +0x3c088 described above.
- 0x074 mode 2 entrant records use the same 12-byte layout as 0x069 ChocoboParam. The racecard row draw reads them, not the 0x069 copy.

## Task 4 answers

### 0x074 mode 4: u32@4, u32@8 and u16@0x0C

0x074 handler 0x100ec2d0 keeps a 276-byte block at +0x3c0cc:

| Block offset | Source |
| --- | --- |
| +0x00 | mode 4 u32@4 |
| +0x04 | mode 4 u32@8 |
| +0x08 | mode 4 u16@0x0C |
| +0x0a | flag byte, gets bit 0x10 |
| +0x0c, +0x10 | mode 1 race params |
| +0x14 | mode 2 entrant records |
| +0x74 | mode 3 names, 20-byte stride |

After mode 4 the handler calls the callback at +0x3c1e8 with argument +0x3c1ec.

- The racecard callback 0x1020aee0 reads only block+0x14 (entrants) and block+0x74 (names).
- A constant search found no reader of +0x3c0cc..+0x3c0db.
- So the three mode 4 fields, and the two mode 1 race params, are stored but never read by the pinned client. A fixture may send any value for them.
- The 0x073 board callback 0x1020ab40 does not read past its own 68 bytes.

### Grade (race name) table file

The chocobor board init at 0x1020aaba asks the language file table for entry 0x1c (call 0x1025cb90). It then loads that file as its name table.

0x1025cb20 selects the language table:

| Table | Selected when | Entry 0x1c | File |
| --- | --- | --- | --- |
| 0x1038bbd0 | Japanese | 55568 | `ROM/187/66.DAT` |
| 0x1038b610 | English (flag bit 7 set) | 55688 | `ROM/187/69.DAT` |
| 0x1038b450 | other | 55808 | `ROM/187/72.DAT` (German text) |
| 0x1038b7d0 | other | 56228 | `ROM/187/75.DAT` |

0x1038b610 entry 0 is 39542, the English keytops3 file. This suggests 0x1038b610 is the English table.

English entries 0-15 of file 55688 (d_msg, inverted bytes):

| Entry | Text |
| --- | --- |
| 0 | "CS Event Race" |
| 1-10 | "Race Type 01" .. "Race Type 10" |
| 11 | "Altana Cup II" |
| 12 | "C1 Crystal Stakes" |
| 13 | "C2 Chocobo Race" |
| 14 | "C3 Chocobo Race" |
| 15 | "C4 Chocobo Race" |

Entries 16-58 are empty. Entries 59-100 hold unrelated synthesis and Mog Bonanza labels.

The 0x073 Ident grade (bits 18-31) presumably indexes this table, but the exact index path was not traced.

### Racecard frames (the "string table")

The racecard row draw 0x1020af30 does not use a string table.
It draws frames from resource "menu    keytops3" (resource 0x101ca200(2), init 0x101c9f20, file 39542 = `ROM/119/51.DAT`).

| Frame | Selector | Drawn |
| --- | --- | --- |
| 455 + rank | bits 5-7 of each stat byte (four ranks) | always |
| 434 + (dword0 & 3) | Orders | only if nonzero |
| 439 + colour | dword2 bits 25-27 | always |
| 444 + gender | dword2 bit 24 | always |
| 462 + weather | dword2 bits 20-23, values 1-8 | always |
| 448 + ability | dword2 bits 9-12 and 13-16 | only if nonzero |
| 446 + (dword0 & 0xF) | low nibble of dword 0 | always |

- Row x offsets: name +0x20 (y+5), ranks +0x3a/+0x68/+0x99/+0xcb, then +0xe0, +0xf0, +0x100, +0x114, +0x14d.
- Row loop 0x1020b150 draws 8 rows, 30 px apart.
- The frame images were not rendered, so what each frame depicts stays open.

## Proposed fixture spec

Six packet-injection fixtures (`kind: packet-injection`, s2c 0x069, size 200).
All of them use header `69 64`, with the sequence filled by the injector. Unlisted bytes are 0.

| ID | @4 Mode | @5 Index | @6 Length | Data at @8 |
| --- | --- | --- | --- | --- |
| cr069-race | 1 | 0 | 8 | u32 8 (weather 0, 8 entrants), u32 0x80000000 |
| cr069-choco | 2 | 0 | 96 | 8 records of `000000006060606000000000` (Orders 0, Item 0, ranks 3, colour 0, gender 0, size 0) |
| cr069-sec0 | 3 | 0 | 192 | sections 0-15, below |
| cr069-sec1 | 3 | 16 | 192 | sections 16-31, below |
| cr069-result | 4 | 0 | 4 | `21436587` (chocobo n finishes place n+1) |
| cr069-end | 5 | 0 | 0 | none |

Section values:

- Positions: chocobo n uses 15 - 2n, which packs to `df9b5713`.
- Section 0 runs From all 0 to the positions, with Trigger `00000020` (Race Start).
- Sections 1-31 hold the positions (From = To = `df9b5713`).
- Section 10 has Trigger `01010001`: chocobo 0 uses a Speed Apple on itself.
- Section 20 has Trigger `80800000`: chocobo 7 is Straining.
- All other triggers are `00000000`.

cr069-sec0 data (192 bytes):

```
00000000df9b571300000020df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571301010001df9b5713df9b571300000000
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
```

cr069-sec1 data (192 bytes):

```
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
df9b5713df9b571380800000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000df9b5713df9b571300000000
```

### Staging

1. Zone 70. Inject in this order: cr069-race, cr069-choco, cr069-sec0, cr069-sec1, cr069-result, cr069-end. Send cr069-end last.
2. Start event 210 with the local player as the event actor, for example `!cs 210`. The block 0 event runs only for the zone/player actor.
3. Answer the event's update with s2c 0x05C that sets p7 = -5 (0xFFFFFFFB). Set p1 bits 18-23 to the wanted value; 0 is the safe default. This needs an event-overlay `onEventUpdate` reply on the zone script, like the update reply in `rendezvous-point-talk-779-781`.
4. A negative control answers with p7 = -6. It needs no 0x069 data.

### expected_reference

- Positive: dialog 9055 "One moment please while entries are confirmed with CRA headquarters." The odds board and racecard close if open. After the -5 update, the race scene plays: eight chocobos with clear weather move through 32 sections. A Race Start cut-in plays at section 0, a Speed Apple cut-in for chocobo 1 at section 10, and a straining animation for chocobo 8 at section 20. The finish order is 1-8.
- Negative (-6): dialog 9053 "I'm sorry. Things are a little confusing now with all these entries. Would you mind coming back a little later? Thank you."
- Without cr069-end (or with a mode 1-4 packet after it): the race task reads only zeros.

Cleanup: none. The client keeps the arrays until new 0x069 packets arrive or it zones.

Limits: client response only. There is no race server state, no betting and no payout.

## Open questions

1. Event actor: does LSB `!cs 210` send the player as the event actor and accept parameters? The overlay route avoids the second need. Confirm both on the lock image.
2. Server silence: if the server never answers SENDTAG, the client probably parks on dialog 9055 with no timeout. A live trial should confirm this.
3. Position scale: is a higher 0-15 position further ahead, and how does a runner interpolate between From and To? Needs a live race render.
4. p1 bits 18-23: their meaning in event 210 is unknown. They are probably a race grade, like the 0x073 Ident.
5. RaceParam[1]: no pinned reader was decoded.
6. Racecard frames 434-470: their images are unknown. Render `ROM/119/51.DAT` to label them.
7. Grade index path: the exact mapping from the 0x073 Ident grade to entries of file 55688 was not traced.
8. Language selection: which of 0x1038b610 and 0x1038b450 the pinned English install selects depends on flag bit 7 of [0x10457bd8]+0x18. That value was not observed live.
9. Event-update payload: the exact 0x05C layout that rewrites Work_Zone[9] needs a check against the Kuluu update decoder.
