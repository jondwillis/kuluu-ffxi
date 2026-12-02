# Unfinished Escutcheon display: static reference research

## Provenance

- Bead: `kuluu-next-f6s0.29.10` (held by another session; this record is linked from a comment only).
- Census gap: "Unfinished Escutcheon: Craftsmanship detail, bonus objectives and progress".
- Actor: `survey-e1c4-yo`. Date: 2026-12-02. Host: Mac mini. Method: static reading only; no client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`) for jump tables and literal format strings.
- Recomp read: `generated/all/funcs_017.c` and `funcs_022.c`.
- DATs read from `build/game-installs/30261102_0` (installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`):
  - `ROM/220/58.DAT`, file id 55692, SHA-256 `c884b6fa3b1fad9dedf907ee07621cd0b92321694bbedaa7102a19e632b71236`.
  - `ROM/187/69.DAT`, file id 55688, SHA-256 `ff1870bc308c941c3f7b4a84e614bc651d1300959a9cf2cebf16a5614be04377`.
  - File ids come from the install's `FTABLE.DAT`/`VTABLE.DAT` (ROM volume 1).
- Kuluu files read at commit `021f0969`: `ffxi-proto/src/decode/inventory.rs`, `kuluu-session/src/session/mod.rs`, `kuluu-render/src/hud/item_screen.rs`, `kuluu-render/src/hud/item_detail.rs`, `ffxi-vocab/src/augments.rs`.
- Prior evidence reused: the 2026-11-24 `survey-portal` live reference observation on the Bead (local untracked artifacts under `artifacts/escutcheon-survey-portal/`; the Bead comment holds the durable summary). It recorded three extdata samples and the displayed pages. This record explains those observations from the binary and predicts untested states.
- Addresses are provenance only. The rules below are our own description. No recomp code is copied.
- The extdata layout and the DAT entries are interoperability contracts and are given exactly.

Guest functions and data:

| Address | Role |
| --- | --- |
| `0x1013eb90` | Item detail window build; calls the extdata builder for item sources 2 and 3 |
| `0x1013c4c0` | Packs a 20-byte work record: extdata bytes 0..11, item id at +0xc, context words at +0xe..+0x13 |
| `0x100ff290` | Extdata detail dispatcher; zeroes the 0x168-byte detail record, then selects a builder by extdata kind |
| `0x10101bf0` | Escutcheon builder (extdata kind 2, sub-kind bit 0x08) |
| `0x10101b50` | Escutcheon synthesis-rate penalty by stage (jump table `0x10101bd8`) |
| `0x100ffa70` | Appends one `{string id, value}` token to the detail record, with a 5-unit line budget |
| `0x100ffad0` | Appends a line break token `{0, 0}` when the current line is not empty |
| `0x1013c680` | Renders the detail record; mode 0 is the token text, mode 1 is the one-line summary |
| `0x1013c410` | Formats one token from the augment string table and appends it |
| `0x101c9a20` | Cached `d_msg` string lookup by entry index |
| `0x1013cda8` | Jump table: stage to Craftsmanship denominator |
| `0x10370e0c` | Literal fallback format `%d.%d` (used only if string 61 is missing) |

## 1. Extdata layout (24 bytes, interoperability contract)

Offsets are zero-based in the item's 24-byte extdata. In packet 0x020 (item attribute) the extdata follows the lock byte (body bytes 13..36).

| Offset | Size | Field | Reference use |
| --- | --- | --- | --- |
| 0 | u8 | Extdata kind | Must be `0x02` for this path |
| 1 | u8 | Sub-kind flags | Bits `0x80`, `0x10`, `0x20` must be clear; bit `0x08` selects the Escutcheon builder. Observed value `0x0b`. Bits `0x01`, `0x02`, `0x04` are not read on this path |
| 2..3 | 2 bytes | Not read | Observed `00 00` |
| 4 | u8 | Status | `0` hides all Escutcheon detail. Any nonzero value enables it. Observed `0x01` |
| 5 | u8 | Bonus objective | `0` = none. `n` selects string 1949+n of `ROM/220/58.DAT` |
| 6..7 | u16 LE | Craftsmanship raw points | Summary percentage and stage 1/2 penalty |
| 8..11 | u32 LE | Stage and penalty word | Bits 0..3 = stage (1 Aspis, 2 Ecu, 3 Scutum, 4 Shield). Bits 4..19 = stage 3 rate field. `stage = 0` hides all Escutcheon detail |
| 12..23 | 12 bytes | Not read by the detail path | The work record copies only bytes 0..11 |

Additional dispatch gates:

- The extdata detail path runs only for item ids `>= 0x2800`. Escutcheon shields (for example Joiner's Aspis 26423) qualify.
- The dispatcher tests sub-kind bits in this order: `0x80`, `0x10`, `0x20`, `0x08`. The first set bit wins. Otherwise the standard augment builder runs.

Observed samples (from the 2026-11-24 reference survey):

| State | Extdata hex |
| --- | --- |
| Stage 1, 2500, objective 2 | `020b00000102c40901000000000000000000000000000000` |
| Stage 1, 2500, objective 0 | `020b00000100c40901000000000000000000000000000000` |
| Stage 1, 2600, objective 2 | `020b00000102280a01000000000000000000000000000000` |
| Ordinary Lauan Shield | 24 zero bytes |

## 2. Display rules

### 2.1 Gating

1. If extdata byte 4 is 0, or the stage nibble is 0, the builder returns no tokens and no summary. The item shows an ordinary detail.
2. Otherwise the builder stores the raw Craftsmanship and the stage in the detail record, and emits tokens as below.

### 2.2 Summary line (page 1)

- Text: `ROM/187/69.DAT` entry 61, `Craftsmanship: %d.%02d%%`.
- Denominator by stage: 1 → 3000, 2 → 5000, 3 → 10000, 4 → 30000, any other nonzero stage → 9999.
- Hundredths = `raw * 10000 / denominator`, integer division (truncation), then capped at 10000.
- Arguments: `hundredths / 100` and `hundredths % 100`. The fraction is zero-padded to two digits.
- Examples: stage 1, 2500 → `Craftsmanship: 83.33%`. Stage 1, 2600 → `86.66%`. Stage 1, 3050 → `100.00%`.
- The summary appears whenever gating passes, even if the token list is empty.
- The 2026-11-24 observation showed it on page 1 after `DEF:1` and `Lv.1 All Jobs`, with a down arrow. The arrow rule is in open question 2.

### 2.3 Token text (page 2)

The builder emits tokens in this order. Each token is a `ROM/220/58.DAT` entry formatted with one integer.

1. Synthesis-rate penalty. Penalty `p` depends on the stage:
   - Stage 1: `p = 30 - raw / 100` (integer division).
   - Stage 2: `p = min(raw / 300, 15)`.
   - Stage 3: let `x` = bits 4..19 of bytes 8..11. If `x >= 128`, `p = 0`. Otherwise `p = min((128 - x) / 3, 30)`.
   - Stage 4: `p = 0`.
   - Other nonzero stage: `p = 100`.
   - If `p > 0`, emit entry 1998 `Synthesis success rate %+d` with value `-p`. The text reads, for example, `Synthesis success rate -5`. If `p <= 0`, emit nothing.
2. If the objective byte is nonzero:
   - Emit a line break if the current line already has a token.
   - Emit entry 1949 `For craftsmanship upgrade:`.
   - Emit a line break.
   - Emit entry `1949 + objective`.

A line break token is `{0, 0}`. It renders entry 0 of `ROM/220/58.DAT`, a single newline. The 5-unit line budget lets short augment tokens share a line. Every Escutcheon token costs one unit, so the explicit breaks put each Escutcheon text on its own line.

Resulting page 2 text shapes:

| Penalty | Objective | Page 2 lines |
| --- | --- | --- |
| yes | yes | `Synthesis success rate -p` / `For craftsmanship upgrade:` / objective text |
| yes | no | `Synthesis success rate -p` |
| no | yes | `For craftsmanship upgrade:` / objective text |
| no | no | no tokens |

### 2.4 Objective strings (`ROM/220/58.DAT`, file id 55692)

| Objective | Entry | Text |
| --- | --- | --- |
| heading | 1949 | `For craftsmanship upgrade:` |
| 1 | 1950 | `Perform a synthesis` |
| 2 | 1951 | `Craft between 6:00 and 17:59` |
| 3 | 1952 | `Craft between 18:00 and 5:59` |
| 4 | 1953 | `Craft Recruit/Initiate recipes` |
| 5 | 1954 | `Craft Novice/Apprentice recipes` |
| 6 | 1955 | `Craft Journeyman/Craftsman recipes` |
| 7 | 1956 | `Craft Artisan/Adept recipes` |
| 8 | 1957 | `Craft Veteran recipes` |
| 9 | 1958 | `Craft Expert and higher recipes` |
| 10..17 | 1959..1966 | `Craft w/fire crystals`, `ice`, `wind`, `earth`, `lightning`, `water`, `light`, `dark` (each `Craft w/<element> crystals`) |
| 18..25 | 1967..1974 | `Craft on Firesday`, `Iceday`, `Windsday`, `Earthday`, `Lightningday`, `Watersday`, `Lightsday`, `Darksday` (each `Craft on <day>`) |
| 26 | 1975 | `Use 3+ materials` |
| 27 | 1976 | `Use 5+ materials` |
| 28 | 1977 | `Use 7+ materials` |
| penalty | 1998 | `Synthesis success rate %+d` |
| line break | 0 | newline |

The client does not range-check the objective byte. Objective 29..48 selects entries 1978..1997. Those hold placeholder text equal to the entry number plus one (for example `1979`). Larger values select unrelated augment strings.

### 2.5 Bonus objectives

- The client shows one objective at most. It is a static label chosen by the byte. The client does not evaluate it.
- The client does not show whether the objective is met, the clock, or the weekday. The server decides qualification.

### 2.6 Updates and packets

- The builder reads only the selected item's stored extdata. No Escutcheon-specific packet or opcode was found. The prior triage `survey-e1c4-wp` reached the same conclusion.
- An in-place extdata change reached the reference as a fresh 0x020 for the same slot and id. Reopening the detail showed the new value (2600 → `86.66%`).
- The detail is rebuilt from the record on each detail build. No cached Craftsmanship state outlives the item.
- Three detail-window paths call the same dispatcher (call sites `0x1013c558`, `0x1013c608`, `0x1013c66c`). Item source 3 uses `0x1013c4c0`, source 2 uses `0x1013c570`. Their mapping to inventory, bazaar, check or trade views is unresolved.

## 3. Open questions

1. Which detail sources reach the dispatcher. Map item sources 2 and 3 of `0x1013eb90` and the third call site to concrete windows (own inventory, bazaar, check, trade, delivery).
2. Page arrow rule. Confirm that the down arrow and page 2 appear only when the token text is nonempty. Stage 4 with objective 0 is the test case.
3. Page 2 header. Kuluu's augment page keeps the first equipment header row (Bronze Cap `[Head]All Races`). Confirm whether the Escutcheon page 2 keeps a header row too. The survey listed only the three token lines.
4. Summary placement. Confirm the summary line position relative to `DEF`, the job line and the description, from a stored or new frame.
5. Other packet carriers. Only 0x020 is observed. Check whether bazaar, check and trade item packets carry the same 24 bytes into this builder.
6. Status values. LSB comments mention status values 3, 4 and 8. The client only tests for nonzero. Confirm no other client consumer reads byte 4.
7. File id provenance. The entries were matched by content scan and by recomp string indices. The constructor-side file id of the two string tables was not traced. A language-relative id table near `0x101b90d5` (base `0xd982`) is the likely route.
8. Natural progress. Retail synthesis updates of the stored fields are not observed. The LSB image has no synthesis-side Escutcheon code.

## 4. Kuluu comparison

Current Kuluu (`021f0969`):

- `ItemAttr` keeps the 24 raw bytes. The session projects charge info, standard augments and furnishing placement. Nothing reads the Escutcheon fields.
- `AugmentExtdata::decode` rejects sub-kind `0x0b` because bit `0x08` is in its other-layout mask. Kuluu therefore shows no wrong augment text for an Escutcheon. It also shows no Escutcheon text.
- `item_screen.rs` turns to page 2 only when a standard augment line exists. An Escutcheon has no continuation arrow and no page 2.
- Kuluu does not read `ROM/187/69.DAT` or `ROM/220/58.DAT`. Standard augment text comes from a hard-coded table in `ffxi-vocab/src/augments.rs`.
- The 2026-11-29 exploratory capture (unqualified dirty-tree binary) matches this reading: `DEF:1`, `Lv.1 All Jobs`, no Craftsmanship line, and no page turn.

| Row | Reference | Kuluu | Suggested status | Reason class |
| --- | --- | --- | --- | --- |
| Craftsmanship summary on page 1 | `Craftsmanship: 83.33%` for stage 1/2500 | absent | different (confirm with a source-qualified pair) | `needs-fix` |
| Page 2 penalty line | `Synthesis success rate -5` | absent | different | `needs-fix` |
| Page 2 objective heading and text | `For craftsmanship upgrade:` / `Craft between 6:00 and 17:59` | absent | different | `needs-fix` |
| Continuation arrow and page turn for an Escutcheon | arrow shown, minus turns, minus returns | no arrow, no turn | different | `needs-fix` |
| In-place update after a new 0x020 | value refreshes on reopen | no consumer | different | `needs-fix` |
| Ordinary shield detail | no extra rows, no arrow | no extra rows, no arrow | matched candidate; needs a paired trial | none until paired |
| Status 0 or stage 0 gating | ordinary detail | ordinary detail (by absence) | matched candidate for the wrong reason; re-check after the fix | none until paired |

Implementation direction for the owner Bead (not done here):

- Decode the Escutcheon fields as a typed value next to `AugmentExtdata` in `ffxi-proto`, gated exactly as in section 1.
- Project it through the existing `InventoryUpdate` path, and refresh it on each 0x020.
- Read the summary format from `ROM/187/69.DAT` entry 61 and token text from `ROM/220/58.DAT` through a DAT adapter. Do not hard-code the English text.
- Reuse `ItemDetailPage` for the page-2 lifecycle. A nonempty token list enables the continuation.
- Keep the charged-item and standard augment branches unchanged.

## 5. Staged live scenarios

Staging is fixture setup, not behavioral authority. Use leased trial accounts on the lock server and restore exact inventory bytes after each run.

Two staging routes:

- GM `!exec` with LSB item exdata (used on 2026-11-24): `local i=player:addItem({id=26423,quantity=1}) i:setExData({status=1,bonusObjective=2,craftsmanship=2500,stage=1})`. Re-zone or reopen the inventory, then read the published 0x020 bytes. LSB field packing for bits 4..19 of bytes 8..11 is not verified from source.
- Exact bytes through the database: with the character offline, set `char_inventory.extra` for the owned slot to the hex below, then log in. Use this route for the stage 3 rate field and for out-of-range values.

Always record the published 0x020 extdata before opening the detail. Compare both clients on the same bytes.

| # | Purpose | Item id | Extdata hex | Expected reference page 1 | Expected reference page 2 |
| --- | --- | --- | --- | --- | --- |
| S1 | Observed baseline | 26423 | `020b00000102c40901000000000000000000000000000000` | `Craftsmanship: 83.33%` | `Synthesis success rate -5` / heading / `Craft between 6:00 and 17:59` |
| S2 | Objective omitted | 26423 | `020b00000100c40901000000000000000000000000000000` | `83.33%` | `Synthesis success rate -5` only |
| S3 | In-place update | 26423 | S1, then `020b00000102280a01000000000000000000000000000000` | `86.66%` after the new 0x020 | `Synthesis success rate -4` / heading / `Craft between 6:00 and 17:59` |
| S4 | Zero progress, objective 1 | 26423 | `020b00000101000001000000000000000000000000000000` | `0.00%` | `Synthesis success rate -30` / heading / `Perform a synthesis` |
| S5 | Cap and no penalty, no objective | 26423 | `020b00000100fa0b01000000000000000000000000000000` (3066) | `100.00%` | none; expect no arrow |
| S6 | No penalty, objective only | 26423 | `020b00000102b80b01000000000000000000000000000000` (3000) | `100.00%` | heading / `Craft between 6:00 and 17:59`, with no leading blank line |
| S7 | Stage 2 | an Ecu-stage shield id | `020b0000010ac40902000000000000000000000000000000` | `50.00%` | `Synthesis success rate -8` / heading / `Craft w/fire crystals` |
| S8 | Stage 2 penalty cap | Ecu-stage id | `020b00000100881302000000000000000000000000000000` (5000) | `100.00%` | `Synthesis success rate -15` |
| S9 | Stage 3 rate field x=98 | Scutum-stage id | `020b0000011cd20423060000000000000000000000000000` (1234) | `12.34%` | `Synthesis success rate -10` / heading / `Use 7+ materials` |
| S10 | Stage 3 rate field x=0 | Scutum-stage id | `020b00000100d20403000000000000000000000000000000` | `12.34%` | `Synthesis success rate -30` |
| S11 | Stage 4, no tokens | Shield-stage id | `020b00000100983a04000000000000000000000000000000` (15000) | `50.00%` | none; expect no arrow (open question 2) |
| S12 | Status 0 | 26423 | `020b00000002c40901000000000000000000000000000000` | ordinary detail | none |
| S13 | Stage 0 | 26423 | `020b00000102c40900000000000000000000000000000000` | ordinary detail | none |
| S14 | Out-of-range objective 29 | 26423 | `020b0000011dc40901000000000000000000000000000000` | `83.33%` | `Synthesis success rate -5` / heading / `1979` |
| S15 | Ordinary shield control | 12289 | 24 zero bytes | ordinary detail | none |

Notes:

- Stage-2/3/4 item ids are not identified in this record. Pick the matching shield ids from the item DAT before staging, or keep 26423 and change only the stage nibble. The client reads the stage from extdata, not from the item id.
- S7 to S11 on item 26423 test the client rules. Matching ids test the full fixture.
- Day and night objectives are labels only. Vana'diel time does not change the client text.
- Run S12 to S15 to show that Kuluu suppresses Escutcheon rows by the same gates after a fix.
