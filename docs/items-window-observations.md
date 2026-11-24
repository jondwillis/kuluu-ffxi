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
