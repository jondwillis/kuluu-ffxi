# UI quad blend and flip bytes (kind 0x31) and zone string DAT resolver: static research

Census gaps: "UI quad with a non-default TexCoordFlags or BlendFactor (kind 0x31)" (owner `kuluu-next-dwfc.9`) and "Zone string DAT resolver (zone + 6420 and + 85335)" (owner `kuluu-next-dwfc.5`).
New Beads: `kuluu-next-dwfc.9.1` (UI blend tuples), `kuluu-next-dwfc.5.15` (string and event DAT bands, EventNum2 rule).
Author: survey-485f-h79, 2026-12-02. Static research only. No client launch, no live trial.

## Identity

- Host MacBookPro. Kuluu `main` at `f1355dda`.
- Reference pin `reference/xi-on-anything` at `4cb22de`. Game `30261102_0`.
- `FFXiMain.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Generated tree `build/reference-november/generated/all/`. Unpacked image `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`.
- Game data: `build/game-installs/30261102_0` (VTABLE/FTABLE file id e maps to `ROM{n}/(e>>7)/(e&0x7F).DAT`).
- Generated C and the unpacked image were read as evidence. No code was copied into Kuluu. VAs are locators in this build only.
- Scripts and outputs (not in Git): `artifacts/survey-485f/h79/` — `scan_ui_quads.py` → `ui_quads.json`, `zone_string_compare.py` → `zone_string_compare.json`, `f_10120790.asm` (handler listing).

## Gap A: kind 0x31 TexCoordFlags and BlendFactor

### Data layout

- Kind 0x31 chunks hold UI element groups of 61-byte components.
- Byte 24 is the flip mode (TexCoordFlags). Byte 41 is blend enable. Bytes 42, 43 and 44 are selectors a, b and c.
- Selector values are 0 Texture, 1 Frame, 2 Zero. The reference's own debug strings use these names, for example "Cell[Zero][Texture][Texture]" (`0x1036D388`).
- The reference object stores the component at object +4. So flip is `[obj+0x1C]` and enable, a, b, c are `[obj+0x2D..0x30]`.

### Reference behaviour

- UV setup `0x1011FB60` tests only bit 0 (swap u) and bit 1 (swap v) of `[obj+0x1C]`.
- Blend handler `0x10120790`. Main caller `0x1011FDF6` pushes `[esi+0x30]`, `[esi+0x2F]`, `[esi+0x2E]`, `[esi+0x2D]`. Other callers: `0x1012016E`, `0x1012018C`, `0x101203B4`, `0x101206F9`, `0x1012077C`.
- D3D8 `SetRenderState` is device vtable +0xC8. States: 0x13 SRCBLEND, 0x14 DESTBLEND, 0x1B ALPHABLENDENABLE, 0xAB BLENDOP.
- Entry: enable 0 sets ALPHABLENDENABLE 0, so the quad draws opaque whatever a, b and c hold. Enable 1 sets ALPHABLENDENABLE 1, and BLENDOP ADD when capability byte `[[0x1045781C]+0x913]` is set.
- Exit `0x10120DE2` resets ALPHABLENDENABLE 0 and BLENDOP ADD.
- Without the `+0x913` capability the handler uses multi-pass fallbacks (device vtable +0xFC/+0xF4). This report covers the capable path only.
- The handler does not touch alpha test.

Switch on (a, b, c), capable path:

| a | b | c=0 | c=1 | c=2 |
|---|---|---|---|---|
| 0 | 0 | debug print `0x1036D274` | print `0x1036D298` | print `0x1036D2B8` |
| 0 | 1 | ONE / SRCALPHA, SUBTRACT | SRCALPHA / INVSRCALPHA (alpha over) | print `0x1036D2D8` |
| 0 | 2 | blend off, opaque (`0x10120CE3`) | SRCALPHA / ONE (additive) | SRCALPHA / ZERO (S·As replace) |
| 1 | 0 | INVSRCALPHA / SRCALPHA | SRCALPHA / ONE, REVSUBTRACT | print |
| 1 | 1 | opaque | print | print |
| 1 | 2 | ONE / SRCALPHA | DESTCOLOR / SRCALPHA | ZERO / SRCALPHA |
| 2 | 0 | print `0x1036D388`, no factors written | SRCALPHA / ONE, REVSUBTRACT | print `0x1036D3A8`, no factors written |
| 2 | 1 | ONE / SRCALPHA, SUBTRACT | ZERO / INVSRCALPHA | print |
| 2 | 2 | print | print | print |

"No factors written" leaves SRCBLEND and DESTBLEND from the previous draw in force.

### Shipped data

`scan_ui_quads.py` parsed 138755 components in 1667 groups across 1428 UI DATs. `ROM3/0/99.DAT` is truncated and did not parse.

| (enable,a,b,c) | Count | Reference | Kuluu `catalogue_blend` | Kuluu atlas |
|---|---|---|---|---|
| (1,0,2,1) | 60249 | additive | SourceAlphaAdditive | additive |
| (1,0,1,1) | 40831 | alpha over | SourceAlphaOver | alpha over |
| (1,2,0,1) | 33027 | reverse subtract | SourceAlphaReverseSubtract | alpha over (differs) |
| (1,0,2,2) | 2145 | S·As replace | UnsupportedMaterial | additive (differs) |
| (0,0,2,1) | 2058 | opaque | Opaque | alpha over (differs) |
| (0,0,1,1) | 180 | opaque | UnsupportedMaterial | alpha over (differs) |
| (0,0,2,2) | 141 | opaque | UnsupportedMaterial | alpha over (differs) |
| (1,1,0,1) | 52 | reverse subtract | SourceAlphaReverseSubtract | alpha over (differs) |
| (1,2,0,0) | 24 | inherited factors, debug print | UnsupportedMaterial | alpha over (undecided) |
| (1,0,2,0) | 24 | opaque | UnsupportedMaterial | additive (differs) |
| (0,1,2,2) | 18 | opaque | UnsupportedMaterial | alpha over (differs) |
| (1,2,0,2) | 6 | inherited factors, debug print | UnsupportedMaterial | alpha over (undecided) |

Flip values: 0 ×136897, 1 ×954, 3 ×622, 2 ×282. No value is above 3. Examples: `prvdunge` flip 3 (×369); `keytops3`, `netmeter`, `key1topu`, `windowps` flip 1; `anc_*` arrows.

Where the non-default tuples occur:

- (1,2,0,0) and (1,0,2,0): only `lobbyps2` (file 79) and `lobbywin` (file 39541), 12 each.
- (1,2,0,2): `windowps` in file 78 (×6).
- (1,0,2,2): `dg_font`, `magico2w` (file 39560, ×88), `magiconw`, `magicon`, `keytops3` (126), `framesus`, `frames`, `fep`, `key1top`, `key1topu`, `lobby`, menumap `m_*` groups, `cntguide`, `eventmap`, `ex*_data`.
- (0,0,1,1) in file 39542: `fontshp` 140/141; `keytops3` 64–67, 525, 526, 549, 550; `windowps` 488, 492–499, 562–569, 687–690.
- (0,1,2,2) in file 39542: `keytops3` 0, 49, 50. (1,1,0,1) in file 39542: `keytops3` 164, `windowps` 137, 168.

Elements Kuluu consumes from file 39542 (`ROM/119/51.DAT`):

- `keytops3` 174 (gil coin): (0,0,2,1), opaque.
- `windowps` 212 (target panel): components 0–3 and 12–13 are (1,0,2,1), with flips 0/1/3/2 on 0–3; components 4–11 are (0,0,2,1).
- `windowps` 38: components 0–1 are (0,0,2,1); component 2 is (1,0,2,1).
- `framesus` 58: components 1–3 are (1,2,0,1).
- `windowps` 68/69/144/145/462/463: mixtures of (1,0,2,1) and (1,2,0,1).
- `windowps` 97, 294/295/296/842, `keytops3` 51, `framesus` 185: (1,0,2,1). `framesus` 6, `fontshp` 5: (1,0,1,1).

### Kuluu comparison

- `ffxi-dat/src/ui_element.rs` keeps every byte. `BlendFactor::from_raw` rejects selector values above 2 and fails the group. No shipped component has such a value.
- Flip handling matches the data: 1 horizontal, 2 vertical, 3 both, and no other value ships.
- `kuluu-render/src/ui_element_atlas.rs` (~316) draws additive when enable is set and byte 43 is Zero, else alpha over. This differs for 8 of 12 shipped tuples, and 2 more are undecided (table above).
- `kuluu-render/src/catalogue_art.rs` `catalogue_blend` (~544) accepts four tuples and rejects seven shipped ones.
- `kuluu-render/src/byte_space_ui.rs` already has Opaque, SourceAlphaReverseSubtract and SourceAlphaReplace blends. The missing work is the decoder and its use in both paths.

### Unresolved

- Alpha test for blend-disabled quads. Opaque draw without alpha test would show the transparent texels of the gil coin. The alpha-test state source was not traced.
- Inherited-factor tuples (1,2,0,0) and (1,2,0,2) depend on the previous draw. They need a lobby trial.
- The non-capable multi-pass path (`+0x913` clear) was not decoded.

## Gap B: zone string DAT resolver

### Reference resolver

- EventMess loader `0x100AE1E0` stores the requested id at `[0x10489888]` and picks a slot:
  - id ≥ 2000 (0x7D0): slot 0x6D, index id − 2000.
  - id ≥ 1000 (0x3E8): slot 0x6C, index id − 1000.
  - id ≥ 256: slot 0x6E, index id − 256.
  - otherwise slot 0x6B, index id.
- Slots are read through `0x1025CB90`. It skips the load when `[0x10489038]` equals the file id. Loads go through `0x101C60C0` / `0x101C5DF0`. A failure prints `0x1035E054` "ERROR!:EventMess file ga nee! [%d]".
- `0x1025CB90` reads the language from `[[0x10457BD8]+8]`. When bit 7 of `[+0x18]` is set, languages 2 and 3 map to 1. `0x1025CB20` sets `[0x1066A61C]` to the table:
  - language 0: `0x1038BBD0` (JP bases 6120, 57913, 68211, 85291).
  - language 1: `0x1038B610` (EN: 6B 6420, 6C 57945, 6D 68511, 6E 85591).
  - language 2: `0x1038B450`, or `0x1038B610` when the flag is set.
  - language 3: `0x1038B7D0`, or `0x1038B610` when the flag is set.
- EN formula: id < 256 → +6420; 256..999 → +85335; 1000..1999 → +56945; ≥ 2000 → +66511.
- Per-language block widths from the bases: 300 ids in the 256 band, 32 ids in the 1000 band, 300 ids in the 2000 band.
- Event bytecode loader `0x100AEB80` uses the same bands with +5820, +84735, +56881 and +65611.

### How ids of 1000 and above arise

- `0x100AED00` takes EventNum, EventPara, EventNum2 and a u16 client field at `[[0x104E0F48]+0x3C40A]` (not identified).
  - Field in 1000..1299: id = field + 1000.
  - Else EventNum == EventNum2: id = EventNum.
  - Else: id = EventNum2 + 1000.
- The same id goes to `0x100AEB80` (event DAT) and `0x100AE1E0` (EventMess).
- Callers: `0x100A0296` (0x032, packet +0x0A, +0x0C, +0x10), `0x100A0381` (0x034, +0x2A, +0x2C, +0x30), `0x100A04D4` (0x033, EventNum2 = EventNum). Caller `0x100967DD` was not examined.

### Comparison

`zone_string_compare.py` reads the EN table from the unpacked DLL and compares the reference formula with Kuluu `string_dat_file_id` for ids 0..65535.

- All ids 0..999 agree. Every id ≥ 1000 disagrees.
- All 300 Kuluu zone ids (`vendor/server/sql/zone_settings.sql`, 0..299) agree.
- Installed EN EventMess files, found by the dialog signature (u32 = 0x10000000 | (size − 4), byte 7 = 0x80):
  - 251 ids in 0..255 (absent: 0, 49, 199, 214, 219) and 43 ids in 256..298.
  - Kuluu zones with no dialog file: 0, 49, 199, 214, 219, 286 (286 not in VTABLE). Both resolvers agree there.
  - id 1000 → 57945 (`ROM/186/97.DAT`, 16331 strings, mog tablet and Super Kupower lines).
  - id 1001 → 57946 (`ROM/186/98.DAT`, item-trade refusal lines).
  - ids 2000..2032 → 68511..68543 (68511 is `ROM/214/64.DAT`, 68512 is `ROM/216/62.DAT`).
  - Matching event DATs: 57881, 57882, 67611..67643.
- Kuluu maps those ids to 86335+ and 87335+, which are not dialog files. `ffxi-dat/src/event_locate.rs` has the same two-band limit.
- Dialog-signed files at 556–587, 856–887, 1032/1033, 1064/1065 and above 2032 belong to other language blocks.

Disagreeing zones: 1000, 1001, 2000–2032.

### Kuluu EventNum2 semantics

- `kuluu-session/src/session/mod.rs` `event_trigger` (~9085) sets `event_zone` = EventNum and `text_zone` = EventNum2, or EventNum when EventNum2 is 0.
- `kuluu-session/src/event_dialog.rs` loads strings with `string_dat_file_id(text_zone)`.
- The reference uses EventNum2 ≠ EventNum to select the shared table id EventNum2 + 1000 for both files. It is not a string-zone redirect.
- The outpost fixture in `kuluu-session/src/session/tests.rs` (~2772, zone 109, text zone 230) asserts the redirect. Under the reference rule that packet selects id 1230, which is outside the 32-id 1000 block.
- LSB sends EventNum2 = textTable or the zone, and no vendor script sets textTable. The trial server therefore never reaches the difference. Retail and injected packets reach it.

### Unresolved

- Identity of the u16 field at `[[0x104E0F48]+0x3C40A]`.
- Caller `0x100967DD` of `0x100AED00`.

## Proposed gap states

### UI quad TexCoordFlags / BlendFactor

- State: scored.
- Row: family `hud`; scenario "main menu gil coin (keytops3 174), target panel body (windowps 212 components 4–11), Magic spell list icons (magico2w (1,0,2,2)), framesus 58 reverse subtract"; status `different`; reason_class `needs-fix`; bead `kuluu-next-dwfc.9.1`; evidence this file; reason "Kuluu atlas maps blend tuples to additive or alpha over only; blend-disabled, reverse-subtract and SrcAlpha/Zero tuples render differently".
- Flip bytes need no Bead. A flip row stays open until a paired trial of `prvdunge` (flip 3) and the `anc_*` arrows.

### Zone string DAT resolver

- State: scored.
- Row: family `zone`; scenario "0x034 with EventNum2 ≠ EventNum (EventNum2 = 1 → event 57882 / EventMess 57946) by packet injection"; status `different`; reason_class `needs-fix`; bead `kuluu-next-dwfc.5.15`; evidence this file; reason "Kuluu has two bands (+6420, +85335) and treats EventNum2 as a string-zone redirect; the reference has four bands and maps EventNum2 ≠ EventNum to table EventNum2 + 1000; zones 1000, 1001 and 2000–2032 disagree".
