# Trust Ascension: static research (2026-12-02)

Static research by survey-e1c4-zz4 for census gap 313, owner Bead kuluu-next-f6s0.27.2.5.
No client, server or lease was used. This pass extends the earlier static passes listed on the gap.
It describes behaviour in our own words. Wire layouts are stated exactly as interoperability contracts.

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044 (Mac mini) |
| Reference | `reference/xi-on-anything` pin 4cb22de, no local changes used |
| Build | 2026-11-02, game 30261102_0 (`build/game-installs/30261102_0`), `FFXiMain.dll` SHA256 prefix d809ebe333019395 |
| Method | Instruction comments in `generated/all/funcs_*.c`, read as a disassembly. Image base 0x10000000. DAT tables read with local scratch scripts. |
| Settings | Not applicable (static). No graphics, font or addon state was involved. |
| Menu sheet | `ROM/119/51.DAT` (file 39542), SHA256 e488c2ca6eb41547534faa56ac92ade7b3f7083e68d36aeda383debf7994bb57 |
| Menu help | `ROM/165/75.DAT` (file 55651), SHA256 29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b |
| Menu labels | `ROM/165/76.DAT` (file 55652), SHA256 ebd5bea49e55e89c74b19309c60f2835fad0f6fc089846838cc8fb9a57cc8217 |
| System messages | `ROM/165/70.DAT`, SHA256 461a985be105cfc30a80d5ac3614bfad8b166b6970e556bb6caac3c896190828 |
| Items | `ROM/217/21.DAT` (file 55667), SHA256 7bde32c64dbf0675ad8434fa0850edd786675b806ed6328661ecd47946457c10 |
| Key items | `ROM/175/35.DAT` (file 55714), SHA256 0ba53b2f9f41019c60665b65b86b886edc1750cd2a3858bbcd0a33395f1074e5 |
| RoE objectives | `ROM/307/16.DAT` (file 55672), SHA256 b2a8886cd83a02943b563ba812a00d61e59a38c19bf5232262bb953caa6fa31e |
| RoE categories | `ROM/307/24.DAT` (file 55673), SHA256 245aa59082addd0db06736b8f047b4ef6709960a71fc47d266217929ee7400f2 |
| LSB hint (not an authority) | `vendor/server`: a 0x08F packet class with no sender; c2s 0x0C5 and 0x0C6 handlers report "not implemented" |

The October install 30261006_0 is not present on this host. November-only claims come from `docs/november-game-data-diff.json` and `docs/feature-census-discovery-audit.json`.

## Findings

### F1. The pinned build has a full Trust Ascension surface

The pinned build has three Trust Ascension windows: `fe_main`, `fe_equip` and `fe_inven`.
All three layouts are November additions to `ROM/119/51.DAT` (404 to 407 records).
The older alter ego point windows (`fp_cat`, `fp_cat2`, `fp_info`) predate November and belong to gap 501.
The surface reaches the server through s2c 0x08E, s2c 0x08F, c2s 0x0C2, c2s 0x0C5 and c2s 0x0C6.

### F2. Status menu row (`statcom2`)

- `statcom2` row index 0xc opens `menu    fe_main` (push at 0x1014a2e3; name string at 0x10372988).
- The row uses windowps frames 845 and 846, a baked "Trust Ascension" label, and help 75.DAT 1099.
- Row text is 76.DAT entry 201 "Trust Ascension". In October the row read "Alter Ego Points" with help 1096.
- The row reset 0x1014a020 dims rows 3, 4, 5, 12 and 13 on each open.
- 0x1014a0b0 then enables the last row when two tests pass. It runs once per open (flag at +0x16).
  - The main job level is 99 or more. The level is the byte at [0x104867f1], from s2c 0x061 byte 0x0D.
  - The player holds key item 3361 "cipher bracelet" or key item 3375 "Celestite Case" (ownership test 0x10097e80).
- A dim row does not open the window. This matches the matched scorecard row "Enter opens nothing" without the unlock.

### F3. Main window `fe_main`

- Layout: a kind 0x30 chunk at `ROM/119/51.DAT` offset 0x2a00e0. It has 7 items. Up and down wrap.
- Opener f_1014cb40, vtable 0x10335680. The constructor is near 0x10147c8f.
- Each item draws a baked label pair (normal, selected) from windowps frames 843/844 and 847..858.
- Row labels, top to bottom: "Alter Ego Points", "Tank", "Melee Fighter", "Ranged Fighter", "Offensive Caster", "Healer", "Support".
- Row help, top to bottom: 75.DAT 1096, 1100, 1101, 1102, 1103, 1104, 1105.
- No row is labelled "Faith Points". That phrase appears only in help 1099 on the Status row.
- Row draw 0x1014caa0 first dims rows 1 to 7. With main job level 99 or more:
  - Key item 3361 enables row 1 ("Alter Ego Points").
  - Key item 3375 enables rows 2 to 7 (the six types).
- Select 0x1014cb50 uses a jump table at 0x1014cbe4.
  - Row 1 opens `fp_cat`, the alter ego point categories (gap 501).
  - Rows 2 to 7 open the type editor (F4) with type 0 to 5 in row order.

### F4. Type editor windows `fe_equip` and `fe_inven`

- Opener 0x10117360 stores the type at +0x58. It opens `fe_inven` (string 0x1036d1b0), then `fe_equip` (string 0x1036d19c).
- Init 0x101173d0, vtable 0x10334000:
  - If no s2c 0x08F has arrived yet (test 0x10117ad0), it sends c2s 0x0C6 through sender 0x100e5260.
  - It sets the edit-allowed flag (+0x50). Editing needs the Mog House zone flag (0x101cd640) and a false result from 0x10097d50.
  - The title is 76.DAT entry 201 "Trust Ascension" (message category 0xd, entry 0xc9).
- `fe_equip` has 10 rows. `fe_inven` shows 11 rows at a time. Neither layout carries frames or help.
- Slot row draw 0x10117580 loops over the 10 slots of the current type.
  - Kind 0 draws an empty row. The slot is locked.
  - Kind greater than 0 draws a badge in column 0. It is keytops3 frame 565 + Kind. Frames 566..580 show "Lv" with digits 1 to 15.
  - Column 1 shows the name of item 29424 + Equipped, or nothing when Equipped is 0.
- Help for each slot row is 75.DAT 1106 + type (0x101179d0 returns 0x452..0x457).
  These texts repeat 1100..1105 and add " Effects vary based on slot level."
- Type paging (input handler near 0x10117960):
  - Input action 0xB6 in group 0x3E moves to the previous type, (t + 5) mod 6.
  - Input action 0xB5 in group 0x3E moves to the next type, (t + 1) mod 6.
  - The keys are Ctrl+Alt+Left and Ctrl+Alt+Right.
  - A further branch focuses `fe_inven` when no slot is pending and plays a cursor sound. Its key is numpad +.
  - Observed keys and cursor rules: docs/trust-ascension-editor-reference-observations-implement-084c-w54-20261224.json.
- Confirm on a slot (0x10117750):
  - On a Kind 0 slot it plays the error sound (0x10037c50) and does nothing else.
  - With no pending pick, it records the slot and moves focus to `fe_inven`.
  - With a pending pick from `fe_inven` (window [0x104e2d24], +0x50 not negative):
    - If editing is not allowed, it shows 70.DAT 178 "That command cannot be used outside of your Mog House." and plays the error sound.
    - If the picked item is already in that slot, the slot is cleared (Equipped becomes 0). Otherwise the slot takes the picked item.
    - It then commits through 0x10117b70 (F5, c2s 0x0C5) and plays the confirm sound (0x10037b90).
- Cancel clears a pending pick (sound 0x10037bf0). With no pending pick it closes the editor (0x101173b0).
- `fe_inven` lists owned Celestite (0x10117e60 through 0x10118110), from the Owned mask in 0x08F.
  - 0x10118150 draws Celestite that is equipped in the current type in green (colour 0x80509050).
  - The item preview uses item 29424 + index (0x101ed8c0).

### F5. Wire contracts

All offsets are from the start of the packet, including the 4-byte header.

s2c 0x08E (handler 0x100e51b0, 104 bytes): stores the alter ego point table.
It sets bit 0x10 at state base [0x104e0f48] + 0x40e65. Getter 0x1014cc00. Its point fields belong to gap 501.

s2c 0x08F (handler 0x100e5290, 176 bytes): stores the Celestite table.
It copies bytes 0x04..0xAF to state +0x2d67c, calls the callback at +0x2d728 and sets bit 0x20 at +0x40e65.

| Offset | Type | Name | Client use |
| --- | --- | --- | --- |
| 0x00 | u16 | id/size | opcode 0x08F |
| 0x02 | u16 | sequence | not read |
| 0x04 | u8[32] | Owned | 256-bit mask. Bit n (n >= 1) means item 29424 + n is owned. |
| 0x24 | u8[20] | category 0 | never read |
| 0x24 + 20k | u8[10] | Kind | type t = k - 1 (k = 1..6). 0 = locked slot; n > 0 = slot level badge n. |
| 0x2E + 20k | u8[10] | Equipped | type t = k - 1. 0 = empty; n = item 29424 + n. |

Accessors: 0x10117a90, 0x10117a70, 0x10117a30, 0x10117c00, 0x10117af0. Type map: 0x10117b10.

c2s 0x0C5 (sender 0x100e5200, 16 bytes): registers the Celestite of one type.

| Offset | Type | Name | Client use |
| --- | --- | --- | --- |
| 0x00 | u16 | id/size | opcode 0x0C5 |
| 0x04 | u8 | k | type + 1 |
| 0x05 | u8[10] | Equipped | the full slot list for that type after the edit |
| 0x0F | u8 | pad | |

c2s 0x0C6 (sender 0x100e5260, 4 bytes, header only): requests s2c 0x08F.
c2s 0x0C2 requests s2c 0x08E (gap 501 shares it).

### F6. Data tables

- 75.DAT 1099: "View Faith Points and change Celestite for each alter ego type."
- 75.DAT 1100..1105: "Change Celestite for {tank, melee, ranged, magic attack, healer, support} alter egos."
- 75.DAT 1106..1111: the same six texts plus " Effects vary based on slot level."
- Key item 3361 (0xd21) "cipher bracelet". Key item 3375 (0xd2f) "Celestite Case".
- Items 29425..29455 are 31 Celestite, in index order 1..31:
  Acc., Evasion, Attack, Defense, M. Atk., M. Def., Regen, Refresh, Casting, TP Gain, 2x Atk., 3x Atk., Counter, TP Drain, Velocity, SC, MB, Grit, Stalwart, Frenzy, Multi, Passive, Focus, Healing, Critical, Fervor, Conceal, Might, M. Boost, Enhance, Weaken.
  The same names are also in `ROM/387/14.DAT`.

### F7. Slot expansion through Records of Eminence

Slot unlocks and slot levels are RoE rewards. The data is in 55672 (objective metadata id 0xE000 + objective id).

| Objective | Metadata id | Text summary |
| --- | --- | --- |
| 1093 | 0xE445 | "Trust Ascension Slot 1": defeat Lv.102+ enemies with an alter ego in the party; reward unlocks Slot 2 |
| 1094 | 0xE446 | "Trust Ascension Slot 2": Lv.104+ enemies with two or more alter egos; reward unlocks Slot 3 |
| 1102 | 0xE44E | "Trust Ascension Slot 1: Lv.2"; reward raises the slot level |
| 1103 | 0xE44F | "Trust Ascension Slot 1: Lv.3"; reward raises the slot level |
| 1109 | 0xE455 | "Trust Ascension Slot 2: Lv.2"; reward raises the slot level |

- Record 4044 (0xEFCC) reads "For unlocking Trust Ascension slots".
- RoE category tree in 55673: record 26 (0xF21A) "Trust Ascension" has three children.
  - 0xF2B1 "Trust Ascension Slot" holds 0xE445 and 0xE446.
  - 0xF2B2 "Trust Ascension Slot 1 - Lv." holds 0xE44E and 0xE44F.
  - 0xF2B3 "Trust Ascension Slot 2 - Lv." holds 0xE455.
- This supports the reading of Kind as a slot level, with 0 as locked.
- The alter ego point unlock text names Syndella in Ru'Lude Gardens (H-5). That NPC belongs to gap 501.

### Not researched

- The s2c 0x08E point field layout beyond its size and flag (gap 501 owns it).
- The server side of slot unlocks and Faith Point gain. LSB has no implementation.

## Kuluu state (main `42837790`)

- `ffxi-dat/src/menu_text.rs` reads 55651 and 55652. `kuluu-render/src/hud/status_text.rs` shows the Status row label and help only.
- No Kuluu code decodes s2c 0x08E or 0x08F. `ffxi-proto` has no c2s 0x0C1, 0x0C2, 0x0C5 or 0x0C6 builder.
- No `fe_main`, `fe_equip` or `fe_inven` window exists. The Status row enable rule (F2) is not modelled.
- Synthetic fixtures exist in `scripts/synthetic-provider/registry.json` under lock bundle kuluu-next-ak76:
  `trust-ascension-points-0x08e`, `-points-0x08e-empty`, `-points-0x08e-cleanup`, `-celestite-0x08f`,
  `-equipment-0x08f-zero`, `-equipment-0x08f-probe` and `-equipment-0x08f-slots`. Their 0x08F layout agrees with F5.

## Staging

1. Lease the trial server, the account and the character with `scripts/lease.py`. Stop if a lease is held.
2. Save the character's main job and level. Set the main job level to 99 with a GM command.
3. Add key items with `!addkeyitem 3361` and `!addkeyitem 3375`.
4. Enter the Mog House. Edits need the Mog House zone flag.
5. Inject `trust-ascension-points-0x08e`, then `trust-ascension-equipment-0x08f-slots`, on the Status menu.
6. Do not confirm an alter ego point spend in `fp_cat2` (gap 501).
7. Cleanup: `!delkeyitem 3375`, `!delkeyitem 3361`, restore the saved level, then zone or relog.
   Or inject `trust-ascension-points-0x08e-cleanup`. Record the restore on the owning Bead.

## Paired-trial recipe

Run each step in the reference baseline profile and in Kuluu with the same staging. Capture frames and packets.

1. Before staging, open Status. Record that the Trust Ascension row is dim (scorecard row already matched).
2. Set level 99 and add key item 3375 only. Open Status. Record that the row is enabled.
3. Open Trust Ascension. Record `fe_main` row labels, order, help and the dim "Alter Ego Points" row.
4. Add key item 3361. Reopen. Record that all seven rows are enabled.
5. Clear 0x08F state by relogging, then open "Tank". Record c2s 0x0C6 on the wire.
6. Inject the slots fixture. Open each type. Record Lv badges, locked rows, item names and help 1106..1111.
7. Use the page keys. Record the type order and the wrap from Support to Tank and back.
8. Confirm a slot, then pick a Celestite. Record the green marking and the c2s 0x0C5 bytes.
9. Confirm a Kind 0 slot. Record the error sound and no packet.
10. Leave the Mog House. Repeat step 8. Record 70.DAT 178 and no c2s 0x0C5.
11. Cancel with and without a pending pick. Record the sounds and the window closes.
12. Open the RoE Trust Ascension category. Record the tree and the five objectives.
13. Run the staging cleanup.

## Proposed rows

| Family | Scenario | Suggested status | Reason class |
| --- | --- | --- | --- |
| status | Status > Trust Ascension row is enabled at main job level 99 with key item 3361 or 3375 | missing | needs-fix |
| status | Trust Ascension main window: seven rows, labels, order and help 1096, 1100..1105 | missing | needs-fix |
| status | Trust Ascension main window dims "Alter Ego Points" without key item 3361 and the six types without 3375 | missing | needs-fix |
| status | Trust Ascension type editor sends c2s 0x0C6 when no 0x08F has arrived | missing | needs-fix |
| status | Trust Ascension type editor slot rows: Lv badge from Kind, blank locked rows, Celestite names (synthetic provider) | missing | needs-fix |
| status | Trust Ascension type editor help 1106..1111 per type | missing | needs-fix |
| status | Trust Ascension type editor page keys cycle the six types with wrap | missing | needs-fix |
| status | Trust Ascension Celestite list: owned items only, equipped items in green (synthetic provider) | missing | needs-fix |
| status | Trust Ascension Celestite registration sends c2s 0x0C5 with the full slot list for the type | missing | needs-fix |
| status | Trust Ascension confirm on a locked slot plays the error sound and sends nothing | missing | needs-fix |
| status | Trust Ascension registration outside the Mog House shows 70.DAT 178 and sends nothing | missing | needs-fix |
| status | Trust Ascension cancel clears a pending pick, then closes the editor | missing | needs-fix |
| journal | Records of Eminence Trust Ascension category: three sub-categories and objectives 1093, 1094, 1102, 1103, 1109 | untested | undecided |

The existing excluded row "Master Levels and Trust Ascension pages with the unlocks" can split into the rows above.
The "Alter Ego Points" row target (`fp_cat`) stays with gap 501.

## Proposed mechanism Beads

1. Decode s2c 0x08F into `TrustAscensionState`.
   - Design: owner `kuluu-session` decode. Resource `TrustAscensionState { owned: [u8; 32], kind: [[u8; 10]; 6], equipped: [[u8; 10]; 6], received: bool }`.
     Replace the whole table per packet. Ignore bytes 0x24..0x37. Drop on logout; keep across zones. Profile: baseline.
   - Acceptance: decoder test on `trust-ascension-equipment-0x08f-slots`; test that category 0 bytes are ignored.
2. c2s 0x0C5 and 0x0C6 builders.
   - Design: owner `ffxi-proto`. 0x0C6 is a 4-byte header. 0x0C5 is 16 bytes: type + 1, then ten Equipped bytes.
   - Acceptance: byte tests for both packets.
3. Status row enable rule.
   - Design: owner the Status menu plugin. Enable the last `statcom2` row when main job level >= 99 and key item 3361 or 3375 is held.
     Read the level from the 0x061 contract and key items from the key item contract. Evaluate on open.
   - Acceptance: system tests for level 98, level 99 without key items, and level 99 with each key item.
4. `TrustAscensionPlugin` windows.
   - Design: menu feature group, baseline. Windows `fe_main`, `fe_equip` and `fe_inven`.
     `fe_main` rows hand row 1 to the gap 501 owner through an event. It omits row 1 action when that owner is absent.
     Editor states: slot list, pending pick, view only outside the Mog House. Order: menu input, then editor state, then presenter.
     Close all three windows on logout and zone. Lv badges and labels are Kuluu-owned scalable assets. Use Bevy UI flexbox or grid.
   - Acceptance: system tests for F3 and F4 input paths; rendered checks against recipe steps 3-11.
     Composition check: Status menu unchanged when the plugin is omitted.
5. RoE Trust Ascension category data.
   - Design: owner the RoE journal plugin. Read the category tree from 55673 at run time. No new mechanism if the tree reader exists.
   - Acceptance: data test that record 26 lists three children and five objectives.

## Open questions

1. What are "Faith Points"? Help 1099 names them, but no window label does. Are they the alter ego points of gap 501?
2. What does the editor draw for Kind greater than 15? Frames past 580 are not "Lv" badges.
3. Which keys raise input actions 0xB5 and 0xB6, and the `fe_inven` focus branch?
4. Are keytops3 frames 566..580 and windowps 843..858 new in November? No October install is on this host.
5. What does 0x10097d50 test? It blocks editing even inside the Mog House.
6. Does the server echo s2c 0x08F after c2s 0x0C5, or does the client keep its own edit? LSB cannot answer.
7. All rendering is unobserved. Every row needs a live paired trial.
