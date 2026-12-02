# Extdata detail builders: Evolith, world serial, ranked augments, and the summary line

## Provenance

- Bead: `kuluu-next-zdd.117` (child of `kuluu-next-zdd.100`). Actor: `survey-485f-h48`. Date: 2026-12-02. Host: MacBook.
- Method: static reading of guest code and data. No client launch, no server use, no emulation run.
- Worked examples in section 8 come from a scratch model of the rules below. They are not reference output.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Generated C read: `build/reference-november/generated/all/funcs_017.c`, `funcs_022.c`, `funcs_024.c`, `funcs_026.c`, `funcs_041.c`.
- Binary read: `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`.
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- DATs read from `build/game-installs/30261102_0` (English file-id set, language table `0x1038b610`):

| File id | Path | SHA-256 | Use |
| --- | --- | --- | --- |
| 55692 | `ROM/220/58.DAT` | `c884b6fa3b1fad9dedf907ee07621cd0b92321694bbedaa7102a19e632b71236` | Augment and Evolith strings (`d_msg`) |
| 55688 | `ROM/187/69.DAT` | `ff1870bc308c941c3f7b4a84e614bc651d1300959a9cf2cebf16a5614be04377` | Rank summary formats (`d_msg`) |
| 55680 | `ROM/333/34.DAT` | `c5b90d92f7b371f36d2e5ccde961cfb5079a8d34ab5428610bcd4ff5132a2d2a` | World names (`d_msg`) |
| 81 | `ROM/118/114.DAT` | `cea25d834e122d1d4caa38a044cb4f68a4085129b7732edd6df19a02817d5d16` | Resource chunk `mnc2`: kind 3 rank data |

- Item names and types come from the item DATs of the same install. Item 2783 `Evolith` is the only item with DAT type 26.
- Kuluu files read at commit `80b11b65`: `ffxi-proto/src/decode/inventory.rs`, `kuluu-render/src/hud/item_detail.rs`.
- Addresses are provenance only. The rules below describe observable input and output in our own words. No recomp code is copied.
- Extdata layouts and DAT layouts are interoperability contracts and are given exactly.

Guest functions and data:

| Address | Role |
| --- | --- |
| `0x1013eb90` | Item detail build. Calls the packers and the renderer (section 7) |
| `0x1013c570`, `0x1013c4c0` | Pack the work record for kind 2 and kind 3 equipment, then call the dispatcher |
| `0x1013c620` | Pack the work record for the Evolith item (type 26) |
| `0x100ff290` | Extdata detail dispatcher. Selects one builder (section 1) |
| `0x101010f0`, `0x10101020` | Kind 2 sub-kind `0x80` unpack, and the Evolith record emitter |
| `0x10101b20` | Kind 2 sub-kind `0x10` (world serial) |
| `0x10101310` | Kind 2 sub-kind `0x20` (rank, cap 15) |
| `0x101014b0`, `0x101015c0`, `0x10101aa0` | Kind 3 sub-kind `0x80` (rank, variable cap), per-augment builder, group helper |
| `0x1013c680` | Renderer. Mode 0 page, mode 1 summary, mode 2 Evolith page, mode 3 Evolith summary |
| `0x1013c410` | Formats one token: `sprintf(format, v, v, v, v, v)` |
| `0x10363af8` | `.data` Evolith effect table, 20-byte entries, ids `0x000..0x145` |
| `0x10370d28` | `.data` 14 shape glyph pointers |
| `0x10370d60` | `.data` 8 element icon pointers |
| `0x10332ca8` | `.rdata` u16[32] RP table for sub-kind `0x20` |
| `0x10332aa8` | `.rdata` u16[256] augment map for sub-kind `0x20` |
| `0x10370e0c..0x10370e50` | `.data` fallback and layout formats (section 6) |
| `0x10370dfc` | `.data` `<%s>`: wraps the summary for the item detail summary field |

## 1. Builder selection

Extdata is 24 bytes. Byte 0 is the kind, byte 1 the sub-kind. The work record copies extdata bytes 0..11 and adds the item id.

1. Item id below `0x2800`: the Evolith item builder (section 2.2), whatever bytes 0 and 1 hold. Only item 2783 reaches it.
2. Kind 2, tested in this order on byte 1:
   - bit `0x80`: Evolith slots (section 2.1).
   - bit `0x10`: world serial (section 3).
   - bit `0x20`: rank, cap 15 (section 4).
   - bit `0x08`: Escutcheon (`docs/escutcheon-display-research-20261202.md`).
   - otherwise: the standard augment path (`docs/augment-text-client-data-20261202.md`).
3. Kind 3 with byte 1 bit `0x80`: rank, variable cap (section 5).

The kind 2 and kind 3 builders run only for item DAT type 4 or 5 that passes the augment gate in the h46 document, section 2.

## 2. Evolith

### 2.1 Equipment slots (kind 2, sub-kind `0x80`)

Three slot records. A record exists when its shape is not 0.

| Field | Slot 1 | Slot 2 | Slot 3 |
| --- | --- | --- | --- |
| Installed effect id (0 = empty) | word at bytes 2..3, bits 0..10 | word at bytes 4..5, bits 0..10 | word at bytes 6..7, bits 0..10 |
| Value index | same word, bits 11..14 | same word, bits 11..14 | same word, bits 11..14 |
| Shape (0 = no slot) | byte 8 bits 0..3 | byte 8 bits 4..7 | byte 9 bits 0..3 |
| Size (shown as size + 1) | byte 9 bits 4..7 | byte 10 bits 0..3 | byte 10 bits 4..7 |
| Element | byte 11 bits 0..2 | byte 11 bits 3..5 | byte 11 bits 6..7, plus word at bytes 6..7 bit 15 as bit 2 |

Words are little-endian.

Per existing slot, in slot order, with records numbered from 1 and skipping absent slots:

- Installed effect: label token then value token. Label = effect table label string. Value = effect table format string with `values[value index]`.
- Empty slot: label `----------------` (55692 `0x3FF`) and an empty value (55692 `0x3FE`).

### 2.2 Evolith item (item 2783, DAT type 26)

One record from the little-endian dword at bytes 0..3:

| Field | Bits |
| --- | --- |
| Effect id | 0..9 |
| Shape | 10..13 |
| Element | 14..16 |
| Size, also the value index | 17..20 |

The page shows the label and the formatted value of that effect, with `values[size]`.

### 2.3 Effect table (`.data`, 20-byte entries)

- Entry: u16 label string id, u16 format string id (both DAT 55692), then 16 signed bytes of values by index.
- Real entries are ids `0x000..0x145`. Data after `0x145` belongs to other tables.
- Families by id range:
  - `0x001..0x08C`: `Vs. <family>: ` labels (beasts ... Luminians) with ten stats each.
  - `0x08D..`: job ability labels with `Ability delay -%d `.
  - Then weapon skill types, magic by element, songs, ninjutsu, blue magic, weather effects.
  - Then unlabelled HP, MP and resist lines, and `<element>-aligned sklchn.:` lines up to `0x145`.

| Id | Label | Format | Values 0..7 |
| --- | --- | --- | --- |
| `0x001` | `Vs. beasts: ` | `Attack%+d ` | 4 5 6 7 8 9 10 12 |
| `0x08D` | `Mighty Strikes: ` | `Ability delay -%d ` | 1 1 1 2 2 3 3 4 |
| `0x0C8` | `Enha.mag. {ERT}: ` | `Recast delay -%d%% ` | 2 2 2 3 3 4 5 7 |
| `0x135` | (empty) | `HP%+d ` | 2 4 6 9 12 16 20 25 |
| `0x145` | `{DKN}-aligned sklchn.:` | `M.B. dmg.%+d%% ` | 1 1 2 3 4 6 8 10 |

Values 8..15 repeat value 7 in the sampled entries.

### 2.4 Glyphs

- Shape 0..13 maps to: (none), `▼`, `◆`, `★`, `△`, `□`, `○`, `▽`, `◇`, `☆`, `▲`, `■`, `●`, `◎`. The client stores them as Shift-JIS text.
- Element 0..7 maps to the FFXI element icon codes `0xEF 0x1F..0x26`: Fire, Ice, Wind, Earth, Lightning, Water, Light, Dark.
- Kuluu must draw these with owned glyphs, not reference fonts.

## 3. World serial (kind 2, sub-kind `0x10`)

- World index = byte 4. A value of 0 becomes 1.
- Serial = little-endian word at bytes 6..7.
- No page text. The builder emits zero tokens.
- Summary: `%s No. %05d` with the world name and the serial.
- World name = DAT 55680 entry at the world index. Entries 98..131 are names (`Undine`, `Atomos`, `Bahamut` ... `Remora`, `Hades`). Other entries are placeholder digits.
- h46 records that this sub-kind never shows the Aug badge.

## 4. Rank, cap 15 (kind 2, sub-kind `0x20`)

Header:

- Path = byte 2 bits 0..1. Shown as the letter `A` + path.
- Rank = byte 2 bits 2..6.
- RP to next rank = 0 when rank is 15. Otherwise it is `RP15[rank]` minus the word at bytes 4..5, clamped at 0.
- `RP15` (`.rdata`, u16[32]): 30 50 80 120 170 220 280 340 410 480 560 650 750 860 980 1110 1250 1410 1580 1760 1960 2170 2400 2650 2910 3180 3460 3760 4070 4400 4750 65535.

Three slots from byte pairs (6, 7), (8, 9), (10, 11). In each pair, the first byte is the augment code and the second byte is the raw value.

1. Look up `map[code]` (`.rdata`, u16[256]).
2. If the string part (below) is 0, the slot emits nothing and has no line.
3. Value = raw + 1. Add 256 when code is odd and in `0x02..0x5F`. Negate when map bit 12 is set.
4. Prefix by map bits 14..15: 1 emits `Automaton: ` (55692 `0x7FD`), 2 emits `Pet: ` (55692 `0x80`), 0 and 3 emit nothing.
5. Map bit 11 clear: one token, string id = map bits 0..10, with the value.
6. Map bit 11 set: bits 0..6 are a stat mask. Each set bit k (0..6) emits string `0x0B + k` (`STR%+d ` ... `CHR%+d `) with the value.

Map content (string ids in DAT 55692):

| Codes | Meaning |
| --- | --- |
| `0x00` | Nothing |
| `0x01` | `----------------` |
| `0x02..0x1D` | Pairs, even then odd (+256): HP, MP, (`???`), Attack, Rng. Atk., Accuracy, Rng. Acc., DEF, Evasion, Mag. Atk. Bns., Mag. Def. Bns., Mag. Acc., Mag. Evasion, DMG |
| `0x1E..0x71` | `???` (`0x7FE`) |
| `0x72..0x7F` | Weapon skill damage, Magic Damage, Blood Pact damage, Avatar perpetuation cost, Blood Pact delay, Haste, Enmity, Enmity (negated), Critical hit rate, Cure casting time, Cure potency, Refresh, Spell interruption, Cure received |
| `0x80..0x87` | `Pet: ` with Mag. Atk. Bns., Mag. Acc., Attack, Accuracy, Enmity, Enmity, HP, MP |
| `0x88..0x8E` | `Pet: ` with one of STR..CHR |
| `0x8F..0x97` | Nothing |
| `0x98..0x9B` | `Pet: ` with Double Attack, Damage taken (negated), Regen, Haste |
| `0x9C..0x9D` | `Automaton: ` with Cure potency, Fast Cast |
| `0x9E..0xAA` | `???` |
| `0xAB..0xBE` | Dual Wield, Damage taken (negated), All songs, `???` ×3, Conserve MP, Counter, Triple Attack, Fast Cast, Blood Boon, Subtle Blow, Rapid Shot, Recycle, Store TP, Double Attack, Snapshot, Phys./Magic/Breath dmg. taken (negated) |
| `0xBF..0xC5` | One of STR..CHR |
| `0xC6..0xCD`, `0xCF` | Nothing |
| `0xCE` | All seven of STR..CHR |
| `0xD0..0xFE` | Skill strings 55692 `0x100..0x12E` (some are placeholder digits, for example `269`) |
| `0xFF` | `???` |

## 5. Rank, variable cap (kind 3, sub-kind `0x80`)

Header, from the little-endian dword at bytes 4..7:

| Field | Bits |
| --- | --- |
| Path (letter `A` + path) | 0..1 |
| RP progress | 2..17 |
| Rank | 18..22 |
| Cap code; max rank = min(30, (code + 3) × 5), so 15, 20, 25 or 30 | 23..24 |
| RP table selector | 26..27 |

- RP to next rank = 0 when rank equals max. Otherwise it is `table[rank]` minus RP progress, with no clamp.
- Gear row = signed word at bytes 8..9.

Resource chunk `mnc2` in file 81 (type 4, data at file offset `0x30`):

| Offset | Content |
| --- | --- |
| `0x0000` | RP table 0, u16[32]: 30 50 80 ... 4750 0 |
| `0x0040` | RP table 1, u16[32]: 750 1600 2500 ... 55800 0 |
| `0x0080` | 1024 gear rows, 12 bytes: u16 augment ids [4] (stop at 0), u32 flags |
| `0x3080` | 1996 augment definitions, 76 bytes each: 8 bytes unused here, u16 kind, u16 param, s16 value per rank [32] |

- Selectors 2 and 3 address offsets `0x80` and `0xC0`, which are gear rows. No valid RP data is there.
- Rows 1..512 are populated. Row flags bit 0 adds a `Main hand: ` line (55692 `0x520`) above the slots on the page.

Per augment id in the row, with `value = definition.value[rank]`:

| Definition kind | Tokens |
| --- | --- |
| any, when value is 0 | `----------------` |
| below `0x800` | kind as string id, with value |
| `0x161` (`TP Bonus %+d `) | value × 10 |
| `0x801` | Group: HP, MP, STR..CHR (strings `0x09..0x11`), each with value |
| `0x802` | param `0x7F`: `All Attr.` then `%+d ` (value). Otherwise names `STR`..`CHR` (`0x7D2..0x7D8`) for set param bits, joined by `/`, then `%+d ` |
| `0x803` | Group: the eight element strings `0x01..0x08` |
| `0x804` | Group: Accuracy, Rng. Acc., Mag. Acc. |
| `0x805` | Group: Attack, Rng. Atk., Mag. Atk. Bns., Magic Damage |
| `0x806` | Group: DEF, Mag. Def. Bns., Evasion, Mag. Evasion |
| `0x807` | Group: Accuracy, Rng. Acc., Attack, Mag. Atk. Bns., DEF |
| `0x808` | Group: Mag. Acc., Mag. Atk. Bns., Magic Damage, Mag. Def. Bns., Mag. Evasion |
| `0x810..0x81B` | Prefix by kind − `0x810`: `Pet: `, `Wyvern: `, `Avatar: `, `Automaton: `, `Luopan: `, `Alter Ego: `, then `Pet: `. Then the rule again with kind = param |
| `0x81C` | param as string id with value 1, then `DMG:%+d%% ` with value |
| `0x1000` | Same as `0x802` with param `0x7F` |

- Group rule: for each set bit i of param, emit `ids[i]` with the value. Groups without separators use each string's own format.
- Definition kind counts in this file: `0x802` 58, `0x804` 108, `0x81C` 61, `0x810` 30, other `0x8xx` few, `0x1E` (DMG) 138. 1072 definitions are kind 0.
- Sample: row 1 holds definitions 1 (`Chance of double damage %+d%% `, rank 10 value 20) and 2 (`"Store TP"%+d `, rank 10 value 10).

## 6. Renderer (`0x1013c680`)

Each token is `sprintf(format, v, v, v, v, v)`. A format without `%d` ignores the value. Output stops when the buffer would overflow.

Mode 0, the page text, uses the first rule that applies:

1. Kind 3 slots exist: optional `Main hand: ` line, then for each of 4 slots with tokens: `[n]`, the tokens, newline.
2. Sub-kind `0x20` slots exist: for each of 3 slots with tokens: `[n]`, the tokens, newline.
3. No Evolith records: the standard token list (h46 document).
4. Evolith records: for each record: `[n]`, label token, value token, newline.

In rules 1 and 2, `n` is the slot position from 1, so an empty slot leaves a gap. In rule 4, `n` counts existing records from 1.

Mode 1, the one-line summary, uses the first rule that applies:

1. World serial: `<world> No. <serial, 5 digits>`.
2. Evolith records: `[n]<element icon><shape><size + 1> ` per record. The final character (a space) is removed.
3. Sub-kind `0x20`: 55688 `0x3F` `Type:%c/Rank:%d/RP:%d` (letter, rank, RP to next). Fallback `%c/%d/%d` if the DAT string is absent.
4. Kind 3: 55688 `0x3B` `Type:%c/Rank:%d[%d]/NextRP:%d` (letter, rank, max, RP to next). Fallback `%c/%d(%d)/%d`.
5. Escutcheon: 55688 `0x3D` `Craftsmanship: %d.%02d%%` (Escutcheon document).

Mode 2 (Evolith item page): the first two tokens only, label then value.

Mode 3 (Evolith item summary): `<element icon><shape><size + 1>`.

Text colour: for sub-kind `0x20` and kind 3, rank at or above the cap sets the detail colour value `0x80407090`. The default is `0x80808080`. The visible tint is not observed.

## 7. Use sites of the summary

All renderer calls are in the item detail build:

| Item | Packer | Page | Summary |
| --- | --- | --- | --- |
| Type 4 or 5, kind 2 | kind 2 | mode 0, 192-byte page buffer | mode 1, 125-byte buffer |
| Type 4 or 5, kind 3 | kind 3 | mode 0 | mode 1 |
| Type 4 or 5, kind 1 or no extdata | separate builder | (not this renderer) | none |
| Type 26 (item 2783) | Evolith | mode 2 | mode 3 |

- A non-empty summary is written as `<summary>` into the item detail summary field.
- Other item types also fill that field without brackets, for example the linkshell case.
- Resolves h46 open question 5: the 7 px badge shift is gated by the language index (French or German), with work record byte `+0x18` bit `0x80` clear.

## 8. Worked examples (scratch model of these rules, not reference output)

| Case | Item and extdata bytes 0..11 | Page | Summary |
| --- | --- | --- | --- |
| E1 | 2783 Evolith: `01 0C 04 00` (effect 1, shape 3, element 0, size 2) | `Vs. beasts: Attack+6 ` | `<{Fire}★3>` |
| E2 | Bronze Cap 12448: `02 80 35 19 00 00 00 00 52 40 01 33` | `[1]HP+9 ` / `[2]----------------` | `<[1]{Earth}◆5 [2]{Light}□2>` |
| S1 | Bronze Cap: `02 10 00 00 64 00 2A 00` | (none) | `<Bahamut No. 00042>` |
| R1 | Bronze Cap: `02 20 15 00 64 00 08 04 99 02 CE 01` | `[1]Attack+5 ` / `[2]Pet: Damage taken -3% ` / `[3]STR+2 DEX+2 VIT+2 AGI+2 INT+2 MND+2 CHR+2 ` | `<Type:B/Rank:5/RP:120>` |
| R2 | Bronze Cap: `02 20 3C 00 00 00 08 04 00 00 00 00` | `[1]Attack+5 ` | `<Type:A/Rank:15/RP:0>`, rank-cap colour |
| K1 | Bronze Cap: `03 80 00 00 A0 0F A8 05 01 00 00 00` | `[1]Chance of double damage +20% ` / `[2]"Store TP"+10 ` | `<Type:A/Rank:10[30]/NextRP:10300>` |
| K2 | Bronze Cap: `03 80 00 00 A0 0F F8 05 01 00 00 00` (K1 at rank 30) | `[1]Chance of double damage +50% ` / `[2]"Store TP"+25 ` | `<Type:A/Rank:30[30]/NextRP:0>`, rank-cap colour |

`/` separates lines. `{Fire}` and the other names stand for element icons.

## 9. Item families (leads for fixture choice, not authorities)

- The client selects these builders from extdata bytes and item DAT type 4 or 5 only. It never tests the item family.
- So any equipment item that passes the gate, such as Bronze Cap 12448, can carry each layout in a trial.
- Evolith slots: equipment with Evolith slots, plus item 2783 itself. Lead: Voidwatch-era gear.
- World serial: unknown. It is a numbered item tied to a world. No client data names the items.
- Rank, cap 15: unknown. The map includes Pet, Automaton and Blood Pact lines, so pet-job gear is likely.
- Rank, variable cap: gear rows in file 81. Rows with the main-hand flag are weapons. Lead: Odyssey gear and Dynamis-Divergence necks.

## 10. Observed versus source-derived

| Claim | Status |
| --- | --- |
| Every rule in sections 1-7 | Source-derived (static reading of the November translation and its data) |
| DAT strings, `.rdata`/`.data` tables, and `mnc2` content | Read directly from the identified files |
| Worked examples in section 8 | Model output from these rules. Not run in the reference |
| Screen position of the summary field and the rank-cap tint | Not traced, not observed |

No reference observation exists yet for these builders.

## 11. Kuluu comparison (commit `80b11b65`)

| Topic | Reference | Kuluu |
| --- | --- | --- |
| Kind 2 sub-kind `0x80`, `0x10`, `0x20` | Own builders | `decode/inventory.rs` rejects sub-kind bits `0xF8`; no text |
| Kind 3 | Builder from file 81 | Not decoded |
| Evolith item 2783 | Page and summary from extdata | No extdata text |
| Summary field `<...>` | Filled by modes 1 and 3 | No such field |
| DATs 55680, 55688, 55692, file 81 | Read | Not read |

## 12. Paired re-trial cases still needed

Baseline profile, same character pair, item detail from Items and from Equipment. Stage the extdata in section 8 on a leased trial character. Record extdata bytes 0..23 with each capture.

| Case | Fixture | Inputs | Expected |
| --- | --- | --- | --- |
| E1 | Item 2783 | Section 8 E1 | Page and summary as in section 8 |
| E2 | Bronze Cap 12448 | Section 8 E2 | Two lines; dashes for slot 2; summary with two records |
| S1 | Bronze Cap 12448 | Section 8 S1 | No page text; `<Bahamut No. 00042>`; no Aug badge |
| R1, R2 | Bronze Cap 12448 | Section 8 R1, R2 | Three and one slot lines; summaries; R2 tint differs from R1 |
| K1, K2 | Bronze Cap 12448 | Section 8 K1, K2 | Two slot lines; summaries; K2 tint differs from K1 |
| K3 | A row with flags bit 0 (for example row 19) | Kind 3, rank 10 | `Main hand: ` line above the slots |

Also record where the summary field appears and its colour.

## 13. Open questions

1. Screen position and font of the summary field. Trace or observe it.
2. Visible tint of the rank-cap colour value `0x80407090`.
3. Whether the server accepts staged extdata for these layouts unchanged.
4. Real item families for the world serial and the cap-15 rank layouts.
