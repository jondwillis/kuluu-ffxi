# Config option storage and entity model fields (static research, 2026-12-04)

Bead: kuluu-next-0bcz. Actor: survey-131d-r8. This is static research only; no client ran.

## Identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game build `30261102_0` (November).
- Evidence tree: `build/reference-november/generated` (unpacked DLL sha256 prefix `9ffe724cc88e61a1`).
- The `reference/xi-on-anything/generated` tree is the September image. Its addresses do not apply.
- Function names below are recomp labels in the November tree. They are locators, not contracts.

## Where option values live

- The client keeps every Config option in one config object: an array of 208 option entries.
- Each entry holds an id, a signed 32-bit current value, a type, min, max, default, listeners and a flag.
- The getter and setter take an option id. Pages call the setter as the player moves a row.
- `scripts/reference_readback.py` already reads `value(id)` through the control-port `lua` command.
  Its pin entry holds the singleton, stride and value offset, behind a code-signature check.
  It was verified live in kuluu-next-1tch (`0x3c`=50, `0x3e`=25, `0x99`=0, `0xc4`=10).
- Read path for pair_state: import `lookup_pin`, `build_code`, `check_signature` from that module.
  No new guest address leaves the adapter. `ref_config` returns `{config_key: kuluu_value}`.
- Some options are bit sets. Option `0x99` bit n and option `0x92` bit n are separate rows.

## Option table

Kuluu value is the `opt(label, value, help)` value. Reference raw value is the option entry value.
Live check for every row: set the row in the reference Config menu, then run
`python3 scripts/reference_readback.py --port <owned port> --option 0xNN`. Expect the raw value shown.

| Kuluu key | Option | Reference raw value per Kuluu option | Default |
| --- | --- | --- | --- |
| auto_target | 0x07 | ON=0, OFF=1 | 0 |
| effects_volume | 0x09 | 0..100 | 100 |
| music_volume | 0x0a | 0..100 | 100 |
| gamma_red / gamma_green / gamma_blue | 0x37/0x38/0x39 | 0..100 | 50 |
| inventory_sort | 0x9a | ON=1, OFF=0 | 0 |
| inventory_sort_type | 0xca | Type 1=0, Type 2=1 | 0 |
| damage_display | 0x13 | Log=0, Both=1, Screen=2 | 1 |
| shadows | 0x3a | High=2, Normal=0, Off=1 | 0 |
| weather_effects | 0x3b | ON=1, OFF=0 | 1 |
| character_models | 0x3c | count, 25..51 accepted | 50 |
| icon_type | 0x99 bit 2 | "1"=set, "2"=clear | clear |
| pc_armor_display | 0xa5 | Normal=0, Static=1 | 0 |
| clipping_plane | 0x3e | 0..25 | 25 |
| footstep_effects | 0x3f | ON=0, OFF=1 | 0 |
| animation_frame_rate | 0x40 | 0..3 | 3 |
| keyboard_size | 0x42 | Full=0, Compact 1=1, Compact 2=2 | 2 |
| background_aspect_ratio | 0x43 | 0..5 | 0 (defined) |
| macro_palette_size | 0x9d | Full=0, Compact=1 | 0 |
| macro_palette_position | 0x9e | Dynamic=0, Static=1 | 0 |
| weapon_effect | 0xbe | ON=0, OFF=1 | 0 |
| style_lock | 0xbf | Normal=0, Static=1 | 0 |
| area_display | 0xc0 | ON=1, OFF=0 | 1 |
| target_expressions | 0x99 bit 7 | ON=clear, OFF=set | clear |
| party_icon_display | 0xc2 | ON=1, OFF=0 | 1 |
| timer_display | 0xc3 | ON=1, OFF=0 | 1 |
| furniture_camera_collision | 0x99 bit 6 | ON=clear, OFF=set | clear |
| software_keyboard | 0xc9 | Off=0, Full=1, Compact=2 | 0 |
| term_filter | 0xce | On=1, Display Name Only=2, Off=0 | 0 |
| mouse_control | 0x90 | Type 1=0, Type 2=1 | 0 |
| screen_edge_panning | 0x8f | ON=0, OFF=1 | 1 |
| camera_view | 0x91 | Normal=0, Chase Cam=1 | 0 |
| third_person_y_axis / third_person_x_axis | 0x8c / 0x8b | Normal=0, Inverted=1 | 1 / 1 |
| first_person_y_axis / first_person_x_axis | 0x8e / 0x8d | Normal=0, Inverted=1 | 0 / 0 |
| chat_language_filter | 0x18 | ON=0, OFF=1 | see doc below |
| auto_disconnect | 0x41 | minutes; -1=OFF | -1 |
| multi_window | 0xb4 | OFF=0, Vertical=1, Horizontal=2 | 0 |
| chat_timestamp | 0xb5 | OFF=0, 00:00=1, 00:00:00=2 | 0 |
| window_type | 0x12 | 0..7 | |
| window_effect | 0xa4 | ON=0, OFF=1 | 0 |
| log1_reactive | 0x0e | ON=0, OFF=1 | 0 |
| log1_max_lines | 0x0f | 4..20 | 10 |
| log1_min_lines | 0x10 | 0..20 | 0 |
| log1_width | 0x9c | 0..100 | 100 |
| log1_resize_time | 0x11 | 3..30; Kuluu level = value - 3 | 5 |
| log2_* (same order) | 0xb6, 0xb7, 0xb8, 0xc5, 0xc6 | as window 1; -1 on 0xc5/0xc6 follows window 1 | |
| effects rows (submenu) | 0x92 bit n | row n; see config-effects-toggles-research-20261202.md | |

Character Information Show/Hide (Misc.) sends a server request and stores no option.
Language filter and auto-disconnect details: `docs/config-langfilter-autodisconnect-static-research-20261203.md`.

## Chat filters

- Option `0x32` holds server word B and `0x33` holds server word C (default 6144).
- Option `0x34` is the local Hold bitmask. Option `0x35` is the System Lv threshold, 0..3.
- Option `0x47` is the Tell extra toggle (default 1).
- The page writes these options when it closes, not per row.
- The incoming filter packet sets `0x32` from packet+8, `0x33` from packet+0xC, `0x35` from bits 3-4 of packet byte 5.
- Row decode: Hold if its Hold bit is set in `0x34`; else ON if its server bit is set; else OFF.
  System Lv row n is ON when `0x35 >= n`.
- Row to bit mapping: `docs/chat-filter-option-words.md` (descriptor table, selectors below 30 are B bits, 30..50 are C bits).
- Hold bits: Say 0, Shout 1, Tell 2, Party 3, Linkshell 4, Emotes 5, Alter egos 6, Unity 7, Linkshell 2 8, Assist J 9, Assist E 10.

## Not decoded

- Font colour rows: options `0x1b..0x31`, `0x9b`, `0xb0`, `0xb3`, `0xcb`, `0xcc` hold packed ARGB. The row map is open.
- Log window category switches: probably options `0xb9..0xbc`. The row map is open.
- Key assignment: options `0x49..0x89` hold scan codes. Defaults depend on the region.

## Entity model and animation fields

The host field table comes from a community SDK header. Its names are not authority.
The meanings below come from the November code that writes each field.

- `Type` (+0xEE, u8): the packet path writes 0 for player characters, 7 for model-only NPCs, 8 for NPCs with a PC-style look.
- `Race` (+0xEF, u8): byte 1 of the PC look block. Code treats 1..8 as valid. Model-only NPCs keep 0.
- `Look.Hair` (+0xFC, u16): byte 0 of the PC look block (the face), zero-extended. It does not hold the race.
- `Look.Head` .. `Look.Ranged` (+0xFE..+0x10C, u16): the eight equipment model words from the look block.
  The static armor substitution builds Head..Feet as `slot << 12 | base`, so bits 12-15 carry the slot.
- When `0xa5` (PC Armor Display) is Static, other PCs' Head..Feet show the static set, not their gear.
  The local player is exempt. Pair checks must hold `0xa5` equal on both sides.
- Model-only NPCs (Type 7): the model number is at +0x10E, inside `Look.unknown0012` bytes 0-1.
  The stored word is the packet model number with bits `0x9000` set. `Look.Head..Ranged` are not written.
- `Animations` (+0x190, 10 x u32): four-character motion tags, little-endian ASCII, space padded.
  - Slots 0-4 are the base set: idle `idl `, `si1 `, walk `wlk `, run `run `, `ci1 `. Type 8 NPCs may get idle `chi `.
  - Slots 5-9 are the active set, chosen from the base set by state: three idle copies, then walk, then run.
  - One state branch writes `df1 `, `ark `, `hsr ` into slots 7-9.
- None of these fields is the motion that plays now. `Animations[0]` (Lua `anim[1]`) is the base idle tag.

## Differences from Kuluu

- Raw encodings differ from Kuluu `opt` values on many rows (for example auto_target ON=0 against 1).
  This is a storage detail. The pair adapter maps raw values to Kuluu values; no row changes.
- animation_frame_rate: the reference option accepts 0..3 (default 3); Kuluu's slider is 0..100 (initial 100). `needs-fix`, after the live check confirms four stops.
- background_aspect_ratio: the reference default is 0; Kuluu starts at 3. The host aspect fix may rewrite it. `undecided`.
- character_models: the reference accepts 25..51; the page and Kuluu show 25..50. Within tolerance unless 51 is reachable.
- pair_state `anim` reads `Animations[0]`, the base idle tag. It does not track motion. `needs-fix` in the adapter.
  Read all ten slots and decode the tags; compare slots 5-9 and `Status`.
- pair_state `model.race` and `model.look` hold for PCs and Type 8 NPCs. Type 7 NPCs need the +0x10E model word. `needs-fix` in the adapter.

## Claims that need a live readback

1. Shadows: the item order High, Normal, Off is assumed from the Kuluu row order. Expect High=2.
2. Area Display ON=1 and every two-choice row: item order assumed to match row order.
3. Window width step of 10 matching Kuluu's 11 levels.
4. Race 1..8 to race name: read one PC of known race.
5. Look.Hair low byte equals the face number of a known PC.
6. Type 7 NPC model word = model number OR 0x9000: read one known NPC.
7. Slots 5-9 change when the actor sits, walks, runs or is engaged.
