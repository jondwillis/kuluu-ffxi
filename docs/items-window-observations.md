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
