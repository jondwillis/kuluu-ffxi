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
