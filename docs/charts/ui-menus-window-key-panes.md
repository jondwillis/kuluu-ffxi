# Windows that take the window key

Read from game 30261102_0 with `scripts/reference_function.py`. No trial covers these rules, unless a line names a row.

## Every window

Question: which reference windows act on the Select Active Window key, and which of them lack the key in Kuluu?

Rule: the key reaches the window that has the focus as message 8. The list has each handler that was found to act on it.
Sound 13 plays at each switch, unless the row says otherwise.

| Window | What the key does | Handlers | Kuluu |
| --- | --- | --- | --- |
| Items, usable items | The list to its Options box, and back | `0x101F1F50`, `0x101F5020`, `0x101F5430` | Has it |
| Storage | The list to its Options box, and back | `0x101DCC60` | Has it |
| Equipment | The grid to the list, and back | `0x101336B0`, `0x10131AF0` | Has it |
| Equipment set editor | The grid to the list, and back | `0x10137170`, `0x101366C0` | Has it |
| Trust Ascension editor | The slots to the owned list, and back. The slots play 4 while one side waits | `0x10117750`, `0x10118260` | Has it |
| Magic List, Abilities | The list to its sort box, and back. An empty list ignores it | `0x1022E040`, `0x1022D8A0`, `0x10225A70`, `0x10225300` | Has it. The way back and the empty list of Abilities, and the 13 of both, were built with the [Mount list](#mount-list) |
| Emote List | The list to its sort box, and back | `0x10227550`, `0x10225300` | Has it |
| Macro palette and line editor | The buttons or the lines to the Options box, and back | `0x101A5F20`, `0x101A65E0`, `0x101A6C60`, `0x101A7750`, `0x101A7920` | Has it |
| Full log | The next channel tab, with sound 2 and not 13 | `0x10139630` | Has the tab (matched row in `chat`). Its sound was not compared |
| Blue magic set editor | The slots to the spells, and back | `0x101E1020`, `0x101E1910` | Built, [see below](#blue-magic-set-spells) |
| Event list with a filter box | The list to the filter box. The way back is silent | `0x101E5A10`, `0x101E5FB0` | Built, [see below](#filter-box-of-an-event-list) |
| Mannequin Equip | The grid to the item list, and back | `0x10135650`, `0x10132240` | Built, [the rule](mog-house-mannequin-equip.md#the-two-orders) |
| Automaton equipment | The slots to the attachments, and back. The slots play 4 while one side waits | `0x10209490`, `0x1020A610` | Built, [see below](#automaton-equipment) |
| Monster instincts | The slots to the instinct list, and back. The way back drops what waits | `0x101450D0`, `0x101445B0` | Built, [see below](#monster-instincts) |
| Treasure Pool | The list to its Option box, and back. The Cast Lot / Pass box ignores it | `0x1013FC80`, `0x101406E0` | Built, [see below](#treasure-pool) |
| Trade with a player | The own offer to the partner's offer, and back. The trade with an NPC has one pane and ignores it | `0x10152BB0`, `0x1013A650` | Built, [see below](#trade-with-a-player) |
| Mount list | The list to the sort box, and back. An empty list ignores it | `0x10227FB0`, `0x10225300` | Built, [see below](#mount-list) |
| Synthesis History | The list to its Options box, and back | `0x101E4280`, `0x101E4870` | Built, [see below](#synthesis-history-options) |
| Search area list | The region rows to the zones of every region, and back. Three of its five uses ignore it | `0x10210510` | Built, [see below](#search-area-list) |
| Character selection | The characters to the Load and Save box, and back. An empty place plays 4 | `0x10243670`, `0x102464D0` | Built, [see below](#character-selection) |

In the text fields (`0x101DF430`, `0x102009F0`, `0x101A6C60`) the same message goes to the text editor and switches no pane.
The generic window rule does nothing with message 8.

Read from: the sender `0x101ACDF0` with `0x1015F2D0` and `0x101196F0`. Each window handler that a table in the image names was
followed with message 8 and with an unused message, and the two paths were compared. Every caller of sound 13 (`0x10037E90`)
is a handler of this list or the log focus key (`0x101593F0`).

Unknowns:

- The windows were named from the menu names near each handler, not from a trial.
- A handler that passes the message to another function can be missing here when it plays no 13.
- "Missing" was read from the Kuluu sources. No client confirmed it.
- Delivery in Kuluu goes between Receive and Send with this key. No such case was found in the reference.

## Blue magic set spells

Question: what does the key do in the Set Spells editor?

Rule:

- With nothing waiting, the key on the slots gives the keys to the spell list, with 13. On the spell list it gives them back, with 13.
  Neither cursor moves.
- In the spell list reached that way, Enter on a spell makes it wait, with 2. The slots take the keys.
- A spell is bright when a slot already holds it. Another needs a high enough level and enough of the points that are left.
  A dim spell plays 4 and nothing waits.
- Enter on a slot then sends the spell for that slot, with 2. The slot that already holds the spell is emptied.
  The client tests no limit at this step. The spell list takes the keys back.
- Cancel on the slots drops the waiting spell, with 3, and the spell list takes the keys back.
- Cancel on the spell list, with no slot waiting, closes the editor.
- The key plays 4 while a spell waits for its slot. It is silent while a slot waits for its spell.
- Type and Remove All work the same in both orders.

Read from: slots `0x101E1020`, spells `0x101E1910`, row colours `0x101E1400`, send `0x100FD0D0`, close `0x101E0730`.

Kuluu: `Cursor::switch_list`, `hold` and `drop_held`, `Data::holdable` and `place` in `kuluu-render-windows/src/hud/blue_spell_editor/model.rs`;
the keys in `editor_key` of `blue_spells_menu.rs`, and the sounds in `blue_editor_cue`.

Unknowns:

- The reference gives the waiting spell a colour of its own. Kuluu keeps the row lit.

## Filter box of an event list

Question: which sounds do the keys play in an event list and in its filter box? The one known list is that of the Linkshell Concierge.

Rule:

- The key in the list gives the keys to the filter box, with 13.
- The key and Cancel in the filter box give them back. The box's own handler plays no sound at all.
- The generic window rule sounds in the box: a move 1, Enter 2 and Cancel 3. So the key that goes back is the only silent one.
- The four rows wrap: Up on the first row goes to the last one, and Down on the last row to the first.
- The box's cursor goes to the first row when the event opens the list. Enter, Cancel and the key leave it where it is.
- In the list a move plays 1 and a press at an edge is silent. Enter plays 2 on each row, the header row included, where it does
  nothing more. Cancel plays 3. The list handler has no refusal in this use, so 4 is not heard.

Read from: list `0x101E5A10` and `0x101E5C60`, box `0x101E5FB0`, `0x101E5F50` and its opening `0x101E5F20` (menu name `lscswin`, its cursor
links in `ROM/119/51.DAT`), scrolled list `0x101F8280`, generic rule `0x101196F0`. No code turns off a sound switch of the box.

Kuluu: `PaneFocus::sounds_after` in `pane_switch_sound.rs` plays 13. `list_window_cue` in `dialog.rs` plays the others, and
`handle_list_window` wraps the rows and keeps the cursor (built, not compiled). Check: `g613_list_filter_cues.py`.

## Automaton equipment

Question: what does the key do in the automaton screen, and what does the order that starts in the list do?

Rule:

- With nothing waiting, the key on the slots gives the keys to the list, with 13. On the list it gives them back, with 13.
  Neither cursor moves.
- While a part waits for its slot, the key on the slots plays 4. While a slot waits for its part, the key on the list is silent.
- In the list reached that way, Enter on a part makes it wait, with 2. The slots take the keys.
- An attachment is bright when a slot already holds it, or when it fits in the capacity that is left. A dim one plays 4.
  A head or a frame is never dim. While the automaton is out, Enter prints the refusal and plays 4.
- A waiting head or frame puts the slot cursor on its slot and holds it there. A waiting attachment puts it on the slot
  that holds the attachment, and never on the head or the frame. Up and Down pass over these two.
- Enter on the slot sends the part, with 2. No capacity is tested. The slot that holds the attachment already is emptied.
  The head or the frame that is on already plays 4 and sends nothing. The list takes the keys back in each case.
- Cancel on the slots drops the waiting part, with 3, and the list takes the keys back.
- Cancel on the list, with no slot waiting, closes the screen.
- In the order that starts at a slot, the head or the frame that is on already also plays 4 and gives the keys back.

Read from: slots `0x10209490`, list `0x1020A610`, slot cursor `0x10209050`, attachment colours `0x10209EC0`, head colours `0x10209CE0`.

Kuluu: `Cursor::switch_pane`, `hold`, `drop_held` and `move_slot`, `holdable` and `place` in
`kuluu-render-windows/src/hud/automaton_equipment/model.rs`; the keys in `automaton_menu.rs`, and the sounds in `automaton_cue`.

Unknowns:

- The reference refuses at the slot while the automaton is out. Kuluu opens the list and refuses at the part.
- The reference narrows the list of every part with the element filter too. Kuluu does so only for the list of a slot.
- The reference gives the waiting part a colour of its own. Kuluu keeps the row lit.

## Monster instincts

Question: what does the key do between the instinct grid and the instinct list?

Rule:

- The key on the grid gives the keys to the list, with 13. It drops nothing.
- The key and Cancel on the list give the keys back to the grid, with 13 and with 3. Both drop the slot or the instinct that waits.
- In the list reached that way, Enter on an instinct makes it wait, with 2, dim or not. Outside the Feretory it plays 4.
  The grid takes the keys. Its cursor goes to the slot that holds the instinct, if one does.
- Enter on a slot then puts the instinct there. That handler plays no sound for it, and 4 for a refusal.
  The slot that holds the instinct is emptied. Another slot that holds it, and a cost over the limit, refuse it.
  The grid keeps the keys, and nothing waits after either result.
- Cancel on the grid closes it and drops what waits.

Read from: grid `0x101450D0`, list `0x101445B0`, equip `0x101430C0`, slot cursor `0x10145290`, Remove All answer `0x10144780`.

Kuluu: `kuluu/src/view_native/text_input/monstrosity_order.rs`, with the list Enter in `apply_choices` of `monstrosity_edit.rs`.

Unknowns:

- Whether the generic window rule adds 2 to the silent Enter on a slot.
- Kuluu does not mark the instinct that waits.

## Mount list

Question: does the sort box of the ability lists cover the Mount list?

Rule:

- The Mount list, Abilities and the Emote List share one box, with one row, Manual. The box keeps which list opened it.
- The key goes from the list to the box, with 13. An empty list ignores it. The key and Cancel in the box go back, with 13.
- Manual starts the same two picks as in Abilities. The help lines of the two picks are entries 998 and 999 of the menu text.

Read from: list `0x10227FB0` with its dispatcher `0x10228130`, opener `0x10227AA0`, box `0x10225300`.

Kuluu: it drew the box beside the Mount list, but the key did nothing there. `manual_category` and `sort_box_key` in
`catalogue_menu/model.rs` now take Mount, and the mount rows keep their manual order. `apply_sort_navigation` plays the 13.
The box is a menu level, so before this the key played the sounds of an opened and a closed level.

Unknowns:

- Kuluu shows the help lines of the ability picks. Entries 998 and 999 were not read.
- Cancel in the box plays 3 in Kuluu. The box handler plays 13; whether the generic window rule adds 3 was not read.
- Weapon Skl. has the same handler with a flag. Kuluu takes no key there.

## Synthesis History options

Question: what do the History list, its Options box and its two buttons do with each key, and what does the list keep?

Rule for the list and the box:

- Enter on a recipe plays 2 and puts the cursor on OK.
- The key in the list goes to the Options box, with 13, also when the list is empty. The key in the box goes back, with 13.
- Cancel in the box also goes back. It plays 3 from the generic window rule, and 13 from the box.
- Favorite marks the recipe under the list cursor and Unfavorite clears the mark. Each plays 2 and goes back to the list.
- With no recipe under the list cursor both rows are dim. A dim row plays 4 and the box keeps the keys.
- The box keeps its cursor row while the window is open.
- The help lines are entries 817 and 818 of the menu help, with the name of the product.

Rule for OK and Cancel:

- A move between the two plays 1. The Cancel key puts the cursor on Cancel with 3, and plays 3 again there.
- Enter on Cancel plays 2 and goes back to the list.
- Enter on a dim OK plays 4. Enter on a bright OK plays 2 and sends the request. When the request is refused, 4 follows.
- OK has the same tests as the Synthesis window, so it prints the same lines.

Rule for what the list keeps:

- A result of 0, 1 or 12 adds a recipe. The list holds 10 recipes, the newest on top. Each row has an icon that shows the mark.
- A new recipe in a full list drops the lowest recipe that has no mark. When all ten have a mark, the new recipe is not added.
- A recipe made again, with the same crystal and materials, goes to the top and keeps its mark.
- That recipe also keeps the product with the lowest grade. The new product replaces the old one when the old one is a Mangled Mess,
  when the old grade is negative and the new one is not, or when the new grade is not above the old one.
  A result with a negative grade never replaces a real product.
- The list is saved in the character's USER folder and read back. The files are [below](#the-saved-history-files).

Read from: list `0x101E4280`, box `0x101E4870`, mark `0x101E47D0` and `0x101E4820`, help `0x101E46D0`, rows `0x101E4560`,
buttons `0x101E2B00`, record `0x101E3110` with `0x101E3260`, `0x101E31A0`, `0x101E3340` and `0x101E3310`,
saved files `0x101E3040` (read), `0x101E30B0` (write), `0x101E3A60` and `0x101E3AC0` (one file), `0x101BB190` and `0x101BAFE0`
(header and checksum), both called from `0x101E2790`.

Unknowns:

- Up and Down wrap in the box, by its entry links. See [the cursor ends chart](ui-menus-cursor-ends.md). No trial.
- The icon of the mark was not seen. Kuluu draws a star at the end of the row.

### The saved history files

Rule:

- Each recipe has one file, `cmb0.dat` to `cmb9.dat`, in the character's USER folder. `cmb0.dat` is the top row.
- A file is 56 bytes. All values are little-endian.

| Offset | Size | Value |
|---:|---:|---|
| 0 | 4 | Version, 1 |
| 4 | 4 | Zero in the files read |
| 8 | 16 | MD5 of bytes 24 to 55 |
| 24 | 4 | 2 in the files read. The read ignores it |
| 28 | 1 | Result code of the latest synthesis |
| 29 | 1 | Grade, signed |
| 30 | 2 | Product item |
| 32 | 2 | Crystal item in bits 0 to 14. Bit 15 is the Favorite mark |
| 34 | 16 | Eight material items, zero for an empty place |
| 50 | 2 | Zero |
| 52 | 4 | 1 |

- The read empties the list and then takes the ten files in order. Each row it takes goes to the foot of the list.
- A file that is absent, fails to read, has another version or a wrong checksum adds no row. The other files are still read.
- A file with zero at offset 52 adds no row.
- Two files of the same crystal and materials give one row. The later file's place is used, and a mark on either stays.
- The write takes the list from the top and writes one file for each row. It deletes no file.
- The list is not written when a recipe is added or marked. It is written by a separate notice to the Synthesis controller.

Read from: the functions listed above. The offsets and the zero header word were checked on the reference's own `cmb0.dat`
to `cmb2.dat` of two characters (`artifacts/survey-485f/w31/backup/USER_7`, `artifacts/survey-503c-t1/fixture/USER-before/14`).
A reference launch with no saved list tried all ten names before the first zone (`artifacts/survey-f8a8-w16/ref-trace.log`).

Unknowns:

- Which events send the read and write notices. The trace fixes a read at entry to the game. The write was not timed.
- No drawing of the list was found to read the result code.

Kuluu: `kuluu/src/synthesis_history_store.rs`. It reads the files when a character enters the game. It writes them at the end
of the frame that changed the list, so a client that dies keeps the list.

## Trade with a player

Question: what do the keys do in the partner's offer, and how does the cursor get there and back?

Rule:

- The key in the own offer gives the keys to the partner's offer, with 13. The key there gives them back, with 13. Neither cursor moves.
  The key also works after OK, while the own offer is locked.
- With the own offer locked, its cursor keeps to OK and Cancel. Down on OK goes to Cancel with 1, and Up on Cancel goes
  to OK with 1. Every other arrow does nothing, so Down does not reach the partner's cells. The key does.
- Down on the lower row of the own item cells goes to the upper row of the partner's cells, in the same column, with 13.
- Up on the upper row of the partner's cells goes to the lower row of the own cells, in the same column, with 13.
  With the own offer locked, it goes to OK, with 13.
- The partner's gil field takes no cursor. The menu of the partner's offer has the eight cells only.
- A move between two cells of the partner plays 1. A cell with an item shows the card of that item.
- Enter in the partner's offer plays 2 and does nothing.
- Cancel in the partner's offer plays 3. It gives the keys back and puts the cursor of the own offer on Cancel.
- The pointer over a locked offer: it takes the cursor to Cancel or to OK. Over any other cell of the offer the cursor
  goes to OK, because the drawing of the window moves it back. A press on Cancel still cancels the trade. A press on OK does nothing.

Read from: own offer `0x10152BB0`, partner's offer `0x1013A650`, the card of a partner's item `0x1013A540`, the pointer
`0x1011A140` and `0x101267F0`. `0x1013AE40` is the trade with
an NPC. It has no case for the key.
The lock: `0x101528E0` sets it, and the drawing of the own offer (`0x10152E80`) keeps the cursor on OK or Cancel and turns
off the arrow links. The menus `trade` (own offer, 11 elements) and `gift` (partner's offer, 8 elements) are in
`ROM/119/51.DAT`.

Unknowns:

- The pointer rule was read from the hit test, the focus move and the drawing. No trial drew it.
- No paired frame shows the cursor in the partner's offer.

## Treasure Pool

Question: what is the second pane of the pool, and what do its keys do?

Rule:

- The second pane is the Option box "Spoils Options". It has one row, Done, and it is open while the list has no other box over it.
- The key in the list goes to the Option box, with 13. The key in the box goes back, with 13.
- Cancel in the box also goes back. It plays 3 from the generic window rule, and 13 from the box.
- Enter on Done plays 2. It passes on each item of the pool for which the player has neither cast a lot nor passed, and goes back to the list.
- The help line of Done is entry 922 of the menu help.
- The Cast Lot / Pass box of one item ignores the key. The Option box is hidden while it is open.

Read from: list `0x1013FC80`, Option box `0x101406E0` (`lnowin`), item box `0x10140860` (`lootope`). A recorded reference frame shows the
Option box with its Done row (docs/feature-census-treasure.json).

Unknowns:

- Whether the server answers each pass with its own line was not compared.
- A click on Done was not read. In Kuluu it does nothing.

## Search area list

Question: which second state does the key turn on in the list of Search, Area?

Rule:

- The list (`arealist`) has two states. In Search, Area both start with the rows Current Area, Current Region and All Areas.
- Current Region is listed only when the region of the player has more than one zone. The count takes every zone of the
  region, visited or not. A player in a zone of no region has no Current Region row either.
- In the first state each region with a listed zone has one row, with the count of its zones. Enter opens the zones of that region.
- In the second state the zones of all those regions follow each other, in the order of the regions. No row names a region.
- The key changes the state, with 13. The cursor goes to the first row and the list to its top.
- From the zones of one opened region, the key goes to the second state. The opened region closes.
- Enter on a zone searches that zone in both states. The same filter picks the zones of both: visited, and with a name.
- The client keeps the state as option `0x45`. The list reads it when it opens and writes it when it closes. It starts on the regions.
- The same list has five uses, and the key works in two of them. One is Search, Area. The other is the zone list of an event.
- Three uses are always in the second state, and the key is silent there. They are the Belligerency zones of an event,
  the Monstrosity list of Search, and a list of 12 rows.
- An event opens both its zone lists with opcode `0xCC` case `0x10`. The mode operand at +4 picks the list: zero is the
  ordinary list, any other value is the Belligerency list.
- The zone list of an event has no scope rows. It shares the stored state with Search, Area. Cancel on its first page closes it.
- Both lists of an event keep the zones of the passage table that are large enough for the size operand. 0xFF asks for no size.
  The Belligerency list also needs a Belligerency cap.
- The Monstrosity list draws the scope rows, under the Current Region rule, and then its zones.
  Its zones are the visited, named zones of the passage table that have a Belligerency cap, in the order of the regions.
  A zone row searches that zone with the Monstrosity condition, as Current Area does for the own zone. The list stays open.
- A zone row of an event reads `Lv%2d~` with the zone's level. A row of the Belligerency list and of the
  Monstrosity list reads `~Lv%2d` with the cap.

Read from: handler `0x10210510`, rebuild `0x10210200`, scope rows `0x1020FB80`, region rows `0x1020FEA0`, zone rows `0x10210040`,
zone filter `0x10107240`, open `0x102103F0`, close `0x10210410`, option table `0x101951C0`. The other uses open from `0x102107E0`,
`0x10210820` and `0x102109B0`. Region of a zone `0x1020BC90`, its zone count `0x1020FD60`, the event opcode `0x100B9D90`,
passage table `0x1020FDA0`. The row notes `0x1020FE30`.

Kuluu: `AreaListView` and `area_rows` in `kuluu-render-windows/src/hud/player_search.rs`, the key in `search_key` of
`text_input/player_search.rs`, and the stored state in `sync_config_store` of `config_pages.rs`, for each character.
The zone list of an event is `event_area_rows`, with `hud/event_area_picker.rs` and `text_input/dialog/area_picker.rs`.
Its sounds are in [audio-system-sound-triggers.md](audio-system-sound-triggers.md#event-windows).
The Monstrosity list is `monstrosity_rows`, drawn by `hud/search_criteria.rs` with its keys in `text_input/search_criteria.rs`.

Unknowns:

- No trial drew the zone rows of the Monstrosity list in Kuluu.
- No trial drew a zone list of an event with the window key, or a Search list without Current Region.
- The list of 12 rows was taken for Unity from its callers. No trial named it.
- That option `0x45` is kept for each character was taken from the other options of the same table.

## Character selection

Question: which box does the key reach, and what does each key do there?

Rule:

- The box (`chfwin`) is Options, Settings Management. Load is above Save. It opens with the list of characters to play.
- With the keys on the characters, the key gives them to the box, with 13. On an empty place it plays 4 and the keys stay.
- The Delete Character list opens no box, so the key is silent there.
- In the box, Up and Down each go to the other row, with 1. Left and Right do nothing.
- The key and Cancel give the keys back to the characters. Each plays 13 alone.
- The box keeps its row. A list of characters that opens again starts on Load.
- Enter plays 2 and opens the File Slot window (`chswin`) for Load or Save. Cancel there comes back to the box.
  After a finished load or save the characters have the keys.
- A pointer press on the box while the characters have the keys acts as the key.
- The File Slot window has the menu sounds: a move of the cursor plays 1, Enter plays 2, and Cancel plays 3.
- On the characters a move plays 1, Enter plays 2, and Cancel plays 3. Enter on an empty place plays 4, also in the Delete Character list.

Read from: characters `0x10243670` with open `0x10242F20`, pointer `0x10242E30`, box `0x102464D0` with open `0x10246480`,
play list `0x10244C00`, delete list `0x1023C840`, File Slot `0x10246610`, end of a task `0x1024520B`, window sounds `0x101196F0`.
Pointer press on the box `0x10242E30`.

Kuluu: `roster_keys_system` in `launcher_ui/lobby/roster/input.rs`, with `OptionsRows` and `start` in `settings_mgmt.rs`.
The key is Numpad + or the second pad button.

Unknowns:

- Which row of the box the pointer then lights, before the next pointer movement, was not read. Kuluu keeps the row of the box.
- The sounds of the question box and the notice of the File Slot flow were not read.
- The lobby of the reference took Numpad + in a trial. Its other keyboard layouts were not tried there.
