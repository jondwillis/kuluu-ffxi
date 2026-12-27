# Records of Eminence data and packet sources (2026-12-15)

Bead: kuluu-next-f6s0.21.1. Actor: implement-ad37-w5. Method: static research only. No client was launched.

Reference: xi-on-anything pin 4cb22de, the generated C of `FFXiMain.dll`, and the unpacked DLL image (base 0x10000000).
Game data: install 30261102_0 (`build/game-installs/30261102_0`), English language tables.
Addresses below are evidence locators in the generated C (`f_<ADDR>`). They are not Kuluu contracts.
LSB references give the server contract only (`vendor/server`, image digest 3177d4f6 on `xi-trial`).

This record extends [vanabout-research-20261202.md](vanabout-research-20261202.md) and
[vanabout-row-unlock-research-20261202.md](vanabout-row-unlock-research-20261202.md).
It corrects one field of those records: objective word 2 is the repeatable flag, not a timed flag.

## 1. Client data

### File map

The client resolves a 16-bit record key through a range table. Each range names a language file id and a record base.
Record `k` of a range sits at byte `(key - range_lo + base) * 0x1400` of its file.
English file ids come from the language table at 0x1038b610; Japanese ids from 0x1038bbd0.

| Key range | Content | English file id | Path on 30261102_0 | Japanese id |
| --- | --- | --- | --- | --- |
| 0xE000-0xEFF7 | objectives | 55672 | `ROM/307/16.DAT` (20,930,560 bytes, 4088 records) | 55552 |
| 0xF200-0xF5FF | category tree | 55673 | `ROM/307/24.DAT` (5,242,880 bytes, 1024 records) | 55553 |
| 0xEFF8-0xEFFF | not researched | 95 | `ROM/314/89.DAT` | |
| 0xF000-0xF1FF | not researched | 55669 | `ROM/288/67.DAT` | |
| 0xF600-0xF613 | not researched | 55504 | `ROM/320/26.DAT` | |
| 0xF620-0xF62F | not researched | 55678 | `ROM/332/49.DAT` | |
| 0xF630-0xF71F | not researched | 55677 | `ROM/332/48.DAT` | |

Both researched files use 0x1400-byte records. Each stored byte is the plain byte rotated left by 5 bits.
Decode each byte by rotating it right by 5 bits.
Text fields use the `d_msg`-style field block: u32 count, then `(u32 offset, u32 type)` pairs relative to the block.
Type 0 is a string: 28 prefix bytes, then NUL-terminated Shift-JIS text. Type 1 is an integer.

### Objective record (file 55672)

Locator: record setup callback 0x1015e130 maps these words; detail draw 0x102336a0 reads them.

| Offset | Type | Meaning |
| --- | --- | --- |
| 0x00 | u32 | key, 0xE000 + objective id |
| 0x04 | u32 | date, YYYYMMDD |
| 0x08 | u32 | repeatable flag: 0 = not repeatable (detail draws "(Not Repeatable)"), 1 = repeatable |
| 0x0C | u32 | number required |
| 0x10 | u32 | Sparks reward |
| 0x14 | u32 | EXP reward |
| 0x18 | u32 | capacity point reward (label " CAP"); 0 in most records |
| 0x1C | u32 | Unity Accolades reward (label " Acc."); 0 in most records |
| 0x20 | field block | 6 fields: name, integer 0, name again, short text, description, empty |

Counts on 30261102_0: 3499 records have flag 0 and 588 have flag 1. About 346 records have a nonzero capacity reward.

Check against the observation of First Step Forward (record 1, key 0xE001):
date 20131211, repeatable 0, required 1, Sparks 100, EXP 300, capacity 0, accolades 0.
Name "First Step Forward". The description begins "Speak to one of the following Records of Eminence guides:".
The detail shows `Number Required 0/1`, `(Not Repeatable)`, and `100 Spa. 300 EXP`. The record matches.

### Category record (file 55673)

Locator: record setup callback 0x1015e4f0; navigation state 0x10231a20; child filter 0x10232570.

| Offset | Type | Meaning |
| --- | --- | --- |
| 0x00 | u32 | key, 0xF200 + category number |
| 0x04 | u16 | child count (at most 27 on 30261102_0) |
| 0x08 | 20 bytes each | child entries |
| 0x238 | field block | name (field 0); field 4 holds a header title in some records |

A child entry is a u16 child key at +0, then four 4-byte conditions at +4, +8, +0x0C and +0x10.
A child key of 0xF200 or above is a subcategory; 0xE000 to 0xEFFF is an objective. Keys 0 and 0xE000 are skipped.
The root of the tree is key 0xF200 (record 0). The navigation keeps five levels of keys.

Each condition is `u16 value` at bytes 0-1, `u8 aux` at byte 2, and `u8 type` at byte 3. A child shows only when all four pass.

| Type | Passes when |
| --- | --- |
| 0 | always |
| 1 | objective `value` is in the completed set (s2c 0x112 bits) |
| 2 | every job in mask (bits 0-21) has a level above 0 |
| 3 | job `byte1` level is at least `byte0` |
| 4 | player flag bit `value` (below 0x180) is set; flag source not identified |
| 5 | skill `byte2` (low 15 bits) is at least `value` |
| 6 | s2c 0x110 byte `0x0C + byte1` equals `byte0`; needs the full 0x112 set first |
| 7 | the Unity leader (low 5 bits of the Unity word) equals `byte0` |
| 8 | any job 1-22 has level at least `byte0` |

Types present on 30261102_0: 0, 1, 4, 6, 7.

The tree on 30261102_0 decodes as follows. Root children: Tutorial (always), Combat (Wide Area), Combat (Region), Fishing,
Crafting, Harvesting, Content, Achievements, Vana'versary, Trust Ascension (all need objective 1 complete),
Unity (needs objective 5), Other (always).
Tutorial children: Basics (always); Intermediate, Intermediate 2, Synthesis, Quests 1, and others need completed objectives.
Basics children: First Step Forward (always), then 15 objectives that need objective 1 or a later one complete.
A new character therefore sees Tutorial and Other at the root, only Basics under Tutorial, and only First Step Forward under Basics.
This matches the observation in [roe-observations.json](roe-observations.json).

### Menu labels (file 55653, `ROM/165/77.DAT`)

The existing `MENU_LABEL_FILE_ID` table holds every label of the branch.

| Entry | Text |
| --- | --- |
| 59, 60 | Current, Completed (quest rows) |
| 108 | Records of Eminence |
| 109, 110 | Current, Objective List |
| 111 | Set objective? |
| 112 | This objective cannot be undertaken again. |
| 113 | Up to fifteen objectives may be set at once. |
| 114 | No current objectives. |
| 115 | Remove objective? |
| 116 | Your progress will be reset if you cancel this objective. Are you sure? |
| 117 | Receive rewards? |
| 118 | You cannot obtain the item. Try again after sorting your inventory. |
| 119 | An error has occurred. |
| 120, 121, 122 | Sparks, Unity Accolades, Deeds |
| 123, 124, 125, 126 | " Spa.", " EXP", " CAP", " Acc." (reward suffixes) |
| 127, 128 | Notice; limited-time event notice |
| 129, 130 | Number Required, Number Completed |
| 131, 132 | Rewards:, (Not Repeatable) |
| 133 | RoE (list window title) |
| 520, 521, 525 | Vana'Bout, Plaudits, Vana'Bout hold text |

The reward line joins `<value><suffix>` pairs with two spaces: Sparks, EXP, then capacity and accolades when nonzero.
Kuluu's `vanabout_removal::rewards_text` joins with one space. Check the spacing in the paired frame; Kuluu text layout may differ within tolerance.

## 2. Packets

### Server to client

| Opcode | Size | Layout | Reference handler | Effect |
| --- | --- | --- | --- | --- |
| 0x110 | 20 | u32 @0x04: Sparks in bits 0-23; u16 @0x08 Deeds; u16 @0x0A Plaudits; 8 bytes @0x0C (byte 0 Unity shared daily index, byte 1 Unity leader weekly index, rest 0xFF from LSB) | 0x10099070 | stores totals; sets ready bit 1 |
| 0x111 | 260 | 64 u32 slots @0x04: objective id bits 0-11, progress bits 12-31 | 0x100990e0 | stores the active log; sets ready bit 2; a slot 63 change triggers a refresh |
| 0x112 | 136 | 128 bytes @0x04 of completion bits; u16 page @0x84 (0-3) | 0x10099150 | copies to byte `page * 128` of the completed set; page 3 sets ready bit 4, page 0 clears it |
| 0x061 | | u32 @0x58: Unity word; accolades = `(word >> 10) & 0x1FFFF`, leader = `word & 0x1F` | 0x100994a0 | Unity Accolades total |
| 0x119 | | ability recast list | 0x10099430 | its first arrival enables the Unity Accolades value in the RoE header |

Handlers are registered at 0x10094682-0x100946da. The ready bits live in one byte (0x1048199c).
The completed set is bit `id` of a 512-byte array: bit `id & 7` of byte `id >> 3`.

Current list order: slot 63 (timed record), slot 42 (development record), then slots 0-29 that hold an objective.
Slots 43-62 are Vana'Bout objectives and do not appear in Current. The root count `Current N/30` counts slots 0-29.

### Client to server

One sender (0x10098fe0) builds all three. Size 8 bytes: the 4-byte header, then u32 objective id at 0x04 (id & 0xFFFF).

| Opcode | Action | Prompt |
| --- | --- | --- |
| 0x10C | set (undertake) | 111 "Set objective?", cursor on Yes |
| 0x10D | remove | 115 "Remove objective?", cursor on No; 116 warning first when progress > 0; Vana'Bout slots use the 525 hold dialog |
| 0x10E | claim rewards | 117 "Receive rewards?", cursor on Yes |

Paired evidence of 0x10E bytes `0e052d032b040000` is in
[packet-handlers-paired-observations-20261205-survey-131d-w25.json](packet-handlers-paired-observations-20261205-survey-131d-w25.json) S6.
LSB names the three opcodes `GP_CLI_COMMAND_ROE_START`, `_REMOVE`, `_CLAIM` (`vendor/server/src/map/enums/packet_c2s.h`).

### Select rules (0x10233d80)

The list accepts input only when it is open and drawn (a ready counter reaches 30).
After any request is sent, input stays locked until the list refreshes.

List refresh (static read, 2026-12-26): the client removes no row itself after a request.
Each s2c 0x111 stores the log and, while Current or Vana'Bout is open, rebuilds that list in the same handler call, keeping the cursor index.
The rebuild waits for no timer, message or window close. The Yes answer to remove or claim only closes the detail and sends the request.
Kuluu follows the same rule. The measured 3.9 s reference claim used the shared server, and the 0.5 s Kuluu claim used a local server.
Packet times for one record on one server are still unmeasured, so the cause of that gap is open.

Current list, Enter on an objective:
- Progress at or above the required count: claim prompt 117.
- The slot 63 or slot 42 objective: no action.
- Otherwise remove prompt 115. Yes sends 0x10D, or shows 116 first when progress is above 0.

Objective List, Enter on an objective. The detail opens; the Set prompt appears only when every check passes:
- not the slot 63 or slot 42 objective;
- not already in the active log;
- fewer than 30 objectives in slots 0-29;
- not completed when the record is not repeatable.

Objective List needs ready bits 1, 2 and 4: all three packets 0x110, 0x111 and the last 0x112 page (0x10087130).

### Header values (0x10234b70)

| Row | Source | Before data |
| --- | --- | --- |
| Plaudits | 0x110 u16 @0x0A | 0 |
| Sparks | 0x110 bits 0-23 of u32 @0x04 | 0 |
| Deeds | 0x110 u16 @0x08 | 0 |
| Unity Accolades | 0x061 Unity word | 0 until the first 0x119; drawn in a highlight colour at 99999 |
| Number Completed | popcount of the first 371 bytes of the completed set | 0 until ready bit 4 |

## 3. Chat line for set

The line comes from the server. LSB sends a basic message (s2c 0x029) with message 704 (`ROEStart`) and the objective id as parameter 0.
The client composes it from the basic-message table, file 7027 (`ROM/27/72.DAT`), entry 704.

Entry 704 is `You have undertaken ` + quote-open (0x87 0xB2) + inline tag kind 0x41 on parameter 0 + `.` + quote-close (0x87 0xB3).
Inline kind 0x41 names the Records of Eminence objective from file 55672.
The entry has no `0x1F` log-mode prefix, so the mode comes from the reference's basic-message routing. The trial observed mode 121.
Entry 705 is the limited-time form: `You have undertaken the limited-time Records of Eminence challenge ` + the same quoted name.
Related entries: 697 "Records of Eminence: <name>.", 698 "Progress: n/m.", 699 "A new objective has been added!",
710 "You are cleared to fulfill this objective once again.", 742 "You are currently unable to undertake this objective.".

Remove has no line. The client sends 0x10D and prints nothing locally.
The basic-message table holds no removal sentence near the RoE entries. The trial observed no line after a confirmed remove.

## 4. Menu identities

| Menu name | Pushed by | Role |
| --- | --- | --- |
| `quest00` | 0x1007d254, 0x1014d8ee | Quests root (main menu Quests row) |
| `quest01` | root select 0x102316d0 | every list under the root; mode = root row index |
| `comyn` | 0x101d2978 | the shared Yes/No prompt |

`quest01` modes: 0 and 1 quest Current and Completed (0x10231e00); 2 RoE Current (open 0x10232b60, draw 0x10232ba0);
3 Objective List (open 0x10232c20, draw 0x10232c60, build 0x10232690); 4 Vana'Bout (0x10232cf0); 5 and 6 at 0x10233230.
The objective detail (0x102336a0) is drawn inside the list flow with the prompt. It has no menu name of its own.
The list title is label 133 "RoE". Each category level shows its name in the header.

## 5. Kuluu coverage and gaps

Present on main at 33490031c:
- `ffxi-dat/src/roe_objective.rs`: file 55672 reader. It reads key, required, Sparks, EXP, accolades, name, and description.
- `ffxi-proto/src/decode/roe.rs`: s2c 0x111 decode; carried to `SceneSnapshot.roe_active_log`.
- `ffxi-proto/src/unity_info.rs`: s2c 0x061 Unity word (accolades).
- `ffxi-proto/src/map.rs` and `kuluu-session/src/session/codec.rs`: c2s 0x10D remove.
- `kuluu/src/view_native/text_input/quests_menu.rs` and `vanabout_removal.rs`: Quests root rows, Vana'Bout list and removal.
- `kuluu-render/src/hud/currencies.rs`: Sparks, Deeds and Unity Accolades from s2c 0x113 for the Currencies window.

| Gap | Reason class |
| --- | --- |
| Objective reader skips the repeatable flag (word 2), the date (word 1) and the capacity reward (word 6) | needs-fix |
| No reader for the category tree (file 55673) or its child conditions | needs-fix |
| No decode of s2c 0x110 (Sparks, Deeds, Plaudits, Unity rotation bytes) | needs-fix |
| No decode of s2c 0x112 (completed set, Number Completed) | needs-fix |
| No c2s 0x10C set or 0x10E claim request | needs-fix |
| RoE Current list, Objective List, objective detail and header values not modelled (quests_menu.rs says so) | needs-fix |
| Basic-message composer lacks inline kind 0x41; Kuluu falls back to LSB enum comments (prints "the timed record 0." for 705) | needs-fix |
| Message 704 log mode 121 not classified | needs-fix |
| Prior docs call objective word 2 a timed flag | needs-fix (corrected here) |

## Open questions

1. The quote glyphs. Entry 704 wraps the name and period in 0x87B2 and 0x87B3. The recorded observation text has no quotes.
   Read the chat line in the paired frame. Kuluu's text decode maps them to curly quotes.
2. The log mode of 705 and of other RoE basic messages is not observed.
3. The flag source of condition type 4 is not identified. It gates 352 child entries.
4. The key ranges 0xEFF8, 0xF000, 0xF600, 0xF620 and 0xF630 are not decoded. They are likely timed, Unity, and Vana'Bout tables.
5. Contents of the Other subtree for a new character: all its subcategories carry conditions, so Other may open empty.
6. All findings above are static. The Bead still needs a fresh paired trial on the current pin.
