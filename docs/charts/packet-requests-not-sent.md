# Requests the reference builds and Kuluu did not send

Read from the baseline game, build 2026-11-02 (30261102_0). No client or server ran.
The id census with every sender is `docs/census/packet-handlers.md`. Its "Kuluu sends" column is older than this chart.
The server answers below come from the LSB sources of the local trial server.

The client puts each outbound packet in one queue function, `0x100FC510`. It takes the id first.
171 places call it. They name 155 ids. One shared sender adds `0x10E`.
All offsets count from the start of the packet. The first four bytes are the header.

## The list

Status `built` means built with this chart, with unit tests and no client trial.

| Id | Kind | Trigger | Kuluu | Effect of the missing request |
| --- | --- | --- | --- | --- |
| `0x077` | change 4 | Distribution > Quartermaster, then a member; `/pcmd looter`, `/acmd looter` | built | The leader cannot give the treasure to one member |
| `0x077` | change 5 | Distribution > Lottery in a party with a quartermaster | built | The leader cannot return to lots |
| `0x070` | group 5 | `/acmd breakup` by the alliance leader | built | The command did nothing; the menu row worked |
| `0x0E4` | - | `/lsmes level` | built | None on LSB, which only logs it |
| `0x0E2` | level | `/lsmes level ls`, `ps` or `all` | built | The owner cannot change who writes the message |
| `0x0E2` | text | `/lsmes clear`, `/lsmes <text>` | built | The message stays; Kuluu asked for it instead |
| `0x11C` | 1 | `/partyrequestcmd remove <name>` | built | The command did nothing; the menu row worked |
| `0x0A2` | number | `/random <number>` | built | None on LSB, which ignores the number |
| `0x0C3` | number | `/makelinkshell <number>`, `/makelinkshell2 <number>` | built | Kuluu made a pearl; LSB refuses a number other than 0 |
| `0x0D3` | 1, 2, 3 | Help Desk: GM call leaves | built | No GM call |
| `0x0D4` | count | Help Desk > support requests opens | built | The server sends no call state |
| `0x0D5` | 0 | Help Desk: first row of the GM answer list | built | The GM answer stays unread |
| `0x0F0` | 0 | Help Desk: the leaf that names the rescue action | built | A stuck character is not moved |
| `0x116` | 0, 1 | Status > Unity opens, for each period that arrived since the last request | built | The window shows the values of the last zone-in |
| `0x117` | 0 | Quests opens, once per arrived s2c `0x110` | built | The same |
| `0x01C` | 1 | A pet is out, and Pet Command is empty or a command names an ability | built | A lost list stays empty until the next zone |
| `0x017` | - | An update leaves an actor incomplete, or names a new id at a used index | built | The actor can stay without data |
| `0x052` | - | The equipment set editor: an item is chosen. See `ui-menus-equipment-set-editor.md` | built (kuluu-next-dwfc.6.12) | The server does not check the set |
| `0x00D` | - | The answer to s2c `0x00B` on zone change and logout | kuluu-next-dwfc.6.13 | None on LSB |
| `0x00F` | - | After the search comment `0x0E0` | kuluu-next-dwfc.6.13 | None on LSB |
| `0x059` | 0, 1 | The end of a synthesis effect | kuluu-next-dwfc.6.13 | None on LSB |
| `0x063` | `0x11` | The end of the dig motion | kuluu-next-dwfc.6.13 | None on LSB |
| `0x066` | - | The older fishing request | kuluu-next-dwfc.6.13 | None; Kuluu sends `0x110`, and LSB treats both alike |
| `0x112` | 2 | The map overlay | kuluu-next-dwfc.6.13 | None on LSB |
| `0x0E0` | type | Search > Edit Comment, a row other than EXP Party > Seek Party | built | The comment is not stored |
| `0x03C` | - | The blacklist is not loaded and a tell, `/blist`, poll, emote or party request needs it | kuluu-next-1yjl.85 (another owner) | The list stays empty if the login list is lost |
| `0x01F` | - | The GM command line of an operator client | none | Not reachable for a player |

Two kinds of ids need no work.

- No caller in the reference: `0x00B`, `0x02A`, `0x035`, `0x038`, `0x039`, `0x072`, `0x073`, `0x075`, `0x082`, `0x08C`, `0x08D`, `0x0C9`, `0x0CA`, `0x0CD`, `0x0CE`, `0x0CF`, `0x0D0`, `0x0D1`, `0x0E9`, `0x0EC`, `0x101`, `0x111`, `0x11A`. A few of these have a caller that itself has none. For `0x08D` only a data table holds that caller.
- No caller for one kind: `0x0DB` kinds 2 and 3, `0x0BE` kind 1, `0x117` kinds 1 and 2.

## Treasure distribution

1. Distribution opens a list of two rows for the party leader: Lottery, then Quartermaster.
2. Enter on Lottery walks the own party. For each member with the quartermaster flag it sends one packet. Then the list closes.
3. A party without a quartermaster sends nothing. The trial of 2026-11-13 saw this case.
4. Enter on Quartermaster opens the member pick on the party list, as Chg. Leader does. Enter on a member sends one packet. The own row is accepted.
5. The pick keeps the Party rows open afterwards. The client prints no line for either.
6. `/pcmd looter <name>` and `/acmd looter <name>` send for any name. Without a name the client prints the name line, then the command error.

The flag is bit 4 of the member flags, in s2c `0x0C8` at byte 6 of an entry and in s2c `0x0DD` at the attribute word.

| Offset | Value |
| --- | --- |
| 4 | member name, 15 characters |
| `0x14` | group kind: 0 party, 5 alliance |
| `0x15` | change kind: 4 give the treasure, 5 end it |

## Alliance breakup command

`/acmd breakup` sends c2s `0x070` with group kind 5 only when the own flags hold the alliance leader bit.
Anyone else sends nothing and sees no line. See `party-menu-actions.md#alliance-dissolve`.
`/pcmd breakup` has the same test with the party leader bit. Kuluu sends that one for a member too; the server refuses it.

## Linkshell message level

These forms work for linkshell No.1 only. Without a shell the client prints the error line of the bare command.

1. `/lsmes level` sends c2s `0x0E4`, 144 bytes. Offset 4 is `0xB0`, offset 7 is the inventory index of the shell, and offset 10 is a 16-bit count.
2. The count rises by one before each send. It has 15 bits and is never 0.
3. `/lsmes level ls`, `ps` and `all` send c2s `0x0E2`. Offset 4 is `0x20`. Offset 5 holds the level times 4: 0, 1 or 2. Offset 10 is the count, not raised.
4. Any other word after `level` sends nothing.
5. `/lsmes clear` stores an empty text. `/lsmes set <text>` and `/lsmes <text>` store the text.

LSB changes the level for the owner of the shell and answers with s2c `0x0CC` in the result form. Kuluu prints nothing for that form.

## Typed numbers

`/random` and the make commands read their first word as a number: decimal, hexadecimal after `0x` or `$`, and binary after `%`.
No word is 0. A word that is no number is -1 for `/random` and 0 for the make commands.
`/random` puts the 32-bit value at offset 4. The make commands put the low byte at offset 4 and the slot number, 1 or 2, at offset 5.

## Party request removal

`/partyrequestcmd remove <name>` sends c2s `0x11C`, 12 bytes: the character id at 4, the entity index at 8 and kind 1 at 10.
The index is 0 for a player outside the zone. The client prints no line.
For an alter ego it prints error line `0xC4` and sends nothing. Kuluu does not have that line here.
Kuluu knows names in the zone only. It sends nothing for another name, as for `add`.

## Ability list again

c2s `0x01C`, 12 bytes: the own actor index at 4 and the number 1 at 8, 32 bits. The server answers with s2c `0x0AC`.
The first version of this chart named the Weapon Skills list. That was wrong: weapon skills never send this request.
Without a pet the client sends nothing. With a pet out it sends one request when:

1. The Pet Command list opens, or is built again because the abilities changed, and it has no row.
2. `/jobability`, `/pet`, `/bstpet` with a name, or `/recast` looks up the name of an ability. `/recast` looks up a spell first.
   A name of kind 2, 6, 10 or 18 (pet commands, blood pacts, ready moves) sends only while the player holds no ability at all.
   Any other ability sends each time, held or not.

The only throttle is the general one: a packet id sent less than 1000 ms ago is dropped, not queued.

## Incomplete actor

c2s `0x017`, 20 bytes. The server sends the actor again and logs a warning for each request.

| Offset | Value |
| --- | --- |
| 4 | actor index, 16 bits |
| 8 | the id in the update |
| `0x0C` | the id held for the index: 0 at first, `0xFFFFFFFF` after a despawn |
| `0x10` | the information blocks held, 16 bits |
| `0x12` | the information blocks of the update, 16 bits |

The client holds, for each index below `0x900`, the last id and all SendFlg bits received for it.
A complete player (s2c `0x00D`) has bits `0x1F`. Another actor (s2c `0x00E`) has 7, or `0x17` when its look kind (byte `0x30`, low 3 bits) is 1 or 7.

- Incomplete: the held bits and the update both lack a needed bit, and the update is not `0x20`.
- Replaced: the update names another id, the held id is neither 0 nor `0xFFFFFFFF`, and the update is not complete.
- A player update with the held id sends when incomplete. With another id it sends when replaced.
- An `0x00E` update sends when incomplete or replaced. So the first partial update of an actor sends.

A despawn empties the entry. The same 1000 ms rule drops a request that follows another.

## Unity and Records

Both packets have 8 bytes with a 32-bit kind at 4. The server answers each with s2c `0x110` and all 64 blocks of s2c `0x063` type 7.

- `0x116`: the menu Status > Unity sends it when it opens or comes back to the front. Kind 0 is the previous period, kind 1 the current one. Kind 0 goes first.
  A kind is due after the last block of its period arrived: byte 8 is the period (0 previous), and byte 9 is the block number `0x1F`.
  A request clears the mark. The 1000 ms rule applies to kind 0; a refused kind 0 stays due. Kind 1 passes the rule.
- `0x117`: the Quests window sends kind 0 when it opens. Each s2c `0x110` makes it due once. The 1000 ms rule applies, and a refused request stays due.

The answer arms both again, so each opening sends one set.
Until the last block arrives, the reference's Unity Information shows "Preparing data. Please wait a moment."
Kuluu shows this only before the first ranking of a session. After that it keeps the old values until the answer arrives.

## Search comment types

c2s `0x0E0` carries the comment type at `0x94`, 32 bits. The high digit is the genre row and the low digit the subtype row, both counted from 1.

| Genre | Rows | Types |
| --- | --- | --- |
| EXP Party, Battle Content, Missions & Quests | seek a party, find members, other | `0x11`-`0x13`, `0x21`-`0x23`, `0x31`-`0x33` |
| Item | sell, buy, other | `0x41`-`0x43` |
| Linkshell | seek a linkshell, recruit, other | `0x51`-`0x53` |
| Looking for Friends | no list; Enter opens the editor | `0x61` |
| Others | no list; Enter opens the editor | `0x73` |

The client sends when the text or the type changed since the last send. Kuluu sends each time the editor closes.

`/seacomup` sends type `0x73`. `/seacomup <genre>` sends subtype 3 of that genre, and `/seacomup <genre> <1-3>` the named subtype.
The genre words are `expparty`, `battlecontent`, `mission&quest`, `item`, `linkshell`, `lookingforfriends` and `others`, in any case.

- A word outside the list, or a number outside 1 to 3, is the command error. The client reads the digits that start the word and ignores further words.
- `lookingforfriends` always sends `0x61` and `others` always `0x73`. The number must still be 1 to 3.
- The command error also answers while the Edit Comment window is open. Kuluu takes no typed line there.
- Each accepted line prints "Registration successful.", also when text and type did not change and nothing leaves.
- An empty comment left at each `/seacomup` in the recorded trial (`docs/social-status-observations.json`). Kuluu does the same.
- The client's Japanese genre words are not built.

## Help Desk

- `0x0D4`, 8 bytes: a 16-bit count at 4. The client sends it each time the support request window opens, not when the Help Desk menu opens.
  Moving between questions keeps the window. The count starts at 1 and skips 0. The server returns it in s2c `0x0B5`, which the client does not show.
- `0x0D3`: the report of the visited questions. Built in packets of at most `0x104` bytes.
- `0x0D5`, 12 bytes with 0 at 4: the player deletes a shown GM answer.
- `0x0F0`, 8 bytes with 0 at 4: the rescue. The server moves the character to its home point, when its setting `SELF_UNSTUCK_ENABLED` allows it. The local trial server has it off.

What sends `0x0D3`:

1. Type 1: Return on a page without child questions, or on a question page that has no call to make.
2. Type 2: Execute on a question page with the property `GMREPORT.GMCALL`. The client prints system message 20, "Your call has been placed in the queue.", and closes the window.
   Then it does what the page names: `EXEC.POLEXIT` runs `/pol`, `EXEC.LOGOUT` runs `/logout`, and `EXEC.RESCUE` sends `0x0F0`. No question comes before that.
3. Type 3: the same for `GMREPORT.NOTICE`. No page of this install has it.

A question page (`DEF QUESTIONNODE`, nodes 3 to 7 of `ROM/19/62.DAT`) has a text row with the prompt, then "Execute.", "Go back." and "Return." (notices 125, 121, 122).
The cursor starts on the text row. Only node 4 has the rescue: request 2, then "My character is stuck".

| Offset | `0x0D3` value |
| --- | --- |
| 4 | type, low 4 bits; version 0, high 4 bits |
| 5 | call count, 1 to 255, one for each report |
| 6 | packet number, 7 bits; `0x80` on the last packet |
| 7 | number of blocks in the packet |
| 8 | blocks: type, length with these 4 bytes, 16 bits of 0, data |

| Block | Data |
| --- | --- |
| 0 | zone and world as 0, the client position, the server position; `0x20` bytes |
| 1 | the data set number (2003022101 in this install), then the visited nodes, 32 bits each |
| 2 | the last error codes; only when there are any |
| 3 | one property as `GROUP.KEY:VALUE`, zero filled to 4 bytes |
| 4 | the login history; only when there is any |

A block that does not fit starts the next packet. The properties go in the order of group, then key.
They are the page's own `EXEC` and `GMREPORT` keys with `on`, `GAME.GMTIME`, `GAME.INFIELD`, `GENERIC.AREACODE`, `GENERIC.CLILANG`, `GENERIC.PLATFORM`, `GENERIC.SELLANG`, `GENERIC.VERSION` and `GMCALL.INPUT` with the typed text.
The server stores the text and refuses a second call within 10 seconds.

The GM's answer is s2c `0x0B6`: message id at 4, sequence at 8, packets left at 10, then the text. When one waits, the support window opens on it.
Its first row is "Delete this message." (notice 123). Enter sends `0x0D5`, then `0x0D3` type 1, and closes the window.

Kuluu sends all four, with unit tests and no client trial. It builds these points without evidence, so a paired tap has to decide them:

- The packet number of `0x0D3` starts at 0.
- The visited nodes are the path from the root to the open page. A node left by Go back is not reported. An answer window reports none.
- The server position of block 0 is the last position Kuluu sent.
- Of the properties, Kuluu sends the page keys, `GAME.INFIELD:on`, `GENERIC.PLATFORM:win` and `GMCALL.INPUT`. It omits the other five, whose values were not recorded.
- A property is zero filled to the next multiple of 4, with no terminator when it already is one.
- The typed text stops at 235 bytes, which one block holds. Execute does nothing while the text is empty.
- The answer page shows the message, then "Delete this message." and "Return.".
- `EXEC.LOGOUT` and `EXEC.POLEXIT` run no command; no page of this install has them.

## Read at

- Queue `0x100FC510`; submit `0x100FC620`.
- Distribution rows `0x10207940`; Lottery `0x10206920`; Quartermaster pick `0x10206980`, callback `0x10206960`; sender `0x100E9560`.
- `/pcmd` and `/acmd` `0x1007D3E0`; `/lsmes` `0x100805F0`; `/partyrequestcmd` `0x1007D9C0`.
- `/random` `0x100799D0`; number parser `0x10079A00`; make commands `0x1007D110` and `0x1007D1D0`.
- Help Desk: `0x0D4` `0x101133A0`, called when the page is built (`0x10219050`); `0x0D5` `0x101153D0`; `0x0F0` `0x100FC900`, called from `0x1021AE00`.
- `0x116` `0x100996A0`, called from `0x1014D830`; both marks cleared at zone-in `0x10093720`; `0x117` `0x100871A0`, called from `0x10233CB0`.
- `0x01C` `0x100FCB10`; its callers `0x102254D0` (Pet Command list) and `0x10224430` (name lookup); own pet `0x101CDAE0`; minimum interval `0x100F9A80`.
- `0x017` `0x100FC980`; `0x059` `0x1009F4C0`; `0x063` `0x10088270`, called from `0x1008E740`.
- `0x0E0` `0x100E5AC0`, called from `0x101DE900` (editor) and `0x101DF150` (`/seacomup`, `0x1007F020`); genre rows `0x1020EE00`; genre words `0x10380118`.

## Unknowns

- The client language numbers of `GENERIC.CLILANG` and `GENERIC.SELLANG`, and the two words of `GENERIC.VERSION`, were read but not compared with a sent packet.
- The count of `0x0D4` lives as long as the client in the reference. In Kuluu it restarts with each map session.
- The words drawn on the Item and Linkshell subtype rows were not observed. Kuluu uses words after the install's help lines 621 to 624.
- One more caller of the ability name lookup, a text path at `0x10076FF0`, was not read to its end. Kuluu does not send `0x01C` there.
- Whether the actor table of `0x017` is emptied at a zone change was not found. Kuluu starts it empty with each map connection.
- The ids that both clients send are compared in `packet-request-bytes.md`.
- The caller that sends `0x112` with kind 1 was not found.
- Whether `/lsmes set` takes one word or the rest of the line was not decided. The command reads one argument, but how the line is split was not read.
- What the reference prints for the result form of s2c `0x0CC` was not read.
- Which party table line follows a quartermaster change, and the line Distribution prints in such a party, were not read.
- The count of `0x0E4` lives as long as the client in the reference. In Kuluu it restarts with each map session.
