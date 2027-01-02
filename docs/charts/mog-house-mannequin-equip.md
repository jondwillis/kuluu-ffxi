# Mannequin Equip chart

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000). No trial ran.

## Two gear changes within 1 s

Scenario: `Mannequin Equip view: two gear changes within 1 s, worn state in the menu, the model and the server`.

### Question

Does the reference limit its c2s 0x03B sends, and does it show a change as worn before the server confirms it?

### Rule

- The reference sets no interval between two changes and waits for no reply.
  Picking an item queues c2s 0x03B, closes the item list, and the next change can start at once.
- The general per-opcode send interval does not apply, because these sends carry a nonzero key.
- A 0x03B that is still unsent is replaced by a newer one with the same key.
  The key is the mannequin's container plus the item index (equip) or slot + 1 (unequip).
  Two changes of different items or slots are both queued.
- The send path writes no local worn state.
- The menu marks worn slots from the mannequin item's extra data, read again each frame. The server's item update changes it.
- The stored mannequin look comes only from s2c 0x026. So an unconfirmed or dropped change never shows as worn.

### Inputs

- The picked item, the mannequin's container and item index, s2c 0x020 (item data) and s2c 0x026 (look).

### Where it was read

- Menu `f_10132240`, `f_10135650`; send choice `f_10134810`; builders `f_100ed590`, `f_100ed600`, `f_100ed670`.
- Queue `f_100fc510`, `f_100dda60` (same opcode and key is overwritten).
- Worn slots `f_10135260`, `f_10135170`, `f_100eb5d0`; s2c 0x020 `f_100ec770`; s2c 0x026 `f_100ec870`, reader `f_1021d990`.

### Unknowns

- How often the queue is flushed, so whether two changes within 1 s share one datagram.
- Whether another widget draws the placed or previewed model from a source other than the 0x026 record.
- What the player sees when the server drops a change.

## Dim rows and refused confirms

Scenario: `Mannequin Equip grid and item list: dim cells, Unequip All with nothing worn, and dim items`.

### Rule

- The grid has 16 cells and the Unequip All row. Eight cells are no mannequin slot. They are dim, and the cursor can rest on them.
- A confirm on a dim row plays 4 and does nothing else. The generic window rule gives this, not the window itself.
- Unequip All is dim while the mannequin wears nothing. Recorded reference frames show it dim with nothing worn, also under the cursor,
  and bright with one item worn.
- With an item worn, Unequip All plays 2 and asks. The cursor starts on No.
- A slot cell plays 2 and opens its item list.
- In the item list, an item that another mannequin wears or that the race cannot wear is dim. It plays 4 and the list stays.
- Another item plays 2 and is put on, or taken off when it is worn.
- A cursor step plays 1. Cancel plays 3. No line is printed in any of these cases.
- A second order takes the item first and its slot after it: [The two orders](#the-two-orders).

### Where it was read

- Grid `f_10135650`; its row states `f_10134960` (the cell's slot from `f_100fe9b0`) and `f_10135170` (worn items).
- List `f_10132240`; row colour `f_101f4180`; send `f_10134810`; generic window rule `f_101196f0`.

### Kuluu

- Built, not compiled: the dim Unequip All, the refusals and the sounds of the grid and the list.

### Unknowns

- What the reference opens for a slot that no stored item fits. Kuluu keeps the grid and plays 2.

## The two orders

Scenario: `Mannequin Equip: the item taken from the list first and then its slot`.

Question: what does the Select Active Window key do between the grid and the item list, and what does an item that waits for its slot do?

### Rule

The window has the two orders of the [Equipment window](ui-menus-equipment-window.md#the-two-orders). It opens in the slot-first order.

- The key on the grid gives the keys to the list of all the gear, with sound 13. On that list it gives them back, with 13.
- The key is silent and does nothing in the list that a slot opened, and while an item waits for its slot.
- The key moves neither cursor.
- Enter on a bright row of the item-first list makes the item wait, with 2. The grid takes the keys. A dim row plays 4.
- The grid cursor goes to the first slot in reading order that takes the item, without a sound. An item that this mannequin wears has only its own slot.
- While the item waits, Left and Right step through those slots and wrap, with 1. Up and Down do nothing. No other cell can be reached.
- Enter puts the item on, with 2. An item that this mannequin wears is taken off instead, in both orders.
- A cell that is no slot of the mannequin refuses the item with 2 and then 4. The cursor cannot reach such a cell with the item list that the window gives.
- After Enter the item no longer waits, and the list takes the keys on its row. The next item can be taken at once.
- Cancel on the grid drops the waiting item, with 3, and the list takes the keys. Cancel on the item-first list closes the window, with 3.

### Where it was read

- Grid keys `f_10135650`, list keys `f_10132240`, first slot `f_10132aa0`, slot of a position `f_10132a80`.
- Send or refuse `f_10134810`, test of a worn item `f_101348c0`, close `f_10135b60`, cursor lock `f_10135170`.

### Kuluu

- Built, not compiled: `switch_mannequin_pane`, `HoldItem` and `PlaceItem` in `kuluu-session/src/local_menu/mannequin.rs`.
  The levels are `MannequinList` and `MannequinPlace`. The keys and sounds are in `dialog.rs` of `text_input`.
- After a Cancel, the grid cursor is on the first slot that takes the item. The reference leaves it on the slot the cursor reached.

### Unknowns

- Whether the grid draws its cursor while the item-first list has the keys. Kuluu draws none.
- How the reference draws the row of the waiting item. Kuluu keeps it lit.
- Whether the list keeps its page while the slot-first grid has the keys. Kuluu draws its first page then, and the row comes back with the keys.
