# Message auto code 0x7F 0xB7 and the 0x7F inventory, static research (2026-12-02)

Static research by survey-e1c4-zz53 for Bead kuluu-next-f6s0.27.70.5.
No client, server or lease was used.
It describes behaviour in our own words. Wire and DAT layouts are stated exactly as interoperability contracts.
Addresses are locators in the pinned build only. Kuluu code must not use them.

Context: `docs/trust-ascension-spend-research-20261202.md` (gap 501) shows that a spend ends with basic message 828.
Kuluu's `ffxi-dat/src/sysmes.rs` does not decode `0x7F 0xB7`, so message 828 does not render.

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044 (Mac mini) |
| Reference | `reference/xi-on-anything` pin 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2, no local changes used |
| Build | game 30261102_0 (`build/game-installs/30261102_0`), `FFXiMain.dll` SHA256 d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb |
| Method | Instruction comments in `generated/all/funcs_*.c`, read as a disassembly. Data tables read from `generated/FFXiMain.unpacked.dll`, image base 0x10000000. DATs read with scratch scripts (not committed). |
| Settings | Not applicable (static). No graphics, font or addon state was involved. |
| Basic messages, English | `ROM/27/72.DAT`, SHA256 c244b049f7998d4e7a36868e30c650ea022be82a1e8ad9c07fc0d1d259b82233 |
| Basic messages, Japanese | `ROM/27/71.DAT`, SHA256 49cbc6402bb21e561470681ca03037b2622e6cd4e3b3524bc91665c91fe97932 |
| System messages | `ROM/27/76.DAT`, SHA256 0d9a5d995bb2abb2e898f347279290eb631f492720e30537af9f9abd00ade17d |
| Emote lines | `ROM/27/70.DAT`, SHA256 764c2380482f7d500f54c92b1211d0f42d921b6a589b942446b667bbe4d400ef |
| Menu system messages | `ROM/165/70.DAT`, SHA256 461a985be105cfc30a80d5ac3614bfad8b166b6970e556bb6caac3c896190828 (no 0x7F codes) |
| Alter ego categories (0xB7) | `ROM/384/121.DAT` (file 55683), SHA256 fa14b4245302b7757122bc97439e880e24816ecd94bc5a2e50bcfc62ae609cd0 |
| Job point categories (0xB1) | `ROM/314/62.DAT` (file 55694), SHA256 9eb9d5903d902a01c15c3618453416109fa54044d9017a576e23e856bd595401 |
| Merit categories (0xB0) | `ROM/169/75.DAT` (file 55686), SHA256 8b72a076f6019df7039703669a230e8ad3f0fb7fb3cb89d949c1b6a1474a70da |
| Label table (0xB5) | `ROM/187/70.DAT` (file 55689), SHA256 51943f1baebfb7ccc01d0f3491e94fc687008dddd91a96826c73fca68bbe35fb |
| Zone dialog | Files `zone + 6420` (zone < 256) and `zone + 85335`, 165 present zones, scanned in full |

File ids come from `VTABLE.DAT`/`FTABLE.DAT` of the same install.
The English language file table is at 0x1038b610. It maps resource 0x1d to file 55686, 0x1e to 55694, 0x20 to 55683 and 0x21 to 55689.
The other language tables (0x1038bbd0, 0x1038b450, 0x1038b7d0) give other files for 0x1d and 0x1e. Resource 0x20 is file 55683 in three of four tables.

## E1. The text expander and the 0x7F dispatch

| Claim | Locator |
| --- | --- |
| One function expands message text for basic, system, dialog and emote lines. | `f_100c1650` (funcs_013.c) |
| A first-level jump table dispatches control bytes below 0x80. | index 0x100c2a00, jumps 0x100c2998 |
| The 0x7F case reads the next byte s. It dispatches s in 0x31..0xB7 through a second table. | case 0x100c17b9; index 0x100c2b38, jumps 0x100c2a90 |
| Any s outside 0x31..0xB7, or without a case, is copied through as two bytes. Later stages handle prompts and emote codes. | default 0x100c2218 |
| A case that fails makes the whole line fail (the expander returns 0). | 0x100c298c |

The line context has two numeric arrays. Both matter for the 0x7F codes.

| Array | Context offset | Size | Written by | Locator |
| --- | --- | --- | --- | --- |
| B (battle and basic) | +0xc50 | 5 dwords | s2c 0x029 and 0x02D | init `f_100c2e20`, copy from 0x104881d0 |
| E (event) | +0xc64 | 8 dwords, followed by a 32-dword block at +0xc84 | event start s2c 0x033/0x034, s2c 0x02A | copy from 0x104899b0 |

First-level code 0x12 prints `B[p]` in decimal. First-level code 0x0A prints `E[p]` in decimal (cases 0x100c26c2, 0x100c24aa).
Basic messages use 0x12. Zone dialog uses 0x0A.

## E2. Rule for 0x7F 0xB7

| Claim | Locator |
| --- | --- |
| `0x7F 0xB7 p` consumes three bytes. p selects `B[p]`. | case 0x100c209b |
| The low 16 bits of `B[p]` are the category id. | 0x100c209b, 0x100bda30 |
| The name is d_msg entry `2 × id` of language resource 0x20. In English that is `ROM/384/121.DAT`. | 0x10162cf0 |
| The string is appended as is. Embedded 0x7F codes in it pass through. No capital letter is forced. | append 0x100c2d00 |
| An index below 0 or at or past the entry count returns no string. The line then fails. | d_msg getter 0x101c9a20 |
| The owning object is a singleton. With no singleton the case fails. | 0x100bda30, pointer 0x10579604, created at 0x10147d68 |
| The table is loaded only by the `fp_cat` menu init and freed by the `fp_cat` close. | load 0x10162c40 from 0x1014cd59; free 0x10162ca0 from 0x1014cdb1 |

`ROM/384/121.DAT` has 514 entries. Even entries are names and odd entries are help text.
So the valid ids are 0..256. Id 257 or more makes line 828 fail.

### Category names (English, game 30261102_0)

| Id | Entry | Name | Note |
| --- | --- | --- | --- |
| 0 | 0 | `0` | placeholder |
| 1 | 2 | `HP/MP` | group name |
| 2 | 4 | `Attributes` | group name |
| 3 | 6 | `Skills` | group name |
| 4..7 | 8..14 | Japanese placeholder text (Shift-JIS) | unused |
| 8 | 16 | `Max HP` | |
| 9 | 18 | `Max MP` | |
| 10 | 20 | `STR` | |
| 11 | 22 | `DEX` | |
| 12 | 24 | `VIT` | |
| 13 | 26 | `AGI` | |
| 14 | 28 | `INT` | |
| 15 | 30 | `MND` | |
| 16 | 32 | `CHR` | |
| 17 | 34 | `Combat Skills` | |
| 18 | 36 | `Magic Skills` | |
| 19..256 | 38..512 | Japanese placeholder text | unused |

### Parameter source for message 828

Message 828 (`ROM/27/72.DAT`) is these 34 bytes:

```
7f b7 00 20 61 74 74 72 69 62 75 74 65 20 69 6e 63 72 65 61 73 65 64 20 74 6f 20 12 01 2e 7f 31 00 07
```

- `7f b7 00`: category name from `B[0]`.
- `12 01`: decimal `B[1]`.
- `7f 31 00`: end of line. `07`: line break.

| Packet | Field (offset includes the 4-byte header) | Slot | Locator |
| --- | --- | --- | --- |
| s2c 0x029 | +0x0C u32 ("param") | `B[0]` | handler `f_1009e8d0` |
| s2c 0x029 | +0x10 u32 ("value") | `B[1]` | handler `f_1009e8d0` |
| s2c 0x02D | +0x10 u32 | `B[0]` | handler 0x1009eb10 |
| s2c 0x02D | +0x14 u32 | `B[1]` | handler 0x1009eb10 |

Kuluu already maps these fields. `decode_battle_message_lines` in `kuluu-session/src/session/mod.rs` puts data1 in `numbers[0]` and data2 in `numbers[1]`.

The Japanese table (`ROM/27/71.DAT`) entry 828 uses the same `7f b7 00` and `12 01`.

### Test vectors (English, `fp_cat` table loaded)

| Input `B` | Output |
| --- | --- |
| `[8, 4]` | `Max HP attribute increased to 4.` |
| `[9, 12]` | `Max MP attribute increased to 12.` |
| `[10, 60]` | `STR attribute increased to 60.` |
| `[16, 1]` | `CHR attribute increased to 1.` |
| `[17, 3]` | `Combat Skills attribute increased to 3.` |
| `[18, 1]` | `Magic Skills attribute increased to 1.` |
| `[1, 5]` | `HP/MP attribute increased to 5.` |
| `[0, 0]` | `0 attribute increased to 0.` |
| `[0x10008, 4]` | `Max HP attribute increased to 4.` (only the low 16 bits are used) |
| `[257, 4]` | No line. The expander fails. |
| any, table not loaded | Unknown. See Q1. |

Ids 11..15 follow the same pattern with `DEX`, `VIT`, `AGI`, `INT` and `MND`.

### Guidance for Kuluu

- Read the names from `ROM/384/121.DAT` with the existing d_msg reader (`ffxi-dat/src/menu_text.rs`). Resolve the file through language resource 0x20, not a fixed path.
- Pass the name table into `sysmes.rs` as a caller-supplied resolver, like the other name sources. Keep `fully_rendered` false when it is absent.
- The `fp_cat` load lifetime is a reference detail. Kuluu may keep the table loaded. Record that as `remaster-presentation` only if a paired trial shows a difference.
- Mask the value to 16 bits. Treat an index past the table as a failed line, not as an empty name.

## E3. 0x7F inventory: reference against Kuluu

Columns:
- Reference: the case behaviour in `f_100c1650`. `B` and `E` are the arrays in E1.
- Kuluu sysmes: `compose()` in `ffxi-dat/src/sysmes.rs`. Unknown codes set `fully_rendered = false` and skip three bytes.
- Kuluu dialog: `decode_dialog_text` in `ffxi-dat/src/dmsg.rs`. Unknown codes emit `{Auto:N}`. They skip three bytes, except 0x85, which skips two.
- Uses: occurrences in the scanned DATs. Zone counts are summed over 165 zones. They can include a few false hits from parameter bytes.

| Code | Reference | Bytes | Kuluu sysmes | Kuluu dialog | Uses |
| --- | --- | --- | --- | --- | --- |
| 0x31 | end of line or prompt; the prompt stage reads the next byte | 2+ | end | prompt | every table |
| 0x32, 0x33, 0x37 | prompt, copied through | 2 | 3-byte skip | prompt doc | 0x33: zones 3 (zone 100, Japanese text) |
| 0x34..0x36 | prompt with argument | 3 | 3-byte skip | prompt doc | zones 3736 / 540 / 380 |
| 0x38 | prompt with two arguments | 4 | 3-byte skip | prompt doc | zones 60 |
| 0x80 | sets a case mode (1..4) for the next name substitution | 3 | capitalize only | `{Capitalize}` | zones 23229; 27/76: 15, 31, 164, 179, 272 |
| 0x81 | linkshell name record `E[p]` (p < 16), set by s2c 0x048 | 3 | unhandled | **unhandled** | zones 18 (zone 231 entries 19323, 19324) |
| 0x84 | list of strings for each set bit of `B[4]`; nothing when `B[4]` is 0 | 3 | no-op | unhandled | 27/72: 118 (2, 64, 67, 69, 70, ...) |
| 0x85 | local player gender `[a/b]` | 2 | unhandled | marker, 2 bytes | zones 32155 |
| 0x86 | plural from `B[p]`, English second form when not 1 | 3 | handled | unhandled | 27/72: 131; 27/76: 10, 213, 228 |
| 0x87 | subject agreement, p=0 actor, else target | 3 | handled | unhandled | 27/72: 642 |
| 0x88 | article `[the /]`, p=0 actor, 1 target | 3 | handled | emote only | 27/72: 790; 27/76: 16; 27/70: 73 |
| 0x8F | job ability name from `B[p]` | 3 | handled | unhandled | 27/72: 116 |
| 0x90 | actor gender `[his/her]` | 2 | handled | emote only | 27/72: 567; 27/70: 28 |
| 0x91 | target gender `[his/her]` | 2 | handled | unhandled | 27/72: 69, 70 |
| 0x92 | plural from **`E[p]`**, English second form when not 1 | 3 | handled (one array) | handled | zones 575181; 27/76: 317 |
| 0x93 | line string argument (context +0xc10) | **2** | unhandled | **unhandled, eats one extra byte** | zones 17 (for example zone 101 entry 11011) |
| 0x94 | `E[p]` as `%02d` | 3 | unhandled | handled | zones 2686 |
| 0x95 | `E[p]` as `$` plus hex | 3 | unhandled | **unhandled** | zones 176 (zone 210 entry 7492) |
| 0x96 | `E[p]` as `%` plus binary | 3 | unhandled | **unhandled** | zones 22 (zone 210 entries 7492, 7606) |
| 0x97 | `B[p]` as `$` plus hex | 3 | **unhandled** | unhandled | 27/72: 740 (two uses) |
| 0x98, 0x99, 0x9A | `E[p]` as `%03d`, `%04d`, `%05d` | 3 | unhandled | unhandled | none found |
| 0x9B | `B[p] × 0.1` as `%.1f` | 3 | handled | unhandled | 27/72: 38 |
| 0xA0 | `E[p]` date: year | 3 | unhandled | handled | zones 271 |
| 0xA1, 0xA2, 0xA3 | date: month, day, hour (`%d`) | 3 | unhandled | handled | zones 397 / 397 / 403 |
| 0xA4, 0xA5 | date: minute, second (`%d`) | 3 | unhandled | **unhandled** | zones 4 each (zone 110 entry 12275) |
| 0xA6, 0xA7, 0xA8 | date: month, day, hour (`%02d`) | 3 | unhandled | **unhandled** | zones 6 / 9 / 9 (zone 182 entry 7283) |
| 0xA9, 0xAA | date: minute, second (`%02d`) | 3 | unhandled | handled | zones 408 / 113 |
| 0xAB | Earth date and time string from `E[p]` | 3 | unhandled | **unhandled** | zones 449 (zone 80 entry 12964) |
| 0xAC | Vana'diel date and time string from `E[p]` | 3 | unhandled | **unhandled** | zones 103 (zone 80 entry 12964) |
| 0xB0 | merit category name from `B[p]` (169/75, through a lookup) | 3 | **unhandled** | unhandled | 27/72: 380, 381 |
| 0xB1 | job point category name, entry `2 × B[p]` of 314/62 | 3 | **unhandled** | unhandled | 27/72: 720 |
| 0xB4 | gil amount from `B[p]` | 3 | handled | **unhandled** | 27/72: 129, 565, 582, 790; 27/76: 12; zones 3 |
| 0xB5 | entry `E[p]` of 187/70 (job, trait and skill labels) | 3 | unhandled | unhandled | none found |
| 0xB7 | alter ego category name (E2) | 3 | **unhandled** | unhandled | 27/72: 828 only |
| 0xFB, 0xFC | caster emphasis, copied through by the expander | 2 | handled | emote only | 27/76: 27; 27/70: 146 |
| others | copied through as two bytes | 2 | 3-byte skip | marker, 3 bytes | 0x39..0x7F, 0x82, 0x83, 0x89..0x8E, 0x9C..0x9F, 0xAD..0xAF, 0xB2, 0xB3, 0xB6 |

Bold marks a code that a table Kuluu decodes with that path actually uses.

Date notes: the date codes add 0x3c307d70 to `E[p]` and break the result into calendar fields (0x101ca2e0). 0xAB uses 0x101ca5a0 and 0xAC uses 0x101ca880.
Kuluu's existing date kinds match the reference: 0xA9 and 0xAA are the zero-padded minute and second.

The `0x7F 0x1C` and `0x7F 0x59` hits in `ROM/27/76.DAT` are not auto codes. They are parameter bytes of a `0x1F 0x7F` log-mode code.

### Unhandled codes that block visible text

Basic messages (sysmes path):
- 0xB7: entry 828 (this Bead).
- 0xB0: entries 380, 381 ("Your <merit> modification has risen/dropped to level N.").
- 0xB1: entry 720 ("Your <job point category> modification has risen to level N.").
- 0x97: entry 740 (two `B` values in hex).

Zone dialog (dialog path):
- 0x93 consumes two bytes. Kuluu skips three, so it drops the next character (for example the comma in "I'm <name>, your ...").
- 0x81 linkshell names, 0x95/0x96 debug hex and binary, 0xA4..0xA8 date fields, 0xAB/0xAC time strings.
- 0xB4 gil (zones 280 and 580).

### Array distinction

Kuluu passes one `numbers` array. The reference has two. 0x92, 0x94..0x9A, 0xA0..0xAC, 0xB5 and 0x81 read `E`. 0x84, 0x86, 0x8F, 0x97, 0x9B, 0xB0, 0xB1, 0xB4 and 0xB7 read `B`.
Basic messages fill `B`. Event dialog fills `E`. Kuluu's one array is correct while each table uses only its own array.
`ROM/27/76.DAT` entry 317 uses 0x92 (an `E` code) in a system message. Q4 covers it.

## Open questions

- Q1. 0xB7 with the `fp_cat` table not loaded. The singleton then holds no d_msg. The getter is called with a null table, which would read address 0 on the original binary. The recomp result is not observed. A live trial must send s2c 0x029 message 828 with `fp_cat` closed.
- Q2. 0x80 case modes 1..4 are applied by 0x100c2bf0. The English meaning of each mode was not traced. Kuluu treats all as capitalize.
- Q3. 0xB0 maps a merit id to a 169/75 entry through a record table (ids below 0x20 use 0x101624d0, others 0x101c95f0). The mapping rule is not resolved. The loader 0x10162410 is called from 0x1014aa47. Its menu and lifetime are not confirmed.
- Q4. Which array the system-message path fills for `ROM/27/76.DAT` entry 317 (0x92) is not traced.
- Q5. 0xB1's loader 0x10162770 is called from 0x1014b74a. Whether it has the same menu-bound lifetime as 0xB7 is not confirmed.
- Q6. 0xAB and 0xAC output formats (0x101ca5a0, 0x101ca880) are not traced. Zone 80 entry 12964 uses parameter 8, which reads past the 8-dword `E` block into the next block.
- Q7. 0x81 record layout: a flag at +8, a packed name at +9 decoded by 0x101ca580, and nibble fields at +6/+7. The meaning of the nibbles (probably the linkshell colour) is not confirmed.
- Q8. No paired trial exists. Message 828 still needs a live reference capture against a Kuluu capture (Trust Ascension spend, recipe step 12 in the gap 501 document).
