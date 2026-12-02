# Augment description text and the Aug/Ex badge rule: client data and static reference research

## Provenance

- Bead: `kuluu-next-zdd.100`. Actor: `survey-485f-h46`. Date: 2026-12-02. Host: Mac mini.
- Method: static reading and a concrete emulation of guest code. No client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`.
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`. Its `.text` is packed (raw size 0). Its `.rdata` (VA `0x1032a000`) and `.data` (VA `0x10350000`) are present.
- DAT read from `build/game-installs/30261102_0`: `ROM/220/58.DAT`, file id 55692, SHA-256 `c884b6fa3b1fad9dedf907ee07621cd0b92321694bbedaa7102a19e632b71236`.
- Kuluu files read at commit `3c2cd0b0`: `ffxi-vocab/src/augments.rs`, `ffxi-proto/src/decode/inventory.rs`, `ffxi-dat/src/menu_text.rs`, `kuluu-render/src/hud/detail_badges.rs`.
- Emulation: a scratch x86-32 interpreter (not committed) ran the dispatcher `0x100ff290` from the unpacked DLL on synthetic extdata. It covered every augment id `0x000..0x7FF` with raw values 0, 1 and 31, for item 12448 (Bronze Cap, armour) and item `0x5000` (a weapon id). It reproduced the observed Bronze Cap line exactly (section 9).
- Addresses are provenance only. The rules below are our own description of observable input and output. No recomp code is copied.
- The extdata layout and the DAT entries are interoperability contracts and are given exactly.

Guest functions and data:

| Address | Role |
| --- | --- |
| `0x1013eb90` | Item detail build. Selects a description builder by extdata byte 0 (1, 2 or 3) |
| `0x1013c570`, `0x1013c4c0` | Pack the work record for extdata kind 2 and kind 3, then call the dispatcher |
| `0x100fef10` | Augment gate: item id and item DAT type (section 2) |
| `0x100fefc0`, `0x100ff040` | Gate plus extdata byte 0 equal to 2, or equal to 3 |
| `0x100ff290` | Extdata detail dispatcher. Returns up to 45 tokens `{u32 string id, i32 value}` |
| `0x100ffb10` | Standard augment decoder: words to stat fields and list entries |
| `0x10363538` | `.data` table: handler per augment id `0x00..0x7F` (null for 0 and `0x54..0x5F`) |
| `0x103329a8` | `.rdata` table for ids `0x280..0x2BF`: `{u16 field offset, i8 multiplier}` |
| `0x10332828` | `.rdata` table for ids `0x480..0x4DF`: `{i16 base id, i16 multiplier}` |
| `0x10100530` | Inserts a list entry, kept sorted by ascending string id (stable) |
| `0x100ff440` | Emitter: fixed field order, 5-unit line budget |
| `0x100ffa70` | Appends one token; skips value 0; inserts `{0,0}` when the budget is short |
| `0x1013c680` | Renders the tokens. Mode 0 is the page text; mode 1 is the one-line summary |
| `0x1013c410` | Formats one token: `sprintf(format, v, v, v, v, v)` |
| `0x1013e050` | Detail badge row: Aug, Rare, Ex, Tmp, Alt |
| `0x101cce70`, `0x101ccf60` | "Instance is augmented" tests for kind 2 and kind 3; also return extdata byte 1 |
| `0x1037e440` | `.data` list: 50 item ids that never show the Aug badge for kind 2 |
| `0x10370a54` | `.data` list: badge sprite indices `294, 295, 296, 293, 842` |

## 1. Augment string table (client data)

- `ROM/220/58.DAT` (file id 55692) is a `d_msg` table with 2048 entries. Each entry has one string field.
- The body is XOR `0xFF` when the encrypted flag is set. Each string field has a 28-byte prefix before NUL-terminated text.
- Kuluu's `ffxi_dat::menu_text::parse_dmsg_entries` already parses this format. No Kuluu code reads file id 55692 today.
- 1297 entries are placeholders: their text is the decimal index plus 1 (for example entry `0xFF` is `256`). The client never selects them for a valid augment.
- Each format carries its own sign, unit and trailing space: `HP%+d `, `Delay:%+d%% `, `"Blood Pact" ability delay -%d `, `Enmity%+d` (no trailing space).
- Some formats hold several `%d`. The formatter passes the same value to each, so `Acc%+d/R.Acc%+d/Atk.%+d/R.Atk%+d` repeats one value.
- Element icons are literal markers in the bytes: `{FIR}`, `{ICE}`, `{WND}`, `{ERT}`, `{LTG}`, `{WTR}`, `{LIT}`, `{DKN}`. A renderer must map them to icons.
- Fixed entries: 0 is `"\n"` (line break token), `0x80` `Pet: `, `0x87` `Avatar: `, `0x67F..0x68E` slot labels (`Main Wpn:` ... `Back:`), `0x7FE` `???`, `0x7FF` `[Trial %d]`.

## 2. When the client builds augment text

- Extdata byte 0 selects the builder: 1 is a different builder (not augments), 2 and 3 reach the augment dispatcher.
- Gate `0x100fef10` for kind 2 and kind 3: item id is not `0xFFFF`, `0`, `0x200..0x203`, `0x108C`, `0x108D`, `0x1525` or `0x1526`; and the item DAT type word is 4 or 5.
- Dispatcher, extdata byte 0 equal to 2, by byte 1 (sub-kind), tested in this order:
  - bit `0x80`: separate builder `0x101010f0` (not decoded here).
  - bit `0x10`: separate builder `0x10101b20` (not decoded here).
  - bit `0x20`: separate builder `0x10101310` (not decoded here).
  - bit `0x08`: Escutcheon (see `docs/escutcheon-display-research-20261202.md`).
  - otherwise: the standard path below. Bits `0x01` and `0x02` do not change the text.
- Extdata byte 0 equal to 3 with sub-kind bit `0x80`: separate builder `0x101014b0` (not decoded here).

## 3. Extdata layout, standard path (24 bytes)

| Bytes | Meaning |
| --- | --- |
| 0 | Kind, `0x02` |
| 1 | Sub-kind. Bit `0x40` marks a trial item. Bits `0x01`/`0x02` feed the badges (section 8) |
| 2..11 | Five little-endian words. Word = `id | (v << 11)`: id in bits 0..10, raw value `v` in bits 11..15 |
| 10..11 | When sub-kind bit `0x40` is set: the trial number instead of word 5 |

- With bit `0x40`, the decoder reads words 1..4 only.
- Word value 0 decodes as id 0, which has no effect.

## 4. Decode rule by augment id range

`v` is the raw 5-bit value. Most ids use `v+1`. Effects add into fixed stat fields or into a sorted list. Section 5 gives the output order.

| Ids | Effect |
| --- | --- |
| `0x000` | None |
| `0x001..0x053` | Per-id rule from the handler table. Exact output per id is in Appendix A |
| `0x054..0x05F` | None |
| `0x060..0x07F` | Pet or Avatar effects (Appendix A) |
| `0x080..0x0FF` | List entry, string = id, value `v+1` |
| `0x100..0x13F` | List entry, string = id − 1, value `v+1` (for example `0x101` gives `Hand-to-Hand skill`) |
| `0x140..0x17F` | List entry, string = id, value `v+1`; `0x153` ×5, `0x156` ×10, `0x161` ×50, `0x168` ×10 |
| `0x180..0x1FF` | None |
| `0x200..0x22F` | STR..CHR combinations (Appendix A) |
| `0x230..0x27F` | None |
| `0x280..0x2BF` | `.rdata` table `0x103329a8`; only `0x280` (`"Counter"`, `2(v+1)`) yields text in this build |
| `0x2C0..0x2E3` | None |
| `0x2E4..0x2EF` | DMG field: blocks of 6 = `+(v+1)`, `+(v+33)`, `+(v+65)`, `+(v+97)`, `−(v+1)`, `−(v+33)`; two fields, both shown as `DMG:%+d ` |
| `0x2F0..0x2FF` | Delay field: blocks of 8 = `+(v+1)` .. `+(v+97)`, `−(v+1)` .. `−(v+97)`; two fields, both shown as `Delay:%+d ` |
| `0x300..0x31D` | Element resistances and combinations (Appendix A) |
| `0x31E..0x33F` | None |
| `0x340..0x347` | Item id ≥ `0x4000` only: string id − `0x17F` (`Add.eff.:{FIR} Dmg.` ..), value `v+5` |
| `0x348..0x359` | Item id ≥ `0x4000` only: string id − `0x17F` (`Add.eff.:Disease` ..), value `v+1` |
| `0x35A..0x37F` | None |
| `0x380..0x38F` | Item id ≥ `0x4000` only: list entry, string id − `0x180`, value `v+1` |
| `0x390..0x392` | List entry, string `(id − 0x36E) × 16 + v`, value 1 |
| `0x3A0..0x3B7` | List entry, string id − `0x150`, value `v` (no +1; `v = 0` shows nothing) |
| `0x3B8..0x3BF` | List entry, string id − `0x150`, value `v+1` |
| `0x3C0..0x3CF` | Two entries: (id − `0x168`, `v`) and (id − `0x150`, `2(v+1)`) |
| `0x3D0..0x3D7` | List entry, string id − `0xD0`, value `v+1` |
| `0x3D8..0x3E7` | List entry, string id − `0x168`, value `2(v+1)` |
| `0x3E8..0x3EF` | Two entries: (id − `0x190`, `v`) and (id − `0x170`, `6(v+1)`) |
| `0x3F0..0x3F7` | Two entries: (id − `0x190`, `v`) and (id − `0x180`, `6(v+1)`) |
| `0x400..0x474` | Weapon skill label (string id − `0x180`) then `DMG:%+d%% ` with `5(v+1)`, on its own line |
| `0x475..0x47F` | None |
| `0x480..0x4DF` | `.rdata` table `0x10332828`: apply base id's rule with `(v+1) × multiplier` (Appendix A) |
| `0x4E0..0x4FF` | List entry, string = id, value `v+1` |
| `0x500..0x517`, `0x530..0x5BF` | List entry, string id − `0x1E0`, value `v+1` (`0x500` gives `Enhances "Mighty Strikes" effect`) |
| `0x518..0x52F` | None |
| `0x5C0` | List entry, string `0x36` (`Parrying rate %+d%% `), value `v+1` |
| `0x5C1..0x5FF` | None |
| `0x600..0x674` | As `0x400..0x474`, label string id − `0x380` |
| `0x675..0x67F` | None |
| `0x680..0x68F` | Slot label, string id − 1 (`Main Wpn:` .. `Back:`), drawn first |
| `0x690..0x6FF` | None |
| `0x700..0x71F` | `Pet: ` then a STR..CHR combination (Appendix A) |
| `0x720..0x7FE` | None |
| `0x7FF` | `???`, value 1 |

The two `.rdata` tables are in the installed DLL and can be read at run time. The other rules live in packed `.text`, so Kuluu must carry them as its own rule table. Appendix A is that table's expected output for the irregular ranges.

## 5. Output order and line breaks (emitter `0x100ff440`)

Order is fixed by stat, not by word slot. Words that hit the same field are summed before output.

1. Slot label (`0x680..0x68F`).
2. Weapon stats: DMG, DMG (second field), Delay, `Delay:%+d%% `, Delay (second field). With a trial number, only the four plain fields, and only when nonzero.
3. HP, MP.
4. STR, DEX, VIT, AGI, INT, MND, CHR.
5. Element fields, `{FIR}` .. `{DKN}`.
6. Accuracy, Attack, Rng. Acc., Rng. Atk., Evasion, DEF, Mag. Acc., Mag. Evasion, Haste.
7. Byte fields `0x80..0xFF` (string = field id).
8. The sorted list (ascending string id).
9. Weapon skill entries, each after a line break: label, then `DMG:%+d%% `.
10. `Exp. Point %+d%% `, then `Cap. Point %+d%% `.
11. Additional effect (`0x340..0x359`).
12. Pet block, after a line break: `Pet: ` or `Avatar: `, pet STR..CHR, then the sorted pet list.
13. Trial: if `0 < trial < 0x8000`, a line break then `[Trial %d]`.

Line budget:

- Each line has 5 units. Most stats cost 1. Rng. Acc., Rng. Atk. and Mag. Acc. cost 3. List entries cost 5. Exp. costs 2, Cap. 3.
- When the remaining budget is below the next cost, the emitter inserts a line break token, then resets the budget.
- Tokens with value 0 are skipped.
- So five 1-unit stats share one line, and each list entry takes its own line.

## 6. Formatting

- Each token prints its DAT format with `sprintf(format, v, v, v, v, v)`, then appends.
- Mode 0 concatenates the tokens in order. Token `{0,0}` prints entry 0, a line break.
- Labels come only from the DAT: `Rng. Acc.`, `Rng. Atk.`, `Mag. Acc.`, `Mag. Evasion`, `Critical hit rate %+d%% `, `Enmity%+d`.

## 7. Worked examples (emulated)

| Words `(id, v)`; sub-kind | Rendered mode-0 text |
| --- | --- |
| `(1,10) (9,15) (23,3)`; `0x03` | `HP+11 MP+16 Accuracy+4 ` |
| `(23,3) (9,15) (1,10)`; `0x03` | `HP+11 MP+16 Accuracy+4 ` |
| `(1,10) (1,5)` | `HP+17 ` |
| `(1,10) (5,3)` | `HP+7 ` |
| `(41,2) (39,3)` | `Critical hit rate +3% ` / `Enmity+4` |
| `(39,3) (41,2)` | `Enmity+4` / `Critical hit rate +3% ` |
| `(27,4) (29,4)` | `Rng. Acc.+5 ` / `Rng. Atk.+5 ` |
| `(1,9) (9,9) (23,4) (25,4) (31,4)` | `HP+10 MP+10 Accuracy+5 Attack+5 Evasion+5 ` |
| `(70,4)` | `Mag. Acc.+5 ` / `"Mag. Atk. Bns."+5 ` |
| `(45,2) (48,3)` | `DMG:+3 Delay:-4% ` |
| `(1,10) (9,15) (23,3) (25,1)`, word 5 = 1234; `0x43` | `HP+11 MP+16 Accuracy+4 Attack+2 ` / `[Trial 1234]` |
| `(96,4) (1,9)` | `HP+10 ` / `Pet: Accuracy+5 Rng. Acc.+5 ` |
| `(0x680,0) (1,9)` | `Main Wpn:HP+10 ` |
| `(0x40B,3)` | `Savage Blade: DMG:+20% ` |

`/` marks a line break token.

## 8. Badge row rule (`0x1013e050`)

Augmented test, in order:

1. Kind 2: the gate of section 2 passes, extdata byte 0 is 2, and the item id is not in the 50-id list at `0x1037e440`. If sub-kind bit `0x10` is set, the instance is not augmented for badges.
2. Otherwise kind 3: the gate passes and extdata byte 0 is 3.

When the instance is augmented, the row reads extdata byte 1:

- Bit `0x02` adds item flag `0x4000` (Ex) for this row.
- Bit `0x01` adds item flag `0x0040` for this row. No badge reads `0x0040`.

Draw order, left to right from the start position:

1. Aug, sprite 293, when augmented.
2. Rare, sprite 294, when flags have `0x8000`.
3. Ex, sprite 295, when flags have `0x4000` (own or added).
4. Tmp, sprite 296, when the item is in the temporary bag. The row ends here; Alt is not drawn.
5. Alt, sprite 842, when flags have `0x0010`. Alt is drawn left of the start position, not after Ex. It is skipped when flags have `0x0800`, the instance is augmented and flags lack `0x0001`.

- The sprite indices are a `.data` list (`0x10370a54`), read from sprite set 1. The 50-id list is also `.data`. Both can be read from the installed DLL at run time.
- Ex is never drawn twice: the added bit is an OR into the flags.
- Corroboration: the observed Opo-opo crown order "All, Rare, Ex" (`kuluu-next-ucg3.8`) fits Alt drawn left of the run.
- Width: the row reserves one slot for Ex when the sub-kind has bit `0x01` or `0x02`, even when only `0x01` is set. A sub-kind `0x01` item therefore leaves an empty slot. Source-only.
- Layout gate: a global setting (`[0x10457bd8]+0x8` in 2..3, with byte `+0x18` bit `0x80` clear) shifts the start left by 7 px per badge. Its meaning is unresolved.

The 50 item ids (decimal): 16607, 16735, 16793, 16892, 16952, 17207, 17275, 17451, 17456, 17507, 17509, 17527, 17589, 17616, 17654, 17699, 17742, 17743, 17744, 17773, 17793, 17815, 17827, 17933, 17944, 17956, 18003, 18005, 18034, 18052, 18053, 18097, 18120, 18144, 18146, 18217, 18378, 18426, 18443, 18492, 18589, 18590, 18592, 18719, 18720, 18753, 18754, 18851, 18944, 19102. The text path does not use this list.

## 9. Observed versus source-derived

| Claim | Status |
| --- | --- |
| Bronze Cap `(1,10) (9,15) (23,3)` reads `HP+11 MP+16 Accuracy+4` | Observed (zdd.56 trial); emulation reproduces it |
| Aug then Ex on that Bronze Cap | Observed; fits the rule when its sub-kind has bit `0x02`. The trial did not record extdata byte 1 |
| Alt left of Rare and Ex | Observed (Opo-opo crown, `kuluu-next-ucg3.8`); fits the rule |
| Rare, Ex, Tmp order | Observed (Dusty potion); fits the rule |
| Every other decode, order, budget, label and badge branch | Source-derived (static reading plus emulation) |

## 10. Kuluu comparison (commit `3c2cd0b0`)

| Topic | Reference | Kuluu |
| --- | --- | --- |
| Label source | DAT 55692 | Hand table, ids 1-42, 51-58, 62-66, from server SQL |
| Labels | `Rng. Acc.`, `Critical hit rate`, `Mag. Evasion` | `Rng.Acc.` and other server spellings |
| Order | Fixed stat order; same field summed | Word slot order; one text per word |
| Line breaks | 5-unit budget with `{0,0}` breaks | One line joined by spaces |
| Sub-kind accepted | Any without `0x80/0x10/0x20/0x08`; bit `0x40` = trial | Requires `0x01` or `0x02` and rejects `0xF8` bits; no trial line |
| Kind 3 | Augmented for badges; text via `0x101014b0` when sub-kind `0x80` | Not decoded |
| Aug art | Sprite 293 | "No client art is known" (owned mark or text) |
| Ex on augmented | Only when sub-kind bit `0x02` | Always |
| Aug exclusions | Gate ids, type 4/5, 50-id list, sub-kind `0x10` | None |
| Tmp and Alt | Tmp suppresses Alt; Alt left of the run | Order Rare, Alt, Aug, Ex, Tmp; Alt always drawn |

## 11. Paired re-trial cases still needed

Baseline profile, same character pair, item detail page 2 from Items and from Equipment. Record extdata bytes 0..11 with each capture. Badge cases E, G and H also serve `kuluu-next-zdd.116`.

| Case | Fixture extdata (byte 0, byte 1, words) | Expected text | Expected badges |
| --- | --- | --- | --- |
| A | Bronze Cap 12448: `02 03`, `(23,3) (9,15) (1,10)` | `HP+11 MP+16 Accuracy+4` | Aug, Ex |
| B | Bronze Cap: `02 03`, `(1,10) (1,5)` | `HP+17` | Aug, Ex |
| C | Bronze Cap: `02 03`, `(41,2) (39,3)` | `Critical hit rate +3%` / `Enmity+4` | Aug, Ex |
| D | Bronze Cap: `02 03`, `(27,4) (29,4)` | `Rng. Acc.+5` / `Rng. Atk.+5` | Aug, Ex |
| E | Bronze Cap: `02 01`, `(25,4) (31,4)` | `Attack+5 Evasion+5` | Aug only, Ex slot empty |
| F | Bronze Cap: `02 43`, `(1,10) (9,15) (23,3) (25,1)`, word 5 = 1234 | `HP+11 MP+16 Accuracy+4 Attack+2` / `[Trial 1234]` | Aug, Ex |
| G | Any id from the 50-id list with type 4/5: `02 03`, `(1,10)` | `HP+11` | No Aug; Ex only if the item's own flags have it |
| H | An Alt (`0x0010`) armour: `02 03`, `(1,10)` | `HP+11` | Alt left, then Aug, Ex |

Also capture the page 2 text colour (open question 4).

## 12. Open questions

1. Builders for sub-kind `0x80`, `0x10`, `0x20` and kind 3 are not decoded. Tracked by `kuluu-next-zdd.117`.
2. Mode 1 one-line summary use sites are not mapped here.
3. Meaning of item flags `0x0040`, `0x0800` and `0x0001` in the Alt condition.
4. Page 2 line colour: an earlier comment on the Bead reports pale yellow in the reference. The colour source was not traced.
5. Which global setting drives the 7 px badge shift.

## Appendix A. Single-word output for irregular ranges (item 12448)

`v` is the raw 5-bit value. `[Pet:]` and `[Avatar:]` are header tokens with value 1. Line break tokens are omitted. DAT text is shown without its trailing space. Rows are in emitted order.

| Id | Tokens: string id `DAT text` = value |
| --- | --- |
| 0x001 | 0x009 `HP%+d` = (v+1) |
| 0x002 | 0x009 `HP%+d` = v+33 |
| 0x003 | 0x009 `HP%+d` = v+65 |
| 0x004 | 0x009 `HP%+d` = v+97 |
| 0x005 | 0x009 `HP%+d` = -(v+1) |
| 0x006 | 0x009 `HP%+d` = -v-33 |
| 0x007 | 0x009 `HP%+d` = -v-65 |
| 0x008 | 0x009 `HP%+d` = -v-97 |
| 0x009 | 0x00a `MP%+d` = (v+1) |
| 0x00a | 0x00a `MP%+d` = v+33 |
| 0x00b | 0x00a `MP%+d` = v+65 |
| 0x00c | 0x00a `MP%+d` = v+97 |
| 0x00d | 0x00a `MP%+d` = -(v+1) |
| 0x00e | 0x00a `MP%+d` = -v-33 |
| 0x00f | 0x00a `MP%+d` = -v-65 |
| 0x010 | 0x00a `MP%+d` = -v-97 |
| 0x011 | 0x009 `HP%+d` = (v+1); 0x00a `MP%+d` = (v+1) |
| 0x012 | 0x009 `HP%+d` = v+33; 0x00a `MP%+d` = v+33 |
| 0x013 | 0x009 `HP%+d` = (v+1); 0x00a `MP%+d` = -(v+1) |
| 0x014 | 0x009 `HP%+d` = v+33; 0x00a `MP%+d` = -v-33 |
| 0x015 | 0x009 `HP%+d` = -(v+1); 0x00a `MP%+d` = (v+1) |
| 0x016 | 0x009 `HP%+d` = -v-33; 0x00a `MP%+d` = v+33 |
| 0x017 | 0x012 `Accuracy%+d` = (v+1) |
| 0x018 | 0x012 `Accuracy%+d` = -(v+1) |
| 0x019 | 0x013 `Attack%+d` = (v+1) |
| 0x01a | 0x013 `Attack%+d` = -(v+1) |
| 0x01b | 0x014 `Rng. Acc.%+d` = (v+1) |
| 0x01c | 0x014 `Rng. Acc.%+d` = -(v+1) |
| 0x01d | 0x015 `Rng. Atk.%+d` = (v+1) |
| 0x01e | 0x015 `Rng. Atk.%+d` = -(v+1) |
| 0x01f | 0x016 `Evasion%+d` = (v+1) |
| 0x020 | 0x016 `Evasion%+d` = -(v+1) |
| 0x021 | 0x017 `DEF%+d` = (v+1) |
| 0x022 | 0x017 `DEF%+d` = -(v+1) |
| 0x023 | 0x018 `Mag. Acc.%+d` = (v+1) |
| 0x024 | 0x018 `Mag. Acc.%+d` = -(v+1) |
| 0x025 | 0x019 `Mag. Evasion%+d` = (v+1) |
| 0x026 | 0x019 `Mag. Evasion%+d` = -(v+1) |
| 0x027 | 0x01d `Enmity%+d` = (v+1) |
| 0x028 | 0x01d `Enmity%+d` = -(v+1) |
| 0x029 | 0x01a `Critical hit rate %+d%%` = (v+1) |
| 0x02a | 0x01b `Enemy crit. hit rate %+d` = -(v+1) |
| 0x02b | 0x01c `"Charm"%+d` = (v+1) |
| 0x02c | 0x08e `"Store TP"%+d` = (v+1); 0x0c3 `"Subtle Blow"%+d` = (v+1) |
| 0x02d | 0x01e `DMG:%+d` = (v+1) |
| 0x02e | 0x01e `DMG:%+d` = -(v+1) |
| 0x02f | 0x01f `Delay:%+d%%` = (v+1) |
| 0x030 | 0x01f `Delay:%+d%%` = -(v+1) |
| 0x031 | 0x020 `Haste%+d%%` = (v+1) |
| 0x032 | 0x021 `"Slow"%+d` = (v+1) |
| 0x033 | 0x022 `HP recovered while healing %+d` = (v+1) |
| 0x034 | 0x023 `MP recovered while healing %+d` = (v+1) |
| 0x035 | 0x024 `Spell interruption rate down %d%%` = (v+1) |
| 0x036 | 0x025 `Phys. dmg. taken %+d%%` = -(v+1) |
| 0x037 | 0x026 `Magic dmg. taken %+d%%` = -(v+1) |
| 0x038 | 0x027 `Breath dmg. taken %+d%%` = -(v+1) |
| 0x039 | 0x028 `Magic crit. hit rate %+d` = (v+1) |
| 0x03a | 0x086 `"Mag. Def. Bns."%+d` = -(v+1) |
| 0x03b | 0x030 `Latent effect: "Regain"%+d` = 10*(v+1) |
| 0x03c | 0x031 `Latent effect: "Refresh"%+d` = (v+1) |
| 0x03d | 0x032 `Occ. inc. resist. to stat. ailments %+d` = (v+1) |
| 0x03e | 0x012 `Accuracy%+d` = v+33 |
| 0x03f | 0x014 `Rng. Acc.%+d` = v+33 |
| 0x040 | 0x018 `Mag. Acc.%+d` = v+33 |
| 0x041 | 0x013 `Attack%+d` = v+33 |
| 0x042 | 0x015 `Rng. Atk.%+d` = v+33 |
| 0x043 | 0x033 `All songs %+d` = (v+1) |
| 0x044 | 0x012 `Accuracy%+d` = (v+1); 0x013 `Attack%+d` = (v+1) |
| 0x045 | 0x014 `Rng. Acc.%+d` = (v+1); 0x015 `Rng. Atk.%+d` = (v+1) |
| 0x046 | 0x018 `Mag. Acc.%+d` = (v+1); 0x085 `"Mag. Atk. Bns."%+d` = (v+1) |
| 0x047 | 0x029 `Damage taken %+d%%` = -(v+1) |
| 0x048 | 0x500 `Exp. Point %+d%%` = (v+1) |
| 0x049 | 0x500 `Exp. Point %+d%%` = v+33 |
| 0x04a | 0x501 `Cap. Point %+d%%` = (v+1) |
| 0x04b | 0x501 `Cap. Point %+d%%` = v+33 |
| 0x04c | 0x01e `DMG:%+d` = v+33 |
| 0x04d | 0x01f `Delay:%+d%%` = -v-33 |
| 0x04e | 0x009 `HP%+d` = 2*(v+1) |
| 0x04f | 0x009 `HP%+d` = 3*(v+1) |
| 0x050 | 0x062 `Mag. Acc.%+d/Mag. Dmg.%+d` = (v+1) |
| 0x051 | 0x063 `Eva.%+d/Mag. Eva.%+d` = (v+1) |
| 0x052 | 0x00a `MP%+d` = 2*(v+1) |
| 0x053 | 0x00a `MP%+d` = 3*(v+1) |
| 0x060 | [Pet:]; 0x012 `Accuracy%+d` = (v+1); 0x014 `Rng. Acc.%+d` = (v+1) |
| 0x061 | [Pet:]; 0x013 `Attack%+d` = (v+1); 0x015 `Rng. Atk.%+d` = (v+1) |
| 0x062 | [Pet:]; 0x016 `Evasion%+d` = (v+1) |
| 0x063 | [Pet:]; 0x017 `DEF%+d` = (v+1) |
| 0x064 | [Pet:]; 0x018 `Mag. Acc.%+d` = (v+1) |
| 0x065 | [Pet:]; 0x085 `"Mag. Atk. Bns."%+d` = (v+1) |
| 0x066 | [Pet:]; 0x01a `Critical hit rate %+d%%` = (v+1) |
| 0x067 | [Pet:]; 0x01b `Enemy crit. hit rate %+d` = -(v+1) |
| 0x068 | [Pet:]; 0x01d `Enmity%+d` = (v+1) |
| 0x069 | [Pet:]; 0x01d `Enmity%+d` = -(v+1) |
| 0x06a | [Pet:]; 0x012 `Accuracy%+d` = (v+1); 0x014 `Rng. Acc.%+d` = (v+1) |
| 0x06b | [Pet:]; 0x013 `Attack%+d` = (v+1); 0x015 `Rng. Atk.%+d` = (v+1) |
| 0x06c | [Pet:]; 0x018 `Mag. Acc.%+d` = (v+1); 0x085 `"Mag. Atk. Bns."%+d` = (v+1) |
| 0x06d | [Pet:]; 0x08f `"Double Attack"%+d%%` = (v+1); 0x01a `Critical hit rate %+d%%` = (v+1) |
| 0x06e | [Pet:]; 0x089 `"Regen"%+d` = (v+1) |
| 0x06f | [Pet:]; 0x020 `Haste%+d%%` = (v+1) |
| 0x070 | [Pet:]; 0x029 `Damage taken %+d%%` = -(v+1) |
| 0x071 | [Pet:]; 0x014 `Rng. Acc.%+d` = (v+1) |
| 0x072 | [Pet:]; 0x015 `Rng. Atk.%+d` = (v+1) |
| 0x073 | [Pet:]; 0x08e `"Store TP"%+d` = (v+1) |
| 0x074 | [Pet:]; 0x0c3 `"Subtle Blow"%+d` = (v+1) |
| 0x075 | [Pet:]; 0x019 `Mag. Evasion%+d` = (v+1) |
| 0x076 | [Pet:]; 0x025 `Phys. dmg. taken %+d%%` = -(v+1) |
| 0x077 | [Pet:]; 0x086 `"Mag. Def. Bns."%+d` = (v+1) |
| 0x078 | [Avatar:]; 0x085 `"Mag. Atk. Bns."%+d` = (v+1) |
| 0x079 | [Pet:]; 0x034 `Breath %+d` = (v+1) |
| 0x07a | [Pet:]; 0x035 `TP Bonus %+d` = 20*(v+1) |
| 0x07b | [Pet:]; 0x08f `"Double Attack"%+d%%` = (v+1) |
| 0x07c | [Pet:]; 0x061 `Acc%+d/R.Acc%+d/Atk.%+d/R.Atk%+d` = (v+1) |
| 0x07d | [Pet:]; 0x062 `Mag. Acc.%+d/Mag. Dmg.%+d` = (v+1) |
| 0x07e | [Pet:]; 0x16a `Magic Damage%+d` = (v+1) |
| 0x07f | [Pet:]; 0x026 `Magic dmg. taken %+d%%` = -(v+1) |
| 0x200 | 0x00b `STR%+d` = (v+1) |
| 0x201 | 0x00c `DEX%+d` = (v+1) |
| 0x202 | 0x00d `VIT%+d` = (v+1) |
| 0x203 | 0x00e `AGI%+d` = (v+1) |
| 0x204 | 0x00f `INT%+d` = (v+1) |
| 0x205 | 0x010 `MND%+d` = (v+1) |
| 0x206 | 0x011 `CHR%+d` = (v+1) |
| 0x207 | 0x00b `STR%+d` = -(v+1) |
| 0x208 | 0x00c `DEX%+d` = -(v+1) |
| 0x209 | 0x00d `VIT%+d` = -(v+1) |
| 0x20a | 0x00e `AGI%+d` = -(v+1) |
| 0x20b | 0x00f `INT%+d` = -(v+1) |
| 0x20c | 0x010 `MND%+d` = -(v+1) |
| 0x20d | 0x011 `CHR%+d` = -(v+1) |
| 0x20e | 0x00b `STR%+d` = (v+1); 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = -(floor(v/2)+1) |
| 0x20f | 0x00b `STR%+d` = (v+1); 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x210 | 0x00b `STR%+d` = (v+1); 0x00d `VIT%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x211 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00c `DEX%+d` = (v+1); 0x00d `VIT%+d` = -(floor(v/2)+1) |
| 0x212 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00c `DEX%+d` = (v+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x213 | 0x00c `DEX%+d` = (v+1); 0x00d `VIT%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x214 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = (v+1) |
| 0x215 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = (v+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x216 | 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = (v+1); 0x00e `AGI%+d` = -(floor(v/2)+1) |
| 0x217 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = (v+1) |
| 0x218 | 0x00b `STR%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = (v+1) |
| 0x219 | 0x00c `DEX%+d` = -(floor(v/2)+1); 0x00d `VIT%+d` = -(floor(v/2)+1); 0x00e `AGI%+d` = (v+1) |
| 0x21a | 0x00e `AGI%+d` = (v+1); 0x00f `INT%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = -(floor(v/2)+1) |
| 0x21b | 0x00e `AGI%+d` = (v+1); 0x00f `INT%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x21c | 0x00e `AGI%+d` = (v+1); 0x010 `MND%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x21d | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x00f `INT%+d` = (v+1); 0x010 `MND%+d` = -(floor(v/2)+1) |
| 0x21e | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x00f `INT%+d` = (v+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x21f | 0x00f `INT%+d` = (v+1); 0x010 `MND%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x220 | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x00f `INT%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = (v+1) |
| 0x221 | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = (v+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x222 | 0x00f `INT%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = (v+1); 0x011 `CHR%+d` = -(floor(v/2)+1) |
| 0x223 | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x00f `INT%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = (v+1) |
| 0x224 | 0x00e `AGI%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = (v+1) |
| 0x225 | 0x00f `INT%+d` = -(floor(v/2)+1); 0x010 `MND%+d` = -(floor(v/2)+1); 0x011 `CHR%+d` = (v+1) |
| 0x226 | 0x00b `STR%+d` = (v+1); 0x00c `DEX%+d` = (v+1) |
| 0x227 | 0x00b `STR%+d` = (v+1); 0x00d `VIT%+d` = (v+1) |
| 0x228 | 0x00b `STR%+d` = (v+1); 0x00e `AGI%+d` = (v+1) |
| 0x229 | 0x00c `DEX%+d` = (v+1); 0x00e `AGI%+d` = (v+1) |
| 0x22a | 0x00f `INT%+d` = (v+1); 0x010 `MND%+d` = (v+1) |
| 0x22b | 0x010 `MND%+d` = (v+1); 0x011 `CHR%+d` = (v+1) |
| 0x22c | 0x00f `INT%+d` = (v+1); 0x010 `MND%+d` = (v+1); 0x011 `CHR%+d` = (v+1) |
| 0x22d | 0x00b `STR%+d` = (v+1); 0x011 `CHR%+d` = (v+1) |
| 0x22e | 0x00b `STR%+d` = (v+1); 0x00f `INT%+d` = (v+1) |
| 0x22f | 0x00b `STR%+d` = (v+1); 0x010 `MND%+d` = (v+1) |
| 0x280 | 0x091 `"Counter"%+d` = 2*(v+1) |
| 0x300 | 0x001 `{FIR}%+d` = (v+1) |
| 0x301 | 0x002 `{ICE}%+d` = (v+1) |
| 0x302 | 0x003 `{WND}%+d` = (v+1) |
| 0x303 | 0x004 `{ERT}%+d` = (v+1) |
| 0x304 | 0x005 `{LTG}%+d` = (v+1) |
| 0x305 | 0x006 `{WTR}%+d` = (v+1) |
| 0x306 | 0x007 `{LIT}%+d` = (v+1) |
| 0x307 | 0x008 `{DKN}%+d` = (v+1) |
| 0x308 | 0x001 `{FIR}%+d` = -(v+1) |
| 0x309 | 0x002 `{ICE}%+d` = -(v+1) |
| 0x30a | 0x003 `{WND}%+d` = -(v+1) |
| 0x30b | 0x004 `{ERT}%+d` = -(v+1) |
| 0x30c | 0x005 `{LTG}%+d` = -(v+1) |
| 0x30d | 0x006 `{WTR}%+d` = -(v+1) |
| 0x30e | 0x007 `{LIT}%+d` = -(v+1) |
| 0x30f | 0x008 `{DKN}%+d` = -(v+1) |
| 0x310 | 0x001 `{FIR}%+d` = (v+1); 0x006 `{WTR}%+d` = -(v+1) |
| 0x311 | 0x001 `{FIR}%+d` = -(v+1); 0x002 `{ICE}%+d` = (v+1) |
| 0x312 | 0x002 `{ICE}%+d` = -(v+1); 0x003 `{WND}%+d` = (v+1) |
| 0x313 | 0x003 `{WND}%+d` = -(v+1); 0x004 `{ERT}%+d` = (v+1) |
| 0x314 | 0x004 `{ERT}%+d` = -(v+1); 0x005 `{LTG}%+d` = (v+1) |
| 0x315 | 0x005 `{LTG}%+d` = -(v+1); 0x006 `{WTR}%+d` = (v+1) |
| 0x316 | 0x007 `{LIT}%+d` = (v+1); 0x008 `{DKN}%+d` = -(v+1) |
| 0x317 | 0x007 `{LIT}%+d` = -(v+1); 0x008 `{DKN}%+d` = (v+1) |
| 0x318 | 0x001 `{FIR}%+d` = (v+1); 0x003 `{WND}%+d` = (v+1); 0x005 `{LTG}%+d` = (v+1); 0x007 `{LIT}%+d` = (v+1) |
| 0x319 | 0x002 `{ICE}%+d` = (v+1); 0x004 `{ERT}%+d` = (v+1); 0x006 `{WTR}%+d` = (v+1); 0x008 `{DKN}%+d` = (v+1) |
| 0x31a | 0x001 `{FIR}%+d` = (v+1); 0x002 `{ICE}%+d` = -(v+1); 0x003 `{WND}%+d` = (v+1); 0x004 `{ERT}%+d` = -(v+1); 0x005 `{LTG}%+d` = (v+1); 0x006 `{WTR}%+d` = -(v+1); 0x007 `{LIT}%+d` = (v+1); 0x008 `{DKN}%+d` = -(v+1) |
| 0x31b | 0x001 `{FIR}%+d` = -(v+1); 0x002 `{ICE}%+d` = (v+1); 0x003 `{WND}%+d` = -(v+1); 0x004 `{ERT}%+d` = (v+1); 0x005 `{LTG}%+d` = -(v+1); 0x006 `{WTR}%+d` = (v+1); 0x007 `{LIT}%+d` = -(v+1); 0x008 `{DKN}%+d` = (v+1) |
| 0x31c | 0x001 `{FIR}%+d` = (v+1); 0x002 `{ICE}%+d` = (v+1); 0x003 `{WND}%+d` = (v+1); 0x004 `{ERT}%+d` = (v+1); 0x005 `{LTG}%+d` = (v+1); 0x006 `{WTR}%+d` = (v+1); 0x007 `{LIT}%+d` = (v+1); 0x008 `{DKN}%+d` = (v+1) |
| 0x31d | 0x001 `{FIR}%+d` = -(v+1); 0x002 `{ICE}%+d` = -(v+1); 0x003 `{WND}%+d` = -(v+1); 0x004 `{ERT}%+d` = -(v+1); 0x005 `{LTG}%+d` = -(v+1); 0x006 `{WTR}%+d` = -(v+1); 0x007 `{LIT}%+d` = -(v+1); 0x008 `{DKN}%+d` = -(v+1) |
| 0x480 | 0x017 `DEF%+d` = 10*(v+1) |
| 0x481 | 0x016 `Evasion%+d` = 3*(v+1) |
| 0x482 | 0x019 `Mag. Evasion%+d` = 3*(v+1) |
| 0x483 | 0x025 `Phys. dmg. taken %+d%%` = -2*(v+1) |
| 0x484 | 0x026 `Magic dmg. taken %+d%%` = -2*(v+1) |
| 0x485 | 0x024 `Spell interruption rate down %d%%` = 2*(v+1) |
| 0x486 | 0x032 `Occ. inc. resist. to stat. ailments %+d` = 2*(v+1) |
| 0x4de | [Pet:]; 0x025 `Phys. dmg. taken %+d%%` = -2*(v+1) |
| 0x4df | [Pet:]; 0x026 `Magic dmg. taken %+d%%` = -2*(v+1) |
| 0x700 | [Pet:]; 0x00b `STR%+d` = (v+1) |
| 0x701 | [Pet:]; 0x00c `DEX%+d` = (v+1) |
| 0x702 | [Pet:]; 0x00d `VIT%+d` = (v+1) |
| 0x703 | [Pet:]; 0x00e `AGI%+d` = (v+1) |
| 0x704 | [Pet:]; 0x00f `INT%+d` = (v+1) |
| 0x705 | [Pet:]; 0x010 `MND%+d` = (v+1) |
| 0x706 | [Pet:]; 0x011 `CHR%+d` = (v+1) |
| 0x707 | [Pet:]; 0x00b `STR%+d` = -(v+1) |
| 0x708 | [Pet:]; 0x00c `DEX%+d` = -(v+1) |
| 0x709 | [Pet:]; 0x00d `VIT%+d` = -(v+1) |
| 0x70a | [Pet:]; 0x00e `AGI%+d` = -(v+1) |
| 0x70b | [Pet:]; 0x00f `INT%+d` = -(v+1) |
| 0x70c | [Pet:]; 0x010 `MND%+d` = -(v+1) |
| 0x70d | [Pet:]; 0x011 `CHR%+d` = -(v+1) |
| 0x70e | [Pet:]; 0x00b `STR%+d` = (v+1); 0x00c `DEX%+d` = (v+1); 0x00d `VIT%+d` = (v+1) |
| 0x70f | [Pet:] |
| 0x710 | [Pet:] |
| 0x711 | [Pet:] |
| 0x712 | [Pet:] |
| 0x713 | [Pet:] |
| 0x714 | [Pet:] |
| 0x715 | [Pet:] |
| 0x716 | [Pet:] |
| 0x717 | [Pet:] |
| 0x718 | [Pet:] |
| 0x719 | [Pet:] |
| 0x71a | [Pet:] |
| 0x71b | [Pet:] |
| 0x71c | [Pet:] |
| 0x71d | [Pet:] |
| 0x71e | [Pet:] |
| 0x71f | [Pet:] |
