# AUCSORT.DAT and acq.dat: contents, readers and writers

This record covers `kuluu-next-7m8.27.19`. It is a source reading. No client ran.

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- The stored round trip `artifacts/survey-e1c4-xl` was not on this host (volume not mounted), so no sample file was read.
- Both files are in `USER/<character id in hex>/` and in the portable set of Settings Management.

## AUCSORT.DAT: the order kept for each auction category

| Rule | Certainty | Reference address |
| --- | --- | --- |
| The file is 0x574 bytes: CRC-32 of the keys, CRC-32 of the counts, 66 x 20 key bytes, 66 count bytes, 2 more bytes. | read | `0x101d7820`, `0x101d7870`; CRC `0x101c8c50`, table `0x1037ce90` |
| The CRC-32 is the common one (reflected, start and final inversion). | read; the first table words match | `0x101c8c50` |
| A key byte has the sort key in its low half and a parameter in its high half. | read | `0x101d76a0`, `0x101d76f0` |
| Keys: 2 Level, 5 Damage, 6 Delay, 7 Defense, 8 Resistance, 9 the single order of the other categories (the search server's name order). | read for the numbers; 2, 5, 6 and 9 agree with the search request | `0x101daa10`, `0x101dabd0`, `0x101d9330` |
| Race (3) and Job (4) are never stored. | read | `0x101d76f0` |
| A chosen order is added after the category's other keys, up to 20. Reset clears the category. | read | `0x101d76f0`, `0x101d7660` |
| Each entry to a category puts its keys, in order, in the search request. The request drops a repeated key. | read | `0x101da6a0`, `0x101d7780`, `0x10104170` |
| The file is read each time the auction window opens, not at world entry. | read | `0x101da2e0` |
| The file is written each time the auction window closes, changed or not. | read | `0x101da370` |
| A missing file, a wrong size or a wrong CRC gives no keys in any category. | read | `0x101d7870`, `0x101d7640` |
| An older 0x550-byte size is converted, then checked. | read; whether such a file passes the check was not worked out | `0x101d7870` |

### Kuluu

- Format: the reference's. The `USER` folder belongs to the install, and the reference opens this same file for the same character.
  A file in another format would fail its check and be overwritten. A Kuluu file with another name would be an unknown file in a folder that the reference's Settings Management walks.
  The macro and equipment set stores follow the same rule.
- Kuluu reads the file at each auction open. This includes the first open after each world entry.
- Kuluu writes a changed choice at once, not at the close.
- Before this change Kuluu kept one Defense or Resistance choice for all armor categories and dropped the others on entry. It is now per category, for every order.

### The search server orders the list

Added 2026-12-27 by `kuluu-next-56mk.18` to `.21`. A source reading; no client ran.

| Rule | Certainty | Reference address |
| --- | --- | --- |
| The reference does not reorder the received list. It sends each key to the search server, the earliest first. | read | `0x101dc1a0`, `0x101d8d50`, `0x101042c0` |
| Level, Damage, Defense and Resistance carry the descending bit (bit 1 of the word after the key). Delay and the name order do not. | read | `0x101dc1a0`, `0x101dbff0`, `0x101d8d50` |
| The third item menu row of a category without equipment clears the category when it holds a key, else adds key 9. | read | `0x101da900` |
| LSB orders Defense by `item_mods` mod 1, not by the description text. An item with no such row sorts last. Ties go by item id. | read | `src/search/data_loader.cpp` `GetAHItemsToCategory` |

Kuluu now sends the same keys and direction bits and keeps the server's order.

## acq.dat: the names last sent a Tell

| Rule | Certainty | Reference address |
| --- | --- | --- |
| The file is 0x80 bytes: 8 names of up to 15 letters, 16 bytes each, newest first. | read | `0x1018d640`, `0x1018da20` |
| The `/tell` command puts its target at the front after the send succeeds. A name already in the list moves to the front. A ninth name drops the oldest. | read | `0x100785a0`, `0x1018d6e0` |
| The file is read once, when the in-game UI objects are made. A read error or a character that is not a letter clears the list. | read; that this is world entry is inferred | `0x101a8b50`, `0x1018da20` |
| The file is written at a zone change and at logout. | read from the hash record `docs/macro-style-lock-and-active-set-save-paired-implement-084c-w231-20261224.json`; the write was not found in the generated code | - |
| The chat mode window (`subwindo`) shows the list on its Tell row. Left and right step through: a name set by the current Tell mode, the current target, then the 8 names. | read for the order; the row and keys are inferred from the switch values | `0x1012ce90`, `0x1012d210`, `0x1012d2b0` |
| Confirm on the row starts Tell mode with the shown name. | read | `0x1012d2b0`, `0x101ad670` |
| Name completion in the chat line also offers names from this list. | read | `0x1018d7f0`, `0x101b6ee0` |
| The incoming-Tell reply list is a second list in the same object. It is not in the file. | read | `0x1018dba0`, `0x1018dc70` |

Kuluu has no list of recent Tell names. Its chat mode window shows only the current target on the Tell row
(`chat_details` in `kuluu/src/view_native/text_input/world_commands.rs`).
So Kuluu writes no acq.dat. The Bead for that feature is named on `kuluu-next-7m8.27.19`.
