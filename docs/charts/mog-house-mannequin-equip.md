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
- A second order exists: the active-window key moves to the list first, with 13. The player takes an item there and then a slot.
  A slot that refuses the held item plays 2 and then 4.

### Where it was read

- Grid `f_10135650`; its row states `f_10134960` (the cell's slot from `f_100fe9b0`) and `f_10135170` (worn items).
- List `f_10132240`; row colour `f_101f4180`; send `f_10134810`; generic window rule `f_101196f0`.

### Kuluu

- Built, not compiled: the dim Unequip All, the refusals and the sounds of the grid and the list.
- Not built: the order with the item first. Kuluu has no way to move to the list before a slot is chosen.

### Unknowns

- What the reference opens for a slot that no stored item fits. Kuluu keeps the grid and plays 2.
