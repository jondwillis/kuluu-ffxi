# Control codes in game text that Kuluu drops or draws differently

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran.

## Question

Which control codes in the installed English text does Kuluu drop, or draw in another way than the reference?
How many strings use each one, and what does a player see?

## Where it was read

- Text expander 0x100c1650: first bytes through the index at 0x100c2a00, second bytes of 7F through the index at 0x100c2b38.
- Inline tags: 0x100be760 (table 0x100bf25c) for the English kinds, 0x100bdc50 (table 0x100be034) for the kinds from 81.
- The expander has two parameter arrays. Battle messages fill the battle array, events and zone messages fill the event array.
- Log mode to colour row: table 0x1036f8c0, read at 0x1012b160. Colour rows: table 0x1036f720, read at 0x1012b190.
- Kuluu at commit 280258111: `ffxi-dat/src/dmsg.rs`, `ffxi-dat/src/sysmes.rs`, `ffxi-proto/src/text.rs`,
  `ffxi-event/src/runner.rs`, `kuluu-session/src/event_dialog.rs`, `kuluu-session/src/session/battle_text.rs`,
  `kuluu-render-windows/src/hud/chat_panel.rs`, `hud/event_query.rs`, `hud/config_submenu/rows.rs`.
- Counts: `scripts/text_control_code_scan.py`, saved as `artifacts/implement-2d89-w282/text-control-codes.json`.
- The mapping of a second byte to its handler is inferred from the order of the jump table.

The scan read these tables:

| Class | Files | Entries | Distinct strings |
|---|---|---|---|
| Zone text | 328 | 3003063 | 147825 |
| Item text | 14 | 143868 | 91356 |
| Record tables (menu, help, ability, spell, status) | 70 | 114808 | 33695 |
| Monster skill names | 1 | 4864 | 3096 |
| Zone 1001 text, old form | 1 | 10268 | 9690 |
| Result words, status lines, Unity lines (7023, 7029, 7039) | 3 | 1671 | 858 |
| Basic (battle) messages | 1 | 1024 | 778 |
| Interface format strings | 7 | 906 | 738 |
| System messages | 1 | 326 | 312 |
| Emote lines | 1 | 198 | 142 |
| Skill names | 1 | 128 | 128 |

No text layout fits files 81, 82, 85, 86, 87, 95, 39541, 39542, 39557, 55504, 55665, 55673 and 55677.
File 55665 is the auto-translate dictionary. Its brackets are not counted here; see `chat-auto-translate-items.md`.

## Rule: codes with a visible difference

Sorted by distinct strings. "Entries" counts the same string once for each table that holds it.

| Code | Strings (entries) | Reference effect | Handler | Kuluu | Bead |
|---|---|---|---|---|---|
| 1F 0F, log mode 15 | 630 (3462) | An act told in a sentence has the Emotes row colour | 0x1012b160 | General pale yellow; the Emotes row does not reach it | kuluu-next-dwfc.3.44 |
| 1F 97, 7C, 0D, 0E, D6 | 11, 5, 3, 3, 3 | White; the pink of mode 123; Party, Linkshell and a Linkshell 2 row | 0x1012b160 | General pale yellow | kuluu-next-dwfc.3.44 |
| 7F 87 n | 415 (447) | Second verb or possessive form when the entity is marked plural (0x00D and 0x00E, byte 0x27 bit 6) | 0x100c21a5, 0x1008aa60 | The first form until kuluu-next-dwfc.3.45; now by the mark | kuluu-next-dwfc.3.45 |
| 7F 84 n | 106 (115) | Result words of file 7023: Cover!, Resist!, Magic Burst!, Immunobreak!, Critical Hit! | 0x100c18e4 | No text until kuluu-next-dwfc.3.43; now the same words | kuluu-next-dwfc.3.43 |
| Lead byte 88 | 75 (124) | Accented Latin letters | 0x1011ddd0 | Replacement character until kuluu-next-dwfc.3.48; now the letter | kuluu-next-dwfc.3.48 |
| Operand 00 of 05, 0D, 13, 18, 7F 95, 96, 99, B5; 1F 92 before 0A | 28 (1023) | The line waits for the confirm key | 0x100c1650 | The line closed on its own until kuluu-next-dwfc.3.54; now it waits | kuluu-next-dwfc.3.54 |
| Tag 82 | 22 (23) | Two-part monster name | 0x100bdd33 | Blank until kuluu-next-dwfc.3.50; now the two words | kuluu-next-dwfc.3.50 |
| Tag 03 | 19 (561) | The article instead of the number when the value is 1 | 0x100be827 | "1" until kuluu-next-dwfc.3.51; now the article | kuluu-next-dwfc.3.51 |
| 18 n | 17 (3287) | Name of the party member with number n | 0x100c23c3, 0x100e8f30 | Blank until kuluu-next-dwfc.3.47; now the name | kuluu-next-dwfc.3.47 |
| 7F B5 n | 15 (15) | Feral skill name of file 55689 | 0x100c211a | Blank until kuluu-next-dwfc.3.50; now the name, also in a menu | kuluu-next-dwfc.3.50 |
| 17 n | 11 (11) | A motion of the Mog House Moogle, no text | 0x100c27f9 | No motion until kuluu-next-dwfc.3.55; now the motion of each line that Kuluu prints (46, 50, 54) | kuluu-next-dwfc.3.55 |
| Tag 15 | 7 (8) | Monster family name | 0x100bf104 | Blank until kuluu-next-dwfc.3.50; now the singular name | kuluu-next-dwfc.3.50 |
| 1E 02 | 7 (7) | Item colour in raw text | 0x100c27ec | Plain colour until kuluu-next-dwfc.3.56; now the item colour | kuluu-next-dwfc.3.56 |
| 7F 99 n | 6 (6) | Number with four digits | 0x100c1ca5 | Blank in zone text until kuluu-next-dwfc.3.53; now the digits | kuluu-next-dwfc.3.53 |
| Tags 42, 45, 88, 89, 8A in basic messages | 6 (6) | Key item, reward, Unity and bonus lines | 0x100bee87, 0x100befda, 0x100bdf00, 0x100bdf52, 0x100bdfe9 | No line until kuluu-next-dwfc.3.52; now 706, 758, 759 and 782 print. Kuluu reads 711 from the same table. 744 stays blank | kuluu-next-dwfc.3.52 |
| EF2F, EF39, EF43 | 3 (30) | Three mentor marker flags | Font page, not read | Replacement character until kuluu-next-dwfc.3.49; now the rank flag of the Assist lines | kuluu-next-dwfc.3.49 |
| 11 n | 1 (328) | Spell name: the learned Trust | 0x100c2652, 0x100bd990 | Blank until kuluu-next-dwfc.3.46; now the spell name | kuluu-next-dwfc.3.46 |

The last two rows have fewer than 5 distinct strings, but each occurs in 30 entries or more.

### Notes to the rows

- 7F 84: the words come from the fifth battle parameter, one bit each, low bit first. Bank n starts at entry 32 n of file 7023.
  Every basic message uses bank 0. One space separates two words. Case codes do not change the words.
  The parameter is the 31-bit field of a 0x028 result (reader 0x1018e010, load 0x1009e090).
  The main, added-effect and reaction lines of one result share it; the text of the message decides if the words show.
  "Cover! ", "Resist! " and "Magic Burst! " end with a space in the file. "Immunobreak!" and "Critical Hit!" do not, so the next word touches them.
- 7F 84, double words: neither client removes a word. Three groups follow from the table.
  Words in the text and no code: 252, 265, 268, 269, 271, 272, 274, 275, 353, 379, 650, 751, 753, 803. The bits change nothing.
  Magic Burst in the text and the code: 747, 748, 749, 750, 752, 754, 755, 804. Immunobreak in the text and the code: 653, 654.
  Critical hit in the text and the code: 67. 746, 747 and 748 hold the code twice.
  These print the word again only if the server also sets its bit. LSB sets no burst bit with the second group:
  it sends the bit for Swipe, Lunge and a dragoon breath, and the Immunobreak and Resist bits with the plain spell messages.
- 7F 84 after 0x029 or 0x02D: these handlers (0x1009e8d0, 0x1009eb10) write only the first two parameters.
  The reference can thus keep the words of an earlier result. No trial showed it. Kuluu prints no word there.
- Mode 15: the colour of the row is 96, 80, 160 at half scale, the Font Colors default of Emotes.
  Mode 208 has the same row in the reference. Kuluu already draws 208 in a measured lavender, but not on the Emotes row.
- Lead 88: the function that turns a code into a font cell gives trails 40 to 7E the cells of C0 to FE, and trail 80 the cell of FF.
  They are the same cells as lead 85, trails 9F to DE. Trails 81 to 9E lead to later cells, which were not looked at; no scanned string uses them.
  The kanji of lead 88 start at trail 9F.
  The pairs are 8869 (56 strings), 8871 (14), 8867 (2), 8860, 8864 and 8868 (1 each).
- Tag 03: it prints event parameter n, and tag 04 prints battle parameter n by the same rule. For exactly 1 the article of the next item takes the place of the number.
  All 19 strings have the form tag 03, space, tag 29, and both tags name the same count. Code 0A always prints digits.
- Tag 82 prints two rows of file 55473 with a space between: rows 0 to 63 are first words, rows 64 to 127 second words. Each operand is an event parameter.
  Tag 15 is the singular name of a row of file 55690. Tags 82, 15 and code 7F B5 use the low 16 bits of the parameter. A missing row prints no line.
- Tag 88 is a row of the trust speech table (file 55693) and tag 8A a row of the augment text table (file 55692), both by a battle parameter.
  Rows 1944 and up of file 55692 are synthesis conditions, such as 1974 "Craft on Darksday". A missing row prints no line.
- Tag 89 reads event parameter 0, and a value from 1 to 11 prints a Unity leader (menu label row 418 plus the value) in braces.
  Basic message 744 has no other text. A battle message packet fills only the battle parameters, so the value is left over from an earlier event.
  A value of 0 prints nothing, and Kuluu prints nothing.
- EF2F to EF4C: the trail byte is the rank icon index of an Assist line (docs/assist-channel-research-20261202.md, Finding 3).
  EF2F, EF39 and EF43 are mentor ranks 1, 2 and 3 with mastery rank 1.
- 1E 02 and 1E 03 set the colours that the item and key item tags use for their names.
- 7F 87: operand 0 asks the actor and any other operand the target. The answer is one bit for each entity index (table 0x1047e858).
  The 0x00D and 0x00E handlers set it from the part that also carries the HP. It is not the name, the count or the party state.
  The player's own bit also comes from the zone-in block and from 0x037; LSB sends 0 there. Kuluu does not read those two.
  Without the installed table Kuluu prints the singular wording.
- 11 n: the low 16 bits of event parameter n are the spell id. The pending case code changes the name.
- 18 n compares n with the member number of each record (0x0DD byte 0x1A) and takes the first match. 0 is the player. No match prints nothing. 19 n takes record n of the same list of 20 records.
- 17 n: the motion names at 0x1035e518 are, by number, 0 exp0, 1 exp1, 2 gak0, 3 gak1, 4 job0, 5 job1, 6 hap0, 7 hap1,
  8 new0, 9 new1, 10 tlk0, 11 tlk1, 12 dan0, 13 dae0, 14 dan1, 15 dae1, 16 dan2, 17 dae2, 18 dan3, 19 dae3, 20 daz0.
  The Moogle is an actor of model 0x52, 0x3d5, 0x58a or 0x939 (0x100a0080). Without one the code does nothing.
  The client never prints 47 to 49, 51, 53 and 55 to 57 by itself: see mog-house-moogle-lines.md.

## No visible effect, or already the same

- Handled: 01 with kinds 01, 10 to 14, 17, 18, 20 to 2A, 30 to 38, 40, 41, 81, 83 to 87; 02, 03, 07 to 0C, 0E, 10, 12, 14, 16, 1C;
  7F 31 to 38, 80, 81, 85, 86, 88, 8F to 96, 9B, A0 to AC, B0, B1, B4, B7, FB, FC; 1E 01 and 1E 05.
- Double-byte pairs: 87B2, 87B3, EF1F to EF26, EF29, EF2A and lead 85 have a drawing.
- Log modes 09, 0A, 2B, 50, 5A, 79 to 7B, 7F, 81, 83, 88, 8A, 8D, 8E, 92, A1, C8 and D0 have a colour or a colour row.
- FA 40 codes (99 entries) are in the format strings of files 48, 50, 63 and 55649. `xistring.rs` expands only the count test of the search result.
  The other entries belong to windows whose wording Kuluu owns, so no raw code reaches the screen.
- 1E 04 (5 strings, 39 entries) colours only debug lines about path nodes.
- No string has two 1F codes. The reference would keep the last mode and Kuluu the first.
- 1E 05 in the header of a menu (3 strings) loses its colour, because `choice_text` strips it. This is below the limit of 5 strings.

## Unknowns

- 05 n in zone text: one string, entry 195 of all 328 zones, prints a skill name from the battle array. Kuluu leaves it blank.
  No sender was found that fills this array for a zone line.
- File 7039 has 550 entries (485 strings) with tag 89: lines of the Unity leaders. No Kuluu source reads the file.
  It is in table slot 10 of 0x1032e600. The packet that asks for a line was not found.
- 1F 97: mode 151 also goes to two other outputs (0x10127d80) and leaves the log function early.
  Older records see such a line as mode 190 in the log. Whether a message window opens for it was not read.
- File 7029 holds 1029 status names. Kuluu takes status names from another file; a difference between the two was not looked for.
- Zone 1001 text (file 57946) writes 7F 81, 82 and 83 with other operands than this expander reads. No event is known to use it.
- 08 prints another own name while a count at +0x210 of the text object is above 0. What sets the count was not read.

## Codes in fewer than 5 strings

Handlers of these codes were not read further.

| Code | Strings | First place |
|---|---|---|
| 19 n with a suffix | 1 (4 entries) | Zone 256 entry 9902 |
| 13 n | 1 | Zone 256 entry 7801 |
| 0D n | 1 | Zone 210 entry 9235, sound test |
| Tag 16 | 1 | Zone 210 entry 7480 |
| Tag 02 | 1 | Zone 210 entry 7481 |
| 7F 97 n | 1 | Basic message 740 |
| 8557, 8569, 85B6 | 1, 2, 1 | Zone 50 entry 5302, files 55651 and 55650 |

## How to show a string

- `!cs <event>` in the zone, for lines that an event prints. The Beads name the zone and event.
- `!exec player:messageSpecial(<entry>, p0, p1, p2, p3)` for zone lines. It fills the event array only.
  The number is the entry of the installed table. Kuluu can move it to another entry when the server uses other numbers, so compare the text.
- `!exec player:messageBasic(<id>, p0, p1)` for battle lines.
