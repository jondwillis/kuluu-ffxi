# Moogle Storage observations

This is the observable specification for the Moogle's Storage list and the
storage windows it opens. Kuluu implements it in the View House provider
(`kuluu/src/view_native/text_input/view_house.rs`) and its presentation
(`kuluu-render-windows/src/hud/view_house.rs`). Trial history is in Beads
(kuluu-next-zdd.74). The earlier Wardrobe notes are in
`docs/items-auto-sort-observations.md`.

## Evidence identity

| Item | Value |
| --- | --- |
| Reference | pin 4cb22de, clean, binary sha256 `34e15b01…0f36` |
| Game | 30261102_0, FFXiMain.dll sha256 `d809ebe3…48fb` |
| Profile | launcher baseline, 1280x720, effective FX settings matched |
| Character | Surveytwor (charid 11), own Mog House 1F, Southern San d'Oria, fresh USER directory |
| Date | 2026-11-24 |
| Frames | `artifacts/zdd.74-c7a1/r1/*.png` with `*-state.json` (worktree of the zdd.74 session) |

## Fixture

The inventory is the zdd.72 fixture: slots 1 to 35, capacity 40. Mog Wardrobe
slots 1 to 3 hold Judge's Bow, Opo-opo Crown and Hume Tunic. The Mog Safe holds
Simple Bed, Maple Table, Brass Flowerpot, Herb Seeds and Fire Crystal x6
(5/50). Capacities: Mog Safe 2 50, Storage 2 (furniture), Mog Locker 0,
Mog Satchel 10, Mog Sack 0, Mog Case 80, each Wardrobe 80.

## Storage list

- Moogle > Storage opens the menu `storage`. The Mog menu is not drawn while
  it is open. The list stands on the chat log in the Mog menu column. With the
  chat log hidden it stands on the lower screen edge.
- Rows: Mog Safe, Mog Safe 2, Storage, Mog Locker, Mog Satchel, Mog Sack,
  Mog Case, Mog Wardrobe, Mog Wardrobe 2 to 8. There is no Cancel row.
- Only Mog Satchel is dim for this character. Enter on it does nothing.
- Down on Mog Wardrobe 8 wraps to Mog Safe.
- Help bar title and line for each row:

| Row | Title | Help |
| --- | --- | --- |
| Mog Safe | Mog Safe | Leave items in the care of your moogle. |
| Mog Safe 2 | Safe 2 | Leave items in the care of your moogle. |
| Storage | Storage | Leave items in the extra storage space of your Mog House furniture. |
| Mog Locker | Mog Locker | View content of Mog Locker. Items can only be removed or stored when inside your Mog House. |
| Mog Satchel | Satchel | Remove or store items in your Mog Satchel. |
| Mog Sack | Mog Sack | Remove or store items in your Mog Sack. |
| Mog Case | Mog Case | Remove or store items in your Mog Case. |
| Mog Wardrobe | M.Ward. | Remove or store items in your Mog Wardrobe. |
| Mog Wardrobe N | M.Ward. N | Remove or store items in your {second … eighth} Mog Wardrobe. |

- Escape returns to the Mog menu on Storage. Storage again reopens the list on
  the row it was closed on.

## Storage windows

- Enter opens the menu `bank` for Mog Safe 5/50, Safe 2 0/50, Storage 0/2,
  Mog Sack 0/0, Mog Case 0/80 and M.Ward. 1 to 8 (3/80, then 0/80).
  Mog Locker 0/0 opens the single read-only pane (`inventor`) and prints
  "You do not currently have access to a Mog Locker."
- Each `bank` open prints "Moogle : I'll look after your items, kupo!".
- The Storage list is hidden while any storage window is open, the read-only
  Mog Locker included. The Locker's empty item card stands on the chat log.
- The title cell is the window caption and the count. The help is "Move an
  item to your inventory." when the cursor row holds an item. It is blank for
  an empty container.
- The container list is on the left with blank slot rows. The inventory list
  is beside it. The item card is under the two lists. Options (`+ :Sort`,
  Auto, Manual, Switch) is at the upper right.
- Mog Sack (capacity 0): every inventory name is dim.
- Wardrobe: only weapon and armor items are bright. Bright: Hume gear,
  Willow Fish. Rod, Little Worm, Troll Gun, Bronze Bullet, Chakram, Judge's Bow,
  Judge's Arrow, Hatchling Shield, Opo-opo Crown, Bronze Knife. Dim: Apple Pie,
  Adventurer Cpn., Rabbit Hide, Fire Crystal, Linkshell, Arrowwood Log,
  Hare Meat, Linkpearl, Wind Crystal, Beastmen's Seal, Stone, Potion,
  Dyer's Woad, Salmon Eggs, Vegetable Seeds, Pickaxe.
- Mog Safe: in the inventory only the equipped Linkshell (equip slot 16) is
  dim. In the Safe, the locked Brass Flowerpot is dim.
- Right focuses the inventory: title "Items 35/40", help "Move an item to your
  Mog Wardrobe." Left returns to the container list.
- Escape returns to the Storage list on the same row.

## Moogle line source and scope

A trial on 2026-11-30 (same pin, binary, game and profile; Banktrial, charid 25,
own Mog House in Northern San d'Oria) traced the line. A packet and chat-log
observer ran in the reference. Trial paths are in Beads (kuluu-next-zdd.27.18).

- The client generates the line. No packet arrived or left during any storage
  open. The same observer recorded the Delivery Box 0x04D/0x04B exchange.
- Text source: dialog table file id 7031 (`ROM/27/76.DAT`, XOR 0x80, 326
  entries), entry 46. It begins with the log mode control `1F 8D` and the
  Moogle speaker control `17 00`. The chat log receives
  `Moogle : ` + `1F 8D` + text + `7F 31`, log mode 141. The rendered colour is
  yellow, about RGB(255, 255, 70).
- Inside the own Mog House it prints once on each `bank` window open, from both
  Moogle > Storage and View House. This covers Mog Safe, Safe 2, Storage,
  Mog Locker with a lease, Satchel, Sack (0/0), Case and Wardrobes 1 to 8.
  Reopening the same container prints it again. Escape prints nothing.
- Outside the Mog House, View House opens Safe, Safe 2, Storage and Locker as
  the read-only `inventor` pane. It opens Satchel, Sack, Case and Wardrobes as
  `bank` windows. No open prints the line.
- Unobserved: a guest's or a Rent-a-Room house, and `/bank` style commands
  outside.

## Options and Switch

A second trial on 2026-11-24 (same pin, game, profile and character; frames
`artifacts/zdd.76-c7a1/r1` in the main checkout) added the wrap, memory and
chat log rows. The Mog Wardrobe was empty (0/80) in that trial.

- Numpad+ in the `bank` window opens Options (`itmsortw`) on Auto. The pane
  cursor bar is not drawn while Options has focus.
- Options does not hide the chat log. With a fresh Moogle line the log stayed
  shown while Options had focus. The first trial's hidden log was the idle
  hide.
- Help: Auto "Auto-sort | Automatically rearrange items.", Manual "Manual Sort
  | Manually rearrange items.", Switch "Switch | Display a different storage
  system." The title cell shows no count.
- Up on Auto wraps to Switch. Down on Switch wraps to Auto.
- Escape from Options returns to the `bank` window. Numpad+ again opens
  Options on the row it left, also after the window closed to the Storage list
  and opened again.
- Enter on Switch opens `itmstora` at the upper right in the Options box's
  place: Inventory, then the 15 Storage rows, as pill buttons. The open
  container, Mog Locker and Mog Satchel are dim. Inventory has the help
  "Inventory | Move an item to or from your inventory." The other rows have
  the Storage list title and help.
- Up on Inventory wraps to Mog Wardrobe 8. Enter on the dim Mog Locker does
  nothing. The list reopens on the row it left.
- Escape from that list returns to Options on Switch.
- Enter on Mog Safe there shows the Mog Safe `bank` window in place with the
  container focused. It prints no Moogle line. Numpad+ there opens Options on
  Switch. Escape then returns to the Storage list on Mog Wardrobe, the row
  that opened the first window.

## Unobserved or unresolved

- Enter on Inventory in the Switch list showed help "Select item to move." on
  the Wardrobe window. Its meaning and the two Escapes after it were not
  qualified.
- Auto and Manual inside a storage window. Kuluu leaves Enter on Auto, Manual
  and the Switch list's Inventory row inert.
- Item transfers beyond single items. The November survey (ref-sh41, own Mog
  House, Mog Safe) moved single items both ways: Enter moves the item under the
  cursor at once, with no prompt, and the cursor stays on its row. Stack
  quantity, a full destination and equipped items were not observed. Kuluu
  moves a stack whole and leaves locked items in place.
- Whether the Options and Switch rows are remembered after the Storage list
  closes. Kuluu forgets them when View House gives up the input.
- Options in a window opened by a typed command or from the View House list.
- Pointer input.
- A Mog Locker with a lease, and a selectable Mog Satchel, in this list.
