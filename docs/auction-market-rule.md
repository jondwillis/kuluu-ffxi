# Auction market rule

Sales Status decides what a listing's side menu allows from one comparison.
The listing's market number is compared with the market of the current zone.
The auction counter and the way the menu opened take no part.
Kuluu encodes the rule in `kuluu-render-windows/src/hud/auction/market.rs`.

## Field

GP_SERV 0x04C commands 0x0C and 0x0D carry one sale-status slot.
The work index at packet byte 0x05 is the slot.
The parcel starts at packet byte 0x14:

| Packet byte | Field | Type |
| --- | --- | --- |
| 0x14 | stat | u8 |
| 0x16 | item_index | u8 |
| 0x18 | name | 16 bytes |
| 0x28 | item_no | u16 |
| 0x2A | quantity | u8 |
| 0x2B | category | u8 |
| 0x2C | price | u32 |
| 0x30 | market_no | u32 |
| 0x34 | lot_no | u32 |
| 0x38 | timestamp | u32 |

`ffxi_proto::decode::AuctionSaleSlot` decodes `market_no`.
The session publishes it as `AhSaleStatus::market_no` in the snapshot.

## Zone table

The client looks the current zone id up in a fixed table.
The zone id comes from the 0x00A zone-in packet.
These zones map to market 4; every other zone maps to market 0:

26, 48, 50, 53, 80, 87, 94, 230, 231, 232, 234, 235, 236, 238, 239, 240, 241, 243, 244, 245, 246, 247, 250, 252, 256, 257.

No other non-zero market appears in the table.

## Comparison

The comparison is exact equality of the u32 `market_no` and the zone market.

| Case | Price History | Stop Sale | Stop Sale help | Row name |
| --- | --- | --- | --- | --- |
| Equal | enabled | enabled | Merchandise currently on auction. Press the confirm button to remove from auction. | green |
| Not equal | dim, inert | dim, inert | This merchandise is on auction in another country and cannot be removed from auction here. | grey |

Price History keeps the help "View recent sales data for this merchandise." in both cases.
Stop Sale is also disabled when `stat` is not 3.
The side menu opens only for `stat` 3.
Enter on a dim row does nothing and sends no packet.

## Live confirmation

An Antidote (item 4148) was listed at 5 gil from La Theine Plateau (zone 102).
Its parcel carried stat 3, category 2 and market_no 4.

- Zone 102: both side-menu rows were dim, with the refusal help on Stop Sale.
- Zone 230 (Southern San d'Oria), about 200 yalms from the counter: the parcel bytes were identical. Both rows were enabled.
- Stop Sale Yes in zone 230 sent one 0x04E command 0x0C for the slot. The server answered with an empty 0x04C parcel and the slot cleared. No log line was printed.

This explains the earlier trials: Southern San d'Oria is in the table and West Ronfaure (zone 100) is not.

## Identity

- Reference: `reference/xi-on-anything` commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, `build/reference-november`, clean.
- Executable SHA-256: `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`, generated build 2026-11-02.
- Game: 30261102_0, FFXiMain.dll SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Settings: launcher baseline profile, 1280x720, 30 FPS request, no texture or DAT overrides, scene effects off, control addon only.
- Server: local LSB trial server.
- Date: 2026-11-30, host MacBookPro.lan.
- The zone table was read from the November recomp data. The live routes confirmed it for zones 102 and 230.
- Evidence: the trial directory and its hashes are recorded in Beads `kuluu-next-zdd.44`.

## Unresolved

- No table entry yields a market other than 4. A server that sends another non-zero `market_no` is always dim under this rule.
- A listing with `market_no` 0 in a zone outside the table was not observed. Equality would enable it. The LSB trial server always sends 4.
