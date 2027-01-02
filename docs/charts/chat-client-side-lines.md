# Chat lines and confirm boxes that the client prints from its own rules

Game 30261102_0. Static read only. No client ran for this chart.

Texts: errors 55646, notices 55648, formats 55649, system messages 7031, confirm boxes also 55650, 55651 and 55653.
Entry `n` of the errors table is entry `n - 1` of the older refusal file 47 from entry 98 on.

Read from: the row print `0x1012B220`, errors print `0x1012B2C0`, notices print `0x1012B270`, plain prints
`0x1012B310`, `0x1012B340` and `0x10129090`, system message print `0x100A1AB0`, confirm box `0x10212440`, and every call of each.
Errors print in mode 123 or 122, and notices in mode 121.

"No id" below means that a search of the Kuluu source found neither the text nor the number. A run must confirm each one.

## Counts

| Source | Read | No id in Kuluu before this work | Added here | Left |
| --- | ---: | ---: | ---: | ---: |
| Errors entries with a call | 109 | 40 | 9 | 31 |
| Notices entries with a call | 222 | 21 | 0 | 21 |
| System message calls | 57 | 3 | 0 | 3 |
| Functions that open a confirm box | 59 | 2 texts | 2 texts | 0 |

- The counts leave out PlayOnline lines, empty entries and window labels.
- The work also adds new triggers for seven errors that Kuluu had: 67, 69, 75, 77, 79, 151 and 158.
- The functions that print a line without these shared printers are in [Direct prints](#direct-prints).

## State gate of typed commands

The dispatcher tests each typed command before its handler (`0x10081230`). The 24-byte row of the command table holds a flag word.

| Flag bit | Meaning when set |
| ---: | --- |
| 0x10 | Refused while a window that takes the input is open |
| 0x20 | Runs while K.O. |
| 0x40 | Runs while mounted |
| 0x80 | Runs while something else holds the player: an event, charm or fishing |

If a state is present and its bit is clear, the command is refused. The first line that applies prints:

1. K.O.: 79.
2. Mounted, whichever state stopped the command: 75.
3. Status byte exactly 6: 77.
4. Charmed: 151.
5. Event or another fishing status: 67.

With bit 0x10, the next tests are the open chat log view (66), the room layout (80) and an open window (69).

- Examples: `/say` 0xC3, `/party` 0xE3, `/map` 0x51, `/names` 0x61, `/jump` and `/logout` 0x01, `/attack` 0x141, `/wave` 0x144.
- The recorded K.O. run agrees with this rule for all its words except two. The reference refused `/names`, which has bit 0x20,
  and ran `/shutdown`, which has not. Kuluu requires both 0x20 and 0x80 while K.O., and lets `/shutdown` run.
  That K.O. sets the 0x80 state is an inference from `/names`.
- `/logout` in fishing printed 67 in a recorded run, as the rule says. `slash-commands-jump-refused.md` gives 77 for `/jump` in fishing.
  By this rule 77 needs status 6, and the other fishing statuses give 67.

Kuluu: had one word list for events, one for K.O. and tests in single commands. It now reads the flag word of the install.
The lists stay for an install without a readable table.

## Party words with an alter ego

With one or more alter egos and no other player in the party, six commands print 158 before their handler:
`/partycmd`, `/alliancecmd`, `/join`, `/decline`, `/invite` and `/autogroup`.

Kuluu: had 158 for `/invite`, `/autogroup` and `/partycmd add`. It now has all six, with the member test above.

## Refusals of single commands

| Id | Trigger | Kuluu |
| ---: | --- | --- |
| 139, 142 | `/equip sub` with a second weapon and no Dual Wield | Present |
| 152, 142 | `/equip sub` with a second weapon and no main weapon | Added |
| 153, 142 | The same with a hand-to-hand weapon, great sword, great axe, scythe, polearm, great katana or staff in the main slot | Added |
| 196 | `/partyrequestcmd add` for oneself or an alter ego | Added |
| 197 | The same for a name on the Blacklist | Added |
| 198 | The same while two flags of the own character are set | The Link menu has the text, the command does not. The flags are not named |
| 156, 157, 188 | `/linkshellmes` without a message or the right | Belongs to the requests of `kuluu-next-dwfc.6.7` |
| 159 | `/partycmd add` for a player who cannot be invited | No id |
| System 105 | `/nominate` in a chat mode that has no poll | No id |

## Guild trade receipts

The receipts are s2c 0x082 (buy) and 0x084 (sell). The client picks the line from the item number and the signed `Trade` byte.

| Item | `Trade` | Buy | Sell |
| --- | --- | ---: | ---: |
| 0 | -5 | 163 | 155 |
| 0 | -3 | 154 | 155 |
| 0 | other | 155 | 155 |
| Set | 0 | 129 | 130 |
| Set | above 0 | Trade line | Trade line |
| Set | below 0 | Trade line and 131 | Trade line and 132 |

- The count of the trade line is the absolute value of `Trade`.
- Kuluu had the sell lines 132 and 155 only, and printed nothing for a refused purchase. LSB answers a refused purchase with item 0
  and `Trade` -1. It now follows the table.

## Refusals by the open screen

Bead: `kuluu-next-dwfc.6.15`. The tests run in this order, and the first that applies prints:

1. A typed line while a sub-target cursor is up, for a word without flag bit 0x02: 164. The chat words and the emotes have the bit.
   A macro line over the cursor runs nothing and prints nothing (`0x10080DC0`).
2. The state gate above.
3. Bit 0x10 and the cursor on log window 1 or 2, or its full view: 66. The state is the word `+0x68` of the target object.
4. Bit 0x10 and the room layout: 80.
5. Bit 0x10 and an open window with flag 0x20000: 69. A window that is closing or hidden does not count (`0x10160290`).

The window table is at `0x10373320`: rows of 0x2C bytes, name first, flag word at `+0x24`. Windows **without** the flag, over which a command runs:

- The main menu `menuwind`, Communication `socialme`, the Commands list `playermo`, `subwindo`, and `myroom`.
- Magic, abilities, emotes and mounts: `magselec`, `mgcmenu`, `abiselec`, `abimenu`, `magic`, `ability`, `emote`, `mount`.
- The delivery windows `delivery`, `post1` and `post2`, the event `query`, and the two log windows.

With the flag: `inventor`, `equip`, `statcom`, `inspect`, `trade`, `loot`, the shops, the auction, the macro and equipment set
windows, Config, Search and its results, the party menus, the map, quests, missions, key items and `faqmain`.

| Id | Trigger | Kuluu |
| ---: | --- | --- |
| 66 | Step 3 | Added |
| 69 | Step 5 | Added for every window with the flag. The View House pages are left open: `bankmenu`, `roomlist` and `jobchang` have the flag, `myroom` and `storage` have not |
| 72 | `/mailbox`, `/sendpost`, `/layout`, `/garden` and the menu row in a Mog House of a city outside the client's list of ten | Not built. Every Mog House city of LSB is in the list, so no player reaches it |
| 83 | `/makelinkshell` and `/makelinkshell2` with the trade window of a player open | Added |
| 84, 85 | `/logout` and `/shutdown` over the delivery Send (84) and Receive (85) window | Added |
| 127 | Trade without a target and with nobody to put the cursor on. The menu stays open | Added. Kuluu printed a line of its own |
| 149 | `/attack` with a target argument that cannot be attacked | Added for NPCs. The bare word keeps the server's line, as the matched rows say |
| 164 | Step 1 | The text was present for four words. Now every word without the bit has it |

Kuluu opens a typed line over Items, Status, Equipment and the Link menu only. Over the other windows a macro line is the way to these refusals.

## Refusals of the magic and ability lists

Bead: `kuluu-next-dwfc.6.16`. A row of either list is tested before its target cursor opens. The first test that applies prints.

| Magic (`0x1022E540`) | Id | Ability (`0x10226180`) | Id |
| --- | ---: | --- | ---: |
| Status byte exactly 6 | 77 | Status byte exactly 6 | 77 |
| Mounted | 75 | Mounted | 75 |
| Resting | 81 | Resting | 81 |
| Seated, chairs included | 160 | Seated, chairs included | 160 |
| Inside a Mog House | 68 | Inside a Mog House | 68 |
| Recast left: a Trust spell 191, another spell | 89 | Status 410 or 411 for one ability type each | 189 |
| Job, level or a missing record | 87 | Weapon skill outside battle | 82 |
| MP below the cost | 88 | Weapon skill below 1000 TP, or a TP cost not held | 95 |
| Blue magic: sets just changed 183, spell not set | 181 | Recast left | 92 |
| Two status rules for ids 0x2E0 to 0x2FF | 87 | MP cost not held | 88 |
| Nobody for the cursor to start on | 90 | Trait row | 94 |
| | | Nobody for the cursor to start on | 93 |

- Tables: spells `0x103879C8`, abilities `0x103871EC`, mounts `0x10387268`. Number 1 of the mount table is 76, the wait before a mount.
- Built: 68, 75, 81, 87, 88, 89, 90, 160 and 191 for spells, with 181 for blue magic. 82, 92, 93, 94, 95 and 189 for
  abilities, with the TP cost of dances and the MP cost of wards. 76 for a mount row while the mount wait runs. Text comes
  from the install table by number.
- A dance costs TP (ability types 11, 12, 13 and 16) unless status 376. Types 6 and 10 cost MP unless status 47. The type
  table is `0x10387220`. The costs are the u16 MP at +6 and TP at +12 of the command record.
- 189 prints on the group row: member type 11 under status 411, type 12 under status 410.
- The mount wait is the u32 at 0xF8 of s2c 0x119 (writer `0x10099430`, refusal `0x10228390`).
- 183 is not built. The client starts a 60 s timer only when the u32 at body offset 0x18 of s2c 0x044 (blue magic) changes.
  LSB sends zeros there, so the line cannot print on an LSB server.
- Every refusal of `0x10226180` also dims its row: the row draw (`0x10226090`) asks the same function. Two lines print
  without a dim row: 94 on the trait list, and 93, which is tested after the refusal. Mount rows follow the same rule
  (`0x10227CF0`, `0x10228390`). Built: `refusals::by_ability_row` answers both the row colour and Enter.
- A refused group row prints its line and does not open its list. The group rows of Quick Draw, Stratagems and Ready have
  recast ids of their own (199, 233, 255), so a spent charge refuses only the members. Built.
- Blood Pacts (types 6 and 10) have an MP test and no recast test. Built.
- Type 20 is the monster skill list of Monstrosity. A skill needs the TP at +0x0C of its command record, else error 95.
  Status 376 does not waive it. Built, with the same cost in the TP box. A skill above the monster level is dim and
  prints nothing (byte +0x0F); Kuluu does not list such a skill.
- Typed `/mount` (`0x1007BB90`) has no wait check, so error 76 belongs to the mount list alone. With a name it tests, in
  order (`0x101CD6A0`): resting 81, seated 160, mounted 75, status 6 77, synthesis 78, costume 177, Mog House 68.
  Synthesis is status 44 exactly. Mog House is the zone-in flag 0x100, so another player's Mog House counts too. Built.
- The test comes before the name is read, so an unknown mount gets the same line. Without a name it is a command error.
- 78 is reachable: the state gate that holds typed commands (`0x10087070`) names fishing statuses, not status 44.
- 77 needs status 6, which LSB does not send. The state gate prints it before `/mount` can.

## Auction House result lines

The s2c 0x04C result byte picks the line. Kuluu prints it when the packet arrives (`result_lines` in `kuluu-session`).

| Command | Result | Line |
| --- | --- | ---: |
| Any | 0xFF | Notice 62 |
| Any | 0xF5 | Error 186 |
| 2 (open) | 0xF6 | Notice 45 |
| 2 | Any other than 1 | Notice 62 |
| 5 (sales status) | 0xF6 | Notice 45 |
| 4 (fee quote) | 0xF3 | Error 109 |
| 12 (stop a sale) | 0xE4, 0xE5 | Error 111 |
| 14 (bid) | 0xE4, 0xE5 | Error 112, after the hold, in place of the bid line |
| 14 | 2 | No line |
| 14 | 1, any other | The "buy" or "unable to buy" line |

- A result other than 1 at command 2 opens no menu. Command 2 with 0xFF prints notice 62 twice.
- The bid handler is `0x101D8FB0` (result table `0x101D906C`, jump table `0x101D905C`).
- A bid with 0xF5 or 0xFF also prints "unable to buy" in Kuluu. The reference result table gives the same; not compared.
- Not built: command 10 (place a sale) with result 2 prints nothing in the reference, and Kuluu prints "Failed to place
  merchandise".
- Result 0xFF of any command prints notice 62 and then closes the first Auction House window by name (`0x100A3AC0`,
  `0x1015FEE0`). With no such window open it only prints. The close handler of that window (`0x101DB940`) closes every
  other Auction House window. Not built: LSB sends results 0, 1, 0xC5, 0xE5 and 0xF6, never 0xFF.
- The same close handler prints a held bid line at once (`0x101D9090`). A bid answer that comes after the close also
  prints at once (`0x101D8FB0`).
- The player can close the window during the hold. Only the line (`0x101D9090`) and one window handler that sets the
  state of an element (`0x101DA8A0`) read the hold mark, so no key test refuses the cancel. The bid send also sets a
  mark that the line clears (`0x101DAB80`). What that mark draws was not read.
- Enter on a row of the bid list or of Sales Status before the result of an own bid prints error 110, plays 4 and
  opens nothing (`0x101D9B50`). The send sets the flag (`0x101DAB80`), and the result clears it (`0x101D8FB0`), as does
  `0x101DB8B0`. The list plays 4 because its confirm handler reports failure (`0x101F85B3`). The bid question closes on
  its own answer, so no second question can be reached while the flag is set. The flag is clear during the hold.
  An earlier version of this chart read the test as the test of the bid question. That was wrong.
- Built, not compiled: Kuluu prints a held line when the player closes the Auction House, and a later answer at once.
  While a bid waits, the keys work, and a row of the bid list or of Sales Status answers with error 110 and sound 4
  (`refused_for_unanswered_bid`). The session also drops a bid command that arrives before the result.

Error 176 comes on Enter on a Sell row (`0x101DAE20`, `0x100FECD0`), before the partial stack note and before error 109.
The item record must have charges (+0x2D), extdata byte 0 must be 1, and byte 3 must have bit 0x10 or 0x20. LSB sets 0x10
below the maximum and 0x20 at zero, so Kuluu compares the charge count with the maximum. Nothing opens.

## Refusals of other menus

| Id | Trigger | State |
| ---: | --- | --- |
| 45, 62, 109, 111, 112, 186 | The Auction House table above | Built |
| 152, 153 | The Equipment menu asks the same test as `/equip` (`0x10133BD0`) | Built |
| 184 | A change in the automaton screen while an own pet with the automaton's name is out | Built |
| 187 | Row 2 (Mode Switch) of the Merit Points menu under status 143, 257 or 269 (`0x1014ACD0`) | Built |
| 190 | The Mog Garden row of the exit list without its flag, which also dims the row (`0x101D7B10`) | Built. Kuluu always dims the row |
| 108 | A bid with no free row among eight sale rows (`0x101DAB80`) | Not built: LSB holds at most seven sales, so it cannot print |
| 110 | Enter on a bid list row or a Sales Status row while the flag of an own bid is set (`0x101D9B50`). The s2c bid result clears it | Built |
| 128 | The shop buy window with no free slot in the inventory (`0x10211290`) | Not built: a matched row of `vendor.json` records no line for this case |
| 194 | Emote List: Enter on a chair row whose bit in s2c 0x11A is clear (`0x10227280`, `0x10227550`). `/sitchair` prints nothing | Built, with the three deeper lists of the window |
| Notice 15 | A synthesis send with more than eight units in the ten slots (`0x101E1D40`). It comes before errors 99, 140, 81 and 100 | Not built: the Kuluu count control stops at eight units, so the state cannot occur. The reference control is not read |
| Notice 296 | Storage window of a safe: Enter on a furnishing that stands on the other floor (`0x101DE220`, `0x101F4370`). Its row is dim red, 0x80602020, against dim grey for one of this floor (`0x101DC7F0`, `0x101DD380`). The Layout list leaves these rows out (`0x101F5840`) | Built in the storage window. `0x101D75B0` must also be false; Kuluu takes that as inside the Mog House |

- The recorded eighth Auction House listing prints notice 55, so LSB does not send 0xF3 there.
- `0x101FCFD0` prints error 138 on a timer, not 128.
- Not read: the two client-side sale steps that also print 109, and "an item in a trade slot".

Emote List rows (file 96, `ROM/327/122.DAT`; texts in file 55676): 32-byte records with the row id, two text entries, the
id of the row that opens its list, the command word and its argument. Record 0 is blank and no list shows it: the
first list starts at `/aim`. `/bell`, `/jobemote` and `/sitchair` have no word
and open a list of 25, 22 and 13 rows. Escape returns to the row that opened the list. A row whose 0x11A bit is clear is
dim. Enter on such a job emote sends it at once, without the target cursor, and with the error sound. Errors 176 and 194
also play the error sound.

The row on which a list opens:

- The window keeps the last row of each list, in eight slots of a list id and a row (`0x106681EC`).
- A cursor move writes the slot of the open list (`0x10226980`). Opening a deeper list (`0x102270B0`) and going back
  (`0x10227110`) write it too. Moves during Manual Sort do not.
- Opening from Communication (`0x10226A70`, `0x10226F70`) always shows the first list, on its kept row.
- A deeper list also opens on its kept row, or on its first row before any visit.
- A kept row past the end becomes the last row (`0x102231A0`).
- Each opening scrolls from the top only until the row shows. So row 13 and later are the last visible row (`0x10222F10`).
- The slots are cleared only when the client makes the window object (`0x10226AE0`).

Built: `EmoteListState::cursors` and `remember_row`. After a Manual Sort the reference keeps the new row at the next move,
and Kuluu keeps it at once.

## Confirm boxes

59 functions open a confirm box. Owner of the open ones: `kuluu-next-dwfc.6.17`.

| Id | Box | Kuluu |
| ---: | --- | --- |
| Notice 237 | Paste over a macro set | Built, see below |
| Notice 238 | Delete a macro set | Built, see below |
| Notice 246 | Remove all Maze Runes | The word is in the source; the box was not compared |
| 55651: 73, 76, 632 | Cancel the logout, temporary logout or shutdown | Not compared |
| 55651: 56 | Place merchandise on auction | Not compared |
| 55653: 45, 47 | Cancel a trade, leave the Mog House | Not compared |
| 55650: 184 | Disband with the adventuring fellow | Not compared |

Also not compared: 55651: 709 (experience points reset) and 55653: 50 (nourish the plant). Most other boxes with a constant id
have their text in Kuluu; notice 26 belongs to PlayOnline. Twelve functions take a text built at run time.

### Macro sets

The boxes belong to the Options window of the macro grid (`0x101A7750`). Its three rows act on the button under the cursor.
When input action 0xA8 of group 0x3E is held for more than 30 ticks, the same three rows become copy, paste and delete of the **set**
(`0x101A7510`). Paste and delete then ask 237 and 238. Row help: system group 14, entries 668 to 670. Copy asks nothing.

- Action 0xA8 has no key of its own in the key table (`0x1036E6E8`), so both keyboard layouts give the same result.
- Its test (`0x101249B0`) is true while Ctrl, Alt, or one of the two pad palette triggers is down.
- The count returns to 0 on release, and the rows act on the button again. Enter and the arrows work with Ctrl or Alt down,
  but Numpad + does not. The player gives the box the cursor first and then holds the key.
- Paste is dim until a set is copied. The copied set is forgotten when the book list closes (`0x101A7B30`).
- Both boxes open on No (fourth argument of `0x10212440`).

Kuluu had the button rows only. It now follows this rule, with 1 second for the 30 ticks. The help line under an open question is an inference.

### Notices without a box

| Id | Use | Kuluu |
| ---: | --- | --- |
| 130, 132, 133 | Texts that the client sends to the GM (`0x100E3570`), as the calls show: a question in an event, a question that an event cancels, and a cancel | No gap of a printed line. The player sees nothing. Compare the reply of the GM question packet instead |
| 191 | Below a search list that was cut (`0x1020C240`) | Missing; built. Printed when the rows are fewer than the count. LSB sends 40 rows at most, in frames of 20. Kuluu read the first frame only and now reads all |
| 4 | Region Info: an area under no country's control (`0x101E98F0`) | Missing; built. It needs owner value 6 in s2c 0x05E (`0x101E96C0`: help kind = owner + 3). LSB never sends 6 |
| 195 to 209, 213, 214 | Help Desk (`0x10218060`) | `kuluu-next-dwfc.6.17`, worker w304 |

## Direct prints

These functions build the text themselves and call the log (`0x10129090`) or the plain prints of mode 121 (`0x1012B310`) and
123 (`0x1012B340`). Text sources: formats are file 50, and entries 0 to 81 are also in 55649. Errors are 55646 and notices are 55648.
"Same" rests on a matched row, or on the same text and trigger in the Kuluu source where the note says so.

| Verdict | Functions |
| --- | ---: |
| Same | 50 |
| Different or missing, built here | 7 |
| Missing, owned by a Bead | 3 |
| Auction house, not compared here | 2 |
| Not reachable in play | 10 |

The count leaves out the five shared printers and the log's own line wrapper (`0x10137A70`).

| Function | Condition | Text | Mode | Verdict |
| --- | --- | --- | --- | --- |
| `0x101530A0` | A trade offer is sent | Format 20 | 121 | Same |
| `0x101DE260`, `0x101DE2E0`, `0x101DE350` | Bazaar: purchase answer, closed midway, visitor in and out | Notices 40, 41; formats 14, 15; error 124 | 121, 123 | Same |
| `0x101EEDE0` | Guild shop closed: hours, holiday | Formats 25, 26 | 121 | Same |
| `0x10205060` | Party or alliance invitation | Formats 3, 4 | 135 | Same |
| `0x1007D9C0`, `0x1007DC00` | `/partyrequestcmd add` | Format 118 | 135 | Same |
| `0x100A2610` | s2c 0x11D: request, end of a request | Formats 119, 120 | 135 | Different; built |
| `0x10206890` | Party > Distribution | Notices 194, 0; format 2 | 121 | Different; built |
| `0x10080390` | Linkshell message | Format 52 | 205, 217 | Same |
| `0x10080570` | Linkshell message: who may write | Notices 188 to 190; error 156 | 205, 123 | Missing; built |
| `0x10080370` | Linkshell message: refused | Error 158 | 123 | Missing; built |
| 14 command handlers | Own lines of `/say`, `/shout`, `/yell`, `/tell`, `/party`, `/linkshell`, `/linkshell2`, `/unity`, `/assistj`, `/assiste`, `/emote`, `/echo`, `/ver` and one more chat word | Formats in the program | By channel | Same |
| `0x1007CAB0`, `0x1007CBA0` | `/playtime`, `/clock` | Formats 46, 47, 58, 66 | By command | Same |
| `0x1007BC10`, `0x10079D40` | `/recast`, answer of `/translate` | Format in the program; formats 103 to 106 | 121 | Same |
| `0x1007EC90`, `0x1015A830` | `/groundtargetst`, `/focustarget` | Notices 318, 319, 314; error 195 | 121, 123 | Same |
| `0x1020C240` | Player search result count | Formats 5, 6, 53 | 121 | Same |
| `0x101F9C60` | Map without the map item | Format 7 | 121 | Same |
| `0x1019D9D0`, `0x101D2240` | Idle warning; screenshot saved or failed | Format 43; notice 66 with format 110, error 141 | 121, 123 | Same |
| `0x101A33F0`, `0x101A35B0` | A macro file with bad data | Error 200 | 123 | Same text and trigger in the source |
| `0x101BEE50` | Term filter without its word file | Notice 346 | 123 | Same |
| `0x100A21C0` | Ballista Scout | Format 57, notice 223 | 121 | Same |
| `0x100A31D0`, `0x100A3240` | Server message | Format 34 | By packet | Same |
| `0x100A0200`, `0x100A02D0`, `0x100A03C0` | An event starts during an event | Notice 129 | 191 | Same text in the source; trigger not compared |
| `0x10077E30` | A command that the client refuses | Error text of the command | 157 | Same |
| `0x100D9B20`, `0x100D9E50` | Battle and basic messages of the server | Server text tables | By message | Same |
| `0x101DE220`, `0x101F4370` | Storage: a furnishing of the other floor | Notice 296 | 121 | Built; not compared |
| `0x10227550` | A chair that the player does not have | Error 194 | 123 | Built; not compared |
| `0x101F4690` | Drop of a protected item | Format 48 | Message box | [Different; built](#second-drop-question) |
| `0x101DF690` | Bazaar purchase window with a tax of 1 percent or more | Format 19 | Help line | Missing; built, see [below](#bazaar-tax-note) |
| `0x10207960` | Window of a pending invitation | Formats 0, 1 | Help line | Missing; built, see [below](#invitation-window) |
| `0x101D8970`, `0x101DAE20` | Auction: fee before a listing; refused listing | Formats 28, 29; format 27, error 176 | 121, 123 | Formats 28 and 29: same text. Format 27 had a fixed 12; it now has the stack size of the item. Error 176, a charged item that is not full: built, not compared |
| `0x100024F0` | A debug switch: model position and icon number | Formats in the program | 121 | Not reachable |
| `0x101DA5D0`, `0x100A9700`, `0x100CEE00` | No caller found | - | - | Not reachable |
| `0x10098610` | s2c 0x0B7: list of user names and numbers | Formats in the program | Log | Not reachable: a service list |
| `0x10200EB0`, `0x10200F30`, `0x102010C0`, `0x102023F0` | Friend messages of PlayOnline: failed send, reading | Formats 45, 111, 112 | 123, 18 | Not reachable without PlayOnline |
| `0x100767C0` | s2c 0x05A with a refused text (`0x100A06E0`, through `0x100767F0`): /aim without a ranged weapon | Notice 102 | 121 | Same |
| `0x100A1580`, `0x100A2580` | s2c 0x014 (text at 0x0C) and s2c 0x016 (text at 7) | Text of the packet | 191 | Same |
| `0x100C3480` | Queue tick of the message manager (`0x100C33D0`): prints each battle and system message after its wait | The queued line | Of the message | Same |
| `0x101DED50` | Reply to a search comment request (`0x1020CA50`) | Header and three comment lines | 204 | Same |
| `0x101ED100` | Failed delete of a PlayOnline friend message (`0x101ECFA0`, `0x100E82E0`) | Two texts of the caller | 121 | Not reachable: the pinned runtime and LSB have no PlayOnline messages |

### Requests to join

s2c 0x11D carries a status byte at body byte 7.

- 0, a request: a name on the Blacklist changes nothing. Another name goes to the front of the View Request list with the current time.
  Format 119 prints if the name is new, or if at least 180 clock units passed since its last request.
  The clock is taken as seconds; the unit is an inference.
- 1, the end of a request: the name leaves the list. Format 120 prints only if the list held the name.
- Another value changes nothing.

Kuluu: read no status byte, so the end of a request printed and listed a new one. It now follows this rule.

### Party treasure setting

Party > Distribution prints before its rows open, for the leader and for a member:

1. Notice 194, if the player's actor has a team word (Ballista and similar).
2. Format 2 with the quartermaster's name, or notice 0 if there is none.

The quartermaster is the first member of the own party with flag 0x10, if the own party has number 0.
Else it is the first member of the alliance with flag 0x20. The flags are those of s2c 0x0C8 and 0x0DD.
That the actor field of rule 1 is the team word is an inference from its writers.

Kuluu: always printed notice 0. It now follows this rule. The snapshot has a new field, `party_quartermaster`.

### Linkshell message answers

s2c 0x0CC: the low four bits of body byte 0 are the status. The word at body byte 152 is the form.

| Form | Status | Line |
| --- | --- | --- |
| 3 | 0 | Write level (body byte 1, bits 2 and 3): 0 notice 188, 1 notice 189, 2 notice 190, mode 205 |
| 1, 3 | 3 | Error 158 |
| 1, 2 | 0, 5 | The message |
| 1, 2, 3 | Other | Error 156 |

Form 6 answers as form 3, but status 3 gives error 156 there. No server source uses it, and Kuluu does not read it.

Kuluu: ignored form 3 and read no status. It now follows this table. A form 1 or 2 with status 0 needs bit 0x40 of byte 0
in the reference. Kuluu does not test that bit.

### Second drop question

Items > Drop asks `Dispose of item?` in the stacked `sortyn` box. Yes there runs `0x101F4690` with the held item.

The item drops at that Yes unless one of these holds:

- Its DAT flags hold Rare (`0x8000`) or Ex (`0x4000`), the bits that `ffxi-dat` decodes.
- It is item 513, a linkshell.
- It is a weapon or armor piece (item type 4 or 5) whose extdata byte 0 is 2, and its id is not listed at `0x1037E440`.
- It is a weapon or armor piece whose extdata byte 0 is 3. The list does not apply.

The list holds 50 item ids and only excludes: a listed id is not augmented by kind 2 (`0x101CCE70`, `0x101CCF60`).
Both tests also need an id that takes augments at all (`0x100FEF10`).

Otherwise the side-by-side `comyn` box opens with format 48, `Really dispose of the %s?`, with the item's list name.
It opens on No. Left and Right toggle the button. Cancel answers No. No count prompt precedes either question.

- No on the second question keeps the item. The Use and Drop box (`iuse`) is still open under it.
- Yes drops the whole stack that the slot holds, and closes `iuse` (`0x101F45C0`).
- A linkshell then asks notice 343 and notice 344, each on No. Only the third Yes drops it (`0x101F4610`, `0x101F4650`).

The only caller of `0x101F4690` is the Drop row of the item command box (`0x101F4970`).
The linkshell menu and the delivery box ask their own questions.

No or Cancel on the first question closes only `sortyn`, so `iuse` stays open with the cursor on Drop.
The stored frame `artifacts/survey-8409-l/ref/q04-drop-cancel.png` shows it for No.

### Bazaar tax note

The help line over another player's wares is entry 47 of 55651 ("Purchase merchandise."). With a tax it is format 19:

- The rate is the tax word of the last s2c 0x105 record with a price above 0 (`0x100E0370`, read by `0x100E0350`), in hundredths of a percent.
- The note shows the whole percent, cut down: 550 gives 5. A rate below 100 keeps the plain line.

Kuluu: always showed the plain line. It now follows this rule with the rate of the last listed ware. No zone of the local server
data sets a tax, so a comparison needs an injected record.

### Invitation window

The Party row of the main menu (`0x10202CF0`) opens window `prtyjoin` while an invitation is pending. Without one it opens the Party rows.

- The frame reads "Accept Invite?" with the rows Yes and No, one above the other (layout and sprites of `ROM/119/51.DAT`). The cursor starts on
  Yes; a recorded state shows the window over the main menu with row 0 of 2 (`docs/feature-census-layout-witnesses-t17.json`).
- The help line is format 0 for a party invitation and format 1 for an alliance one, with the inviter's name. The window writes it again
  after each cursor move (`0x10207960`), so the row helps "Accept invitation." and "Decline invitation." do not stay.
- Yes sends c2s 0x074 with 1, and No sends 0. Both clear the invitation and close this window (`0x102079E0`). The main menu stays.
- Escape closes the window and keeps the invitation.

Kuluu: opened the Party rows. It now opens this window. The snapshot has a new field, `party_invite_alliance`. The help-bar title is not read;
Kuluu keeps "Party" there.

## Not read

- The unit of the 180 limit of a repeated request to join.
- The writers of the state word `0x1047E5AC` and of the chat log view state.
- Whether a chat line can open over each window with the flag that error 69 tests.
- The order of the trade line and the notice of a partial guild trade. Kuluu keeps the recorded order: notice first.
