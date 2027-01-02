# Auto-Translate Items category charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Items category producers, order and lifetime

Scenario: `chat: Auto-Translate Items category after an auction category view, a treasure-pool drop,
a received item token and a logout to relogin: listed names, order, duplicates and lifetime`.

### Question

Which events add an item to the Items category of the Auto-Translate list?
In what order are the items listed, how long is the list, what happens to a duplicate and to the oldest entry,
and what clears the list?

### Rule

The category is the client's item-name cache, not a record of player actions.
It lists every item whose name the client has looked up since the client code was loaded, up to the cache limit.

What adds an item:

- Any lookup of an item name by item id, when the id is not yet cached. The record is read from the item DAT files.
- Any draw or window that loads an item's full record. The item is cached when that read finishes.
- A chat log line with an item token (`FD` type 7, 9 or 10): the line's tokens are expanded as it is added
  to the log, and the expansion looks the item up. A line that the log refuses is not expanded.
- An auction category list: each name cell that the list draws loads its item. A row that is never drawn adds nothing.
- The treasure pool window: each pool entry that it draws loads its item. The lot menu of an entry also loads it.
- A game message whose text names an item through the message item macro looks the item up.
  The "obtains" line of a treasure item was seen to do so.

A full record that the client still holds from an earlier load is not read again.
Drawing it does not put it back in the list after the list has dropped it. A name lookup does.

Contents and order:

- The list holds 200 items at most, keyed by item id. An item that is already cached is not added again.
  Looking it up again does not move it.
- When all 200 places are used, each new item overwrites the oldest addition (first in, first out).
- Two ids with the same name both appear.
- The picker rebuilds the category each time it builds the whole list, and sorts it by name in ascending order.
  Age is not visible. The comparison function depends on the client language setting.
- A shown name is at most 30 bytes.
- Items with a name that starts with `.` are left out, as are ids 0x7400 to 0xFFFE.
- The category is absent when it has no item. It follows the dictionary categories and the Key Items category.
- Neither category exists until the list has once been opened with no word before the caret. Until then a typed word
  finds no item and no key item name. A live trial on 2027-01-02 showed that a later new item also does not
  complete until another empty open (`docs/input-items-paired-observations-20270102.json`, kuluu-next-0x8c.25).
  Kuluu reads the cache at each Tab.
- The Key Items category is separate: it lists the key items that the player holds, unsorted, without ids 0x181 to 0x183.

Lifetime:

- Nothing clears the cache: not a zone change, a logout or a change of character. A logout and relogin was seen live.
  It starts empty when the client code is loaded, and ends with the process.

### Inputs

- Item id, from the token, the list row, the pool entry or the message parameter.
- The item DAT record (name).
- The client language setting at `[0x10457bd8]+8`, for the sort.

### Where read

- Cache: 200 slots of 0x294 bytes at 0x10602620, cursor at 0x106229cc. Each slot holds the id at +0 and the name at +0x1b4.
  Lookup `1015b580`; the only writer is `1015b5c0`.
- Name lookup `1015d210` (cache, then held records, then a 0x280 byte DAT read).
- Record load `1015d1a0`, `1015cfb0` (100 held records), with completion callback `1015d150`.
- Chat log add `10129090` (expand flag) to `101b8830`, `101adf60`, `101adbb0`, token expansion `101bd6d0`.
- Auction list row setup `101d9980` (column type 0x1a or 0x19), list draw `101f8070`, cell draw `101f6180`.
- Treasure pool window draw `10140210`, lot menu `10140860`. Message item macro `100a0d80`.
- Category build `101bc880` (count `101bc700`, fill `101bc770`, filter `101bc6d0`), Key Items `101bcc50`,
  rebuild order `101bcd10`, sort `101bc090` with comparison `101bde00`.
- Category names: string table 0x0B, entries 0x91 and 0x92 (Items), 0x93 and 0x94 (Key Items).

### Unknowns

- Whether an inventory change alone adds an item. No packet handler for `0x1D`, `0x1E`, `0x1F`, `0x20`, `0xD2` or `0xD3`
  reaches an item lookup within five direct calls. Virtual calls and queued messages were not followed.
  Which login step looks up the bag contents is also open.
- Whether the drawn row range of a list is exactly the visible page.
- Which chat lines the log refuses, including filtered lines.
- The category label text of string table 0x0B, and the sort order for each language, were not read from the DAT.
