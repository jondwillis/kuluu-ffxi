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
