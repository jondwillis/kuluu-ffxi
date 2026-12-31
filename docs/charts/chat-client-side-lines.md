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
The lists stay for an install without a readable table. The window test covers the Items, Equipment and Status windows only.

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
| 149 | `/attack` with a target that cannot be attacked | No id. Kuluu prints the server's line |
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

Owner: `kuluu-next-dwfc.6.15`.

| Id | Trigger | Kuluu |
| ---: | --- | --- |
| 66 | A command with bit 0x10 over the chat log view | No id |
| 69 | A command with bit 0x10 over any other input window | Three windows only |
| 72 | `/mailbox`, `/sendpost`, `/layout`, `/garden` and the menu row while the Moogle is away | No id |
| 83 | `/makelinkshell` and `/makelinkshell2` during a trade | No id |
| 84, 85 | `/logout` and `/shutdown` over the delivery Send and Receive windows | No id |
| 127 | Trade with nobody in range | No id |
| 164 | A command over a sub-target cursor in an event | Not compared |

## Refusals of menus and actions

Owner: `kuluu-next-dwfc.6.16`. Kuluu has no id for these.

| Id | Trigger |
| ---: | --- |
| 76, 89, 95, 181, 183, 189, 191 | Spell and ability refusal rows, by number |
| 90, 93 | A spell or an ability without a valid target |
| 87 | Automaton and blue magic sets: job or level |
| 108 to 112, 186; notice 62 | Auction: bid limit, seven sales, pending bid, full bag, closed |
| 128 | Shop purchase with a full bag |
| 152, 153 | The Equipment menu. `/equip` has them |
| 184 | Automaton equipment while the automaton is active |
| 187 | A menu action under a level restriction |
| 190 | Mog Garden without its requirements |
| 194 | A chair that the player does not have |
| Notice 15 | Too many synthesis materials |
| Notice 128 | An item that is in a trade slot already |
| Notice 296 | Layout: a furnishing of the other floor |

The tables that map a spell or ability refusal number to its row were found (`0x103871EC`, `0x10387268`, `0x103879C8`) and not decoded.

## Confirm boxes

59 functions open a confirm box. Owner of the open ones: `kuluu-next-dwfc.6.17`.

| Id | Box | Kuluu |
| ---: | --- | --- |
| Notice 237 | Paste over a macro set | No id |
| Notice 238 | Delete a macro set | No id |
| Notice 246 | Remove all Maze Runes | The word is in the source; the box was not compared |
| 55651: 73, 76, 632 | Cancel the logout, temporary logout or shutdown | Not compared |
| 55651: 56 | Place merchandise on auction | Not compared |
| 55653: 45, 47 | Cancel a trade, leave the Mog House | Not compared |
| 55650: 184 | Disband with the adventuring fellow | Not compared |

Also not compared: 55651: 709 (experience points reset) and 55653: 50 (nourish the plant). Most other boxes with a constant id
have their text in Kuluu; notice 26 belongs to PlayOnline. Twelve functions take a text built at run time.

Notices without an id and without a box: 4, 130, 132 and 133 (GMTELL), 191 (search list cut),
and 195, 200 to 203, 208, 209 and 214 (Help Desk).

## Direct prints

These functions build the text themselves and call the log (`0x10129090`) or the plain prints of mode 121 (`0x1012B310`) and
123 (`0x1012B340`). Text sources: formats are file 50, and entries 0 to 81 are also in 55649. Errors are 55646 and notices are 55648.
"Same" rests on a matched row, or on the same text and trigger in the Kuluu source where the note says so.

| Verdict | Functions |
| --- | ---: |
| Same | 45 |
| Different or missing, built here | 4 |
| Missing, owned by a Bead | 6 |
| Auction house, not compared here | 2 |
| Not reachable in play | 9 |
| Trigger not read | 6 |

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
| `0x101DE220`, `0x101F4370` | Layout: a furnishing of the other floor | Notice 296 | 121 | Missing: `kuluu-next-dwfc.6.16` |
| `0x10227550` | A chair that the player does not have | Error 194 | 123 | Missing: `kuluu-next-dwfc.6.16` |
| `0x101F4690` | Drop of a protected item | Format 48 | Message box | Missing: `kuluu-next-dwfc.6.22` |
| `0x101DF690` | Bazaar purchase window with a tax of 1 percent or more | Format 19 | Window text | Missing: `kuluu-next-dwfc.6.23` |
| `0x10207960` | Window of a pending invitation | Formats 0, 1 | Window text | Missing: `kuluu-next-dwfc.6.23` |
| `0x101D8970`, `0x101DAE20` | Auction: fee before a listing; refused listing | Formats 28, 29; format 27, error 176 | 121, 123 | Not compared: `kuluu-next-dwfc.6.16` has the auction |
| `0x100024F0` | A debug switch: model position and icon number | Formats in the program | 121 | Not reachable |
| `0x101DA5D0`, `0x100A9700`, `0x100CEE00` | No caller found | - | - | Not reachable |
| `0x10098610` | s2c 0x0B7: list of user names and numbers | Formats in the program | Log | Not reachable: a service list |
| `0x10200EB0`, `0x10200F30`, `0x102010C0`, `0x102023F0` | Friend messages of PlayOnline: failed send, reading | Formats 45, 111, 112 | 123, 18 | Not reachable without PlayOnline |
| `0x100767C0`, `0x100A1580`, `0x100A2580`, `0x100C3480`, `0x101DED50`, `0x101ED100` | Not read | - | - | Open: `kuluu-next-dwfc.6.23` |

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

## Not read

- The unit of the 180 limit of a repeated request to join, and the six printers named above.
- The writers of the state word `0x1047E5AC` and of the chat log view state.
- Which windows have the flag that error 69 tests.
- The order of the trade line and the notice of a partial guild trade. Kuluu keeps the recorded order: notice first.
