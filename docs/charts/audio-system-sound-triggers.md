# Sounds the client plays from its own code

Read from game 30261102_0 (`reference_function.py`, image base 0x10000000). No client ran for this chart.
Earlier trials that heard a sound are named in the table.

Scenario: `Interface sounds the client plays by number`.

## Question

Which system sounds does the client play from its own code, which event plays each one, and what does Kuluu do?

## Rule

The client loads each system sound by a four-digit name. `0002` is the file `se000002.spw`.

| Sound | What plays it | Kuluu |
| --- | --- | --- |
| 1 | The cursor moved to another row | Same |
| 2 | A confirm on a normal row. Also Enter on a chat line with text, whatever its command does, and the Heal key with nothing to lock on | Same for the shared lists and for the windows in "Windows without the shared rows" |
| 3 | A cancel. Also Escape in the chat line, both to empty and to close it | Same |
| 4 | A confirm on a dim row, and a row that a window refuses. A refused typed command is silent | Plays it for five windows, for a failed screenshot, for a refused furnishing place, and for a cancel that a choice list refuses. A dim row of a shared menu list or of a provided page also plays it, and so does a refused row in "Windows without the shared rows". |
| 5, 6 | Nothing. The two functions have no caller | None needed |
| 9 | The first target, and a confirm on a target | Same (`docs/world-target-sounds-paired-implement-084c-w18-20261223.json`) |
| 10 | The target changed to another one | Same |
| 11 | The Commands window opened from the field | Same |
| 13 | The focus went to another pane, or the active-window key stepped the log focus | Same for the item lists, the Equipment window, storage, macro editor, Emote List, magic and ability lists, Trust Ascension, the blue magic set editor, the filter box of an event list and the log. The windows that lack the key are in [ui-menus-window-key-panes.md](ui-menus-window-key-panes.md) |
| 14 | The main menu opened. Also the key that switches between first person and the chase camera | Same |
| 15 | A confirm turned an event message page that waits for a key. Also a rune rotation in the Maze Tabula | Same. The rune rotation was heard in `docs/instance-content-residual-observations-survey-a0a0-w49-20261204.json` |
| 16 | The screenshot key, in the game with the windows hidden | Same |
| 39 | A count in the PlayOnline status rose while an option is on | Not played. Out of scope (kuluu-next-7m8.27) |
| 40, and 17 plus the call number | An incoming tell, and a chat call | Same |
| 22, 27, 29, 31, 33, 34, 38 | A party invitation, by the Alarm choice. The Alarm list plays each one as a preview | Same |
| 8058 | A furnishing moved one step in the Layout | Same |
| 8059 | A furnishing turned in the Layout | Not played. Kuluu has no key that turns it: kuluu-next-f6s0.107 |
| 8060 | The Layout placed a furnishing | Same |

"Same" means the same number for the same trigger in the source. It is not a trial result.

### Generic window rule

Each window has three switches, for the cursor sound, the confirm sound and the cancel sound.

- Cursor on: a move to another row plays 1.
- Confirm on: a confirm plays 4 when the row is dim and 2 when it is not.
- Cancel on: a cancel plays 3.
- The main menu and the second Commands page have the confirm sound off. A dim row there is silent, and each open row plays 2 from its own code.

### Event windows

- A choice list plays 3 for a cancel that the event allows, and 4 for a cancel that it refuses.
- A message page plays 3 for a cancel that the event allows, and nothing for one that it refuses.
- An event that runs with no message window plays 3 for a cancel that it allows.
- The zone window of an event: a move to another row plays 1. Enter on a region or a zone plays 2.
  Cancel plays 3, from an opened region and from the first page. The window key is in
  [ui-menus-window-key-panes.md](ui-menus-window-key-panes.md#search-area-list).
  Read from the handler `0x10210510`, which plays 2 and 13, and the generic window rule `0x101196F0`.

### The screenshot key

Sound 16 plays when the key is accepted, before the file is written. A save that fails plays 4.

## Windows without the shared rows

These windows read their own keys in Kuluu. The rules were read from the client, and no trial covers them.
In each window a move to another entry plays 1, a move at an edge is silent, and a cancel plays 3, unless the row says otherwise.
Only the main menu and the second Commands page play 14 when they open. Trade, Shop, Auction, Bazaar and Check open silently.

| Window | Confirm on a normal entry | Dim or empty entry | Refused action | Before | Now |
| --- | --- | --- | --- | --- | --- |
| Items and usable items | 2 | 4; an empty list is silent | 4 alone | Silent when the list stayed | Same, and a dim row opens nothing |
| Treasure Pool | 2 | 4 | 4 for a slot already passed | 2 from the new level | Open rows the same. A passed slot is not dim in Kuluu. The Option box is in [its rule](ui-menus-window-key-panes.md#treasure-pool) |
| Equipment grid | 2 | 2; an empty slot also opens its list | 2 and then 4 for a locked slot, or when a held item does not fit | 2 from the new level | The same |
| Equipment item list | 2 | 4 | 4 alone | Refusals silent | Same from a slot and from a list opened first. The window key plays 13 ([Equipment window](ui-menus-equipment-window.md#the-two-orders)) |
| Trade pane, NPC | 2 | No dim entry | OK on an empty offer: 2 and then 4 | 14 at the opening, 3 at any close, else silent | Same. Escape 3 moves to Cancel |
| Trade pane, player | 2 | No dim entry | None | As above | Same. The partner's cells are in [their rule](ui-menus-window-key-panes.md#trade-with-a-player) |
| Trade item list | 2 | 4; an empty list is silent | 4 | Silent | Same |
| Count and gil controls | 2 | - | - | Silent | Same. A changed value is silent in both |
| Delivery, Send grid with a recipient | 2 | - | Gil with no free slot: 4 | Silent | Same. Cancel sounds, but its action is not built |
| Delivery, Send grid with no recipient | 2 on a filled slot | 4 on an empty slot | OK and gil: 4 | Silent | Same |
| Delivery, Recipient pane | 2 | - | OK with an empty or invalid name: 2 and then 4 | 4 for an invalid name | Same. Up from the name to the grid is silent |
| Delivery, name entry | Enter 2 | - | - | Silent | Same. Escape 3 |
| Delivery, item list | 2 | 4; an empty list is silent | 4 | Silent | Same |
| Delivery, Receive grid and its actions | 2, also on an empty slot | Dim Return: 4 | A server refusal: 4 | Only the server refusal | Same |
| Shop, Auction and Bazaar lists and boxes | 2 | 4; an empty list is silent | 4 | 14 and 3 at the edges, drawn boxes 2 | Same |
| Check | 2 | 4 for View Wares with no wares | - | 14 and 3 at the edges | Same |
| Storage | 2 | 4 | 4 for a full bag | Pane keys 13 | Same. Left or Right to the other pane plays 13 |
| Change Jobs chooser and job grid | 2 | 4 | The present main or support job: 2 and then 4 | The chooser 2, also on a dim row; the grid silent | Same. A move plays 1 and Escape 3 |
| Automaton and Trust lists | 2 | - | 4 | Refusals only, for some | Not changed |
| Blue magic set editor | 2 | 4 | 4 for a spell that cannot be set | Silent | Same. The window key plays 13, or 4 while a spell waits for its slot |
| Automaton equipment | 2 | 4 | 4 for an attachment that does not fit | Silent | Same. The window key plays 13, or 4 while a part waits for its slot ([rule](ui-menus-window-key-panes.md#automaton-equipment)) |
| Monster instinct list | 2 | - | 4, and the list closes to its slot | 2 | Same |
| Macro edit window | 2 | - | 2 and then 4 for Prev on the first button and Next on the last | Silent | Same. The keys inside a text field were not read |
| Macro Options boxes | 2 | 4 for Paste with nothing copied, and the box stays | - | Silent | Same. A cancel plays 3 and 13 |
| Mannequin grid and list | 2 | 4 for a cell that is no slot, Unequip All with nothing worn, and a dim item | 4 after the 2 for a held item that the slot refuses | Silent | Same. The window key plays 13 ([mog-house-mannequin-equip.md](mog-house-mannequin-equip.md#the-two-orders)) |
| Own bazaar price control and Sell box | Not read | - | - | Silent | The generic rule: 2, 3, and 1 between the answers. A changed value is silent |
| Synthesis window | 2 | A dim material: 4; an empty list is silent | 2 and then 4 for a refused OK | Silent | Same. See [Synthesis window](#synthesis-window) |

Shop, Auction, Bazaar and Check were read through the generic window rule and the item list rule, not from their own handlers.

In Kuluu, such a window reports `MenuCue`s to the menu cue observer and plays nothing itself. A frame with a report
plays only the report: no opening, closing, level or row sound comes on top. The equipment and item lists report their row to
the confirm rule of the shared lists instead.

### Dim item rows

Read from the item list callback, its colour rule and the scrolled list. No trial covers the confirm.

- A row is dim when the lock flag of its slot is anything but 0, 5 (worn) or 27 (on a mannequin).
  So an item in use (15), a worn linkshell or a placed furnishing (19) and an item on sale (25) are dim.
- A confirm on a dim row plays 4 and opens nothing. A worn item is bright and opens its actions.
- A spent or recharging item is not dim in the Items window. In the usable items list, a worn one that is not ready is dim.

### Equipment

- A list row is bright for a worn item. Another item needs a fitting race, main job, level and superior level,
  and none of its slots locked by the server (s2c 0x01B). See [Rows that are open](ui-menus-equipment-window.md#rows-that-are-open).
- The grid opens no list for a locked slot. A refused held item is dropped, and the keys return to the list.

### Storage panes

- Left or Right that gives the keys to the other pane plays 13. Toward the pane that has the keys, it is silent.

### Blue magic set spells

- Enter on Remove All always opens the question, with sound 2. The number of set spells plays no part.
- Yes sends the c2s 0x102 with the present set, also when that set is empty.
- The window key goes between the slot list and the spell list, with 13. While a spell waits for its slot it plays 4.
  While a slot waits for its spell it is silent. The rule is in [ui-menus-window-key-panes.md](ui-menus-window-key-panes.md#blue-magic-set-spells).

### Synthesis window

- Grid: a move plays 1, and a press at the edge is silent. Enter on a slot plays 2 and gives the keys to the material list.
- Escape puts the cursor on Cancel with 3. It plays 3 again when the cursor is on Cancel. Enter on Cancel plays 2 and closes the window.
- OK plays 2. A refused OK then plays 4, and the window stays.
- Material list: a move plays 1, a bright row 2, a dim row 4, and Escape 3. An empty list is silent for Enter.
- Count control: a changed count is silent, Enter plays 2 and Escape 3.
- The refusals of OK, in order: a forbidden state, a crystal or a material that is gone or locked (no line), more than eight units
  (Notice 15), no material (Errors 99), a full bag (Errors 140), healing (Errors 81), and a repeat that comes too soon (Errors 100).
- Errors 100 has two causes: a request that still waits for its answer, and a repeat inside the delay after the last one (0x100e4120, 0x100e4140).
- Kuluu refuses locally for no material and while a request waits for its answer. The second one prints Errors 100.
- Not read: where the keys go after Escape in the count control. Kuluu gives them to the slot.
- The History window has its own handlers. Its sounds are in [ui-menus-window-key-panes.md](ui-menus-window-key-panes.md#synthesis-history-options).

### Monster species and instincts

- The species worn now plays 4 and the list stays. The worn species is the one that the server last sent.
- Another species of its family is taken at once, with 2. A species of another family opens a question, with 2.
- Each row plays 4 outside the Feretory.

### Macro Options boxes

- A cancel and the window key both give the keys back to the grid or to the lines, and that plays 13.
- The generic window rule adds 3 for the cancel. So a cancel plays 3 and 13, and the window key plays 13 alone.

## Where it was read

- One function for each sound: 0x10037b30 (1), 0x10037b90 (2), 0x10037bf0 (3), 0x10037c50 (4), 0x10037d10 (5), 0x10037cb0 (6), 0x10037d70 (9), 0x10037dd0 (10), 0x10037e30 (11), 0x10037e90 (13), 0x10037ef0 (14), 0x10037f50 (15), 0x10037fb0 (16), 0x10038010 (39).
- Callers: 59 functions for 1, 102 for 2, 41 for 3, about 79 for 4, and about 41 for 13.
- 0x10038070 plays the Alarm choice by index. 0x100380f0 plays a call or a tell.
- 0x101d6c70 plays 8058, 8059 and 8060 for 0x101cf930, the Layout placement.
- 0x101196f0 is the generic window rule. 0x1014f9e0 is the choice list and 0x10138030 is the message page.
- 0x101b1680 is the chat line. 0x10159570 is the Heal and lock key. 0x101593f0 is the active-window key.
- 0x101f8280 is the generic scrolled list. 0x101f4180 and 0x101de150 are the item lists, and 0x101f1fe0 is the Items list.
- 0x101f1cb0 is the row colour of the Items list and 0x101f1de0 that of the usable items. 0x10131940 is that of the equipment list,
  0x10133450 its test and 0x100fd4a0 the locked slots.
- 0x101e1020 and 0x101e1910 are the blue magic lists, and 0x101e1b30 answers the question. 0x10143f80, 0x10143270, 0x101445b0, 0x10144990 and 0x101450d0 are the monster windows.
- 0x101a6c60, 0x101a7750, 0x101a7920 and 0x101a65e0 are the macro windows. 0x10135650 and 0x10132240 are the mannequin windows.
- 0x101dcc60 and 0x101dbc00 are the storage list and its Options box.
- 0x101336b0 and 0x10131af0 are the equipment grid and its list. 0x1013ae40 is the NPC trade and 0x10152bb0 the player trade.
- 0x1013bac0 and 0x10141fc0 are the count and gil controls. 0x101300e0 is the Send grid, 0x10150a30 the Recipient pane
  and 0x1014e370 the Receive grid. 0x1013fc80 is the Treasure Pool.
- 0x101e2b00 is the Synthesis window and 0x101e1eb0 its OK. A refused OK plays 4: a state that forbids synthesis, no ingredient,
  more than eight ingredients, a full bag (Errors 140), healing (Errors 81), or a repeat that comes too soon (Errors 100). The window has the generic rule for its rows.
  0x101e1d40 holds the tests from the units on, and 0x101e3510 the test of the crystal and the materials. 0x101e4090 is the material list.
- 0x1014fd80 is the second Commands page. 0x1009cee0 stores the flag that opens the player's house to visitors.
- 0x10159bc0 and 0x1015a380 open the Commands window. 0x101d2240 is the screenshot key.

## Refusals

These rules were read from the client. No trial covers them.

- A typed line: 0x101b72e0 handles Enter. A line with text runs its command and returns 1, and 0x101b1680 then plays 2.
  The command's own result is dropped, so an unknown or a refused command also plays 2 and never 4.
- An empty line returns a negative value. The chat line plays nothing for it in normal entry.
- The chat line plays 4 only while the phrase list is up, or when the line takes no more text.
- A printed refusal: 0x1012b2c0, 0x1012b270 and 0x1012b220 print an error line and play nothing.
  The caller plays 4. Of 128 functions that print such a line, 16 also have a call for 4.
- Error line 178, "outside your Mog House", is printed by five windows, and each plays 4. Kuluu plays 4 with that line.
- Error line 188, "another character's Mog House", plays 4 from a menu row and nothing at the six other places that print it.
- Two typed commands play 4: `/layout` (0x1007e630) and `/remodel` (0x1007e7a0). Both do so while the player's own
  Mog House is open to visitors, or while a request to open it waits for its answer. The command error follows, as after each failed
  handler (0x10080dc0). The typed line also plays its own 2. Their other refusals add no sound.
  All the tests, in order, are in [slash-commands-mog-house-words.md](slash-commands-mog-house-words.md). Kuluu plays this 4.
- The menu row that plays 4 with error line 188 is the storage row of the second Commands page. In another character's Mog House
  it prints 188 and plays 4 and then 2 in one key. While the house data has not arrived it plays 4 and then 2 with no line.
  Kuluu plays 4 and then 2 in another character's house. It does not know that the data is late, so it opens the list then.
- An event with no message window: 0x10096640 plays 3 when the event takes the cancel key. It is silent while the event refuses it.
- The Layout view with no menu: 0x101d6360 plays 1 for each arrow, 2 for a confirm and 3 for a cancel.

## Unknowns

- The bit of the player's own record that dims every row of the Items list (0x101cd9b0): its meaning is unknown.
- The handler of the own bazaar price control was not found.
- The order in which the 3 and the 13 of a cancelled macro Options box are heard.
- Whether a key can turn a page that also turns by itself. Kuluu keeps such a page silent.
- The event list's filter box: the sounds of a move, a confirm and a cancel inside it. Its window key is in
  [ui-menus-window-key-panes.md](ui-menus-window-key-panes.md#filter-box-of-an-event-list).
- Whether an empty slot of the Receive window has another sound than 2. No dim state was found there.
- The order in which 2 and 4 are heard when one key starts both.
- The option and the count behind sound 39. The PlayOnline meaning is inferred from the two readers.
- A sub-target line that opens the sub-target cursor now plays 2 before 9 and 10 in Kuluu. An earlier trial listed 2 for a sent chat command, and 9 and 10 for the cursor, but not all three in one key.
