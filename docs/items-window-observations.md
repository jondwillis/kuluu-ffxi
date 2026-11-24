# Items window observations

These observations come from the pinned reference.
They use reference pin `4cb22de`, game `30261102_0`, the baseline profile and 1280 × 720 output.
Trial frames are recorded in the Beads named below.

## Use target step and return (kuluu-next-zdd.53)

Scenario: Southern San d'Oria, `!additem 4112 2` (Potion), main menu > Items, a Potion row, Enter, Use, Enter.

- The Items list hides during the target step. The target starts on the own character.
- The help bar title reads `Items`. Its hint reads `Select target to use item on.`
- After the confirm, the Items list returns and the own character stays the target.
- The used Potion row left the list. The page moved up one row, so the cursor kept its drawn row.
  It moved from the first Potion to the row above it.
- After a refused use (a full inventory), the Items window and the item description stay open.

Unobserved: a use refused before it is sent, and a zone change during the target step.
Kuluu returns to the world in the zone-change case.

## Temporary items (kuluu-next-zdd.58)

Scenario: Southern San d'Oria, `!addtempitem 5431 1`, then `!addtempitem 5394 1`, then the Items window.

- There is no Temporary pane or tab outside the Mog House.
  The temporary rows lead the list, above the inventory rows: Dusty Potion, then Gnostic's Drink.
- Temporary names keep a light salmon colour, about (255, 205, 172), with or without the cursor.
- The title counter reads `2/50` on a temporary row and `38/40` on an inventory row.
- The description of Dusty potion shows the badges Rare, Ex and Tmp, in that order.
- After `!zone 101`, the server holds no temporary items and the list shows none.

Unobserved: the temporary rows inside the Mog House, an order rule beyond these two items, and other badge combinations.
Kuluu keeps its Temporary pane inside the Mog House and lists temporary rows in slot order.

## Usable item rows (kuluu-next-zdd.83)

Source: stored baseline frames from survey 61fc (Items lists in w3 p28 and p60, w5 temporary-row frame).
Item flags come from the item DAT of game `30261102_0`.

- Rows of usable items draw yellow: Potion, Antidote, Hare Meat, Apple Pie, Fire and Wind Crystal, Stone, all four Toolbags.
  Each of them has item flag bit 0x0200.
- Rows without that bit draw white: Rabbit Hide, Arrowwood Log, Little Worm, Linkpearl, Bronze Bullet, Troll Gun, fishing rod, arrows, Hume gear.
- The glyph gradient runs from about (255, 255, 170) at the top to (255, 255, 200) at the bottom.
- The cursor row stays white (Toolbag (Uchi) in p60). Worn rows stay green. Temporary rows stay salmon.
- Unobserved: a usable row that is also dim (charges spent), the Usable list, the treasure pool and bag panes other than Inventory.
  Kuluu draws yellow in the Inventory pane only.

## Refused use (kuluu-next-zdd.84)

Scenario: Kuluu with a full inventory (30/30), a Toolbag (Uchi), main menu > Items > Toolbag > Use > Enter.
After the refusal line the Items list, its cursor and the item description stay open, as in the reference.
Kuluu prints the first refusal line only. The reference adds `Unable to use item.` and colours the lines differently (other Beads).
