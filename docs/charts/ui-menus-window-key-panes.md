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
| Treasure Pool | The list to a second pane, when that pane is open. In the box of one item, back to the list, as Cancel does | `0x1013FC80`, `0x101406E0` | Missing |
| Trade with an NPC or a player | From one pane back to the offer | `0x1013A650`, `0x10152BB0` | Missing |
| Mount list | The list to the sort box, and back. An empty list ignores it | `0x10227FB0`, `0x10225300` | Built, [see below](#mount-list) |
| Synthesis History | The list to its Options box, and back | `0x101E4280`, `0x101E4870` | Missing. Kuluu draws the box. [Rule](#synthesis-history-options) |
| Search, the list that narrows down | Turns a second state of the list on and off, except in three of its modes | `0x10210510` | Missing |
| Character selection | The characters to a two-row box, and back. An empty place plays 4 | `0x10243670`, `0x102464D0` | Missing |

In the text fields (`0x101DF430`, `0x102009F0`, `0x101A6C60`) the same message goes to the text editor and switches no pane.
The generic window rule does nothing with message 8.

Read from: the sender `0x101ACDF0` with `0x1015F2D0` and `0x101196F0`. Each window handler that a table in the image names was
followed with message 8 and with an unused message, and the two paths were compared. Every caller of sound 13 (`0x10037E90`)
is a handler of this list or the log focus key (`0x101593F0`).

Unknowns:

- The windows were named from the menu names near each handler, not from a trial. This is least certain for the
  second pane of the Treasure Pool (`lnowin`), Search (`scsibori`) and the box of the character selection (`chswin`).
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

Question: which sound does the window key play between an event list and its filter box?

Rule:

- The key in the list gives the keys to the filter box, with 13.
- The key and Cancel in the filter box give them back. That handler plays no sound for either.

Read from: list `0x101E5A10`, box `0x101E5FB0` (menu name `lscswin`).

Kuluu: `PaneFocus::sounds_after` in `pane_switch_sound.rs`.

Unknowns:

- Whether the generic window rule adds 3 to the Cancel and 2 to the Enter in the box.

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

Question: what do the key and the two rows of the Options box do?

Rule:

- The key in the History list goes to the Options box, with 13, also when the list is empty.
- The key and Cancel in the box go back to the list, with 13.
- Favorite marks the recipe under the list cursor and Unfavorite clears the mark. Each plays 2 and goes back to the list.
- The list holds 10 recipes. Each row has an icon that shows the mark. A recipe made again keeps its mark.

Read from: list `0x101E4280`, box `0x101E4870`, mark `0x101E47D0` and `0x101E4820`, rows `0x101E4560`, repeat `0x101E31A0`.

Unknowns:

- Not built. Kuluu has no mark, no limit of 10 and no saved list.
- A search for the first recipe without a mark (`0x101E32F0`) suggests that a full list drops an unmarked recipe. Its caller was not read.
- Whether the generic window rule adds 3 to the Cancel.
