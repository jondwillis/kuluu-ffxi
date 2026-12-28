# Auto-Translate Items category: static reference research

Census gap: "Auto-Translate: recent inventory, auction and battle items populate the Items category".

## Provenance

| Field | Value |
|---|---|
| Date | 2026-12-02 |
| Actor | survey-e1c4-yj (survey mode) |
| Method | Static reading of the recompiled guest code and `generated/FFXiMain.unpacked.dll`. No client launch. |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` |
| Game | `30261102_0` (image base `0x10000000`) |
| Kuluu commit read | `43744207` (`ffxi-proto/src/autotranslate.rs`, `ffxi-dat/src/autotranslate_names.rs`, `kuluu/src/view_native/text_input/chat.rs`, `kuluu-render/src/hud/chat_panel.rs`) |
| Owner Bead | `kuluu-next-0x8c.9` (held by another session; scope unchanged; this doc is linked from a comment) |
| Related | `kuluu-next-3l5b` (picker), survey-portal live evidence of 2026-11-24 and survey-e1c4-wr static note of 2026-12-02 (both in `kuluu-next-0x8c.9` comments) |

All rules below are in our own words. No generated C is copied.
Addresses are guest virtual addresses in this build only. Keep them inside reference adapters and notes.

### Functions and data read

| Address | Role |
|---|---|
| `0x10602620` | Item-info cache: 200 records of `0x294` bytes (ends at `0x106229C0`). |
| `0x106229CC` | 16-bit insert cursor of that cache. |
| `0x1015B580` | Cache lookup by item id. Linear scan; returns the record or null. |
| `0x1015B5C0` | Cache insert. Optional dedup, ring cursor, copies parsed DAT fields and the name. |
| `0x1015D210` | Blocking item-info get. Cache hit, else loaded buffer, else synchronous DAT read; inserts on miss. |
| `0x1015CFB0` | Asynchronous item-info request. Starts a DAT read with completion `0x1015D150`. |
| `0x1015D150` | Async completion. On success parses the record and inserts with dedup on. |
| `0x1015D1A0`, `0x1015D1E0` | Async get: cache hit, else request; inserts when the buffer is ready. |
| `0x1015D310`, `0x1015D340`, `0x1015D380` | Thin wrappers over `0x1015CFB0` used by menus. |
| `0x101BC6D0` | Items-list filter. Hides a record whose name starts with `.` or whose id is in `0x7400..0xFFFE`. |
| `0x101BC700` | Counts listable cache records and the byte size of the list. |
| `0x101BC770` | Writes one list entry per listable record, in slot order: 4-byte token plus length-prefixed name. |
| `0x101BC880` | Builds the Items category. Labels from string table `0x0B` entries `0x91` and `0x92`. |
| `0x101BCC50`, `0x101BCA00`, `0x101BCA80` | Build the Key Items category (labels `0x0B` `0x93`/`0x94`; token type `0x13`). |
| `0x101BCD10` | Rebuilds both dynamic categories. Called from `0x101BD060` when the top-level category list is requested. |
| `0x101BC090` | Category "set list" (vtable `0x10338C94` slot 5). Sorts the Items entries; Key Items pass a flag that skips the sort. |
| `0x101BDEB0`, `0x101BDE80`, `0x101BDE00` | Entry compare chain (vtable `0x10338CE8`). Language-dependent name compare. |
| `0x10327340` | ASCII case-insensitive bounded compare (runtime library). |
| `0x101BD6D0` | Resolves a 4-byte token to display text. Item tokens call `0x1015D210`. |
| `meta/builds.json` `cexi_items` | Optional host patch at `0x101BC6E2` changes the id gate to `0xE000`. Baseline launches pass `--cexi off`. |

## Rules found

### 1. Storage, capacity, order and lifetime

- The Items category is not a separate "recent" list. It is a view of the client's general item-info cache.
- The cache holds 200 records. Each record has the item id first and a 32-byte name field at `+0x1B4` (30 characters plus terminator).
- The name is the item's short DAT name in the client language (for example `Arrowwood Lbr.`), not the long log name.
- Insert rule: an id that is already cached is not inserted again. Every insert path checks the cache first.
- Eviction rule: the cursor advances by one slot per insert and wraps at 200. It skips a slot whose in-use byte (`+0x1B3`) is non-zero. The chosen slot is cleared and overwritten.
- So eviction is first-in, first-out by insert time. A repeat access of a cached item does not refresh it.
- The picker does not keep its own list. It rebuilds the Items and Key Items categories each time the top-level category list is requested (picker open).
- Filter at build time: skip empty slots, names that start with `.`, and ids `0x7400` to `0xFFFE` inclusive. Id `0xFFFF` is not filtered.
- The `cexi_items` host patch narrows the hidden range to `0xE000..0xFFFE`. The launcher baseline passes `--cexi off`, so the retail gate applies.
- Display order: the entries are sorted by name in ascending order when the category is loaded. Slot order does not show.
- The sort is a selection sort with a language-dependent compare. In the language branch that maps to code 1, the compare is ASCII case-insensitive, bounded by the current minimum's name length.
- The Japanese branch uses a plain byte compare. Two other language codes use a separate locale compare (`0x101C9E70`, not decoded).
- The language-code-to-language mapping is an inference. The live English capture shows alphabetical order, which is consistent with this branch.
- Persistence: memory only. No function that references the cache writes it to a file. Nothing under `USER/<charid>/` holds it.
- No clear routine references the cache. Static reading predicts that the list survives zoning and a logout to the title or character select in the same process. A process restart empties it.
- Live agreement (survey-portal, 2026-11-24): alphabetical insertion of `Bilbo`; repeat views did not add duplicates; a relaunch returned the list to the login state.

### 2. Producers

The single producer rule: any item-info resolution by id that misses the cache adds that item.
This covers a blocking get (`0x1015D210`) and the completion of an asynchronous request (`0x1015D150`).
The server never sends the list. It only causes item names to be shown.

Callers grouped by the menu names that the nearby code references. The grouping is an inference from neighbourhood, not a traced call path.

| Family | Caller functions | Nearby menu names |
|---|---|---|
| Inventory, item sort, item use, item detail, Mog House layout | `0x101F1FE0`, `0x101F2100`, `0x101F43B0`, `0x101F4490`, `0x101F4970`, `0x101F6150`, `0x1013DFA0`, `0x1013EB90` | `inventor`, `itmsortw`, `itmsort2`, `iuse`, `iteminfo`, `itemxinf`, `itemyinf`, `itmstora`, `rmlo1..4` |
| Equipment and character screens | `0x10117E60`, `0x10132BB0`, `0x10133BD0`, `0x10134360`, `0x10135630` | `fe_inven`, `fe_equip`, `equip`, `persona`, `playermo` |
| /check inspect and Mog storage | `0x10136590`, `0x10136DC0`, `0x10137470` | `inspect`, `mnstorag`, `mcresed` |
| Mog storage control and comments | `0x101DE150`, `0x101DF860`, `0x101DFA70`, `0x101DFE30`, `0x101E00C0` | `bank`, `itemctrl`, `comment` |
| Auction House | `0x101DAE20`, `0x101DD4A0`, `0x101DD840` | `auc2`, `auc3`, `auc4`, `auchisto`, `aucweapo`, `aucarmor`, `aucitem`, `aucmeals`, `aucammo`, `aucmater` |
| Treasure pool (battle loot) | `0x10140210`, `0x10140860` | `loot`, `lootope`, `lnowin` |
| Battle and system log messages | `0x100BE060`, `0x100BE6A0`, `0x100BF3E0`, `0x100C0440`, `0x100C0500` (callers `0x100C1650`, `0x100C33D0`) | message formatter strings such as `{%s} ` |
| Trade and gifts | `0x101529A0`, `0x101548E0` | `trade`, `gift`, `itemctrl` |
| Delivery box | `0x101318D0`, `0x10131AF0`, `0x10132240`, `0x1012FAD0` | `delivery`, `stringdl` |
| Synthesis | `0x101E28B0`, `0x101E4030`, `0x101E46D0` | `cmbmenu`, `cmbhwin`, `cmbhlst`, `trddummy` |
| NPC and guild shops | `0x10210F70`, `0x10211290`, `0x102115E0`, `0x102117B0`, region of `0x101ED9C0`..`0x101EE8D0` | `shopbuy`, `shopsell`, `guildsho` |
| Gardening and automaton | `0x10209050`..`0x1020A3A0`, `0x10209320` | `plnt1..6`, `automato`, `statpup` |
| Quests, guides, linkshell, map | `0x10231BF0`..`0x10235B50`, `0x101E68E0`, `0x101E70F0`, `0x101FAA30`..`0x101FFAE0` | `quest01`, `guide00`, `link1..13`, `maplist` |
| Chat line and text commands | `0x100A0D80` (reached from `0x100A06E0`), `0x1007AD70`, `0x1007B1C0` | `%s : `, `<bt>`, `<me>` |
| Auto-Translate token display | `0x101BD6D0`, `0x101B95A0` | `fep`, `feppalle` |

Consequences:

- Inventory: an item enters when a menu shows its name or detail. The live login state (41 entries) suggests that the bag contents load at login. The exact login trigger is open.
- Auction House: each name cell that the category list draws adds its item. A row that is never drawn adds nothing.
  See `docs/charts/chat-auto-translate-items.md`. The live counts (Swords +16, Axes +24) came from lists that were not checked for undrawn rows.
- Battle: no s2c handler for `0x0D2` (`0x100ECC70`) or `0x0D3` (`0x100ED0C0`) calls a lookup directly. The name resolves when the treasure pool window or the log message shows it.
- Received chat: displaying another player's Auto-Translate item token resolves its name and adds that item.
- Bazaar: the `bazaar` menu string is at `0x1014FD80`. No caller near it was found. A shared item widget may still resolve names. Open.

### 3. Rendering and chat encoding

- Category header token: type `0x07`, language byte, then `0x00 0x00`. Labels come from string table `0x0B` entries `0x91` and `0x92`; live shows `Items`.
- The Key Items category is separate: type `0x13`, labels `0x93`/`0x94`. It lists owned key items in table order, excludes ids `0x181..0x183`, caps at 254, and is not sorted.
- Each row shows the cached short name. The sort puts rows in ascending name order.
- Item token, 4 bytes, wrapped in `0xFD` on both sides in the chat payload (6 bytes total). This is an interoperability contract:

| Byte | Value |
|---|---|
| 0 | type: `0x07` when both id bytes are non-zero; `0x09` when the high byte is zero; `0x0A` when the low byte is zero; `0x08` when both are zero |
| 1 | client language byte, the same byte that phrase tokens carry (`0x02` in the English capture `fd02020111fd`) |
| 2 | id high byte, or `0xFF` when it is zero |
| 3 | id low byte, or `0xFF` when it is zero |

- Decode rule (`0x101BD6D0`): any type `0x07..0x12` is an item token. `(type - 7) & 3` selects the form: 0 both bytes, 1 header (id 0), 2 low byte only, 3 high byte only.
- Types `0x13` and up use the same pattern for key items. The decoder ignores the language byte for items and shows the reader's own name for the id.
- An unknown or empty id makes the resolver fail. The item-token branch does not fall back to the phrase dictionary.

## Kuluu comparison

| Topic | Reference (static) | Kuluu at `43744207` | Suggested status | Reason class |
|---|---|---|---|---|
| Picker and Items category | Items category in the picker, rebuilt at each open | No picker; Tab is bound to `CycleTarget` (`kuluu-render/src/keybinds/mod.rs`); picker work is `kuluu-next-3l5b` | missing | needs-fix |
| Item-info cache as list source | 200-entry FIFO, dedup by id, memory only | No recent-item store | missing | needs-fix |
| Producers | Any shown item name: inventory, AH lists, loot, logs, trade, shops, received tokens | None | missing | needs-fix |
| Sort | Ascending by name, ASCII case-insensitive in the code-1 branch | Not applicable | missing | needs-fix |
| Filter | Hide names that start with `.`, hide ids `0x7400..0xFFFE` | Not applicable | missing | needs-fix |
| Persistence | Memory only; empty after restart | Not applicable | missing | needs-fix (keep memory-only) |
| Item token encode | `FD type lang hi lo FD` with `0xFF` substitution | No encoder (no picker) | missing | needs-fix |
| Item token decode of `0x07`/`0x09`/`0x0A` | id rule as above | `ffxi_proto::autotranslate::tag_target` uses the same rule | matched in source; needs a paired receive trial | none yet |
| Decode of types `0x08`, `0x0B..0x12`, `0x14`, `0x17+` | Treated as item or key-item forms by `(type - 7) & 3` | `tag_target` returns `None`; falls to the frozen phrase table | different (edge case, no known emitter) | undecided |
| Name source | Installed DAT short name in client language | `InstalledNames` resolves installed item names | matched in source; needs a paired receive trial | none yet |

Architecture note for the owner: a Kuluu item-info cache resource, with an insert-on-resolve contract, should feed the picker.
Name resolution sites in inventory, auction, loot, log and chat decode would insert into it. The picker reads and sorts it at open.
This matches the existing Bead design ("shared phrase catalog should project recent item IDs"). The design should state FIFO with dedup, not most-recent-first.

## Open questions

1. Which login-time path adds the bag contents (41 entries at first open)? Candidates: inventory packets `0x01F`/`0x020` and a menu prefetch.
2. Does a logout to the title or character select in the same process keep the list? Static reading predicts yes.
3. Does the treasure pool window or the "obtained" log message add a battle item first? Either one adds it.
4. Does the bazaar browse list add items?
5. Are rows evicted after more than 200 distinct items? Expected: the earliest inserts leave first, and a repeat view does not protect them.
6. What text do labels `0x0B`/`0x91` and `0x92` hold? Live shows `Items`; the second may be a reading key or a help line.
7. Which language codes use `0x10327340`, which use `0x101C9E70`, and does a prefix tie order the same as the live list?

## Live paired scenarios

Use a fresh process and a fresh private `USER` on each side. Open Auto-Translate > Items after each step and record entries and count.

1. Login baseline: open Items before any menu. Record the count and the first rows. Then open the inventory without moving, and reopen Items.
2. Inventory unseen item: GM-add an item that is not in the list (`!additem`). Reopen Items before you open the inventory, then after you open it.
3. Auction: open one AH category and return at once without moving. Confirm that every listed item is added and that no duplicates appear.
4. Battle loot: defeat a mob with a known drop. Reopen Items when the treasure pool shows, and again after the "obtains" log line.
5. Received token: have a second character send an item token for an unseen item. Reopen Items on the receiver.
6. Trade, shop, bazaar and synthesis: show one unseen item through each route, one route per step.
7. Eviction: browse AH categories until more than 200 distinct items load. Check that the earliest entries leave and that a repeat view does not keep them.
8. Lifetime: log out to character select and back in the same process. Then exit and relaunch.
9. Encoding: insert one item from Items and send it. Capture the outbound `0x0B5` body and compare it with the 6-byte rule above, including an id with a zero byte.
10. Filter: if the fixture can show an item with id `0x7400` or higher, confirm that it does not appear.
