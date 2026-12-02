# Maze Monger tabula, vouchers and runes: static research (2026-12-02)

Census gap 227, "Maze Monger runes and vouchers".
Family `content`. Owner Bead `kuluu-next-f6s0.27.58`. Worker `survey-e1c4-zz3`.
Static research only. No client ran and no lease was taken. Nothing here is a paired observation.

## Sources

- Host: Mac mini (`JonathaMini8044`).
- Pinned reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  Read: `generated/all/funcs_*.c` and `generated/FFXiMain.unpacked.dll` (strings, vtables, jump tables).
  Addresses are guest addresses in that build. The generated C was read as evidence. No code was copied.
- Game `30261102_0` at `build/game-installs/30261102_0`. `FFXiMain.dll` SHA256 begins `d809ebe333019395`.
  DAT files, resolved through `VTABLE.DAT` and `FTABLE.DAT`:
  - item DAT 55667, `ROM/217/21.DAT` (SHA256 `7bde32c64dbf0675...`), block stride 0x1400, blocks rotated right by 5 bits;
  - rune and voucher text table 55691, `ROM/219/86.DAT` (SHA256 `94c38c290f8c176b...`), 32768 entries, XOR 0xFF body;
  - menu help `ROM/165/75.DAT` (SHA256 `29de04d7...`) and notice text `ROM/165/72.DAT` (SHA256 `4ef9975f...`);
  - Lower Jeuno (245) event file `ROM/21/54.DAT` (SHA256 `94a10cf70dffa1de...`).
- Earlier static work, reused after a check of every address below:
  `docs/survey-485f-r1-content-mechanisms-20261201.json` (`mechanisms.maze-monger`, `fixture_recipes`);
  census gap 227 triage (`static_contract_20261201`, `static_pass_h19`, `static_pass_h37`, `static_triage_2026_12_01`).
  The h37 recipe file `artifacts/survey-485f/h37/spec.md` does not exist.
- Staging hints, not authorities: vendored LSB `vendor/server` (partial tree).
  `src/map/packets/s2c/0x0ad_dungeon.h` gives the 0x0AD layout. `src/map/enums/packet_c2s.h` names c2s 0x0D8 `GP_CLI_COMMAND_DUNGEON_PARAM`.
  The vendored tree has no 0x0D8 handler and no Lower Jeuno maze NPC script.
  Gap 227 triage records that the deployed `xi-trial` image has `ENABLE_MMM = 0`, `Chatnachoq.lua` and `data/maze.lua`.

## Findings

### F1. s2c 0x0AD stores the unlock bitsets and refreshes nothing

- Handler `0x100e6290` copies 128 bytes from packet offset 4 into client state +0x3c368. It sets bit 0 of +0x3c364 (data present).
  It opens, redraws or notifies no window. Getter `0x100e6190` returns that block to the picker.
- Interoperability contract (pinned handler; LSB layout agrees): packet size 0x84.
  - +0x04, 8 bytes: voucher bitset. Bit i unlocks item 0x7040 + i (28736 + i).
  - +0x0C, 64 bytes: rune bitset. Bit i unlocks item 0x7080 + i (28800 + i).
  - +0x4C, 56 bytes: copied, not read by the picker.
- 64 voucher bits and 512 rune bits agree with the 64 x 512 text table in F8.
- Consequence: a 0x0AD alone has no visible effect. It changes only the lists the next picker builds.

### F2. Picker objects and layouts

- Picker object pointer `[0x10664c64]`, 0x118 bytes. Created at `0x101d2c13` (constructor `0x101fe610`, vtable `0x1033bbf8`).
  Destroyed at `0x101d37ee` with the other menu singletons.
- Main window layout `menu    prvdungp` (string `0x10386210`, menu table entry `0x10374ea0`).
- Filter sub-list layout `menu    prvdunsi` (string `0x10386224`, table entry `0x10374ecc`, object `[0x10664c68]`).
- The voucher and rune list reuses the Blue Mage set list. `bluinven` (`0x10383108`) is shown on the shared object `[0x10664854]`.
  `bluehelp` (`0x1038311c`, object `[0x10664858]`) is the description panel.
- List data source `[0x10664c6c]`, vtable `0x1033bc40`, constructed at `0x101ffa40`.
  Its title comes from message category 0xd entry 0x96 (method `0x101fffb0`). That text is not resolved statically.

### F3. Event path: VM opcode 0x71 sub 0x20 and 0x21

- Sub 0x20 (handler `0x100b93e0`) is 16 bytes long. It resolves seven u16 operands at code +2 to +0xE.
- Operand namespaces: 0x1000-0x105F Work_Zone, 0x1100 Work_Zone_Memorize, 0x1700 Work_Zone_1700, below 0x50 Work_Local.
- If the picker object exists, it opens the picker in view mode with an event slot of -1. It then advances 16 bytes.
  The first operand is the tabula item id. The other six are the six exdata dwords.
- Every Lower Jeuno use (F10) reads operands 0x1002-0x1008, that is Work_Zone[2..8]. The server fills these through event parameters.
- Sub 0x21 (handler `0x100b9470`, 2 bytes) closes the picker. Event end (`0x100ae92b`) also closes it.

### F4. Opener state

Opener `0x101fe4d0` stores:

- mode byte +0x14: 0 editable, 1 view only;
- tabula item id +0x18;
- six exdata dwords +0x3c to +0x50;
- inventory slot +0x17 (-1 from an event).

It clears the held rune and the ready flags, opens `prvdungp`, sets the `bluehelp` geometry and shows `[0x10664854]`.

### F5. Item path: the tabula item opens the picker without a server event

- The item menu handlers `0x101f4a3d` and `0x101f2027` test the item type word (item record +0x14b4).
  - Type 0x16 (Maze Tabula M01-M03) opens the picker editable.
  - Type 0x17 (Maze Tabula R01-R03) opens it view only.
- The open path (`0x101fe570`) reads the inventory record (44-byte stride at state +0x9868): item id at +0, 24-byte exdata at +0x10.
- Which item menu command reaches these handlers is not resolved. Open question 3.

### F6. Item DAT 55667: tabulae, vouchers and runes

- The type u16 is at block +0x0A. Type-specific data starts at block +0x14 (item record +0x1530).
- Tabulae M01-M03, items 0x7000-0x7002 (28672-28674), type 0x16. Description: they let the player design their own maze.
- Tabulae R01-R03, items 0x7020-0x7022 (28704-28706), type 0x17. Description: completed and ready to be submitted.
  - Type data: a 25-byte 5x5 cell map. 0xff open, 0xfe blocked, 0x00-0x07 an element cell.
  - M01 blocks cells 6 and 18. M02 and M03 have element cells.
- Maze Voucher 01-09, items 0x7040-0x7048 (28736-28744), type 0x18.
  Descriptions name the maze objective, for example "Sanitization Team Alpha." and "Materialization Team.".
  Type data: a rune compatibility bitset. Bit i allows rune 0x7080 + i (test `0x101ffae0`).
  Vouchers 01 and 02 allow runes 001-037 and forbid 038-077. Vouchers 03-09 allow between 17 and 62 runes.
- Maze Rune 001-119, items 0x7080-0x70F6 (28800-28918), type 0x19. 100 rune items exist in that range.
  Examples: 001 "Aquan.", 002 "Amorph.", 017 "Supreme Might.", 119 "Magic Burst.".
  Type data: byte 0 element (0xff means none, stored as 8); byte 1 rune category, used by the type filter.
- The client builds a rune table (`0x10664a60`, up to 0x200 entries) a few entries per frame (`0x101ff5f0`).
  Each entry packs element (low nibble) and category (high nibble). The window draws only after the table is ready.

### F7. Main window `prvdungp`

- Draw (`0x101ff6c0`) runs only when the picker is ready. It draws:
  - the voucher icon and name, emphasis colour 0x80509050;
  - a pulsing cell cursor;
  - the 25 cells (`0x101ff230`);
  - up to 12 placed runes (`0x101ff2d0`). A rune on a cell of its own element uses the match style; otherwise the normal style;
  - the held rune at the cursor.
- Input (`0x101ff8a0`, jump table `0x101ff9a0`). Menu input codes:
  - 1-4 move the cursor;
  - 5 places the held rune (`0x101ff040`). Success plays the confirm sound and returns to the list; failure plays the error sound;
  - 6 drops the held rune and plays the cancel sound;
  - 7 rotates the held rune through four orientations (`0x101ff200`);
  - 8 does nothing;
  - 9 selects a cell under the pointer.
- Readiness: `0x101fef90` computes the blocked-cell mask from the 0xfe cells (cell i is bit 24 - i). `0x101fe8a0` decodes the exdata (F9).
- On show (`0x101fe760`): list mode 0 (voucher list) when editable, mode 2 when view only. The list sits beside the window.
  The grid origin is window +0x28, +0x38.

### F8. Voucher and rune list

- Voucher list (`0x101ffc60`): one row per unlocked voucher. Help line 677.
  The current voucher row uses emphasis 0x80509050 and gets the initial selection. Other rows use 0x80808080.
- Rune list (`0x101ffd70`): one row per unlocked rune that passes the type filter. Help line 678.
  - Runes the voucher does not allow: grey 0x80404040, help line 679.
  - Runes already attached: 0x80509050. The held rune: 0x80804020.
- Filter row (`0x101ffc00`): help line 676. Type filter (`0x101ffb50`): -1 shows all categories; otherwise one category.
- Confirm and cancel (`0x10200200`):
  - The filter row opens the `prvdunsi` sub-list.
  - A grey row plays the error sound.
  - Rune list (mode 1): picks the rune up and moves focus to the grid.
  - Voucher list (mode 0): with no voucher, it sets the voucher. With a different voucher set, it asks yes or no first.
    The question is notice category 9 entry 246: "All Maze Runes will be removed.\nDo you wish to proceed?". Yes clears all runes.
  - View-only list (mode 2): confirm forwards a selection to two other menu objects (`[0x10579384]`, `[0x10579388]`). Open question 1.
  - Cancel in the rune list returns to the voucher list. Otherwise cancel closes the picker.
- Hover (`0x102000c0`) fills `bluehelp`:
  - a voucher, or a rune in voucher mode: the item description;
  - a rune in rune mode: text table 55691, entry rune_index * 64 + voucher_index.
    Entry 0: "The rune reads "Aquan."\nAquan-type foes will be lured\ninto the maze.". Voucher 2 adds "in higher proportion".
  - an attached rune: a preview of that rune.
- Help strings confirmed in `ROM/165/75.DAT`:
  676 "Narrow down list of Maze Runes by type.", 677 "Please select a Maze Voucher.",
  678 "Please select a Maze Rune.", 679 "This Maze Rune cannot be used with the current Maze Voucher.".

### F9. Commit on close and the tabula exdata contract

- Close (`0x101fe5c0`) sends c2s 0x0D8 only when all of these hold: editable, slot >= 0, ready, and the encoder (`0x101fec10`) reports a change.
  The encoder reports no change when no voucher is set or the exdata is unchanged. The window closes in every case.
- c2s 0x0D8 interoperability contract (pinned sender `0x100ec530`; LSB names it `GP_CLI_COMMAND_DUNGEON_PARAM`), size 0x28:
  - +0x04 u16: state +0x40e58, probably the own actor index;
  - +0x06 u16: tabula item id;
  - +0x08 u8: inventory slot;
  - +0x0C u32: state +0x3c440, probably the own character id;
  - +0x10, 24 bytes: the new exdata.
- Tabula exdata, 164 bits used, LSB-first (from the encoder and decoder `0x101fe8a0`):
  - bits 0-6: voucher index, item - 0x703F; 0 means no voucher;
  - bits 7-31: cell occupancy, cell i at bit 31 - i;
  - bits 32 + 9k: rune k index, 9 bits, item - 0x707F;
  - bits 140 + 2k: rune k rotation, 2 bits;
  - k = 0..11 in ascending cell order. At most 12 runes.
- The client sends no other packet for voucher or rune changes. Unlocks come only from 0x0AD.

### F10. Lower Jeuno events that open the picker

- Opcode 0x71 0x20 with operands 0x1002-0x1008 appears in `ROM/21/54.DAT`:
  - Shopfront, actor 17780944, event 20001 (code offset 39);
  - actor 17780947, events 20008 (offset 618) and 20009 (offset 965);
  - actors 17780949-17780957, events 20013, 20015 ... 20029 (offsets 458 and 680).
- Chatnachoq, actor 17780943, event 20030 has two 0x71 0x20 byte pairs (offsets 2687, 2722).
  Their operands (0x000c, then 0x8000 six times) do not fit the pattern. They are probably data, not instructions.
- The event path opens the picker view only (F3), so these events show a tabula supplied by the server. They do not edit it.
- Event lists per actor: 17780943 [10095, 20030, 20070]; 17780944 [20001]; 17780945 [20003];
  17780946 [20004-20007, 20070]; 17780947 [20008, 20009, 20070]; 17780958 [10096].
- The r1 notes cite order confirmation lines 9767-9781 in the Lower Jeuno dialog file. Not verified here.

### Not researched

The maze zones, the in-maze HUD and messages, Moblin Marbles display and the pouch lines (`ROM/27/72.DAT` 567-568, an LSB lead).

## Kuluu state (main `2cf67aba`)

- No s2c 0x0AD decoder. `ffxi-proto/src/map.rs` uses 0x0AD only as c2s `GUILD_SELLLIST`, which is a different direction.
- No c2s 0x0D8 sender. No tabula exdata codec.
- `ffxi-event/src/opcode_meta.rs`: `OP_MENU = 0x71` and `sub_size(0x71, 0x20) == Some(16)`. The VM steps over the instruction.
  No adapter opens a picker for sub 0x20 or closes one for 0x21.
- `ffxi-event/src/vm.rs`: Work_Zone exists and PENDINGNUM lands at index 2. The operands of F3 therefore read server values.
- `ffxi-dat/src/item_dat.rs`: `ITEM_DAT_VOUCHERS_AND_SLIPS = 55667`. Item names resolve (`Maze Tabula M01` test). Type data at +0x14 is not decoded.
- No `prvdungp`, `prvdunsi` or maze list. No reader for text table 55691.
- `kuluu-render/src/hud/currencies.rs` has a Moblin Marbles row.
- Bead `kuluu-next-f6s0.27.58` design: `MazeMongerPlugin` in the content group, optional in baseline, resources `MazeDungeonState`, `MazePickerRequest`, `MazeItemCatalog`.

## Staging

- Editable picker: `xi-trial` with your own leased pair. No server change is needed.
  1. Give your own character a Maze Tabula M01 (`!additem 28672`) and optionally an R01 (`!additem 28704`).
  2. LSB sends 0x0AD at login from stored unlocks. The trial image has no GM command for unlocks.
     Use the synthetic provider for unlocks (next item), or edit only your own character's stored unlocks.
  3. LSB has no 0x0D8 handler, so commits do not persist. Relog restores the old exdata. This is a staging limit, not reference behaviour.
- Unlock lists: lock server `xi-survey` with bundle `kuluu-next-4y3c` and fixture `maze-0x0ad-vouchers-runes`.
  It unlocks vouchers 28736-28737 and runes 28800-28802 and 28808. Inject after login and before opening the picker.
  Vouchers 01 and 02 allow the first four fixture runes.
  The fixture also unlocks rune 038 (item 28837, rune bit 37: byte +0x10 bit 5) for the grey row (kuluu-next-f6s0.27.58.6).
- Event view path: lock server `xi-survey`, fixture `maze-picker-shopfront-20001` (overlay on Shopfront 17780944, event 20001).
  It passes Work_Zone[2..9] as event parameters 0-7. See the event view recipe below.
  Fixture `maze-picker-chatnachoq-20030` is superseded. It now runs the stock `xi.mmm` handlers unless local variable `synMazeProbe` is set.
- In-maze surfaces: no provider. `ENABLE_MMM = 0` on the trial image, and LSB has no maze instance. Leave them `untested`.

## Paired-trial recipe (editable picker)

Preconditions: launcher baseline profile with verified settings, `server:lock` through `synthetic_provider.py lock acquire`, one leased pair.
Both characters hold Maze Tabula M01 in inventory. Use one Kuluu build and one reference per step. Capture both clients after each step.

1. Log in. Inject `maze-0x0ad-vouchers-runes`. Expect no visible change (F1).
2. Open the item menu and use the tabula. Expect `prvdungp` with the 5x5 grid (cells 6 and 18 blocked) and the voucher list beside it.
   Expect help 677 and two voucher rows.
3. Hover each voucher. Expect its item description in the help panel. Confirm the first voucher.
4. Expect the rune list with the filter row first and help 678. Record grey rows and help 679 on a grey row.
5. Hover a rune. Expect the 55691 text for that rune and voucher. Open the filter row and pick one type. Expect a shorter list.
6. Pick a rune. Rotate it once. Place it on an open cell. Place a second rune on a blocked cell and record the error sound.
7. Return to the voucher list and choose the other voucher. Expect confirmation 246. Answer No, then repeat and answer Yes. Expect empty cells.
8. Place one rune and close the picker. Capture packets. Expect one c2s 0x0D8 with the exdata of F9.
9. Reopen without change and close. Expect no 0x0D8.
10. Use an R01 tabula, if staged. Expect the view-only list. Record what confirm does (open question 1).
11. Cleanup: relog, remove staged items from your own characters, then `lock release`.

## Event 20001 decode (survey-485f-h88)

Static decode of `ROM/21/54.DAT` block 173 (sha256 `94a10cf7...3956`) with the Kuluu event container and VM IF semantics.
Text is `ROM/25/54.DAT` (sha256 `ed041909...375b`), XOR 0x80, entries 9767-9781.

| Code offset | Operation | Observable |
|---|---|---|
| +7 to +34 | Split Work_Zone[2] (p0): bits 0-15 tabula id, bits 16-23 gil / 10, bits 24-31 C.C. points | none |
| +39 | 0x71 0x20 with Work_Zone[2..8] (p0-p6) | picker view of the supplied tabula |
| +60 | message 9767, C.C. points in parameter 8 | "You are about to order a maze with your specified settings. Proceed? (You have accumulated <n> C.C. points.)" |
| +64 | 0x71 0x21 | picker closes |
| +64 to +94 | query 9768, then query 9769 with the gil cost | "Order this maze?" Yes/No; "This transaction will require <gil> gil." |
| +95 | No at 9768 | event ends without a message |
| +268 | Cancel at 9769 | 9771 "You have canceled your maze order." |
| +103 | Proceed: Work_Zone[9] (p7) >= cost | 9776 "Your request for entry is being considered...", then a wait for the server |
| +116 | Proceed: p7 < cost | 9781 "You lack the gil necessary to order this maze." |
| +145 | server reply word, L0 == 4 | 9770 "Now entering the maze." and scheduler animations (inferred) |

This answers open question 8 statically and gives the parameter map for open question 4. A reference run still confirms both.

## Paired-trial recipe (event view, `maze-picker-shopfront-20001`)

Preconditions: launcher baseline profile with verified settings, `server:lock` through `synthetic_provider.py lock acquire` with bundle `kuluu-next-4y3c`, one leased pair.

1. Place both characters in Lower Jeuno (245) at (-89.0, -0.1, -207.0), facing the Shopfront (-90.092, -0.100, -208.202).
2. Optional: inject `maze-0x0ad-vouchers-runes`. Event view does not need it.
3. Talk to the Shopfront. Expect the view-only picker: M01 grid (cells 6 and 18 blocked), voucher 01, rune 001 on cell 12.
   Expect 9767 with 5 C.C. points. Capture both clients.
4. Advance the message. Expect the picker to close and query 9768 Yes/No. Answer No. Expect the event to end silently.
5. Talk again and answer Yes. Expect query 9769 with 100 gil. Choose Cancel. Expect 9771.
6. Talk again, Yes, Proceed. Expect 9776, then the event ends after the fixture reply (reply word 0).
7. `!exec player:setLocalVar('synFunds',50)`, talk, Yes, Proceed. Expect 9781.
8. Record any difference in order (picker before or with 9767) and the 0xA7 wait behaviour. Cleanup: relog, `lock release`.

Kuluu expectation today: the VM steps over 0x71 0x20 and 0x21, so Kuluu shows the messages and queries without a picker (row 11 `missing`).

## Proposed rows

| Family | Scenario | Suggested status | Reason class |
|---|---|---|---|
| items | Maze Tabula M01 from the item menu opens the editable maze picker (`prvdungp`) | missing | needs-fix |
| content | Maze picker voucher list: unlocked vouchers, current-voucher emphasis, help 677 and item descriptions (synthetic provider) | missing | needs-fix |
| content | Maze picker rune list: filter row, grey incompatible runes with help 679, attached and held emphasis (synthetic provider) | missing | needs-fix |
| content | Maze picker type filter sub-list `prvdunsi` narrows the rune list | missing | needs-fix |
| content | Maze picker rune help text from table 55691 for the selected voucher (synthetic provider) | missing | needs-fix |
| content | Maze tabula 5x5 grid: blocked cells, rune placement, rotation, element match style and error sound | missing | needs-fix |
| content | Maze voucher change asks notice 246 and clears runes on Yes | missing | needs-fix |
| content | Maze picker close sends c2s 0x0D8 with the encoded tabula only after a change | missing | needs-fix |
| content | Maze Tabula R01 opens the picker view only | untested | undecided |
| content | s2c 0x0AD alone changes nothing visible (synthetic provider) | untested | undecided |
| content | Shopfront event 20001 shows a server-supplied tabula view only, Lower Jeuno (synthetic provider) | untested | undecided |
| content | Maze Monger in-maze messages and HUD | untested | undecided |

Kuluu ignores 0x0AD, so the `untested` 0x0AD row may coincide by accident. Score it only from a paired trial.

## Proposed mechanism Beads

1. Decode s2c 0x0AD into `MazeDungeonState`.
   - Design: owner `kuluu-session` decode; resource `MazeDungeonState { vouchers: [u8; 8], runes: [u8; 64], present: bool }` read by `MazeMongerPlugin`.
     Replace the whole state per packet; emit no UI event. Reset on logout. Profile: baseline.
   - Acceptance: decoder test for the fixture (vouchers {28736, 28737}, runes {28800, 28801, 28802, 28808}); test that bytes +0x4C are ignored.
2. Maze item catalog from DAT 55667 and text table 55691.
   - Design: owner `ffxi-dat`; `MazeItemCatalog` with tabula cell maps, voucher compatibility bitsets, rune element and category.
     Add a reader for table 55691 indexed rune_index * 64 + voucher_index. Derive both from the installed DATs at run time.
   - Acceptance: tests for M01 blocked cells 6 and 18, a voucher bitset, rune 001 element and category, and table entry 0.
3. Tabula exdata codec and c2s 0x0D8.
   - Design: owner `kuluu-session` (`MazeTabula` encode and decode per F9) plus a c2s 0x0D8 builder in `ffxi-proto`.
     Send only on close when editable, slot >= 0 and the encoding changed. Profile: baseline.
   - Acceptance: round-trip tests at 0, 1 and 12 runes; byte test of a 0x28-byte packet; no packet for an unchanged close.
4. Maze picker UI plugin.
   - Design: `MazeMongerPlugin` in the content group, optional in baseline as the Bead says.
     Main window, voucher and rune list, help panel and `prvdunsi` filter. Share the list and help presenter with the Blue Mage set list if one exists.
     States: voucher list, rune list, holding, view only. Order: input, then picker state, then presenter. Close and clear state on event end and zone.
     Use Bevy UI flexbox or grid, shared spacing tokens and Kuluu-owned assets. Use reference frames for order, grouping and rough proportion only.
   - Acceptance: system tests for each F7 and F8 input path; rendered checks against recipe steps 2-7; composition check that the item menu is unchanged without the plugin.
5. Item menu and event VM adapters raising `MazePickerRequest`.
   - Design: the item menu raises `MazePickerRequest { item, slot, exdata, editable }` for item types 0x16 and 0x17.
     The event VM adapter raises it for 0x71 0x20 (operands from Work_Zone, slot -1, view only) and a close for 0x71 0x21.
     The VM keeps stepping 16 and 2 bytes when no plugin consumes the request.
   - Acceptance: VM test that 0x71 0x20 raises the request with seven resolved operands and consumes 16 bytes; item menu test for both types.
6. Retarget the picker fixture to Shopfront (harness only).
   - Design: owner `scripts/synthetic-provider`. Replace `maze-picker-chatnachoq-20030` with an overlay on Shopfront 17780944 event 20001.
     Pass the tabula item id and six exdata dwords as event parameters 2-8. Label it "synthetic provider (not LSB-produced behaviour)".
   - Acceptance: registry check passes; one reference run shows the view-only picker from the overlay.
   - Status (survey-485f-h88, 2026-12-02): fixture `maze-picker-shopfront-20001` added; registry tests pass. The reference run is the recipe above.

## Open questions

1. View-only confirm forwards a selection to `[0x10579384]` and `[0x10579388]`. Do these return a result to the running event?
2. The list title comes from message category 0xd entry 0x96. A live capture resolves its text.
3. Which item menu command opens the picker for a tabula (use, check or another command)?
4. How do the LSB event parameters map onto Work_Zone[2..8] for the overlay? Static answer: `startEvent` parameter n lands in Work_Zone[2 + n] (decode above). Verify with a reference run before scoring row 11.
5. The in-maze HUD, messages and maze zones are not researched. No staging provider exists for them, so they stay `untested`.
6. Is a forbidden rune also hidden when the filter is "all", or always listed grey? The builder suggests grey; a trial confirms it.
7. The 0x0AD layout has 64 voucher bits and 512 rune bits, but only 9 vouchers and 100 runes exist. Are the other bits ignored?
8. Order confirmation lines 9767-9781 in the Lower Jeuno dialog file: decoded statically (event 20001 table). A reference run confirms the text and order.
