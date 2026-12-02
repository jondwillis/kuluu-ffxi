# Trust Ascension: spending alter ego points, static research (2026-12-02)

Static research by survey-e1c4-zz51 for census gap 501, owner Bead kuluu-next-f6s0.27.2.
No client, server or lease was used. This pass extends `docs/trust-ascension-research-20261202.md` (gap 313).
It describes behaviour in our own words. Wire and DAT layouts are stated exactly as interoperability contracts.
Addresses are locators in the pinned build only. Kuluu code must not use them.

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044 (Mac mini) |
| Reference | `reference/xi-on-anything` pin 4cb22de, no local changes used |
| Build | game 30261102_0 (`build/game-installs/30261102_0`), `FFXiMain.dll` SHA256 prefix d809ebe333019395 |
| Method | Instruction comments in `generated/all/funcs_*.c`, read as a disassembly. Image base 0x10000000. DATs read with scratch scripts in `artifacts/zz51/` (not committed). |
| Settings | Not applicable (static). No graphics, font or addon state was involved. |
| Menu sheet | `ROM/119/51.DAT` (file 39542), SHA256 e488c2ca6eb41547534faa56ac92ade7b3f7083e68d36aeda383debf7994bb57 |
| Menu help (table 0xb) | `ROM/165/75.DAT` (file 55651), SHA256 29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b |
| Menu words (table 0xc) | `ROM/165/77.DAT` (file 55653), SHA256 4e188fbceba49f20cc67ee8b6cf388cfc1d93abdd00ccf756dd9a4e5a8dab06d |
| Menu sentences (table 0xa) | `ROM/97/38.DAT` (file 50), SHA256 b0a2965329a08404094c0df1a370d423c638c2cb65f15e32dbd9495ca7fcce33 |
| System messages | `ROM/165/70.DAT`, SHA256 461a985be105cfc30a80d5ac3614bfad8b166b6970e556bb6caac3c896190828 |
| Basic messages | `ROM/27/72.DAT`, SHA256 c244b049f7998d4e7a36868e30c650ea022be82a1e8ad9c07fc0d1d259b82233 |
| Category caps | `ROM/384/118.DAT` (512 B), SHA256 0516ad230426f96e2fa75f7dba1fb7377fe6b6b0b2bdd868bfd1b6cd50a714eb |
| Category groups | `ROM/384/119.DAT` (288 B), SHA256 09cff694589e91c8989606b2d9968e563aaf415c873a9dec49ff4f88b6d403b2 |
| Category names, English | `ROM/384/121.DAT` (file 55683), SHA256 fa14b4245302b7757122bc97439e880e24816ecd94bc5a2e50bcfc62ae609cd0 |
| Category names, Japanese | `ROM/384/120.DAT` (file 55563), SHA256 ff09ff5664b3c01fcc62815e7c84c15e9aed1f1bdbce2e53a9a5a935652a6ccb |
| October layouts | `docs/feature-census-layout-data.json` (game 30261006_0, DLL prefix 042884888eea4fad) |
| LSB hint (not an authority) | `vendor/server` partial tree (last commit 2021d91d; trial image label 73e01519) |

The language file table at 0x1038b610 maps resource 0xa to file 50, 0xc to 55651, 0xd to 55652, 0xe to 55653 and 0x20 to 55683.
Menu table 0xc loads resource 0xe (loader near 0x10155348). So table 0xc is `ROM/165/77.DAT`.

## Observable specification

### S1. Menu path and gates

- Path: Status > "Trust Ascension" > `fe_main` row 1 "Alter Ego Points" > `fp_cat` > `fp_cat2` > Yes/No dialog.
- The Status row and `fe_main` row 1 gates are in the gap 313 document (F2, F3).
  Row 1 needs main job level 99 or more and key item 3361 "cipher bracelet".
- `fp_cat` and `fp_cat2` make no level or key item test of their own.
- Each window sets an edit-allowed flag on open. It is true only in a Mog House (0x101cd640) and when 0x10097d50 returns false.
- Outside the Mog House the windows open and show data. Confirm on a category is refused (S4).

### S2. `fp_cat`: the group list

- Layout: `ROM/119/51.DAT` chunk at 0x29f990. Window 366 x 190, 11 row slots of 16 px, help 75.DAT 1097.
- Instance [0x105795f8], vtable 0x10335ce0, init 0x1014cd20, close 0x1014cda0.
- On open, the client sends c2s 0x0C2 if no s2c 0x08E has arrived this session (flag bit 0x10, getter 0x1014cc00).
- On open it also opens `fp_info` (S5). On close it closes `fp_info`.
- Rows come from the group table (S7). A group is listed when its id and first category are not zero.
- Pinned rows, top to bottom: "HP/MP", "Attributes", "Skills". Groups 4 to 7 are empty and not listed.
- Cursor move writes the group description to the shared description line ([0x10664858]).
  All three descriptions read "Valid from Lv. 99 or higher.".
- Confirm plays the confirm sound, keeps the cursor row, and opens `fp_cat2` for that group.
- Cancel closes `fp_cat` (and `fp_info`).

### S3. `fp_cat2`: the category list

- Layout: chunk at 0x29fce0. Same size and position as `fp_cat`. 10 row slots, help 75.DAT 1098.
- Instance [0x105795fc], vtable 0x10335d50, init 0x1014d140, close 0x1014d1b0.
- On open it sends c2s 0x0C2 if no 0x08E has arrived. The cursor starts on row 1.
- It registers a redraw callback for s2c 0x08E. Each new 0x08E rebuilds the rows and keeps the cursor row. Close removes the callback.
- Rows: the group's categories in table order (up to 16).
  - HP/MP: Max HP (8), Max MP (9).
  - Attributes: STR, DEX, VIT, AGI, INT, MND, CHR (10 to 16).
  - Skills: Combat Skills (17), Magic Skills (18).
- Four columns per row:

| Column | Content | Source |
| --- | --- | --- |
| 1 | category name | 384/121 entry 2 x id |
| 2 | current level, `%d` | 0x08E `Upgrades[id]` |
| 3 | cap, `/%d` | 384/118 cap byte (60 for all pinned categories) |
| 4 | cost: the word "NEXT", then `%d P` | 165/77 entry 90; 0x08E `Costs[id]` |

- Cursor move writes the category description (384/121 entry 2 x id + 1) to the description line.
  Example: "Uses 1 alter ego point to increase the alter ego's Max HP by 5."
- Colours (ARGB as drawn, for emphasis only):
  - Not edit-allowed, or no 0x08E yet: every column dim grey. The cost column is not drawn.
  - Edit-allowed and 0x08E received: name, level and cap in normal text.
  - Maxed (level >= cap): level and cap in the blue highlight colour (0x802060a0). Cost is not drawn.
  - Not maxed: cost drawn in normal text. It is dim when `Points < Costs[id]`.
- A cost of 0 is drawn as "0 P" and counts as affordable. Only a maxed row hides the cost.

### S4. Confirm, cancel and the Yes/No dialog

- Cancel, or confirm with no valid row: close `fp_cat2`, back to `fp_cat`.
- Confirm when not edit-allowed: show 70.DAT 178 "That command cannot be used outside of your Mog House." and play the error sound.
- Confirm on a maxed or unaffordable row: nothing happens. No sound, no message, no packet.
- Confirm on a valid row: confirm sound, then open the shared Yes/No window `merityn` (the merit-point dialog).
  - Text: 97/38.DAT entry 123, with the cost and the category name substituted.
  - Example: `Use 4 alter ego points to raise your "Max HP" by one level?`
  - The noun follows the cost: "point" for 1, "points" otherwise.
  - The dialog opener sets its cursor to item 2 (0x1011a320 with 2). Which button that is remains open (Q1).
- Yes sends c2s 0x0C1 with the category id. No closes the dialog and sends nothing.
- The client changes no local value after Yes. Only the next s2c 0x08E redraws the list and the balance.

### S5. `fp_info`: the balance

- Layout: chunk at 0x29fff0, 112 x 40. Instance [0x10579600]. Draw 0x1014d780.
- It draws `Points/1000` (for example "50/1000"). The 1000 is fixed in the client.
- It uses the blue highlight colour when `Points >= 1000`, else normal text.
- `fp_help` (chunk 0x2a0060) has no DLL reference. The census excludes it.

### S6. Wire contracts

All offsets are from the start of the packet, including the 4-byte header.

c2s 0x0C2 (sender 0x100e5180): 4 bytes, header only. Requests s2c 0x08E.

c2s 0x0C1 (sender 0x100e5140): 8 bytes.

| Offset | Type | Name | Client use |
| --- | --- | --- | --- |
| 0x00 | u16 | id/size | opcode 0x0C1 |
| 0x04 | u16 | category | category id (8 to 18 in the pinned tables) |
| 0x06 | u16 | not written | left as the buffer held it |

s2c 0x08E (handler 0x100e51b0): 104 bytes. Each packet replaces the whole table.

| Offset | Type | Name | Client use |
| --- | --- | --- | --- |
| 0x04 | u16 | Points | balance in `fp_info`, affordability test |
| 0x06 | u16 | unknown | stored, no reader found |
| 0x08 | u8[32] | Upgrades | level per category id |
| 0x28 | u16[32] | Costs | next-level cost per category id |

The handler sets received bit 0x10 at state +0x40e65 and calls the `fp_cat2` redraw callback when one is set.
The same layout is in the registered fixture `trust-ascension-points-0x08e`. The recomp now confirms it.

### S7. Data tables

- `ROM/384/118.DAT`: 4-byte records at offset 4 x id: u16 sub-index, u8 flag (1), u8 cap. Ids 8 to 18 have cap 60.
- `ROM/384/119.DAT`: 8 records of 36 bytes: u16 group id, u16 pad, u16 categories[16].
  Group 1: 8, 9. Group 2: 10 to 16. Group 3: 17, 18. Groups 4 to 7: empty.
- `ROM/384/121.DAT` (d_msg, language resource 0x20): entry 2 x group id is the group name, entry 2 x group id + 1 its description.
  Entry 2 x category id is the category name, entry 2 x category id + 1 its description.
  Max HP rises by 5 a level, Max MP by 2, every other category by 1.
  Entries 8 to 15 and 38 onward hold Japanese placeholder names.
- 75.DAT 1096 to 1098: help for `fe_main` row 1, `fp_cat` and `fp_cat2`.
- 27/72.DAT entry 828: "<code 0x7F 0xB7, parameter 0> attribute increased to <number, parameter 1>."
  Code 0x7F 0xB7 is not decoded. It probably names the category from parameter 0 (Q3).

### S8. What the client does not do

- The client does not test the 1000 cap before it sends c2s 0x0C1.
- The client has no handler for message 828 in these windows. A server-sent 828 line goes to the chat log only.
- `fp_cat2` sets a debounce byte to 0 and only decrements it. It has no effect.

## Server lead (not an authority)

- The vendored `vendor/server` tree is partial. It has the enum entries (c2s 0x0C1, s2c 0x08E) and the 0x08E class.
- That class fills `Points` from `char_points.alter_ego_points` and writes zeros to every `Upgrades` and `Costs` entry.
- The vendored tree has no c2s 0x0C1 or 0x0C2 handler file and no 0x08E send site.
- The 2026-11-29 gap triage read upstream LSB: c2s 0x0C1 checks category 8 to 18, Mog House, key item 3361 and main job 99.
  It then echoes 0x08E without spending. Message 828 is commented out there.
- With such a server, every row shows level 0 and "NEXT 0 P", and every row is confirmable.
  After Yes the server answers with the same zero table. No spend is observable without the synthetic provider.

## What the synthetic provider needs for a spend

1. A follow-up fixture `trust-ascension-points-0x08e-after-spend`: the base fixture with Points 46, Max HP level 4 and Max HP cost 5.
2. Inject it after the client sends c2s 0x0C1. The server's own echo arrives first, so inject after a short delay
   (`python3 scripts/synthetic_provider.py inject-command --delay 2 trust-ascension-points-0x08e-after-spend`).
3. An optional chat line: `!exec player:messageBasic(828, 8, 4)`. The parameter order is a guess (Q3).
4. A balance fixture `trust-ascension-points-0x08e-cap`: Points 1000, to check the `fp_info` highlight.
5. Register the new fixtures in `scripts/synthetic-provider/registry.json` under bundle kuluu-next-ak76 before the hold.

## Kuluu state (main `232ca3a4`, read only)

- `kuluu-render/src/hud/status_text.rs`: the Status row label and help (`AlterEgoRow`, 76.DAT 201, 75.DAT 1096/1099).
- `kuluu-render/src/hud/status_panel.rs` and `kuluu-render/src/hud/menu.rs`: the row is listed as `StatusEntryKind::AlterEgoPoints`.
- `kuluu/src/view_native/text_input/status_menu.rs` (about line 158): the row is always dim and confirm does nothing.
- `ffxi-proto/src/map.rs`: no constant or builder for c2s 0x0C1 or 0x0C2. No decoder for s2c 0x08E. The packet is ignored.
- `ffxi-dat`: no reader for `ROM/384/118`, `119` or `121`. The generic d_msg reader (`ffxi-dat/src/dmsg.rs`) can read 121.
- `ffxi-dat/src/sysmes.rs`: code 0x7F 0xB7 is unknown. Message 828 composes as not fully rendered.
- No `fp_cat`, `fp_cat2`, `fp_info` window and no Yes/No flow for this feature.

## Paired-trial staging recipe (lock bundle kuluu-next-ak76)

Run inside one `server:lock` hold. Use one leased trial character per client. Lease before any edit.

1. Record the character's main job and level, key items and `char_points.alter_ego_points`.
2. In the Mog House: set main job level 99 and `!addkeyitem 3361`.
3. Open Status > Trust Ascension > "Alter Ego Points". Record `fp_cat` rows, help 1097, descriptions and "N/1000".
4. Record the c2s 0x0C2 on first open, and the server's own 0x08E answer.
5. Open "HP/MP". Inject `trust-ascension-points-0x08e`. Expect Max HP "3 /60 NEXT 4 P" and Max MP "60 /60" in blue with no cost.
6. Back out. Open "Attributes" and "Skills". Expect STR cost 2, Combat Skills "5 /60" cost 6, Magic Skills cost 75 dim.
7. On Magic Skills, press confirm. Expect nothing: no sound, no dialog, no packet.
8. On Max MP, press confirm. Expect nothing.
9. Open "HP/MP" again, select Max HP and confirm. Record the dialog text, button labels and the default button.
10. Choose No. Expect no packet. Confirm again and choose Yes. Record c2s 0x0C1 bytes (category 8 at offset 4).
11. Inject `trust-ascension-points-0x08e-after-spend`. Expect "46/1000" and Max HP "4 /60 NEXT 5 P", cursor kept.
12. Optional: run the 828 line (step 3 of the provider list). Record the chat text and colour.
13. Inject `trust-ascension-points-0x08e-cap`. Expect "1000/1000" in the highlight colour.
14. Leave the Mog House. Open the windows and confirm Max HP. Expect 70.DAT 178 and the error sound, no dialog.
15. Inject `trust-ascension-points-0x08e-empty`, then `-cleanup`.
16. Cleanup: `!delkeyitem 3361`, restore the job level, zone or relog. Lock release resets the database and reports the checksum.

Capture packets on both clients. Compare Kuluu screenshots with the reference at each step.

## Proposed scorecard rows

| Family | Scenario | Suggested status | Reason class |
| --- | --- | --- | --- |
| status | Alter Ego Points group list: three rows HP/MP, Attributes, Skills, help 1097 and group descriptions | missing | needs-fix |
| status | Alter Ego Points balance window "N/1000", highlight at 1000 or more | missing | needs-fix |
| status | Alter Ego Points category list: name, level, "/60" and "NEXT n P" columns, descriptions (synthetic provider) | missing | needs-fix |
| status | Alter Ego Points category list colours: maxed blue without cost, unaffordable cost dim | missing | needs-fix |
| status | Alter Ego Points list sends c2s 0x0C2 on first open when no 0x08E has arrived | missing | needs-fix |
| status | Alter Ego Points confirm on maxed or unaffordable row does nothing | missing | needs-fix |
| status | Alter Ego Points confirm outside the Mog House shows 70.DAT 178 with the error sound | missing | needs-fix |
| status | Alter Ego Points Yes/No text 97/38 entry 123 with cost and name, default button | missing | needs-fix |
| status | Alter Ego Points Yes sends c2s 0x0C1 with the category id; No sends nothing | missing | needs-fix |
| status | Alter Ego Points list and balance redraw on a new 0x08E, cursor kept (synthetic provider) | missing | needs-fix |
| chat | Basic message 828 "<category> attribute increased to N." | untested | undecided |

The existing excluded row "Master Levels and Trust Ascension pages with the unlocks" can split into these rows and the gap 313 rows.

## Proposed needs-fix Beads

1. Decode s2c 0x08E and build c2s 0x0C1 and 0x0C2.
   - Design: owner `ffxi-proto` (`map.rs` constants and builders, a decoder module). Encode the S6 layouts directly.
     Keep the u16 at 0x06 as an opaque field. Leave bytes 6 and 7 of 0x0C1 zero and record that as a port choice.
   - Acceptance: decoder test on `trust-ascension-points-0x08e`; byte tests for both requests.
2. `AlterEgoPointsState` session resource.
   - Design: owner `kuluu-session`. Fields `points`, `upgrades: [u8; 32]`, `costs: [u16; 32]`, `received`.
     Replace the whole table per packet and emit an `AlterEgoPointsUpdated` event. Keep across zones. Clear on logout.
     Expose a request contract that sends 0x0C2 once when `received` is false. Profile: baseline.
   - Acceptance: tests for replace, received flag, logout clear and one-shot request.
3. Alter ego category data.
   - Design: owner `ffxi-dat`. Read 384/118 caps, 384/119 groups and the language names file at run time.
     Select the names file through the language resource table, not a fixed path.
   - Acceptance: data tests for three groups, 11 categories, cap 60 and the "Max HP" name and description.
4. `AlterEgoPointsPlugin` windows.
   - Design: menu feature group (`NativeCommandMenuPlugins`), baseline. Windows `fp_cat`, `fp_cat2` and `fp_info`.
     Entry: an event from the `fe_main` row 1 owner (gap 313 Bead 4). Without this plugin, row 1 stays inert.
     Gates: edit-allowed from the Mog House contract. Refusal uses the system message contract for 70.DAT 178.
     Confirm reuses the merit-point Yes/No presenter if one exists. Otherwise add a shared Yes/No plugin first.
     Order: menu input, then `AlterEgoPointsState` apply, then window state, then presenter.
     Cleanup: close all windows and any open dialog on logout and zone. Remove the redraw subscription on close.
     Text and chrome are Kuluu-owned scalable assets. Layout uses Bevy UI flexbox or grid with shared spacing tokens.
   - Acceptance: system tests for S2 to S5 input paths; a rendered check against recipe steps 3 to 14.
     Composition checks: Status menu and `fe_main` unchanged when the plugin is omitted; one owner of the Yes/No dialog.
5. Basic message code 0x7F 0xB7.
   - Design: owner `ffxi-dat/src/sysmes.rs`. Collect reference evidence first: the formatter case for 0xB7 in the pinned build.
     Then compose the name from the alter ego category data.
   - Acceptance: compose test for entry 828; paired chat line from recipe step 12.

## New census gaps

1. Basic message 828 "<category> attribute increased to N." The code 0x7F 0xB7 is not decoded in Kuluu. Owner: chat family.
2. Correction, no new gap: `docs/synthetic-provider.md` line 186 says `fp_cat`, `fp_cat2` and `fp_info` are new in November.
   The October layout census (30261006_0) already contains them and `fp_help`. Only the `fe_*` windows are new.
3. Fixture follow-up: `trust-ascension-points-0x08e-after-spend` and `-cap` are not registered (provider step 5).
4. Correction, no new gap: the fixture `trust-ascension-points-0x08e` expects a dim name for Magic Skills.
   This pass reads the list builder (0x1014d410) as dimming only the cost column. The name keeps normal text. The trial decides.

## Open questions

1. Which button does the `merityn` dialog select first: item 2 is set, but the item order is not traced.
2. What is the u16 at s2c 0x08E offset 0x06? No reader was found.
3. What does code 0x7F 0xB7 render, and which 828 parameter holds the category and which the level?
4. Does the retail server send message 828, a new 0x08E, or both after c2s 0x0C1? LSB cannot answer.
5. What does 0x10097d50 test? It blocks editing even in the Mog House (shared with gap 313).
6. Does an open Yes/No dialog survive a new 0x08E? The redraw callback rebuilds only the list.
7. All rendering is unobserved. Every row needs a live paired trial.
