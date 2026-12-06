# Ancestry Moogle race change: static reference research

## Provenance

- Beads: `kuluu-next-f6s0.28.22` (census gap 545, "Ancestry Moogle: inspect equipment affected by a gender change")
  and `kuluu-next-f6s0.32.7` (census gap 547, "Character race change: preview appearance and cancel the service flow").
  Both are owned by other sessions. This record is linked from a comment only.
- Actor: `survey-e1c4-yx`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Recomp read: `generated/all/funcs_*.c` (event VM handlers listed below).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- DATs read from `build/game-installs/30261102_0`. File ids come from the install's `VTABLE.DAT`/`FTABLE.DAT`:

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 6052 | Event DAT, zone 232 Port San d'Oria | `ROM/21/41.DAT` | `5d8ff00b95f98413692ef82987f61717141ba6d97b92eab0cf5c03e32f9a804c` |
| 6056 | Event DAT, zone 236 Port Bastok | `ROM/21/45.DAT` | `c0e6dbad530f4645e2a35d92930ada37721c052caef47d65c426515a037adea8` |
| 6059 | Event DAT, zone 239 Windurst Walls | `ROM/21/48.DAT` | `39dafdc1b0043a0122d5db4475d8d1127ef42743ba76f982616514049f7fc000` |
| 6652 | Dialog DAT, zone 232 | `ROM/25/41.DAT` | `d9f6e3ba0c66508827351b83ab8f5a2b6323c1489bfd168038d5334ea33cdb60` |
| 6656 | Dialog DAT, zone 236 | `ROM/25/45.DAT` | `916ceb1213d70c164739712b9f7d9087500fa61b82f2b10abbc58dd76bb642f1` |
| 6659 | Dialog DAT, zone 239 | `ROM/25/48.DAT` | `a83a2a391258d764d3782c9b56de2e2eb9c99483d1010721957363aad0804fab` |

- Server scripts read from the deployed trial image: `/Users/jon/OrbStack/docker/containers/xi-trial-map-1/server/scripts/`
  (`globals/ancestry_moogle.lua`, `commands/racechange.lua`, `zones/*/IDs.lua`, `utils/utils.lua`).
  They are interoperability evidence for the trial server only. They are not a correctness authority.
- Kuluu files read at commit `6cf81688`: `ffxi-event/src/vm.rs`, `ffxi-event/src/opcode_meta.rs`, `ffxi-event/src/cue.rs`,
  `kuluu-session/src/event_dialog.rs`, `kuluu-render/src/look_resolver.rs`.
- Method: the event-VM bytecode decode of `docs/airship-attendant-research-20261202.md`.
  The container layout is the one `scripts/event_dat_blocks.py` reads.
  A scratch disassembler did a recursive walk from each event entry. It reached every byte path with no bad opcode.
- Addresses are provenance only. The rules below are our own description. No recomp code is copied.
- Event bytecode, operand encoding and dialog strings are interoperability contracts and are given exactly.

Operand notation: `Ln` = local work n, `Zn` = zone work n (`Z0` menu result, `Z1` EndPara, `Z2..Z9` event params 0..7),
`MPn` = message param n (operand `0x1700+n-8`), `Rn` = the block's immediate ref n.

Guest functions:

| Address | Role |
| --- | --- |
| `0x100bc290` | Event VM opcode dispatch (jump table `0x100bc960`) |
| `0x100b1150` | Opcode `0xB6` look family. Sub index table `0x100b1dc4`, jump table `0x100b1d8c` |
| `0x100b1b14` | `0xB6` sub `0x16`: local player race and nine look words |
| `0x100b1d35` | `0xB6` sub `0x17`: local player model scale (operand × 0.01, constant `0x1032aa18`) |
| `0x100ba190` | Opcode `0x9D` table family (jump table `0x100ba858`) |
| `0x100b6440` | Opcode `0x46` camera (jump table `0x100b6674`, four cases) |
| `0x100b5a90` | Opcode `0x34` map load (operand passed to `0x1018c970`) |
| `0x100b63a0`, `0x100a0510` | Opcode `0x43` case 0 builds c2s `0x05B` with update mode; case 1 waits for the ack |

## 1. Event map

The three Ancestry Moogles run the same script. Each has two companion actors.

| Zone | Actor | Role | Event ids (tag order) | Code bytes |
| --- | --- | --- | --- | --- |
| 232 | 17727687 | Ancestry Moogle | 65535, 833, 832 | 5116 |
| 232 | 17727688 | Music worker | 65535, 832 | 152 |
| 232 | 17727689 | `Previous_Race` actor | 65535, 832, 65535 | 136 |
| 236 | 17744239 / 40 / 41 | Same three roles | 65535, 480, 479 / 65535, 479 / 65535, 479, 65535 | 5122 / 152 / 136 |
| 239 | 17756513 / 14 / 15 | Same three roles | 65535, 580, 579 / 65535, 579 / 65535, 579, 65535 | 5116 / 152 / 136 |

- Event 833/480/580 is "not eligible". Event 832/479/579 is the service.
- The Bead text says "Southern San d'Oria". The San d'Oria Moogle is in Port San d'Oria, zone 232.
- Zone variants differ only in these points (normalised listing diff):
  - Message ids. Bastok = San d'Oria + 1954. Windurst = San d'Oria − 748. The text is the same.
  - Actor ids, the song restored at exit (107, 152, 151) and the zone reloaded at exit (232, 236, 239).
  - Scratch zone work: the music slot is `Z79`/`Z64`/`Z32`. The original-look copy is `Z80..Z83`/`Z65..Z68`/`Z33..Z36`.
  - One extra `0x4E` hide of a local NPC (San d'Oria 17727598, Bastok 17743971; Windurst hides one later).
- The music worker (actor +1) polls the music slot. When the slot changes, it plays that song on BGM slots 0 and 1 (`0x5C 00/01`).
- The `Previous_Race` actor (+2) has a tag-2 routine. It sets its own look from the original-look copy with `0xB6 0x0B`.
  Race = copy 0, face = copy 1 × 2 + copy 2, five armour words 8, two weapon words 0.
  It sets its scale with `0xB6 0x0F` from the size table in section 4.

## 2. Entry branches

### Not eligible (833, entry `0x0001`)

1. Look-and-talk, then message 12222 "Welcome to the Race Change service, kupo!".
2. `Z7` (param 5) is a flag word:
   - 0: message 12223 (official website hint). End.
   - bit 3 set: time-left lines from `Z6` (param 4, seconds), then message 12230 with item 9772. End.
   - bit 2 set: message 12224 (thanks). Then message 12253 (trade offer). If bit 0 is set, run the inspection (section 5).
3. `0x21`, end.

### Service (832, entry `0x004C`)

1. Disarm cancel (`0x42`). Copy params: `L0` race = `Z2`, `L1` face = `Z3`, `L3` size = `Z4`, `L2` hair = `Z5`, `L11` flags = `Z7`.
   Working copies `L4..L7` and the zone original-look copy take the same values.
2. Message 12222.
3. `Z6` (seconds left) decides the gate:
   - `> 0`: time-left lines, then 12231 and 12232. Continue.
   - `-1`: continue with no lines.
   - `0`: if `L11` bit 0, message 12253 and the inspection, else message 12223. Then `0x21`, end. No service.
4. Fade out (scheduler `0x45/0x55` key `fdo1` on `0x7ffffff8`).
5. Look request: `Z1` bits 0..7 = 2, then `0x43 00` / `0x43 01` (update, option 2).
   After the ack, `L12..L19` = `Z2..Z9`. These are the player's eight current equipment look words (head to ranged).
6. Scene setup:
   - Camera lock `0x46 01`. Wait 120. `0x38 19`. Music slot = 169. Map load `0x34 744`. Wait 30. Clock hold `0x77 11,1`.
   - Hide entity alias `0x7ffffff8` and show the player (`0x4E`). Place the player at the origin (`0xBA`, all zero).
   - Request the `Previous_Race` tag-2 routine (`0x29`). Place it at (0, 1500, 0) with heading 192 (`0xBA`). Wait for its load.
   - Hide the old appearance (`L23` = 2, `0x4E 01`). This is the default display. Apply the preview look and size.
     Start the idle animation. Fade in (`fdi1`).
7. Main menu loop (section 3).
8. Exit: fade out, restore the original look and size, release the camera (`0x46 00`), play the zone song,
   reload the zone map keeping state (`0x35`), wait for the player model (`0xB6 0x10`), restore the clock (`0x78`).
9. If the end option is `0x40000000`, fade in with `fdi2`. Else fade in with `whi1`. `0x21`, end.

## 3. Main menu tree

Message 12233 is the menu. The cursor default is `L31`, the last row picked. Rows 0..3 show a "Changing" marker
when the working value differs from the original (`MP10..MP13`). Row 4 shows the camera state (`MP14`).

| Row | Text | Action |
| --- | --- | --- |
| 0 | Select race | Submenu 12237. Rows 0..7 = race 1..8, row 8 = Back. Markers: Selected (1), "(race before change)" (2). A pick sets `L4`, re-applies look, size and idle animation, and sets the race song. |
| 1 | Select face type | Submenu 12238. Faces 1..8 + Back. Sets `L5` = 0..7, re-applies look. |
| 2 | Select hair color | Submenu 12239. Hair A/B + Back. Sets `L6` = 0/1, re-applies look. |
| 3 | Select size | Submenu 12240. Small/Medium/Large + Back. Sets `L7` = 0..2, re-applies size. |
| 4 | Enable camera movement | Toggle. On: message 12234 (shift + camera key hint), `0x46 00`, `0x46 03` with offset (4.0, −1.2, 0), `L25` = −1. Off: `0x46 01`, `L25` = 0, idle animation restarts. |
| 5 | View current appearance | Submenu 12241, see below. |
| 6 | Change to specified appearance | Confirm path, see below. |
| 7 | Exit | Exit path, see below. A cancelled menu takes the same path. `Z0` = 999 redraws the menu. |

Race song by race (`Z79` value): Hume M 133, Hume F 168, Elvaan M 132, Elvaan F 131, Tarutaru M 167,
Tarutaru F 130, Mithra 166, Galka 165. The menu song is 169.

Submenu 12241 "Character display settings". Check markers: rows 0..1 by `MP13` (`L24`), rows 2..4 by `MP12` (`L23`), rows 5..6 by `MP11` (`L22`):

| Row | Text | Effect |
| --- | --- | --- |
| 0 | Display edits | `L24` = 0. Player `0x6C` value 128 over 30 frames (normal). |
| 1 | Display translucently | `L24` = 1. Player `0x6C` value 48 over 30 frames. |
| 2 | Don't display old | `L23` = 2. Hide `Previous_Race` (`0x4E 01`). Default at scene start. |
| 3 | Display old | `L23` = 0. Show `Previous_Race` (`0x4E 00`), `0x6C` value 128. |
| 4 | Display old translucently | `L23` = 1. Show `Previous_Race`, `0x6C` value 48. |
| 5 | Display overlap | `L22` = 1. Place `Previous_Race` at the origin. |
| 6 | Display old to the side | `L22` = 0. Place `Previous_Race` at (0, 1500, 0), heading 192. |
| 7 | Back | Return. |

Confirm path (row 6):

1. No edits: message 12242. Return to the menu.
2. Race changed: messages 12243 (loses previous race and gender equipment), 12245, 12246, 12247 (stats adjusted).
3. Message 12248 (summary: race `MP10`, face `MP11` (1-based), hair `MP12`, size `MP13`).
4. Query 12250 "Change your character to this appearance?". No returns to the menu.
5. Query 12251 "Are you absolutely sure?". No returns to the menu.
6. Yes: message 12252, emote, animation wait, schedulers `who1` and `main`.
7. End option `Z1`: bits 0..7 = 1, bits 8..11 = race, bit 12 = hair, bits 13..15 = face, bits 16..17 = size. Leave the loop.

Exit path (row 7 or cancel):

1. Edits exist: message 12235 (lose current appearance), then query 12236 "Are you finished making changes?". No returns to the menu.
2. No edits, or Yes: music slot = 0, `Z1` = `0x40000000`, leave the loop.

## 4. Preview mechanics (client-decided)

The preview changes the local player entity. The server takes no part until the end option.

- Look: `0xB6 0x16` (width 22). Operand +2 = race. Operands +4..+0x14 = nine look words:
  face, head, body, hands, legs, feet, main, sub, ranged. The handler writes the local player entity,
  marks the look dirty and requests a model reload. Then `0x80` waits for the player load.
- Preview look words: face = face × 2 + hair, five armour words 8, three weapon words 0.
  So the preview shows the new race in default armour with no weapons.
- Restore look words: race and face from the original values, armour and weapons from `L12..L19` (the option-2 reply).
  If flag bit 1 is set, the head word is 4096.
- Scale: `0xB6 0x17` (width 4). The player model scale = operand / 100. `0x9D 00` reads the percent from a table
  at code offset `0x0D2C`, index (race − 1) × 4 + size:

| Race | Small | Medium | Large |
| --- | --- | --- | --- |
| Hume M/F, Elvaan M/F | 95 | 100 | 105 |
| Tarutaru M/F | 82 | 87 | 92 |
| Mithra | 89 | 93 | 97 |
| Galka | 92 | 96 | 100 |

- Idle animation: scheduler pairs `0x45/0x55` on the player with race keys `shm0`, `shf0`, `sem0`, `sef0`, `stm0`, `smf0`, `sgm0`.
  With the camera enabled, `0x9D 07` (call through a code table, width 6) selects size variants such as `shm1`..`shm3`.
- Camera: `0x46 03` (width 8) reads three operands × 0.001 as an offset from the player. The offset latches on the first call
  (flag `0x1048a99a`). Cases 0 and 1 are width 2. Case 2 is width 4.
- Old appearance: the `Previous_Race` actor shows the original look. It is moved, hidden and made translucent by `0xBA`, `0x4E` and `0x6C`.
- Scene: map 744 is loaded with `0x34`. The zone map comes back with `0x35`. The identity of map 744 is an open question.

## 5. Equipment inspection (gap 545)

Subroutine `0x0FD9`, shared by 833 and 832:

1. Message 12254 "Let me see if you have any.", message 12255 (NPC-held or storage-slip items are ineligible),
   query 12256 "Have the moogle check?". No or cancel returns.
2. Disarm cancel. Message 12257 "Let's get down to business, kupo.".
3. `Z1` bits 0..7 = 3. `0x43 00` / `0x43 01`: update round trip with option 3.
4. After the ack: `Z2` (param 0) `<= 0` gives 12261 "Wait...I can't take anything you have.". Else 12260 "That should cover it!".
5. Re-arm cancel. Return.

The client does not decide which equipment is affected. Messages 12258 "I can take the following:" and
12259 "Your <item>." are not in the Moogle's ref table. So the server must send them as message packets
during the update, with the item id as the message param. The reply param 0 is the count.
The trade itself is outside this script (an ordinary NPC trade).

## 6. Client and server split; synthetic provider

| Step | Decided by | Wire |
| --- | --- | --- |
| Gate (time left, flags) | Server params | Event start params |
| Current look words for restore | Server | Update reply to option 2: `PENDINGNUM` num[0..7] → `Z2..Z9` |
| Menus, preview look, scale, camera, display settings, music | Client | None |
| Inspection list and count | Server | Message packets 12258/12259 plus update reply num[0] for option 3 |
| Confirm | Client builds the option; server applies it | c2s `0x05B` end, option bits in section 3 |
| Cancel/exit | Client | c2s `0x05B` end, option `0x40000000` |

Synthetic provider parameters (drive every branch with no change applied):

- Service event (832/479/579) params: race 1..8, face 0..7, size 0..2, hair 0..1, seconds left (`> 0`, `0`, `-1`),
  flags (bit 0 = inspection offered when seconds = 0, bit 1 = head word 4096 on restore), 0, 0.
- Option-2 reply: eight look words (head, body, hands, legs, feet, main, sub, ranged).
- Option-3 reply: messages 12258 and 12259 (item param) for each item, and num[0] = count. Count 0 gives 12261.
- Not-eligible event (833/480/580): param 4 = seconds left, param 5 flags (bit 0 inspection, bit 2 thanks, bit 3 time left with item 9772).
- End: accept `0x40000000`. Reject any option with bits 0..7 = 1 and log it. Never apply it.

Trial-server behaviour (from the deployed scripts, not a reference claim):

- Service params are (race, face >> 1, size, face % 2, seconds left, 0, 0, 0). Flags are always 0.
- The scripts have no `onEventUpdate`. So the option-2 reply carries no look words, and the option-3 inspection never lists items.
- The cooldown branch starts 833 with param 5 = 5 (bits 0 and 2). The plain branch starts 833 with no flags.
- `utils.EVENT_CANCELLED_OPTION` = `bit.lshift(1, 30)`. It matches the client's exit option.
- The confirm option is decoded as race = bits 8..11, face/hair = bits 12..15, size = bits 16..17. It matches the client's packing.
- `!racechange` has permission 3. It sets `[RaceChange]Eligible` to now + 14 days and clears `[RaceChange]Last`.

## 7. Dialog strings (zone 232; Bastok + 1954, Windurst − 748)

| Id | Text (control codes simplified) |
| --- | --- |
| 12222 | Welcome to the Race Change service, kupo! |
| 12223 | Please check the official website for more details regarding our service. |
| 12224 | Thank you for using the Race Change service, adventurer! |
| 12226..12229 | Time left: days; hours/minutes/seconds; minutes/seconds; seconds |
| 12230 | Please make sure to exchange your <item> while it is still valid, kupo. |
| 12231, 12232 | Expiry and network warnings |
| 12233 | Character Race Change Service Menu (eight rows, section 3) |
| 12234 | Camera help: hold down the shift key and press the camera key |
| 12235 | You will lose your character's current appearance. Are you sure you want to exit the process? |
| 12236 | Are you finished making changes? Yes/No |
| 12237 | Race list: Hume ♂/♀, Elvaan ♂/♀, Tarutaru ♂/♀, Mithra, Galka, Back |
| 12238 | Face 1..8, Back |
| 12239 | Hair A, Hair B, Back |
| 12240 | Small, Medium, Large, Back |
| 12241 | Character display settings (eight rows, section 3) |
| 12242 | You have not edited any character attributes... |
| 12243 | ...will lose its previous race as well as any gender-specific equipment. |
| 12244..12246 | Exchange and check hints |
| 12247 | Stats adjusted (HP, MP, STR...) |
| 12248 | Summary: race, face, hair, size |
| 12249 | This will change your character's appearance. Are you sure? |
| 12250 | Change your character to this appearance? Yes/No |
| 12251 | Are you absolutely sure? Yes/No |
| 12252 | May Altana bless you... |
| 12253 | You can trade me certain items that you can no longer use because of your race or gender change, kupo! |
| 12254 | Let me see if you have any. |
| 12255 | Items held by NPCs or stored with storage slips are ineligible. |
| 12256 | Have the moogle check? Yes/No |
| 12257 | Let's get down to business, kupo. |
| 12258 | I can take the following: (server-sent) |
| 12259 | Your <item>. (server-sent) |
| 12260 | That should cover it! |
| 12261 | Wait...I can't take anything you have. |
| 12262 | You were unable to use the specified appearance for your character. (server-sent on failure) |

## 8. Kuluu comparison (source only)

| Point | Kuluu at `6cf81688` | Effect on this script |
| --- | --- | --- |
| `0xB6` subs `0x16`, `0x17` | `opcode_meta.rs` `sub_size(OP_LOOKSET, ..)` knows subs up to `0x15` only | The VM returns `Unimplemented` at the first preview look (`0x0C60`). The service never reaches the menu. |
| `0x46` case 3 width | `sub_size(OP_DEFCAMERA, ..)` gives 4 for case 2 and 2 for every other case | Case 3 is width 8. Camera enable lands on `1F 80` and stops the VM. |
| `0x9D 07` call table | `sub_size(OP_STRINGOPS, 7)` is `None` | The camera idle-animation path stops the VM. |
| `0x9D 00` table read | `indexed_work_access` matches the reference semantics | Size table read works. |
| Look and scale cues | `cue.rs` has no player-look, entity-look or scale cue. `0xB6 0x0B`/`0x0F` step by width only | No preview model swap, no `Previous_Race` look, no scale. `look_resolver.rs` can resolve faces and gear per race once a cue exists. |
| `0x6C` transparency | Stepped by width. `EventCue::Transpar` exists but the VM does not emit it | No translucent display settings. |
| `0x34`/`0x35` map load | Stepped by width | No scene map 744. Position placement via `0xBA` is emitted. |
| `0x43` update round trip | Implemented. s2c `0x05C` `PENDINGNUM` lands in `Z2..Z9` (`apply_pending_num`) | Option 2 and option 3 replies work. |
| Menus, `0x4E`, `0xBA`, `0x77/0x78`, `0x5C`, `0x29`, `0x45/0x55` | Implemented or cue-emitting | Expected to work once the VM stops failing. |
| Server messages 12258/12259 during an event | Not verified in this survey | Needs a trial or a provider check. |

## 9. Suggested scorecard rows

| Gap | Scenario | Status | Reason class |
| --- | --- | --- | --- |
| 547 | 832 entry with seconds > 0: welcome, time left, warnings, fade, scene | different | needs-fix |
| 547 | Main menu 12233 rows, markers and cursor memory | different | needs-fix |
| 547 | Race submenu: preview model swaps race, song changes | different | needs-fix |
| 547 | Face and hair submenus: preview face changes | different | needs-fix |
| 547 | Size submenu: preview scale per table | different | needs-fix |
| 547 | Camera toggle: hint 12234, free camera with offset, toggle back | different | needs-fix |
| 547 | Display settings 12241: translucent, hide, overlap, side | different | needs-fix |
| 547 | Confirm path declined at 12250 and at 12251 returns to the menu | different | needs-fix |
| 547 | Exit with edits: 12235, 12236 Yes, end option `0x40000000`, look restored, zone reloaded | different | needs-fix |
| 547 | Exit with no edits and menu cancel | different | needs-fix |
| 547 | 832 with seconds = 0 (no service) and 833 not-eligible lines | undecided | undecided (expected to work; no Kuluu capture) |
| 545 | Inspection prompt 12254..12256, No returns | undecided | undecided (expected to work; no Kuluu capture) |
| 545 | Inspection Yes: option-3 round trip, server list 12258/12259, 12260 or 12261 | undecided | undecided (needs a provider with a list) |

## 10. Implementation mechanisms (one per independent mechanism)

1. Opcode widths: add `0xB6` subs `0x16` = 22 and `0x17` = 4, `0x46` case 3 = 8, and `0x9D` sub 7 = 6 to `sub_size`.
   Implement `0x9D 07` as a call through a code-offset table indexed by a work operand, pushing return pc + 6.
   Test: a byte fixture of the camera and preview fragments steps without `Unimplemented`.
2. Player look override cue: `0xB6 0x16` emits a local-player race and nine-word look cue. `0x80` on the player waits for the reload.
   Owner: an event-look plugin that holds the override for the event and drops it at event end and zone reload.
   It feeds `look_resolver` with the event race.
3. Player scale cue: `0xB6 0x17` (and `0x0F` for the event entity) emits a scale percent cue. Same owner and cleanup as mechanism 2.
4. Entity look cue: `0xB6 0x0B` on the event entity sets an NPC character look (race, face, seven words). It drives `Previous_Race`.
5. Transparency: emit `EventCue::Transpar` from `0x6C` and render it per entity.
6. Event camera case 3: a player-relative camera with the latched offset and player camera control during the event.
7. Scene map load: `0x34` loads map 744 for the event. `0x35` returns to the zone and keeps state. This needs map 744's identity first.
8. Server-sent event messages: render 12258/12259 with item params while the event holds the update.

## 11. Open questions

1. What is map 744 (`0x34`)? Observe it in the reference trial and record the zone or room id and the background.
2. What does `0x5C b0` in the music worker do for songs 168, 131, 130 and 166?
3. What does retail send in the option-2 reply? The trial server sends no update. Check what the restore shows with the trigger params left in `Z2..Z9`.
4. Which packet carries 12258/12259 on retail, and when? The trial server cannot show it.
5. Does the camera offset latch reset per event? Flag `0x1048a99a` bit 0 is set once in case 3. Its clear site was not read.
6. What do trigger params 6 and 7 carry on retail? The trial server notes "seen random values". The client reads them only through `Z8`/`Z9` after the update.

## 12. Reference trial recipe (no confirm)

Prerequisites: follow the reference-client and verify skills. Use the launcher baseline profile and verify effective settings.

1. Lease a trial account and the server clock with `scripts/lease.py` (actor prefix required). Stop if the lease is held.
2. Record the character's race, face, size and the `[RaceChange]*` charvars before the trial.
3. GM: `!racechange <name>`. Move to Port San d'Oria with `!pos 75 -16 -119 232` (the NPC script notes `73.7 -124 -16`; check the facing).
   Census gap 547 notes a map watchdog crash on 2026-12-01 in this zone. Check map health first.
4. Talk to the Ancestry Moogle (17727687). Capture welcome, time-left lines, fade and scene setup.
5. Walk each row: every race, face, hair and size; camera on and off; each display setting. Capture model, scale, song and camera.
6. Pick "Change to specified appearance". Answer No at 12250. Repeat and answer No at 12251. Never answer Yes at 12251.
7. Exit with edits: Exit, then Yes at 12236. Capture the restore, the zone reload, the fade and the c2s `0x05B` option `0x40000000`.
8. Repeat with no edits, and once with menu cancel.
9. Inspection: set `[RaceChange]Last` to now to reach the cooldown branch (833, param 5 = 5). Answer No at 12256, then Yes.
10. Restore the charvars and position. Record the fixture change and its revert on the owning Bead.
11. Record the host, game hash, reference commit, settings and scenario with each capture.

## 13. Operand layout of the four opcode forms (static, implement-ec11-w4, 2026-12-06)

Method: read the handler control flow in `generated/FFXiMain.unpacked.dll` (pin and hashes as in Provenance).
Checked against the zone 232 Moogle block bytes. The rules below are our own description.

- `0x9D 07` (handler `0x100ba5f9`, from jump table `0x100ba858` entry 7): `9D 07 <table: u16> <index: work operand>`.
  - The table operand is a raw byte offset into the block's event data. It is not a work operand.
  - The index is read as a work value, sign-extended from 16 bits. Each table entry is a u16 code offset.
  - The callee is the entry at `table + 2 × index`.
  - The handler pushes `pc + 6` and jumps to the callee. It uses the same helper (`0x100b0510`) as `0x1A`.
  - So it shares the eight-entry jump stack with `0x1A`. A full stack leaves the pc on the instruction, as for `0x1A`.
  - Zone 232 sites: `0x0E82` (table `0x101A`) and `0x0F7E` (table `0x106A`). The index is a work value set just before
    each call as `w × R29 + w'`. Each table has 40 entries, and every entry is a code offset at or above `0x10BA`.
- `0x46 03` (case 3 of jump table `0x100b6674`): reads three work operands at +2, +4 and +6, then advances 8.
- `0xB6 16`: `B6 16 <race> <nine look words>`, 22 bytes, ten work operands. `0xB6 17`: `B6 17 <scale percent>`, 4 bytes.
