# Merit Raise and Lower: packets and confirmations

Reference observation, 2026-12-14. Pinned reference 4cb22de1, baseline profile, local LSB server.
The character was a WHM99 in its own Mog House with Limit Breaker (key item 606) and 30 merit points.
Tool: `scripts/reference_packet_tap.py` with c2s and s2c payload taps.
The frames and raw taps stay outside Git. Bead kuluu-next-f6s0.23.1.3 records their paths.

## Unlock timing

- Merit Points opened only after a zone-in that held Limit Breaker.
- With the key item added during the session, Enter on Status > Merit Points sent nothing and opened nothing.

## s2c 0x08C: merit levels

- Body, after the 4-byte header: u16 count, 2 pad bytes, then `count` entries of 4 bytes, then zero pad.
- Entry: `[u16 merit id][u8 next cost][u8 level]`.
- Max HP is id 0x0040, Max MP 0x0042, Maximum Merit Points 0x0044.
- At zone-in the reference received five 256-byte packets with count 61 each.
- After each Raise or Lower it received one packet with count 1 and the changed entry.
- Raise Max HP: `8c08d100 01000000 40000201 00000000` (next cost 2, level 1).

## c2s 0x0BE: one Raise or Lower

- 12 bytes. Body: `0x03`, then 1 for Raise or 0 for Lower, then u16 merit id / 2, then 4 zero bytes.
- Raise Max MP: `be067d01 03012100 00000000`.
- Lower Max HP: `be062d01 03002000 00000000`.
- No packet left the client before the second Yes.

## s2c reply bundle

One server sequence carried, in order:

1. 0x029: actor and target are the player; param1 = merit id / 2; param2 = new level.
   Message 380 for a Raise ("risen"), 381 for a Lower ("dropped").
2. 0x063 type 2 with the new merit point balance.
3. 0x08C with count 1 and the changed entry.
4. 0x037, 0x061, 0x062, 0x119, 0x0AC, 0x067.

Balances: 30, Raise Max HP 29, Lower Max HP 29 (no refund), Raise Max MP 28, Lower Max MP 28.

## Menu flow

1. Status > Merit Points > Categories > HP/MP. The HP/MP list replaces the Categories list in place.
2. Enter on a merit row opens Raise and Lower at the top right, in place of Categories and Mode Switch. The cursor is on Raise.
   The merit list stays drawn with its row highlighted.
3. Enter on Raise or Lower opens a vertical Yes/No list titled "Commands" under it. The cursor is on No.
4. Yes replaces that list with the horizontal Yes | No window at the bottom left, with the question. The cursor is on No.
   The help bar and title are blank.
5. Yes sends c2s 0x0BE. The menu returns to the merit list and keeps its cursor.

## Enablement and values

- Lower is dim at level 0.
- Raise is dim when the balance is below the next cost.
- At 0 P on a level-0 row, Enter opens nothing.
- At 0 P on a raised row, Raise/Lower opens with Raise dim.
- Each merit row shows `n  NEXT c P`. The value is dim when c exceeds the balance; the name keeps its color.
- After Raise Max HP: `1  NEXT 2 P`, Merit Points 29 P, Combo Total/Max 1/75.

## Texts

- Raise help: `Use merit points to raise various skills and attributes.`
- Lower help: `Lower previously raised skills and attributes. Merit points will not be reimbursed` (no final period).
- The Commands Yes/No keeps the help of the chosen action.
- Raise question: `Use 1 merit point to raise your "Max HP" by one level?`
- Lower question: `Lower your "Max HP" by one level? The point(s) used to raise it will not be reimbursed.`
- The question for a cost above 1 was not observed.
