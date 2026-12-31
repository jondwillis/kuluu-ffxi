# Equipment comparison card

Static reading of `FFXiMain.dll`, game 30261102_0 (`reference/baseline.json`). No client ran.

Question: what do Ctrl and the left trigger do in an item list of the Equipment window?

## The card

- The comparison is a window of its own, menu `itemyinf` (`0x105793c0`). It is a second item card, of the class of the usual card `iteminfo`.
- It stands directly above the usual card, with the same left edge (`0x1013c150`). It stands above the augment card `itemxinf` when that one is open.
- The upper card shows the worn item. The lower card shows the item under the list cursor, as it always does (`0x101f3d70`).
- While both are open they take the same count of extra lines, the larger of the two.

## The button

The button is the press edge of Ctrl or LT, not RT (`0x10131e80`, `0x1013c050`). It does nothing while the windows are hidden.

| State | Result of a press |
| --- | --- |
| Card closed, list opened from a slot | The card opens on the item worn in that slot |
| Card closed, item list first | The card opens on the item worn in the slot that the highlighted item fits. The grid cursor goes to that slot, with no sound |
| Same, item with two slots (ears, rings) | The slots take turns, the first one first |
| Slot with nothing worn | The card opens empty |
| No item under the cursor | Nothing |
| Card open | The card closes |

A direction, confirm or cancel in the list drops the worn item and starts the slots again (`0x10131af0`, `0x10131fe0`). The open card is then blank
(`0x1013f6f0`, `0x1013d340`).

## Kuluu

Kuluu follows the table in `equipment_screen/compare.rs` and `text_input/equipment_compare.rs`. Differences that remain:

- The two cards keep their own heights.
- The upper card shows the static text of the worn item, without its augments and with no second page.
- The worn item drops when the list row changes, not on a direction that leaves the row in place.

## Unknowns

- Whether the blank card stays on screen after a cursor move. The text is cleared; no code that hides the window was found.
- Whether a close by the button keeps the turn of the two slots. It is inferred from the code that opens the card.
- The sound of the open and the close.
