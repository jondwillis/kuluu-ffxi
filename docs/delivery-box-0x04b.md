# Delivery box: s2c 0x04B parcel layout and Receive slot lines

## Provenance

Captured on 2026-11-30 from the pinned reference, commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
The reference executable SHA256 is `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The game was 30261102_0, with `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The reference used the launcher baseline profile at 1280x720 against the local LSB trial server.
Client-Lua packet and text listeners recorded every packet and raw log line.
The run index and hashes are in `artifacts/ref-3cb8/dbox/evidence.json`, which Git does not track.
Bead `kuluu-next-zdd.40` holds the full observation.

The layout below is an interoperability contract read from these captures.
The split of the word at 0x2C into an item and a count comes from the singular and plural texts.
It does not come from server source.

## Full-form 0x04B layout

The packet is 0x58 bytes. Offsets count from the packet start, including the 4-byte header.

| Offset | Type | Field |
| --- | --- | --- |
| 0x04 | u8 | Command (0x01 list, 0x05 count, 0x06 slot item, 0x08 take echo, 0x09 return, 0x0A take confirm, 0x0E open, 0x0F close) |
| 0x05 | u8 | Box (1 = incoming) |
| 0x06 | u8 | Slot, 0 to 7 |
| 0x0C | u8 | Result |
| 0x10 | u32 | Stat (7 = filled) |
| 0x14 | char[16] | Sender name, NUL-padded |
| 0x2C | u16 | Sold item id. Auction proceeds only; otherwise 0. |
| 0x2E | u16 | Sold count |
| 0x30 | u16 | Item id (0xFFFF = gil) |
| 0x38 | u32 | Gil amount or item quantity |
| 0x3C | 28 bytes | Item extdata |

Captured examples, from offset 0x2C:

- Auction proceeds, 1 rabbit hide sold for 5 gil: `58030100 ffff0000 00000000 05000000`.
- Auction proceeds, 3 antidotes sold for 15 gil: `34100300 ffff0000 00000000 0f000000`.
- A player's apple pie: `00000000 3d110000 00000000 01000000`.
- 300 gil from a player: `00000000 ffff0000 00000000 2c010000`.

A returned item arrives as an ordinary parcel from the player who returned it. LSB sends no return marker.

## Receive slot lines

The reference prints a slot line each time the cursor moves onto a qualifying slot.
That includes slot 1 when the Receive window opens.
It prints nothing when Escape returns from the buttons to the same slot, and nothing after Take or Return.

Each line is two log lines in chat mode 121, both white. The item name is green.

| Parcel | Lines |
| --- | --- |
| Gil from `AH-Jeuno` with a sold item | `Slot 1:` / `The money the buyer paid for the rabbit hide you put on auction, 5 gil.` |
| The same, sold count 3 | `Slot 4:` / `The money the buyer paid for the 3 antidotes you put on auction, 15 gil.` |
| Gil from any other sender | `Slot 3:` / `300 gil, sent to you by Shadenative.` |
| Gil from `AH-Jeuno` with sold item 0 | Nothing |
| An item, including a returned item | Nothing |

Only the sender name `AH-Jeuno` was observed. Whether another name or only a prefix gets the auction text is not established.
Gil from another sender prints the "sent to you by" form even when the sold item field is filled.

The game's system-message table (ROM/27/76.DAT) holds these texts and the take and return lines.
`ffxi_dat::sysmes::delivery` lists the entry numbers measured on game 30261102_0.
