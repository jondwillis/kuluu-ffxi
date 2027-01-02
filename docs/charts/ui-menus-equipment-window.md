# Equipment window

Read from game 30261102_0 with `scripts/reference_function.py`. One trial covers the page rule of the slot list. No trial covers the other rules.

## The two orders

Question: what does the Select Active Window key do between the Equipment grid and its item list, and where does each cursor land?

Rule:

- The window has two orders. In the slot-first order, Enter on a slot opens the list for that slot. The window opens in this order.
- In the item-first order, the item is picked first and the slot after it.
- The window key on the grid in the slot-first order starts the item-first order. The list takes the keys, with sound 13.
- The window key on the list in the item-first order goes back to the slot-first order. The grid takes the keys, with sound 13.
- The key does nothing, and is silent, in two states: a list that Enter on a slot opened, and an item that waits for its slot.
- The key moves neither cursor. The grid keeps its slot, and the list keeps its row and its page.
- Escape on the list in the item-first order closes the window. Escape on the grid drops a waiting item, and the list takes the keys.
- Enter on a list row in the item-first order makes the item wait, with sound 2. The grid takes the keys.
- The grid cursor then goes to the first slot in reading order that takes the item. An item now worn has only its own slot.
- While the item waits, Left and Right step through those slots and wrap. Up and Down do nothing.
- Enter on the grid equips the item, or refuses it with 2 and then 4. Both drop the item, and the list takes the keys.
- Enter on a slot in the slot-first order opens the list on the container of the item worn there.
  The page goes to the top, and the cursor keeps its line in the window.

Read from: grid keys `0x101336B0`, list keys `0x10131AF0`, first slot `0x10132AA0`, step `0x10132C40`,
order at the opening `0x101329C0` and `0x10132A00`, Sub refusal `0x10133BD0`.

Kuluu: `switch_equipment_pane` in `kuluu/src/view_native/text_input/equipment_menu.rs`, `held_item_slots` and
`step_among` in `kuluu-render-windows/src/hud/equipment_screen.rs`. The slot-first list is `MenuKind::EquipSlot`,
and the item-first list is `MenuKind::EquipInventory`.

A trial of 2027-01-01 observed the page rule in the reference (`artifacts/implement-2d89/s87/slotlist/`). The list stood
on its twelfth row, two rows down. After Escape and Enter on the same slot it showed its first ten rows, with the cursor
on the tenth.

## Rows that are open

Question: which rows of the Equipment lists are bright and take a confirm?

Rule:

- An item now worn is always bright.
- Another item needs a fitting race, a fitting main job, a high enough main level, and no locked slot among its slots.
- It also needs a superior level that is not above the player's own. The own value comes from s2c `0x061`.
- A confirm on a dim row plays 4 and keeps the list.

Read from: row test `0x10133450`, own superior level `0x101CDBD0`, locked slots `0x100FD4A0`.

Kuluu: `menu::equipment_item_open`. A value that has not arrived refuses nothing.
