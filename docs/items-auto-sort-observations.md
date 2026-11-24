# Items Auto sort observations

This is the observable specification for the Items window display order:
Options > Auto, and the Config Inventory Sort and Type rows on item arrival.
Kuluu implements it in `kuluu_render::hud::item_detail::ItemAutoSortPlugin`.
Trial paths and history are in Beads (kuluu-next-zdd.72).

## Evidence identity

| Item | Value |
| --- | --- |
| Reference | pin 4cb22de, clean, binary sha256 `34e15b01…0f36` |
| Game | 30261102_0, FFXiMain.dll sha256 `d809ebe3…48fb` |
| Profile | launcher baseline, 1280x720, effective FX settings matched |
| Character | Surveytwor (charid 11), Southern San d'Oria, fresh USER directory |
| Date | 2026-11-23 |

## Fixture

The fixture is the same for the reference character and the Kuluu character
(charid 12). Both have inventory capacity 40. Slots 1 to 35 hold:

| Slots | Items |
| --- | --- |
| 1-4 | Hume M Boots, Hume Slacks, Hume Tunic, Hume M Gloves |
| 5-8 | Apple Pie, Adventurer Cpn., Rabbit Hide, Fire Crystal x5 |
| 9-12 | Linkshell (equipped), Arrowwood Log, Willow Fish. Rod, Little Worm x9 |
| 13-16 | Hare Meat, Linkpearl, Wind Crystal, Rabbit Hide |
| 17-20 | Troll Gun, Arrowwood Log, Beastmen's Seal, Stone |
| 21-24 | Potion (quantity 2), Bronze Bullet x50, Dyer's Woad, Salmon Eggs x6 |
| 25-28 | Chakram, Vegetable Seeds x2, Judge's Bow, Judge's Arrow x98 |
| 29-32 | Fire Crystal x3, Hatchling Shield, Opo-opo Crown, Bronze Knife |
| 33-35 | Potion, Pickaxe, Bronze Bullet x30 |

Potion has stack size 1. A quantity of 2 in one slot is not a valid stack.
Both clients received the same slot, so the comparison still holds.

## Observations

- Config defaults for a fresh USER directory: Inventory Sort OFF, Type 1.
- Type 1 help: "Sort items by category when organizing them."
  Sort ON help: "Automatically sort items as they enter your inventory."
  Type 2 help starts "Sort items by name when organizing them and stacking
  them wh…" (the text is clipped at 1280x720).
- On zone entry the list is in server slot order. The header shows 35/40.
- The equipped Linkshell row (Linkshell 1) is dim, name and icon. The
  unequipped Linkpearl row is bright. No gear was worn in this fixture.
- Options > Auto opens "Sort items?" with Yes and No. No is the default.
  The header count is hidden while the prompt is open.
- No returns to Options on Auto. The title is "Auto-sort" and the help is
  "Automatically rearrange items." The list does not change.
- Yes under Type 1: the header shows 31/40, and the list cursor is on the top row.
  The server merged the stacks: Fire Crystal 8, Bronze Bullet 80,
  Arrowwood Log 2 and Rabbit Hide 2. The two Potion slots stay separate.
- The Type 1 order is ascending item DAT sort value, then ascending item id.
  The DAT sort value is the u16 after the item type in the item block header,
  `ItemTable::sort_value`. The 31 rows were:
  Fire Crystal, Wind Crystal (0); Pickaxe, Potion, Potion, Hare Meat,
  Apple Pie, Stone, Salmon Eggs (200); Bronze Knife 10199, Judge's Bow 11299,
  Troll Gun 11499, Judge's Arrow 11599, Bronze Bullet 11799,
  Willow Fish. Rod 11899, Little Worm 11999, Chakram 12272;
  Hatchling Shield 50099, Opo-opo Crown 50135, Hume Tunic 50299,
  Hume M Gloves 50399, Hume Slacks 50499, Hume M Boots 50599;
  Linkshell, Linkpearl, Adventurer Cpn., Vegetable Seeds, Arrowwood Log,
  Rabbit Hide, Beastmen's Seal, Dyer's Woad (65000).
  An item-id-range category order does not give this result. It puts Pickaxe
  last and orders weapons and armor by id.
- Sort OFF, Type 1: an arriving Ice Crystal goes to the end of the list.
  The server puts it in the first free slot, which the Auto merge emptied.
  So a slot emptied by a merge does not keep its old place in the order.
  Reopening Items keeps the last list cursor row.
- Sort ON, Type 1: an arriving Antidote re-sorts the whole list. The earlier
  Ice Crystal moves to row 2, and the Antidote follows the Potions.
- Sort OFF, Type 2: an arriving Earth Crystal goes to the end. Auto Yes then
  merges nothing new and keeps the display order. The Earth Crystal stays last.

## Unobserved

- The order of two rows with the same sort value and item id. The Potion rows
  looked the same. Kuluu keeps slot order for these ties.
- Type 2 name sorting and server-side stacking. This LSB server does not move
  slots.
- Mouse activation of Auto.

## Mog House Wardrobe

Trial: same reference and game identity, Surveytwor inside Mog House 1F
(Southern San d'Oria), 2026-11-23. Mog Wardrobe held Judge's Bow,
Opo-opo Crown and Hume Tunic in slots 1 to 3. Mog Wardrobe 2 was empty.

- Items in the Mog House is the same window as outdoors. The item box
  still offers only Use and Drop. Left and Right page the list. Tab does
  nothing. Items never lists a Wardrobe.
- The Wardrobe opens from the Moogle: Storage (help "Check all items in
  your Mog Safe and other storage systems."). The Storage list is Mog Safe,
  Mog Safe 2, Storage, Mog Locker, Mog Satchel, Mog Sack, Mog Case, then
  Mog Wardrobe and Mog Wardrobe 2 to 8.
- Mog Wardrobe: the title cell is "M.Ward." with "3/80". The help is "Move an
  item to your inventory." The Moogle says "I'll look after your items,
  kupo!". The Wardrobe list shows the three items and then blank slot rows.
  The inventory list is beside it. Items that cannot go in a Wardrobe are dim
  (Apple Pie, Adventurer Cpn., Rabbit Hide, Fire Crystal, Linkshell,
  Arrowwood Log). The item card is under the two lists.
- Options are Auto, Manual and Switch. Switch has the help "Display a
  different storage system." It opens Inventory, Mog Safe, Mog Safe 2,
  Storage, Mog Locker, Mog Satchel, Mog Sack, Mog Case and Mog Wardrobe 1
  to 8. The open Wardrobe and the inaccessible Locker and Satchel are dim.
  In that list the title is "Inventory" and the help is "Move an item to or
  from your inventory."
- Mog Wardrobe 2 (empty): "M.Ward. 2" with "0/80", only blank rows, and an
  empty item card.
