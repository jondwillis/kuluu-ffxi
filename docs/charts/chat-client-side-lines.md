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
| Functions that open a confirm box | 59 | 2 texts | 0 | 2 texts |

- The counts leave out PlayOnline lines, empty entries and window labels.
- The work also adds new triggers for seven errors that Kuluu had: 67, 69, 75, 77, 79, 151 and 158.
- About 75 direct prints of format entries were listed and not compared with Kuluu.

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
- Left: the ability type 20 TP check (`0x1022627E`). The reference also dims a refused ability row (`0x10226090`); Kuluu does
  not. Typed `/mount` has no wait check. 77 needs status 6, which LSB does not send.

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
- Not built: the reference closes the window on 0xFF. Command 10 (place a sale) with result 2 prints nothing in the
  reference, and Kuluu prints "Failed to place merchandise".

## Refusals of other menus

| Id | Trigger | State |
| ---: | --- | --- |
| 45, 62, 109, 111, 112, 186 | The Auction House table above | Built |
| 152, 153 | The Equipment menu asks the same test as `/equip` (`0x10133BD0`) | Built |
| 184 | A change in the automaton screen while an own pet with the automaton's name is out | Built |
| 187 | Row 2 (Mode Switch) of the Merit Points menu under status 143, 257 or 269 (`0x1014ACD0`) | Built |
| 190 | The Mog Garden row of the exit list without its flag, which also dims the row (`0x101D7B10`) | Built. Kuluu always dims the row |
| 108 | A bid with no free row among eight sale rows (`0x101DAB80`) | Not built: LSB holds at most seven sales, so it cannot print |
| 110 | A bid confirm while the flag of an earlier bid is set (`0x101D9B50`). The s2c bid result clears it | Not built: Kuluu takes no input while a request is open. Check whether the reference lets a second confirm through |
| 128 | The shop buy window with no free slot in the inventory (`0x10211290`) | Not built: a matched row of `vendor.json` records no line for this case |
| 194 | No direct errors print and none of the three tables holds this id | Counted as no gap. `/sitchair` (`0x1007C390`) prints nothing |
| Notice 15 | A synthesis send with more than eight units in the ten slots (`0x101E1D40`) | Not built: the Kuluu count control stops at eight units. Check the reference control |
| Notice 296 | Layout, a furnishing with flag 0x40 at byte +0x11 while `0x101D75B0` is false (`0x101DE220`, `0x101F4370`) | Not built: Kuluu lists only the furnishings of its floor |

- The recorded eighth Auction House listing prints notice 55, so LSB does not send 0xF3 there.
- `0x101FCFD0` prints error 138 on a timer, not 128.
- Not read: the two client-side sale steps that also print 109, and "an item in a trade slot".

## Confirm boxes

59 functions open a confirm box. Owner of the open ones: `kuluu-next-dwfc.6.17`.

| Id | Box | Kuluu |
| ---: | --- | --- |
| Notice 237 | Paste over a macro set | Not built, see below |
| Notice 238 | Delete a macro set | Not built, see below |
| Notice 246 | Remove all Maze Runes | The word is in the source; the box was not compared |
| 55651: 73, 76, 632 | Cancel the logout, temporary logout or shutdown | Not compared |
| 55651: 56 | Place merchandise on auction | Not compared |
| 55653: 45, 47 | Cancel a trade, leave the Mog House | Not compared |
| 55650: 184 | Disband with the adventuring fellow | Not compared |

Also not compared: 55651: 709 (experience points reset) and 55653: 50 (nourish the plant). Most other boxes with a constant id
have their text in Kuluu; notice 26 belongs to PlayOnline. Twelve functions take a text built at run time.

Macro sets: the boxes belong to the Options window of the macro grid (`0x101A7750`). Its three rows act on the button under the cursor.
When input action 0xA8 of group 0x3E is held for more than 30 ticks, the same three rows become copy, paste and delete of the **set**
(`0x101A7510`). Paste and delete then ask 237 and 238. Row help: system group 14, entries 668 to 670. Copy asks nothing.
Kuluu has the button rows and a box for a macro book, and no set rows. The key behind action 0xA8 is not read.

Notices without a box:

| Id | Use | Kuluu |
| ---: | --- | --- |
| 130, 132, 133 | Texts that the client sends to the GM (`0x100E3570`), as the calls show: a question in an event, a question that an event cancels, and a cancel | No gap of a printed line. The player sees nothing. Compare the reply of the GM question packet instead |
| 191 | Below a search list that was cut (`0x1020C240`) | No id. Needs a search with more results than the server returns |
| 4 | Region Info: an area under no country's control (`0x101E98F0`) | No id |
| 195 to 209, 213, 214 | Help Desk (`0x10218060`) | `kuluu-next-dwfc.6.17`, worker w304 |

## Not read

- The writers of the state word `0x1047E5AC`.
- Whether a chat line can open over each window with the flag.
- The order of the trade line and the notice of a partial guild trade. Kuluu keeps the recorded order: notice first.
