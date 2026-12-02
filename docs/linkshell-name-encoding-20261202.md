# Linkshell name encoding (s2c 0x0C9, 0x0CC, item data)

Static binary research for `kuluu-next-mwmc.7`, survey-485f-h44, 2026-12-02. No client ran.
This document is the observable specification for the packed linkshell name.
Guest addresses are evidence locators only. Keep them out of Kuluu source.

## Provenance

- Reference: xi-on-anything pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local patches.
- Generated C: `build/reference-november/generated/all/funcs_*.c`, build `2026-11-02`, read as evidence only.
- Game: `30261102_0`, `FFXiMain.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Handler map: `artifacts/survey-485f/r1/s2c-handler-map-4cb22de1.txt` (local, not committed).
- Server (packet producer, interoperability contract): trial image
  `ghcr.io/landsandboat/server@sha256:3177d4f6aeffc68968a8c2405a8ccfc57068940444840f16a1d91aeb8c5d31db`,
  label revision `73e015192696e3208d0e3af46215db8fc79fb49c`. `vendor/server` is at the same commit.
- Real bytes: trial fixture `artifacts/survey-8409-e/fixture/before.sql` (local, not committed).
  It is the fixture of `docs/two-client-social-paired-observations-20261128.json`.
- Kuluu event log of the garbled trial: `artifacts/survey-8409-e/k1/events.jsonl` (`check_general_received`).

## 1. Wire layout

s2c 0x0C9 with OptionFlag 1 (GENERAL) carries the linkshell row of a Check reply.
Offsets below are body offsets, after the 4-byte subpacket header.

| Body offset | Size | Field | Reference handler use |
|---|---|---|---|
| 0 | 4 | UniqNo | Must equal the pending Check target, else the packet is dropped |
| 4 | 2 | ActIndex | Must equal the pending Check target index |
| 6 | 1 | OptionFlag | 1 selects this layout |
| 10 | 2 | Linkshell ItemNo | 0 means no shell; the row is not drawn |
| 12 | 16 | Packed name | Copied verbatim into Check state |
| 28 | 2 | Colour | Low 12 bits: R bits 0-3, G bits 4-7, B bits 8-11 |

- Reference locator: 0x0C9 handler `0x100e5c30`. Mode 1 copies 16 bytes from packet `+0x10` (body 12).
- LSB `0x0c9_equip_inspect_general.cpp` copies the 15-byte item `Exdata::Linkshell::Name` into `sComLinkName[16]`.
  Body byte 27 stays 0.
- Kuluu `EquipInspectGeneral` offsets 10, 12 (length 16) and 28 agree with both. The offset is not the defect.

The same packed name appears in two other places:

- Linkshell item data (24 bytes): name at item-data offset 9, 15 bytes. Colour word at offset 6. LSB `Exdata::Linkshell`.
- s2c 0x0CC (linkshell message): `encodedLsName` at body offset 156 (packet `+0xA0`), 16 bytes.
  Handler `0x100ea950` decodes it at `0x100ea9d6`, `0x100eaa38` and `0x100eaa7a`.
- s2c 0x0E0 (handler `0x100ea8c0`) carries no name. It stores the slot and item index only.

## 2. Encoding and reference decode

The name is a sequence of 6-bit codes packed MSB-first.
Code `i` occupies bits `6i .. 6i+5` of the buffer, where bit 0 is the most significant bit of byte 0.

Reference decoder: `0x100ed790` (destination, size, source). Wrapper `0x101ca580` calls it with a 21-byte static buffer.
Per code `i` from 0 while `i < size`:

- `r = (6i) mod 8`, `k = (6i) div 8`.
- If `r <= 2`: `code = (byte[k] >> (2 - r)) & 63`.
- Else: `code = (((byte[k] << 8) | byte[k+1]) >> (10 - r)) & 63`.

Alphabet (reference):

| Code | Output |
|---|---|
| 0 | `` ` `` (0x60) |
| 1-26 | `a`-`z` |
| 27-52 | `A`-`Z` |
| 53-61 | End of name |
| 62 | Space |
| 63 | End of name |

Terminator and limits:

- Decoding stops at the first code 53-61 or 63.
- If no end code occurs within `size` codes, the last output position becomes NUL.
  The wrapper (size 21) shows at most 20 characters. The 0x0CC path (size 20) shows at most 19.
- If byte 0 of the packed buffer is 0, the decoder writes nothing. The static buffer keeps its previous text.
  Check only decodes when ItemNo is nonzero, so this branch needs a malformed packet. Kuluu shows no name there.
- There are no digit codes. A name never contains digits.

LSB encoder (`EncodeStringLinkshell`, `src/common/utils.cpp`) writes the same order.
Its `packBitsLE` reverses the byte order around `packBitsBE`, so it packs MSB-first despite the name.
After the last code it writes one-bits to fill the last byte. When 0 or 2 bits remain, it writes 6 one-bits instead.
So the next code reads as 60 or 63, which the reference treats as end of name. A name that ends on a byte boundary gets 0xFC.
Its digit codes 53-62 are a server-only extension. The reference client reads 53-61 as end of name and 62 as space.

## 3. Presentation in the Check window

Locator: Check window draw `0x101352f0` (row code from `0x1013549c`), name cache at `0x10135034`.

- The window decodes the name once with `0x101ca580` and caches the text while the cache is empty.
- The linkshell row draws only when ItemNo is nonzero and the cached text is not empty.
- The row is the linkshell item icon (ItemNo), drawn at half scale, followed by the decoded name text.
- The icon is tinted with the colour word. Each 4-bit level `n` maps to channel value `13n + 0x38`. Alpha is 0x80.
- When both the viewer's and the target's Ballista allegiance are 2-6, a chevron row replaces the linkshell row.
  See `kuluu-next-f6s0.27.2.6`.

Kuluu presents the row with owned scalable assets: icon of the shell item, tinted by the colour, then the name.
Do not copy the pixel offsets.

## 4. Shared decoder

The wrapper `0x101ca580` also decodes item data `+9` at these call sites:
`0x100a388c`, `0x1012e320`, `0x1012e415`, `0x101b9837`, `0x101cd0b6`, `0x101e4ede`, `0x101e539d`, `0x101e6e14`, `0x101e6fa3`.
These are the held and equipped linkshell item names. The Check name and the 0x0CC name use the same rule.

Kuluu status:

- `ffxi-proto/src/self_chat.rs` `linkshell_item_name` already implements this rule for item data.
  It was pinned against reference-sent c2s 0x0C4 names ("ls", "Aprobe", "Abcdefgh").
- `ffxi-proto/src/linkshell_name.rs` `decode` is wrong. It reads codes LSB-first (little-endian bit fields).
  It maps 53-62 to digits and drops the previous character on code 0. All three rules disagree with the reference.
  Its only production caller is `EquipInspectGeneral::linkshell_name` (Check).
- Its round-trip tests pass because the test encoder uses the same wrong bit order.
- Kuluu does not decode s2c 0x0CC yet (`kuluu-next-zdd.60` owns the linkshell message).

## 5. Worked example: "Surveyls"

Fixture row: character 9 (Surveyref), inventory slot 9, item 513, signature `Surveyls`.
Item data: `05 00 00 00 00 00 77 F7 01 B5 54 96 15 93 13 FC 00 ...`.
Packed name (item data 9..): `B5 54 96 15 93 13 FC 00 00 00 00 00 00 00 00`.
LSB sends these bytes in 0x0C9 body 12..27, followed by one 0 byte.
`EncodeStringLinkshell("Surveyls")` gives the same bytes.

| i | MSB-first code | Reference | LSB-first code | Kuluu `linkshell_name::decode` |
|---|---|---|---|---|
| 0 | 45 | S | 53 | 0 |
| 1 | 21 | u | 18 | r |
| 2 | 18 | r | 37 | K |
| 3 | 22 | v | 37 | K |
| 4 | 5 | e | 21 | u |
| 5 | 25 | y | 12 | l |
| 6 | 12 | l | 57 | 4 |
| 7 | 19 | s | 4 | d |
| 8 | 63 | end | 60 | 7 |
| 9 | - | - | 3 | c |
| 10 | - | - | 0 | drops `c`, stops |

- Correct rule: `Surveyls`.
- Kuluu rule: `0rKKul4d7`. This is the exact string in `artifacts/survey-8409-e/k1/events.jsonl` (two Check replies).
- The `8rKKul4d7` reading in session 1 frames is a glyph misread. The session event log records `0rKKul4d7`.
  An `8` would need code 61 at position 0, which these bytes cannot produce.

No raw 0x0C9 packet capture exists in `docs/` or `artifacts/`.
The server copies the stored item-data name verbatim, so the fixture bytes are the wire bytes for this scenario.

## Root cause

`linkshell_name.rs` reads LSB's `unpackBitsLE` as little-endian bit extraction.
In LSB the "LE" helpers reverse bytes and are MSB-first. The Kuluu port therefore uses the wrong bit order.
It also takes LSB's decoder alphabet (digits) instead of the reference alphabet.

## Correction for Kuluu

- Decode 0x0C9 body 12..27 with the reference rule in section 2. Reuse the existing `self_chat::linkshell_item_name` rule.
  Do not keep a second linkshell-name codec.
- Return no name when ItemNo is 0 or packed byte 0 is 0.
- Show at most 20 characters in the Check window.
- Draw the row as tinted shell icon plus name, as in section 3.

## Acceptance

- Unit test: packed bytes `B5 54 96 15 93 13 FC` + zeros (16 bytes) at body 12 decode to `Surveyls`.
- Unit tests for code 62 (space), code 0 (`` ` ``), codes 53-61 (end), and a 20-character name.
- Paired Check re-trial: scenario `cases.check_player` in `docs/two-client-social-paired-observations-20261128.json`.
  Surveyref wears the Surveyls shell. Kuluu checks Surveyref. Compare with reference frame
  `artifacts/survey-8409-e/cases/baz2-r-check/r.png`: icon plus `Surveyls`.
- Scorecard row "Check window on a linkshell member shows the linkshell name" moves only after that paired trial.

## Unresolved

- The reference was not run for this document. The draw order and tint come from static reading of the draw routine.
- The stale-buffer branch (packed byte 0 is 0 with nonzero ItemNo) was not exercised.

## Paired Check re-trial

On 2026-12-02, both MacBook clients used game `30261102_0`. The reference used the November baseline above.
Surveytwor (charid 11) wore item 513 in zone 230. Its packed name decoded to `Surveyls`.
The database snapshot contained colour `0xf777`. The Check reply therefore supplied RGB (147, 147, 147).

- Reference Check on Surveytwor showed a gold shell followed by `Surveyls`, immediately below View Wares.
  Frame: `artifacts/implement-d353-bazaar/ref-wa-trace-0.png`.
- Surveytwon (charid 12) targeted Surveytwor and opened Check from Commands.
  Kuluu `80e58823`, Minimum graphics, received 0x0CA and both 0x0C9 replies.
  Its settled frame showed the same shell and name in the same row. The first rendition was too dark.
  Frame: `artifacts/implement-d353-shell/kuluu-check-before-tint.png`.
- The shared map relay then stopped delivering zone packets. The final tint check used the production Check plugin offscreen.
  It decoded the target's recorded item, packed name and colour from a reconstructed GENERAL body.
  It loaded the item icon from the same November DAT. The 1280×720 frame shows the gold shell and plain name below View Wares.
  Frame: `artifacts/implement-d353-shell/offline-check.png`.
- At 16×16, the crest's red-channel 80th percentile, 95th percentile and maximum were 161, 211 and 255.
  Reference values were 161, 205 and 255. The final renderer applies twice the supplied colour, with neutral alpha fully opaque.
  Kuluu source: `d5ad3ea5`. Stable native executable SHA-256: `4bd5038cebe84daf71b48bab6461f3ec5abb70a9c74daa44cfc37e500b0f8c2f`.

The live pair establishes the target, routing, name and row placement. The offscreen comparison covers the final tint adjustment.

A later isolated-server reference capture confirmed the exact sprite material on the same character.
Draw 535 returned through `0x10135548` and used texture × diffuse × 2 for RGB and alpha.
All four vertices had diffuse `0x80939393`. The 32×32 source covered a 16×16 quad at (31.5, 209.5).
Alpha testing required a value greater than 96. Blending was disabled.
Original frame: `artifacts/implement-d353-shell/lock-reference-check.png`. Private draw trace: `/private/tmp/d353-crest-private.draw`.
