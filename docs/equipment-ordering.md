# Equipment item order

Equipment orders its full preview and selected-slot candidates independently from the Items window's saved display order.
Observed weapons precede armor, with ascending item IDs inside each category.
Main and Sub lists retain that order after filtering.
Inventory and Mog Wardrobe use the same policy.

The reference fixture distinguished storage, alphabetical, and item-ID order with Bronze Dagger, Onion Sword, and Bronze Sword.
Both containers displayed IDs 16448, 16534, and 16535.
Moving Onion Sword in Items Manual mode did not change either Equipment list.
Items Auto sorting also left Equipment unchanged.

The shared item-order key serves Equipment and Items Auto.
It does not replace the Items window's manual display order or other dynamic-menu policies.
Sorting moves complete action rows, preserving container and slot identities for keyboard and pointer selection.
Equal IDs retain source order; duplicate-item tie behavior remains unobserved.

Evidence uses reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e` and the unmodified retail UI assets at 1280×720.
Fresh executable identity, settings, fixture identities, and captures are under `artifacts/equipment-order-20261103`.
