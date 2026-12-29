# Delve, Skirmish and Coalition assignments (research, 2026-12-02)

Actor `survey-e1c4-zz2`. Census gap 223, owner Bead `kuluu-next-f6s0.27.59`.
Static research only. No client was launched. No lease was taken.
Companion evidence, not repeated here:

- `docs/survey-485f-r1-content-mechanisms-20261201.json`, mechanism `coalition-delve-skirmish`: 0x071 Mode 3 path, actors, fixture recipes, lock bundle kuluu-next-4y3c.
- `docs/battlefield-time-limit-box-20261202.md` (kuluu-next-ucg3.4): the `cnttime` countdown box driven by s2c 0x075.
- `docs/objective-utility-0x075-observations-20261201.json` (kuluu-next-ucg3.20): 0x075 wire layout.
- `docs/feature-census-october-quest-pages.json`: October-pin capture of the empty Coalition quest pages.

## Sources

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  `generated/FFXiMain.retail.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
  `generated/FFXiMain.unpacked.dll` sha256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
  Image base 0x10000000; `.data` raw offset 0x26400 maps to VA 0x10350000.
  Generated C in `generated/all/funcs_*.c` was read as a disassembly listing. No generated code is copied here.
  Kuluu must not transcribe it. Addresses apply to this pin only.
- Game: `build/game-installs/30261102_0`, read-only. DAT paths were resolved through FTABLE/VTABLE.
  Menu `d_msg` tables are XOR 0xFF. Zone dialog tables are XOR 0x80 after a 4-byte header.
- DAT identities used (sha256 prefix):

| DAT | File id | Content | sha256 |
|---|---|---|---|
| `ROM/165/77.DAT` | 55653 | Currency labels | `4e188fbc...` |
| `ROM/165/75.DAT` | 55651 | Currency help | `29de04d7...` |
| `ROM/293/70.DAT` | 55739 | Adoulin quest titles | `fd120f50...` |
| `ROM/293/71.DAT` | 55740 | Coalition assignment titles | `c74a4486...` |
| `ROM9/5/101.DAT` | zone 256 dialog | Western Adoulin | `9f6dfe7f...` |
| `ROM9/5/106.DAT` | zone 261 dialog | Ceizak Battlegrounds | `b9fba44d...` |
| `ROM9/5/58.DAT` | zone 261 events | Ceizak event blocks (`scripts/event_dat_blocks.py`) | `82e3f544...` |

- Server lead only: vendored LSB `vendor/server` (Kuluu tree `2021d91d`). It is a partial snapshot. LSB is not a correctness authority.
- Kuluu state was read at commit `f696abba`.
- Host: Mac mini.

## Findings

### F1. Status > Currencies 2 carries every Adoulin balance

- Opening the page calls `0x10099630`. It stores the one-shot callback `0x1022b6a0` at `[0x1048905c]`.
  It then sends c2s 0x115 with a header-only body (`0x100fd6a0` through `0x100fc510`).
- Callers: `0x1022b897` (in `0x1022b830`) and `0x1022c30c` (in `0x1022c2b0`).
  The Currencies 1 counterpart is `0x10099620` with slot `[0x10489058]`.
- The s2c 0x118 handler `0x10099660` (`funcs_010.c:126733`) calls the stored callback once, then clears it.
  An unrequested 0x118 has no visible effect.
- The callback builds a list of 97 rows. Each row is filled through `0x1022b2b0`.
- Adoulin rows and help (labels `ROM/165/77.DAT`, help `ROM/165/75.DAT`):

| Label id | Label | Help id | Help meaning |
|---|---|---|---|
| 191 | Bayld | 777 | Earned from colonization efforts |
| 209 | Coalition Imprimaturs | 795 | Replenish over time |
| 192 | Kinetic Units | 778 | From trading crystals to waypoints |
| 193 | Obsidian Fragments | 779 | Skirmish currency (Ornery Dhole, Oston, Divainy-Gamainy) |
| 194 | Lebondopt Wings Stored | 780 | Stored with Lola |
| 195 | Pulchridopt Wings Stored | 781 | Stored with Lola |
| 196 | Mweya Plasm Corpuscles | 782 | Delve currency (Forri-Porri) |

- Wire contract (LSB lead, agrees with Kuluu): Bayld i32 at 0, Kinetic Units u16 at 4, Imprimaturs u8 at 6,
  Obsidian Fragments i32 at 8, the two wing counts u16 at 12 and 14, Mweya Plasm i32 at 16.

### F2. Quests > Coalition: Current and Completed Assignments

- s2c 0x056 is handled by `0x10098ad0` (registered at `0x10094682`/`0x10094689`, `funcs_010.c:120768`).
- The handler selects a quest area from the 16-bit port value:

| Ports (current / completed) | Area | Content |
|---|---|---|
| 0x50-0x88 / 0x90-0xC8 | 0-7 | Original regions to Aht Urhgan |
| 0xE0 / 0xE8 | 8 | Abyssea |
| 0xF0 / 0xF8 | 9 | Adoulin |
| 0x100 / 0x108 | 10 | Coalition |

- Each port stores 32 bytes (256 quest bits). Current areas go to the array at `0x10480cf8`. Completed areas go to `0x10480e58`.
- Each port also sets one bit in the receipt mask `[0x1048105c]`. Current sets bit `area`. Completed sets bit `area + 11`.
  Coalition sets bits 10 and 21. Ports 0xD0-0xDF set bits 22-23. Ports 0x30-0x3F set bits 24-25.
- When the mask reaches 0x83ffffff, the handler sets the ready flag `[0x1048103f]` and calls `[0x10481060]`.
  So the journal waits for the Coalition ports as well as the others.
- Title table `ROM/293/71.DAT` (file 55740) has 96 entries. Each is [bit id, "+Title", description].
  Assignment kinds by bit range: Procure 0-7, Clear 8-15, Provide/Deliver/Support 16-31, Gather 32-47,
  Survey/Analyze 48-63, Preserve 64-72, Patrol 73-79, Recover 80-85, Research 86-92, Boost 93-95.
- Every Coalition title starts with "+". Other tables use "+" rarely (55722 has 2 titles, 55739 has 8).
  The rendering of this prefix is not confirmed (open question 2).
- The DLL holds a list of journal file ids at VA `0x1038b710`-`0x1038b777`. It contains 55706-55724, 55735-55738, 55741, 55742, 55739 and 55740.
  Pointers near it (`0x1038b450`, `0x1038b610`, `0x1038b7d0`) are stored to `[0x1066a61c]` at `0x1025cb47`-`0x1025cb74`.
  The binding of area 10 to file 55740 is inferred from the order. The reading code was not traced.
- October-pin reference capture: page index 10 "Coalition: Current Assignments" / "Coalition: Completed Assignments".
  Both were empty ("No current quests." / "No completed quests."). Right from Coalition wraps to San d'Oria.

### F3. Task Delegator dialog (Western Adoulin, `ROM9/5/101.DAT`)

- 7334-7353: first-visit explanation of coalition assignments.
- 7354: main menu "What would you like to do? (n imprimaturs)". Choices: Undertake, Report, Cancel, Check distribution time, Explanation, End.
- 7356-7369: cancel flow and imprimatur count "How many will you use?" with One to Five.
- 7370-7377: referendum vote lines.
- 7378, 7386, 7393: assignment-type menus. A ★ marker (SJIS 81 9A) appears on rows the event parameters select.
- 7379-7400: zone lists, for example "[Accept/Report on/Cancel] which coalition assignment?".
- Kuluu's `ffxi-dat/src/dmsg.rs:1060` maps SJIS 81 9A to ★. It resolves `{Choice:N}[a/b]` alternatives.
- Actors and events (companion doc): W. Adoulin 17825848-51 (events 2007, 2009, 2011, 2012); E. Adoulin 17829944-45 (2008, 2010).

### F4. Delve and Skirmish entry is field-zone battlefield dialog

- Ceizak Battlegrounds (`ROM9/5/106.DAT`, zone 261):
  - 7992-8001: Skirmish transport and party lines.
  - 8008: "Ready for an alluvion skirmish?" with No, Alluvion A-E, and "Just a regular skirmish".
  - 8009-8011: fracture and obscured-domain lines.
  - 8022: "Consume your <key item> and send all [party/alliance] members to [Fractures/the obscured domain]?".
  - 8025: "Entering [/Skrimish: /Alluvion Skirmish:] <zone>. Proceed?". "Skrimish" is the retail spelling in this DAT.
  - 8034/8035: "Expend your <key item>..." and "Have at it?" with "Delve into the depths." / "Hold on.".
- The same Delve lines appear in dialog DATs 103, 106, 107, 108, 110, 111 and 112, and in [U] zones 109 and 116.
  The dialog DAT is `ROM9/5/(101 + zone - 256)`.
- Skirmish [U] zones 259 (DAT 104), 264 (109), 271 (116) and 275 (120) hold in-battle lines.
  Examples: "You have n minutes (Earth time) to complete the battle", "Exiting in", time reset, "You have lost the skirmish",
  "Primary/Secondary objective: Defend the Cantonment", "motes of Puissance", and a Vagary line (120:7509).
- Skirmish entry items are simulacra (for example "Rala simulacrum" in `ROM/175/35.DAT`). The Delve entry key item was not resolved.
- Ceizak event blocks (`ROM9/5/58.DAT`) that reference these message ids (u16 byte match, not decoded bytecode):

| Block | Actor | Events | Message ids referenced |
|---|---|---|---|
| 85 | 17846830 | 6000, 5501, 5503 | 8034, 8035 (Delve) |
| 94 | 17846760 | 101 | 8008 (alluvion) |
| 95-99 | 17846862-17846866 | 8700-8704 | 8008 |
| 101 | 17846759 | 4500-4508 | 8008 |

  These are candidates. A byte match can be a false positive. A live trial or bytecode decode must confirm them.

### F4a. Ceizak Delve fracture entry, decoded (survey-485f-h88, 2026-12-02)

Method: container layout from `ffxi-dat/src/event_dat.rs` and a linear walk with Kuluu's opcode table `ffxi-event/src/opcode_meta.rs`.
No recomp code was read or copied. Game 30261102_0, event DAT `ROM9/5/58.DAT`, dialog DAT `ROM9/5/106.DAT`.

- Message ids reach the message opcodes only through the block reference table (operand `0x8000 | index`).
  8008, 8022 and 8025 are in no reference table of `ROM9/5/58.DAT`. The raw u16 matches in blocks 94-99 and 101 are false positives.
  The source of those three prompts stays open.
- Block 85, actor 17846830 (LSB script `qm_unfettered`, at 278, 0, -129): events 65535, 6000, 5501 and 5503.
  Events 6000 and 5503 are empty. Event 5501 is the Delve fracture entry:

| Step | Message | Text |
|---|---|---|
| 1 | 8032 | "Your <key item> emits a strange pulse!" |
| 2 | 8033 (menu) | "Now what?" Use the <key item>. / Do nothing. |
| 3 | 8034 | "Expend your <key item> and head down into the fracture with your alliance members?" |
| 4 | 8035 (menu) | "Have at it?" Delve into the depths. / Hold on. |
| 5 | 8000 | "Your request for entry is being considered..." |
| 6 | 7997 | "You cannot enter at this time. Please wait a moment and try again." (busy reply) |

- Parameters: p1 is the key item. The event copies it to message parameter 0 before 8032.
  p0 is kept in a local. p2 is packed into bits 16-29 of the update option. p3-p6 are unused.
- An actor constant (reference 821) selects the fracture path (8034/8035). The values 813-815 select the obscured-domain path (8043/8044), which other zones use.
- After step 5 the client sends an event update. Reply p7 selects the branch: 1 transport (second update, 8009), 2 busy (7997 with a retry counter), 3-7 cancel.
- Delve entry key item: the event takes it from p1, so the server chooses it.
  Key-item table `ROM/175/35.DAT` entry 2296 "celadon yantric planchette" is "attuned to lift the veil shrouding a fracture in Ceizak Battlegrounds".
  Siblings: 2297 zaffre (Foret de Hennetiel), 2298 alizarin (Morimar Basalt Fields), 2529-2531 phlox, russet and aster (obscured domains in Marjami Ravine, Yorcia Weald and Kamihr Drifts).
- Fixture: `delve-fracture-ceizak-5501` (event overlay, bundle `kuluu-next-4y3c`).

Recipe (lock server `xi-survey`, one leased pair):

1. `!zone 261`, then `!pos 276 0 -129 261` twice. Target the ??? and Talk.
2. Expect steps 1-2 with "celadon yantric planchette" in the name slot. Choose "Do nothing." once and expect the event to end with no text.
3. Talk again. Choose Use, then "Hold on.". Expect step 3 and 4, then the end.
4. Talk again. Choose Use, then "Delve into the depths.". Expect step 5, then step 6 after the busy reply.
5. Optional: `!exec player:setLocalVar('synKI', 2297)` changes the name slot. `synR7` 3 gives the silent cancel. Reset both to 0.
6. Compare text, menu rows and order in both clients.

### F4b. Ceizak Skirmish prompts 8008, 8022 and 8025 (implement-2d89-w184, 2026-12-29)

No event in the installed game shows these three ids against the Ceizak table.
The same prompt texts sit at other ids in other zones, where events 5502, 5515 and 5517 show them.
Evidence and limits: `docs/adoulin-skirmish-prompt-source-static-implement-2d89-w184-20261229.json`.

### F5. Currency exchange and waypoint menus

- Exchange header (Western Adoulin 12043): "What will you do? ([Bayld/Obs. Frag./Corpuscles]: n)". Line 12041 is the redemption line.
- Waypoint menus 7814-7842 show "(Kinetic Units: n)". Line 11405 is a currency exchange that lists Bayld.
- Correction to the companion doc: W. Adoulin 12137 and E. Adoulin 12314 are not Delve/Skirmish entry menus.
  Lines 12130-12145 show a spoils-intelligence service: "Inquire about what? (Bayld: n)" with Nothing, Skirmishes, Delve, then "Which [Skirmish/Delve] area?".

### F6. No dedicated layout or packet

- The DLL `menu    <name>` strings for colonization are `colopoin`, `colorank` and `coloresu` only (owned by zdd.23.13).
- `k1assign` and `k2assign` are key-assignment windows, not Coalition windows.
- No layout string names Delve, Skirmish, Coalition, Bayld or Imprimatur.
- So the in-battle HUD is the shared 0x075 countdown (ucg3.4) plus zone dialog and chat lines.
- Region Info > Colonization uses s2c 0x071 Mode 3 (companion doc): six 4-bit ranks at 0x10, eight zone records at 0x18-0x37, a u32 at 0x38.
  It is accepted only after the Region Info request (c2s 0x05A) registers the one-shot callback.

## Kuluu today

| Piece | State | Evidence |
|---|---|---|
| Currencies 2 rows and help | present | `kuluu-render/src/hud/currencies.rs:419-472`, 97 rows; row "Status > Currencies 2 page and row help" is `matched` (zero balances likely) |
| Quest journal (0x056) | absent | No 0x056 decode; no "Coalition" in any `.rs` file. `ffxi-dat/src/journal_metadata.rs` covers mission tables only |
| Coalition title table 55740 | absent | Not loaded |
| Region Info > Colonization | partial | `kuluu-render/src/hud/region_maps.rs:96` shows a Bayld box with no value; no 0x071 decoder |
| Task Delegator, Forri-Porri, Ornery Dhole dialogs | generic | Event dialog runs through the shared event path; never trialled for these actors |
| 0x075 countdown | absent | Owned by ucg3.4 / ucg3.18 |

## Staging

- LSB (vendored) has no Task_Delegator, Forri-Porri or Ornery_Dhole script. `instance.lua` comments out the Skirmish entries.
  So LSB cannot produce a real assignment, Delve or Skirmish.
- Shared server `xi-trial`, own leased pair only:
  - `!addcurrency bayld 1234`, `kinetic_units 567`, `obsidian_fragments 890`, `mweya_plasm 4321`, `coalition_imprimaturs 3`.
  - `!addquest 10 <id>` and `!completequest 10 <id>` to set Coalition bits (LSB log id 10 is a hint; verify the 0x056 port).
  - Save the character rows first. Restore them before release.
- Lock server `xi-survey` (bundle kuluu-next-4y3c, through `python3 scripts/synthetic_provider.py lock acquire`):
  - Lua overlays in `scripts/synthetic-provider/fixtures/coalition-task-delegator-2007/`, `delve-forri-porri-7600/` and `skirmish-ornery-dhole-7599/`.
  - The 0x071 Mode 3 answer belongs to kuluu-next-f6s0.27.65.
  - A new overlay would be needed for the Ceizak entry events (F4 candidates). Mark results "synthetic provider (not LSB-produced behaviour)".

## Paired-trial recipe

One leased pair. Reference baseline profile with verified settings. Kuluu Minimum graphics at 30 FPS.

1. On `xi-trial`: save both characters' rows. Run the `!addcurrency` commands above on each character. Zone once so 0x118 data is fresh.
2. Open Status > Currencies 2 on both clients. Capture the first seven rows. Select Bayld and Mweya Plasm; capture the help line.
3. Run `!addquest 10 0` and `!completequest 10 1` (hint ids). Zone once. Open Quests, page right to Coalition.
   Capture Current and Completed lists and one detail text. Record the 0x056 port in the Kuluu `client.log`.
4. Restore the rows on `xi-trial`. Release the pair.
5. In the lock bundle kuluu-next-4y3c on `xi-survey`: go to Western Adoulin at -86.6, 3.324, 18.0 (rot 192). Talk to Task_Delegator (event 2007 overlay).
   Capture the first-visit text and the main menu with the imprimatur count. Step through Undertake to one zone list.
6. Go to 59.3, -0.75, -68.5 (Forri-Porri, event 7600). Capture the exchange header. Repeat at 72.5, -0.75, -82.5 (Ornery Dhole, 7599).
7. Optional, after M4: in Ceizak, trigger the Delve entry with `delve-fracture-ceizak-5501` (F4a recipe). Capture 8032-8035, 8000 and 7997.
8. Release the lock.

Record host, game hash, reference commit, settings manifest, fixture ids and the leased characters with the frames.

## Proposed rows

These are proposals. They are not scorecard edits. Family is `content` unless stated.

| R# | Scenario (proposal) | Status | Reason | M# | Bead |
|---|---|---|---|---|---|
| R1 | Quests > Coalition Current/Completed Assignments with one staged assignment (ports 0x100/0x108, titles 55740) | missing | needs-fix | M1 | zdd.26 (family `quests-roe`) |
| R2 | Non-zero Bayld, Imprimaturs, Kinetic Units, Obsidian Fragments and Mweya Plasm on Status > Currencies 2 | different (unverified with non-zero values) | undecided | M3 | f6s0.27.59 (family `status`) |
| R3 | Task Delegator event 2007: explanation, main menu with imprimatur count, assignment-type menu with ★ rows | missing (untrialled) | undecided | - | f6s0.27.59 |
| R4 | Forri-Porri event 7600: exchange header with Mweya Plasm balance | missing (untrialled) | undecided | - | f6s0.27.59 |
| R5 | Ornery Dhole event 7599: exchange header with Obsidian Fragments balance | missing (untrialled) | undecided | - | f6s0.27.59 |
| R6 | Ceizak fracture and alluvion Skirmish entry prompts (8008, 8022, 8025, 8035) | missing (untrialled) | undecided | M4 | f6s0.27.59 |

Notes:

- R3-R6 use the shared event dialog path. They are `undecided` because no paired trial exists. A trial may score them matched directly.
- No row is proposed for the in-battle countdown. The existing ucg3.4 row covers it.
- No row is proposed for Region Info > Colonization. The existing zdd.23.13 rows cover it.

## Proposed mechanism Beads

Not created. The owner or parent decides.

### M1. Coalition quest area in the quest journal (subtask of kuluu-next-zdd.26)

- Design:
  - Owner plugin: `QuestJournalPlugin` (zdd.26 target). Current owner: none.
  - Contracts: 0x056 port decode for all areas including 8, 9 and 10; the receipt mask and ready state; title table 55740 with bit id, title and description.
  - Ordering: packet ingest, then journal state update, then the Quests menu provider.
  - Cleanup: clear all quest areas and the ready state on character change or logout.
  - Profile: reference baseline.
- Acceptance: unit test decodes ports 0x100 and 0x108 into area 10; the menu lists the staged title; paired frame from recipe step 3 matches R1.

### M2. 0x071 Mode 3 decoder

- Already in the f6s0.27.59 design and kuluu-next-f6s0.27.65. Not repeated. It feeds the Colonization page (zdd.23.13).

### M3. Non-zero Currencies 2 paired check

- No code change expected. Implementation exists in `CurrencyPresentationPlugin` (`kuluu-render/src/hud/currencies.rs`).
- Acceptance: recipe steps 1-2 on both clients; the seven rows show the same values and help.

### M4. Research the Delve and Skirmish entry events

- Design: survey-only. Decode the Ceizak event blocks 85, 94, 95-99 and 101 in `ROM9/5/58.DAT`.
  Bind each to its message ids and parameters. Resolve the Delve entry key item name.
- Acceptance: a table of event id, actor, message ids and parameters; one overlay fixture for the lock bundle.

## Open questions

1. Does the client bind quest area 10 to file 55740? The order of the DLL file-id list suggests it. The reading code was not traced.
2. How does the Quests list draw the leading "+" of Coalition titles? It may be a marker or plain text. A paired frame decides.
3. Which Ceizak events and parameters show the entry prompts? Which key item does Delve consume? (M4)
   Partly answered in F4a: event 5501 with p1 = key item (2296 for Ceizak). The source of 8008, 8022 and 8025 is still open.
4. Does retail send 0x075 during Delve and Skirmish? Only a retail-like capture answers this. No provider exists.
5. Are "motes of Puissance" only chat text, or do they also have a HUD element? No layout string names them.
6. Does LSB log id 10 map to ports 0x100/0x108? Does `!addquest 10` stage it? Verify in the Kuluu `client.log`.
7. Which event parameters hide or mark rows in the Task Delegator menus? The ★ marker is parameter-selected.
8. The companion doc labels W. Adoulin 12137 and E. Adoulin 12314 as an "area menu". F5 shows a spoils-intelligence service. Update that doc when it is next edited.
