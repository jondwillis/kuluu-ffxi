# Item detail badges: Rare, Ex, Alt, Aug, Tmp (static reference research)

Bead: `kuluu-next-f6s0.28` (census gap 502). Actor: `survey-e1c4-zz35`. Date: 2026-12-02.
The method is static reading of the pinned reference and a scan of the installed item DATs.
No client was launched. No Kuluu source was edited.

## Provenance

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Game build `30261102_0`.
- Binary: `reference/xi-on-anything/generated/FFXiMain.unpacked.dll`, image base `0x10000000`. The generated C is in `generated/all/funcs_*.c`.
- DATs: `build/game-installs/30261102_0/ROM/118/106.DAT` to `110.DAT`, `ROM/217/21.DAT`, `ROM/286/73.DAT`, `ROM/288/67.DAT`, `ROM/288/80.DAT`, `ROM/301/115.DAT`. This is the item DAT list of `ffxi-dat/src/item_dat.rs`.
- DAT layout: blocks of `0x1400` bytes (`0xC00` on older installs), each byte rotated right by 5. The item id is the u32 at 0. The flag word is the u16 at 4. The scan used a throwaway script. It is not in the repo.
- Server comparison: `vendor/server/sql/item_basic.sql` (community source, a lead only; it is not a client authority).
- Addresses are provenance only. The rule below is our own description of observable behavior. No recomp code is copied.
- This note extends `docs/augment-text-client-data-20261202.md` section 8. That note found the row builder `0x1013e050`. This note adds its owner, its surfaces, the flag bits and the item examples.

## Guest addresses

| Address | Role |
| --- | --- |
| `0x1013e050` | Draws the badge row of the item detail window |
| `0x1013e2c0` | Draws the detail window body. It is the only caller of `0x1013e050` (call at `0x1013e460`) |
| `0x1013ea30` | Window draw entry. It chooses `0x1013e2c0` by the page state at `+0x382` |
| `0x1013f660` | Sets the shown item: item id, container byte, mode, slot index |
| `0x1013f6f0` | Second setter of the same window |
| `0x1013f7b0` | Another setter. Auction, craft and Blue Magic help callers also call it. Its role is not decoded |
| `0x10370fec` | `.data` string `menu    windowps`, the sprite list the badges use |
| `0x10370a54` | `.data` badge sprite index list: 294, 295, 296, 293, 842 |
| `[0x10457bd8]` | Global settings object. Offset `+8` and byte `+0x18` bit `0x80` only shift the row (see Layout) |

## The rule

One window class draws the badges. Its flag word comes from the item DAT record of the shown item. The surface does not change it.
Each caller only chooses the item, its container and a mode.

Flag bits the row reads:

| Bit | Server-side name (lead) | Use in the badge row |
| --- | --- | --- |
| `0x8000` | Rare | Rare badge, sprite 294 |
| `0x4000` | Ex | Ex badge, sprite 295 |
| `0x0010` | CAN_SEND_ACCT | Alt badge, sprite 842 |
| `0x0800` | CANEQUIP | With an augmented instance, can hide Alt |
| `0x0001` | AUG_SENDABLE | Keeps Alt for an augmented instance |

Order, left to right:

1. Aug, sprite 293, when the instance is augmented.
2. Rare, when the item has `0x8000`.
3. Ex, when the item has `0x4000`, or when the instance sub-kind adds it (see the augment note).
4. Tmp, sprite 296, when the window mode is 3 (temporary container). The function then returns. Alt is not drawn.
5. Alt, when the item has `0x0010`. Alt is drawn one badge width left of the nominal start. It is not between Rare and Ex.

Alt is skipped when all three hold: the item has `0x0800`, the instance is augmented, and the item lacks `0x0001`.
Alt does not depend on Rare or Ex. An item with `0x0010` and neither tag shows Alt alone.
The row shows the Alt, Rare, Ex order "All, Rare, Ex". This matches the observed Opo-opo crown (`kuluu-next-ucg3.8`).

Layout: when the global setting at `[0x10457bd8]+8` is 2 or 3 and byte `+0x18` bit `0x80` is clear, the start moves left. The row is then centered by the count of badges. Its meaning is unresolved.

## DAT flags equal the server item flags

On this install 23507 of 23525 items that exist in both sources have the same low 16 bits in the DAT and in `item_basic.sql`. The 18 differences are bit `0x80` (9), bit `0x10` (8) and one `0xc002` case.
So the DAT flag word is the same word the server stores. Bit `0x0010` is the server flag CAN_SEND_ACCT.
This supports the gap triage: Alt marks items sendable between characters of one account. The pinned client only reads the bit. It does not test the account.
The 8 bit-`0x10` differences are newer gear that the DAT marks Alt and the vendored server does not: 21600, 21739, 22189, 22190, 22311, 24305, 24306, 24307. The vendored SQL may be older than the deployed server.

## Surfaces

Callers of the shared setter `0x1013f660` or `0x1013f6f0`, by nearby menu names. Mapping is by neighboring strings, so each is a lead until a trial confirms it.

| Surface | Evidence |
| --- | --- |
| Items and Equipment | Callers near `menu    inventor`, `iteminfo`, `itemxinf`, `equip` |
| Mog storage and bank | Caller near `menu    itemctrl`, `bank` |
| Trade and gift | Caller `0x10152e80` near `menu    trade`, `gift`, `itemctrl` |
| Auction House | Callers `0x101d9a90`, `0x101d9b50`, `0x101da580` near `auclist`, `auc3`, `auc4` |
| Synthesis and recipe history | Callers `0x101e2800`, `0x101e2d40`, `0x101e4460` near `tskill`, `cmbmenu`, `cmbhlst` |
| Loot, Blue Magic help, mount pages | Callers near `loot`, `bluehelp`, `mp_mntp2` |

Not found: a direct caller in the delivery box (`menu    delivery`, `post1`, `post2`) or bazaar functions. They may use the Items window setter or another path.
Open item: find the delivery send list code path. The trial below decides it.

## Example items on the 30261102_0 DATs

The flag word is DAT and server alike. Names are DAT text.

| Case | Item id | Flags | Expected row |
| --- | --- | --- | --- |
| Ex and Alt | 17008 Reg. MMM Ball | `0x7850` | Alt, Ex |
| Ex and Alt, equipment | 16509 Aspir Knife | `0x7854` | Alt, Ex. With an augment: Aug, Ex and no Alt (no `0x0001`) |
| Ex and Alt, equipment with `0x0001` | 20505 Condemners | `0x7851` | Alt, Ex. With an augment Alt stays |
| Ex, not Alt | 18924 Agni's Staff | `0x7840` | Ex |
| Rare, Ex and Alt | 138 Jeunoan Tree | `0xf050` | Alt, Rare, Ex |
| Rare and Alt | 1404 Seal of Genbu | `0xb054` | Alt, Rare |
| Alt only | 1488 A" Egg | `0x3050` | Alt |
| Rare only | 86 San d'Orian Tree | `0x8000` | Rare |
| Rare, Ex, not Alt | 5431 Dusty Potion | `0xf640` | Rare, Ex (and Tmp in the temporary container; observed) |
| No badge | 16535 Bronze Sword | `0x0824` | none |

Counts over 31231 DAT items: none 11412, Rare 1823, Ex 951, Rare+Ex 11293, Alt only 332, Rare+Alt 33, Ex+Alt 1461, Rare+Ex+Alt 3926. Alt items without Ex exist, so Alt is not an Ex-only mark.
Many Alt items also carry `0x2000` (NODELIVERY on the server). The pinned client still draws Alt for them.

## Kuluu comparison (commit `3f6f3a43`)

| Topic | Reference | Kuluu (`kuluu-render/src/hud/detail_badges.rs`) |
| --- | --- | --- |
| Order | Aug, Rare, Ex, Tmp; Alt left of the row | Rare, Alt, Aug, Ex, Tmp (comment says Alt before Ex, Rare unobserved) |
| Alt with Tmp | Not drawn | Drawn |
| Alt with augment | Skipped when `0x0800`, augmented, no `0x0001` | Always drawn |
| Alt position | One badge width left of the start | Between Rare and Ex |
| Alt art | Sprite 842 from list `menu    windowps` | Same; falls back to text "Alt" on older installs |
| Aug art | Sprite 293 | No art; owned mark or text |
| Surfaces | One shared detail window | Items, Equipment, Shop, Trade, Delivery draw badges. Auction, Check and bazaar do not |
| Placement outside Items | Same window row | Inline after the title in Equipment, Shop, Trade and Delivery (unobserved) |
| Flag source | DAT flag word | DAT flag word (same) |

## Paired trial steps (two characters on one account)

Baseline profile. Same account, same world. Lease the trial account first (`scripts/lease.py`).

1. Give character A the items above: ids 17008, 18924, 138, 1488, 86, 16535, plus augmented 16509 and 20505 if the fixture allows.
2. Reference: open the Items window, focus each item, open the detail card. Capture the badge row. Record the extdata bytes for the augmented items.
3. Reference: repeat from the delivery box send list (pick an item, view its detail), from Trade, and from the Auction sell list.
4. Reference: log in character B on the same account. Open its delivery box. Send 17008 and 18924 from A to B. Record which sends the client allows and any refusal line.
5. Kuluu: repeat steps 2 to 4 with the same ids. Compare badge order, position and presence per surface.
6. Move an item to the temporary container (Dusty Potion 5431 plus 17008 via GM) and confirm Alt is absent while Tmp shows.

## Open questions

1. Does the client show a refusal or hide the item in the delivery send list for Ex items without Alt? Not read in the code.
2. Whether the deployed server stores Alt for the 8 items above.
3. Delivery box and bazaar badge callers (not found).
4. Which setting drives the left shift of the row.

## Proposed mechanism Beads (for the owner to create)

1. Fix badge order and Alt placement in `detail_badges.rs`: Aug, Rare, Ex, Tmp, with Alt one width left. Add Tmp-suppresses-Alt and the augmented Alt skip. Test with the table above.
2. Move badge rule inputs to a typed contract (`ItemBadgeInput`: flags, augmented, temporary) so every surface uses one plugin and Auction and bazaar can reuse it.
3. Paired trial for the surfaces and the delivery send list.
4. Static research: find the delivery box and bazaar item-info path in the recomp.

## Delivery and bazaar paths (zz38)

Bead: `kuluu-next-558.1`. Actor: `survey-e1c4-zz38`. Date: 2026-12-02. Same pin, build and method as above. Static reading only.
Verdict: the delivery lists and the bazaar list all reach the shared item detail window. None draws its own info card or its own badges.
The zz35 scan missed them because they use a third setter, `0x1013f600`.

### Method

1. The menu table in `.data` pairs each `menu    <name>` string with a global slot. Slots: delivery `[0x10579350]`, post1 `[0x1057960c]`, post2 `[0x10579614]`, bazaar `[0x10664638]`, iteminfo `[0x105793bc]`, itemxinf `[0x105793c0]`, itemyinf `[0x105793c4]`, bank `[0x10664620]`.
2. The slot writers show each window constructor. Constructors and primary vtables are in the table below.
3. A direct-call graph over the generated functions, started at each vtable method, found paths to the setters. Reads of the iteminfo slot inside each window confirmed them.

### Shared detail window (iteminfo)

| Address | Role |
| --- | --- |
| `0x1013be60` | Constructor of the `iteminfo` window. Vtable `0x10334f20` |
| `0x1013eb60` | Vtable slot 4 (draw). It jumps to `0x1013ea30`, which calls the body `0x1013e2c0` |
| `0x1013f600` | Third setter: item id, pointer to the instance data, byte, dword. It resets the window by `0x1013d340`, then stores id at `+0x24` and the pointer at `+0x348`. Container byte `+0x26` stays 0 |
| `0x1013d340` | Reset. Clears id, container byte, mode state and the instance pointer |

The badge builder `0x1013e050` reads the item id at `+0x24` and the instance pointer at `+0x348`. So a caller of `0x1013f600` gets Rare, Ex, Alt and the Aug check from the DAT flags and the row data. The container byte stays 0, so the Tmp mode (3) never applies on these paths.
This extends the setter list: `0x1013f660`, `0x1013f6f0`, `0x1013f7b0` and `0x1013f600`.

### Windows and verdicts

| Window | Constructor | Primary vtable | Draw and card path | Verdict |
| --- | --- | --- | --- | --- |
| `delivery` | `0x1012f760` | `0x103346e8` | Slot 4 `0x1012fad0` draws 8 rows from state base `+0x2c7d8`, stride `0x48`, using the icon routine `0x1015d340`. It calls `0x1013f600` on `[0x105793bc]` at `0x1012fbf0`, and with an empty item at `0x1012fc15` | Shared card. No own card or badge |
| `post1` | `0x1014dd20` | `0x10335e48` | Slot 4 `0x1014de60` draws 8 rows from state base `+0x2ca24`, stride `0x48`, same icon routine. It calls `0x1013f600` at `0x1014df56` and `0x1014df7f` | Shared card. No own card or badge |
| `post2` | `0x1014ef40` | `0x10335ea8` | Slot 4 `0x1014f080` draws one frame and a text strip. `0x1014f250` sets two text lines. No item setter is reachable | Own text banner, not an item card. No badge |
| `bazaar` | `0x101de3f0` | `0x10339f60` plus child list vtables `0x10339fa8`, `0x10339fec` | Slot 38 of the third child list, `0x101df770`, takes a row cursor. It looks up the row by `0x100e0300`, then calls `0x1013f600` (found) at `0x101df7d6` or `0x1013f6f0` (not found, clear) at `0x101df7c7` | Shared card. No own card or badge |

The delivery state rows and the post1 state rows sit in one record: the second block starts `0x24c` bytes after the first. Both draw loops pick the row under the menu cursor (cursor index at `[window+8]+0x4c`) and only when the menu focus test `0x10160350` is true.
A row with item id `0xffff` is the gil row. The window then stores the gil amount at `+0x20` of the card instead of an item.

### Per list answer

| List | Evidence | Verdict |
| --- | --- | --- |
| Delivery box, first row block (`delivery`, `+0x2c7d8`) | Setter `0x1013f600` at `0x1012fbf0` | Reaches `0x1013e2c0` through the iteminfo window. Badges as in the rule above |
| Delivery box, second row block (`post1`, `+0x2ca24`) | Setter `0x1013f600` at `0x1014df56` | Same path |
| Bazaar list (`bazaar`) | Setter `0x1013f600` at `0x101df7d6` | Same path. The row data come from a client table at `[0x104e0f48]+0x3af60` (48-byte entries) |

Which block is the "send list" and which the "receive list" is not decided. The static data gives only the block order and the row state sets (`delivery` states 1 to 16, `post1` states 6 to 14). A paired trial with a send and a receive item decides it. It does not change the card path.
Whether the bazaar window serves both the purchase list and the own price-set list is not decided. Static reading shows one bazaar window with one hover handler. The own price-set flow may also use the Items window, which already reaches the card (zz35 table).

### Corrections to the zz35 section

- Open question 3 ("delivery box and bazaar badge callers") is answered: they call `0x1013f600` (and `0x1013f6f0` for the empty bazaar case).
- `0x101de050` (calls `0x1013f6f0` with mode 1) is in the `bank` window (slot `[0x10664620]`, created at `0x101d2a54`), not the bazaar. `bank` was already in the Mog storage row.
- Card position in these windows is the iteminfo window's own position, not an inline strip. So Kuluu inline badges after the title in Delivery are a presentation guess. The reference draws one card row with the same builder.

### Effects on Kuluu surface coverage (`zdd.116`)

- Delivery and bazaar need the same badge input as the Items card: DAT flags, an augment flag from the row extdata, mode 0. No Tmp.
- Reuse of `ItemBadgeInput` (mechanism Bead 2 above) fits: both lists feed id and instance data to the one card.

### Open items

1. Which of `delivery` and `post1` is the send list. A trial or the message table decides it.
2. Bazaar own price-set list: window or Items window path.
3. Extdata layout at row `+0x2c` for delivery rows (the Aug check reads it). Check with a trial that sends an augmented item.

## Delivery send list grey rule (w24)

Bead: `kuluu-next-i0cp`. Actor: `survey-5ef9-w24`. Date: 2026-12-03. Static reading only.
This answers open question 1 of the zz35 section.
Read the generated tree `build/reference-november/generated/all` (build 2026-11-02, the `30261102_0` DLL above).
`reference/xi-on-anything/generated` is an older build, and its addresses differ.

| Address | Role |
| --- | --- |
| `0x1012f5a0` | Row colour of the delivery Send item picker (vtable `0x10334680` slot 12, global `[0x10579354]`). Grey `0x80404040`, white `0x80808080` |
| `0x10130c80` | Sets delivery window byte `+0x1f2` (same account) from s2c 0x04B command `0x0C`: Result 1 and ResParam1 1 |
| `0x101f2b3f` | Item list draw. It applies a lock-byte gate after the picker colour (jump table `0x101f2d70`) |

Rule for an inventory row, with F the item DAT flag word:

1. F has `0x0010` (Alt): grey unless the recipient check reported the same account. Also grey when the instance is augmented with extdata byte 1 bit `0x02` and F lacks `0x0001`. `0x2000` is not tested.
2. Otherwise: grey when F has `0x2000` (NODELIVERY), or when the instance has that augment bit.
3. Grey when the slot is equipped, or when it is the item that s2c 0x0E0 named for linkshell entry 1.
4. Grey when the row lock byte is not 0, 5 or `0x1B`.

Ex (`0x4000`) and Rare (`0x8000`) are not read. The w16 trial fits all 13 rows, with a recipient on another account. `'A' Egg` (`0x3050`) is grey in the reference frames.
Confirming fixtures: Wing Egg 117 (`0xD040`, predicted white), Bonbori 180 (`0x3040`, predicted grey), and a recipient on the same account.
