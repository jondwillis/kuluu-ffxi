# Chocobo raising: static reference research

## Provenance

- Bead: `kuluu-next-f6s0.27.7`. Another session owns it. A comment links this record.
- Census gap 151: "Chocobo raising: stable, care plan and chick growth".
- Actor: `survey-e1c4-zd`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Recomp read: `generated/all/funcs_012.c` (event VM dispatch and handlers), `funcs_013.c` (dialog formatter), `funcs_017.c` (calendar helpers).
- Event bytecode was decoded with a scratch disassembler. It uses the Kuluu opcode width table (`ffxi-event/src/opcode_meta.rs`). Event 823 decodes with no invalid opcode.
- DATs read from `build/game-installs/30261102_0`. Event file id = 5820 + zone, dialog file id = 6420 + zone, resolved through `VTABLE.DAT`/`FTABLE.DAT`:

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 6050 | Event DAT, zone 230 Southern San d'Oria | `ROM/21/39.DAT` | `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81` |
| 6054 | Event DAT, zone 234 Bastok Mines | `ROM/21/43.DAT` | `abd18df934dc22485ee31f41357e02eeda5a2ccc7834a6f873a87eaef5e17cf0` |
| 6061 | Event DAT, zone 241 Windurst Woods | `ROM/21/50.DAT` | `3b2a51c0cb803f5a02efb36c1a239b4ae7e8428b831e3911c29d13dbf8d7c46c` |
| 6063 | Event DAT, zone 243 Ru'Lude Gardens | `ROM/21/52.DAT` | `e73aa76b1a886d772983f5302edd313e127167a8f152af5f759b1b535f2cc330` |
| 6064 | Event DAT, zone 244 Upper Jeuno | `ROM/21/53.DAT` | `9e3833c60c415610183e1ee6a8984d224591af33fed5c344cd4de5fde07880aa` |
| 6650 | Dialog DAT, zone 230 | `ROM/25/39.DAT` | `d76c2d2a57fabe3698338a4036b99e6521099ca099b3b3c99cbae53b6b3a9a93` |
| 6654 | Dialog DAT, zone 234 | `ROM/25/43.DAT` | `61bcf27839f318fc141eea5256c0fc6bb225c8b1efa2af1a221b9c2877a11701` |
| 6661 | Dialog DAT, zone 241 | `ROM/25/50.DAT` | `11fe8cedc6e0713eb3c59570233407c5373ef6c86d7ad67955575d4b79464c89` |
| 6663 | Dialog DAT, zone 243 | `ROM/25/52.DAT` | `df5de3dbe1fe6da8223b34bc23696336e05a2ce70d47b02cf75d6fb3a5a49e23` |
| 6664 | Dialog DAT, zone 244 | `ROM/25/53.DAT` | `4cd7458eb282c6741822df66c090ef15ea6e2522045fb43ff7941e4640ed777d` |

- Server scripts are staging and contract hints only, not behaviour authority. They were read from the deployed trial image at
  `/Users/jon/OrbStack/docker/containers/xi-trial-map-1/server/scripts/globals/hobbies/chocobo_raising/`:

| File | SHA-256 |
| --- | --- |
| `README.md` | `0161d5e74c651f3b410ebae64c3eb182d478fdf89449e80961e3f75151079d70` |
| `chocobo_raising.lua` | `d1007abeb8a7f6067134c5804e87d06497e1e7dbe3d42f8a43e706ac1cc89868` |
| `constants.lua` | `dd0d1f637d2852560404aab4f5dbb40dd7850c05158f7c832003aa39d003b349` |
| `event_vm.lua` | `a51d18fbd4ca80167db2f7707aeb8a1c2cb85837777337d42f9de338142de2ee` |
| `event_playout.lua` | `2f5fdbcb0c33617fb8fda982da1ae5ae022fd0be431005b7a0ad9e4e85d1c3a4` |
| `care_plan.lua` | `aae81ba3e5940fef3cd482c64be22e30cd70d3d01be952213e64619b0b021306` |
| `debug_vm.lua` | `7b2038269c97db009bb8cc43134078509836551661f2a738443529618b19fc09` |
| `model.lua` | `da1afc125defa9c46ffaea277539ff278f92c5db7423c8a6ed2c3314748162ff` |
| `settings.lua` | `2a871a02f9070245613bf1b82ab20f2db8a4c9d14bd2c39a52d23914ecc89772` |

- NPC actor ids come from `data/zones/<zone>/npcs.yaml` in the same image.
- Kuluu source read at `b83ab401`. `d1934aeb` has no change in `ffxi-event`, `ffxi-dat` or `kuluu-session`.
  Files: `ffxi-event/src/vm.rs`, `ffxi-event/src/opcode_meta.rs`, `ffxi-dat/src/dmsg.rs`,
  `kuluu-session/src/event_dialog.rs`, `kuluu-session/src/session/mod.rs`, `kuluu-session/src/wire_translate.rs`.

Guest functions cited (provenance only):

| Address | Role |
| --- | --- |
| `0x100bc290` | Event VM dispatch; jump table `0x100bc960` |
| `0x100b04e0` | `0x13` handler |
| `0x100b35e0` | `0x2F` handler |
| `0x100b8a80` | `0x7C` handler |
| `0x100b90e0` | `0x83` handler |
| `0x100b9ba0` | `0x92` handler |
| `0x100babe0` | `0xAA` handler |
| `0x100bb340` | `0xAD` handler |
| `0x100bc000` | `0xC3` handler; slot table at `0x104893c0` |
| `0x100bdc50` | Dialog formatter, inline tag kinds `0x81`-`0x8A` (table `0x100be034`) |
| `0x10103bd0`-`0x10103cb0` | Calendar field helpers used by `0xAA` |

## 1. Event map

Zone 230 (Southern San d'Oria) is the main sample. Hantileon is actor `17719570` (65470 code bytes, 1443 immediate refs).

| Event | Entry | Role (from bytecode and server use) |
| --- | --- | --- |
| 817 | `0x0001` | Greeting when the chocobo is at another stable (intro) |
| 821 | `0x004f` | Ends at once |
| 822 | `0x005f` | Short branch |
| 823 | `0x062e` | Main event: report, main menu, care, schedule, naming, condition |
| 824 | `0x062c` | `0x21` then END |
| 825 | `0x3909` | Shows message 10980 ("eat: item (count)") |
| 826 | `0x37de` | Egg trade |
| 827 | `0x390f` | Cutscene host; includes the debug menus 10910-10915 |
| 829 | `0x0cfa` | Shared report scenes |
| 830, 852 | - | END only |
| 831 | `0x007c` | Reject (other trainer holds the chocobo) |

Other actors in zone 230:

- `17719600`: blank cutscene actor, 11350 code bytes, events 823, 827, 830, 843, 844, 845, 852.
- `17719571`-`17719581`: story trainers, event 861.
- `17719583`: 13608 code bytes.
- `17719346` (VCS_Debug): events 599 and 862.

Bastok Mines (zone 234):

- Zopago `17735824`: events 508-513, 515, 542.
- Helper `17735849`, VCS_Debug `17735727` (event 551).

Windurst Woods (zone 241):

- Pulonono `17764419`: events 741-746, 748, 766.
- Helper `17764442`, Kiria-Romaria `17764441`, VCS_Debug `17764444` (event 773).

The server csid table (`chocobo_raising.lua`) agrees with this map:

| Zone | intro | main | trade | reject | chicks | walks | watch | debug |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 230 | 817 | 823 | 826 | 831 | 852 | 298/299/300 | 304 | 862 |
| 234 | 508 | 509 | 512 | 515 | 542 | 554/555/556 | 560 | 551 |
| 241 | 741 | 742 | 745 | 748 | 766 | 810/811/812 | 816 | 773 |

## 2. Server contract

All growth, stage, care outcomes and report content come from the server. The client renders them.

Start packets (from `event_playout.lua`, `event_vm.lua`):

- Talk: s2c `0x033` (start event with strings). Strings are full name, first name, last name and an empty string. Numbers are `0, infoFlag, sex, 0, 0, 0, 0, location`.
- Food trade: the same packet, with p0 = item id (10 when mixed) and p7 = item count.
- Egg trade: s2c `0x032`, event 826, p0 = Vana'diel time and p7 = location.
- Reject: event 831, p0 = saved location. Wrong stable: event 817 with params 1, 1, 1, 1.

Update loop. The bytecode sets Z1 to a command (low byte; argument in the high bits). It then runs `0x43 00` (send c2s `0x05B`) and `0x43 01` (wait).
The reply comes back as s2c `0x05C` (numbers) or `0x05D` (strings). Example at 823 `0x07be`: `SET Z1 = 208`, `43 00`, `43 01`.
If Z2 is not `0xFFFFFFFF`, the script asks QUERY 12008 ("Hear the report?").

| Cmd | Name | Reply |
| --- | --- | --- |
| 208 | Check report status | Z2 = `0xFFFFFFFF` when there is no report |
| 214 | Pre-menu | - |
| 215 | Main menu | Mask. A clear bit n shows main-menu row n |
| 216 | Forced naming | - |
| 240 | Give up | - |
| 241 | Feed | - |
| 242 | Care action | - |
| 243 | Care menu | Mask, energy |
| 244 | Appearance | Colour, beak, talons, tail, stage, 1 |
| 246 | Event playout | Remaining, scene id, whistle quest, count, stage; `0xFFFFFFFF` when done |
| 248 | Report | Day range header; gil, good and poor counts; stage; named; conditions; retirement |
| 250 | Care schedule menu | Four plans (3-bit length, 5-bit type per byte), locked plan, stage mask |
| 251 | Condition | Packed stats, affection, energy, hunger, personality, weather, abilities, stage, sex, conditions |
| 254 | Set care plan | Argument: slot (bits 0-7), length (8-10), type (11-15) |
| 255 | Name | Argument: two 10-bit word offsets |
| 32, 40, 46, 50, 88, 95, 96, 217, 221-223, 226, 229, 232, 252 | Other commands | See `constants.lua` |

The immediate refs of 823 contain the command values 208, 214, 215, 241, 246, 248, 254 and 255 (refs index 175 and up).

Scene ids for 246: location × 256 + offset. Location is 1 San d'Oria, 2 Bastok, 3 Windurst.
Offsets: 0-12 care-plan reports, 33-38 growth (33 egg hatching, 34 chick to adolescent), 42-44 walks, 48-86 conditions and others.

## 3. Menu tree and text (dialog 6650)

Control codes: `<07>` newline, `<0b>` choice start, `<0c><n>` choice list from param n, `<0a><n>` number param n,
`<1c><n>` event string slot n, `<08>` player name. `<01><05><kind><82><80+p>...` is an inline tag.

Talk to Hantileon with a chocobo (823):

1. 11189 "Hello, `<08>`. I have some information to relay to you regarding `<01><05><84><82><80><80><80>`." The tag is kind `0x84`, the chocobo name slot.
2. 12008 "Hear the report?" Hear a detailed report. / Hear a brief report. / Skip the report. / I'm done here. 12009 "Are you sure?" Yes. / No.
3. 10585 "What would you like to do?" Rows: Ask about chocobo's condition. / Care for your chocobo. / Set up a care schedule. /
   Name your chocobo. / Request documentation. / Register to call your chocobo. / Receive your `<item>`. / Purchase `<item>`. / then "----" filler rows.
   The row order is the bit order of the command 215 mask. Server bits 26-28 (debug), 29 (retire), 30 (give up) and 31 (exit) fill the late rows.

Sub-menus:

| Id | Text |
| --- | --- |
| 10587 | "Request which documentation?" Chococard. / Racing Form. / Nothing. |
| 10626, 10627 | "Next program: `<0c><04>`[13 plan names]" then "Plan 1: ..." or "Plan 3: ..." with `<0c>` choice lists |
| 10628 | "Choose a plan for your chocobo." Basic care. / Rest. / Take a walk in town. / Listen to music. / Exercise alone. / Exercise in a group. / Interact with children. / Interact with chocobos. / Carry packages. / Exhibit to the public. / Deliver messages. / Dig for treasure. / Act in a play. |
| 10630 | "For how many days?" One. ... Seven. / I've changed my mind. |
| 10685 | "What will you do?" Watch over the chocobo. / Tell a story. / Scold the chocobo. / Compete against others. / Go on a walk (short). / Go on a walk (regular). / Go on a walk (long). |
| 10686 | "`<0c><00>`[care action]?" Yes. / No. |
| 12013 | "Choose the pace for your `<0c><00>`[short walk/regular walk/long walk]." Leisurely. / Brisk. / Cancel. |
| 10696 | "Choose a word category (`<0c><00>`[first name/last name])." 1-letter words. ... 14-letter words. |
| 10699 | "Choose a word.(`<1c><00>`)" Rows are inline tags of kind `0x86` with params 0, 1, 2 and up |
| 10697 | "Is this name okay?" `<1c><00> <1c><01>`? Yes! / On second thought... |
| 11255, 11259 | "Give up?" and "Give up raising your chocobo?" |
| 11273, 11275 | "Retire `<kind 0x84 slot>`?" and "Really retire your chocobo?" |
| 11952 | "What will you do?" Bring it home. / Leave it. |
| 10575 | "Is this okay?" Yes. / No. |
| 11101 | "A chick has hatched from the egg!" |
| 10980 | "eat:`<item>`(`<0a><00>`)" |

Debug menus, GM only (in 827 and on VCS_Debug):

- 10910 "Choose an area." San d'Oria. / Bastok. / Windurst. / Chocobo Circuit (Debug only). / Cancel.
- 10911 "Choose an event category." Care plans. / Direct care. / Status abnormalities. / Other. / Cancel.
- 10914 status events (Injury ... Laziness healed).
- 10915 "Other" events: Traded egg. / Chick born. / Becoming a young chocobo. / Becoming a mature chocobo. / ... / Matchmaking.

Census-cited ids, decoded from the same DAT:

| Id | Text |
| --- | --- |
| 10638 | "This is the basic care plan for your chocobo. Under this plan, we will provide for your chocobo's most fundamental needs." |
| 10763 | "Chicks hatch from eggs, grow into young chocobos, and finally mature." |
| 10788-10790 | Basic care plan explanation (three lines) |
| 10939 | "Growth stage: `<0c><00>`[Egg/Chick/Young chocobo/Mature chocobo/Peak ability/Settling down/Retirement]" |
| 11846 | "Now feeding the chocobo..." |
| 11864 | "`<kind 0x84 slot>` weakly swallows the `<item>`." |

Of these, only 11864 is a direct immediate ref in the 823 walk (411 message ids).
The others are probably reached through computed message ids (base plus work). This is not confirmed.

Zones 234 and 241 use the same structure with their own message bases. Their id offsets were not decoded.

## 4. Special opcodes and formatter kinds

Reference behaviour, written as our own description:

| Op | Width | Reference behaviour | Use in raising events |
| --- | --- | --- | --- |
| `0x13` | 5 | Work A = random integer in 0..B | 823 picks scene variants (`13 4b00 0c80`: L75 = random 0..1) |
| `0x83` | 3 | Work A = current game clock in Earth seconds from the Vana'diel epoch | 823 reads the clock before each scene |
| `0xAA` | 17 | Splits work A (seconds) into year, month, day, weekday, hour, minute and moon fields; writes them to seven work operands | 823 keeps only the hour (L79), then runs `0x77 L79 ...`. Static reading only: the live reference holds 09:00 at any entry hour (2026-12-08, survey-131d-w453) |
| `0xC3` | 7 | Slot A (0-7) = string operand B and integer C. The formatter reads these slots | 823 fills slot 0 before message 11189 (`c3 0180 3f10 4310`) and slot 1 elsewhere |
| `0x2F` | 6 | Sets or clears an actor flag (entity `+0x120` bit 19) | Cutscene actors |
| `0x92` | 6 | Sets or clears an actor flag (entity `+0x12C` bit 16) | Cutscene actors |
| `0x7C` | 6 | Sets or clears entity `+0x128` bit 17 when `+0x120` bit 9 is set | Cutscene actors |
| `0xAD` | 12 | Reads a case 0-9, a work value and two actors. Calls one of ten actor methods with the tag `main` | Chocobo actors `17719571` and `17719577` in the scene code |
| `0x9D 07` | jump | Computed jump through a table indexed by work | 827 debug "Other events" menu (10915), `0x3665` |
| `0x6B` | 9 | Plays a named four-character motion on an actor | `chi0` and `idl0` on chick actors |
| `0x4A`, `0x1E` | 9, 5 | Actor turn and face operations | Player and trainer |

Formatter inline kinds (dialog formatter `0x100bdc50`):

- Kind `0x84`: insert the `0xC3` slot string that message param n selects. Used by 11189 and 11273 for the chocobo name.
- Kind `0x85`: set the gender wording flag from the slot integer.
- Kind `0x86`: insert word n of the naming word list. Used by 10699.

## 5. Kuluu comparison (source only)

| Item | Kuluu state | Effect |
| --- | --- | --- |
| `0x43` send and wait, s2c `0x05C` | Handled (`OP_SENDTAG`) | Update loop runs |
| s2c `0x05D` strings | Handled. Seeds `pending_strings`, which only `0xB4 01` reads | - |
| s2c `0x033` start strings | Decoded into `DialogState.strings` and the wire state. The event text path does not use them | - |
| `<1c><n>` slots | `clear_event_chocobo_names` prints an empty string | 10697 shows "? Yes!" with no name. 10699 header is empty |
| `0x13` | No handler. Stepped by table width | Work keeps its old value. Scene variants do not vary |
| `0x83`, `0xAA` | No handler. Stepped by width | L79 keeps its old value. `0x77` then holds the clock at that hour, not at the current hour |
| `0xC3`, kinds `0x84`/`0x85`/`0x86` | No handler. `dmsg.rs` drops unknown inline kinds | Chocobo name is blank in 11189, 11273 and 11864. Naming word rows in 10699 are blank. Gender wording is not set |
| `0x2F`, `0x92`, `0x7C` | No handler. Stepped by width | Actor flag effects absent |
| `0xAD` | No handler. Stepped by width | Effect not decoded |
| `0x9D 07` | Returns `Unimplemented` (`opcode_meta.rs` and test `sub_width_opcodes_stop_rather_than_falling_back_to_the_fixed_size`) | The GM debug "Other events" path stops the event |
| `0x9D 04` | Stepped by width 8 | Effect not decoded |
| `0x6B`, `0x4A`, `0x1E` | No handler. Stepped by width | Chick motions and turns absent |
| Appearance (244) | No chocobo look path in the event VM | Chick and adolescent model parts depend on server look data |
| `0x7E` mount, `0xB6` look families | Width table only | - |

All sub-family opcodes in the Hantileon events have a Kuluu width, except `0x9D 07`.
Four single sites (`59 81`, `72 83`, `AC 83`, `B6 83`) are in 827 desync regions. They are disassembler artefacts.

## 6. Suggested scorecard rows

| Scenario | Status | Reason class |
| --- | --- | --- |
| Hantileon with a chocobo: greeting 11189 names the chocobo (kind `0x84` slot from `0xC3`) | different | needs-fix |
| Feeding result 11864 names the chocobo (kind `0x84`) | different | needs-fix |
| Report prompt 12008 and confirm 12009 | open until paired | - |
| Main menu 10585: rows shown by the command 215 mask, in order | open until paired | - |
| Condition report (command 251) | open until paired | - |
| Care schedule 10626-10630 with commands 250 and 254 | open until paired | - |
| Care menu 10685, confirm 10686, walk pace 12013 (commands 243 and 242) | open until paired | - |
| Naming: word category 10696, word list 10699 (kind `0x86`), confirm 10697 (`<1c>` slots) | different | needs-fix |
| Retire prompt 11273 names the chocobo | different | needs-fix |
| Cutscene clock hold in event 823 (`0x77`). Paired 2026-12-08: the reference holds a fixed 09:00 at entry hours 00:45 and 15:35, not the current hour; Kuluu matches (docs/chocobo-report-clock-hold-survey-131d-w453-20261208.json) | matched | - |
| Scene variant choice uses `0x13` random | different | needs-fix |
| Hatch and growth scenes 33-38 through 246 playout | open until paired | - |
| Chick and adolescent appearance from command 244 | open until paired | - |
| Give up 11255/11259, No branch | open until paired | - |
| GM debug menu 10910/10911/10914 | open until paired | - |
| GM debug "Other events" 10915 (`0x9D 07` jump) | different | needs-fix |
| Actor flag ops `0x2F`, `0x92`, `0x7C` and `0xAD` in raising scenes | open until paired | undecided |

Mechanisms, one per independent piece:

1. Event name slots: implement `0xC3` and formatter kinds `0x84` and `0x85` in `ffxi-event` and `ffxi-dat`. Feed slot strings from the event string operands.
2. Event string slots `<1c>`: resolve them from the s2c `0x033` strings instead of clearing them. Remove `clear_event_chocobo_names` for events that carry strings.
3. Naming word list: implement kind `0x86`. Derive the word table from the game data that the reference reads (source not yet found).
4. Game clock in the VM: implement `0x83` and `0xAA` from the Vana'diel calendar. The 823 report hold does not depend on it: the live reference holds 09:00 at any entry hour (2026-12-08).
5. VM random: implement `0x13` with a seedable source so tests stay deterministic.
6. Computed jump: implement `0x9D 07` with its table width.
7. Actor ops: decide `0x2F`, `0x92`, `0x7C`, `0xAD`, `0x6B` after a paired trial shows their visible effect.
8. Plugin boundary: a future `ChocoboRearingPlugin` owns raising menus and scenes. It reuses `DialogUiPlugin` and `BaselineEventDialogPlugin`. Mechanisms 1-6 are shared event VM work, not raising-specific.

## 7. Provider and staging

- Provider: the trial server has chocobo raising enabled. No synthetic provider is needed.
- Storage on the server: `char_chocobos`, `char_pet.chocobo_user_data` and character variables.
- Days advance only at the chocobo's own stable. The GM debug menu (GM level 1 or more, on the VCS_Debug chocobo) fast-forwards events.
- Items: eggs 2312, 2314, 2317; Gysahl Greens 4545; whistle 15533; key items 138 and 3055.
- Existing staging recipe: `chocobo-raising-forget` in `docs/trial-staging-recipes-20261201.json`. It warns not to hand-write `char_chocobos` rows.
- Chars 15/16 were staged and restored across 32 tables before. The Bead comments record the fixture path.

## 8. Open questions

1. Which string operand `0xC3` reads (`Z63` in 823), and whether it is a `0x033` start string. A live trace of slot table `0x104893c0` answers this.
2. Resolved: the kind `0x86` naming word list is `d_msg` file 55474. See [8.1](#81-naming-word-list-kind-0x86).
3. What the ten `0xAD` actor methods do, and what `0x9D 04` does.
4. The visible effect of `0x2F`, `0x92` and `0x7C` in raising scenes.
5. Message id offsets for Zopago (234) and Pulonono (241).
6. How the script reaches the census ids 10638, 10763, 10788-10790, 10939 and 11846 (computed message ids are suspected).

### 8.1 Naming word list (kind `0x86`)

Static research only. Actor `survey-19ec-cw1`, 2026-12-02, Mac mini. No client launch.
Pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
Recomp read: `build/reference-november/generated/all/funcs_012.c`, `funcs_013.c`, `funcs_031.c`, `funcs_041.c`.
Binary read: `build/reference-november/generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724c...3869` (same image as the Provenance list).

Guest functions cited (provenance only):

| Address | Role |
| --- | --- |
| `0x100bdc50` | Dialog formatter. Jump table `0x100be034` maps kind `0x86` to `0x100bde8e` and kind `0x87` to `0x100bdebc` |
| `0x100bdbe0` | Reads one tag operand. `82 n0 n1 n2` gives message-parameter index `(n0&0x7F) \| (n1&0x7F)<<7 \| n2<<14` |
| `0x100bd760` / `0x100bd820` | Formatter singleton at `0x1048ab68` and its constructor. It binds four `d_msg` string tables at object offsets `0x788`, `0x7f0`, `0x858`, `0x8c0` |
| `0x101c9950` | Binds a string table to a file id. It reads the 0x40-byte `d_msg` header |
| `0x101c9a20` | Returns field 0 of entry n through a small cache. It fails when n < 0, n >= entry count, or the entry is not loaded yet |
| `0x1025cb90` / `0x1025cb20` | Language file-id tables (`0x1038bbd0`, `0x1038b450`, `0x1038b610`, `0x1038b7d0`) |

Observable specification:

1. A kind `0x86` tag names one message parameter. The formatter reads that parameter's value as a word index.
2. It inserts the text of entry `index` of file id 55474 (`0xD8B2`). The constructor binds this id as a constant. The client language does not change it.
3. Message 10699 has 30 rows. Row r is the tag `01 05 86 82 <0x80+r> 80 80`, so row r shows the word whose index is in message parameter r (r = 0..29).
4. The index is a direct, zero-based entry index. There is no offset and no category base in the formatter.
5. A missing word (index out of range, or the entry not loaded yet) makes the formatter return failure for the whole message build. Its visible effect was not traced.
6. Kind `0x87` uses the same rule with the language table entry 28. That is file 55688 for English (`ROM/187/69.DAT`, table `0x1038b610`). 10699 does not use it.

File 55474 (an interoperability contract):

| Field | Value |
| --- | --- |
| Path | `ROM/202/48.DAT`, resolved through `VTABLE.DAT`/`FTABLE.DAT` |
| SHA-256 | `c1a122609a086d410dd3a3b48d287b43f3852a3ba6fdfa22caaad10bb98850c0`, 46968 bytes |
| Format | `d_msg`, bytes after the header inverted (flag at `0x0A` = 1), header 0x40, index 6648 bytes, entry count 831 |
| Entry | Index of `(offset, length)` pairs. Each entry has one string field. Text is ASCII |
| Parser | The same layout as `ffxi-dat` `parse_dmsg_entries` (`ffxi-dat/src/menu_text.rs`). `text(entry, 0)` gives the word |

The words are grouped by letter count. Data-derived checks (index: word):

| Letters | Indices | Count | First | Last |
| --- | --- | --- | --- | --- |
| 1 | 0-5 | 6 | 0 `G` | 5 `Z` |
| 2 | 6-11 | 6 | 6 `II` | 11 `XI` |
| 3 | 12-59 | 48 | 12 `Ace` | 59 `XII` |
| 4 | 60-167 | 108 | 60 `Aile` | 167 `Zero` |
| 5 | 168-341 | 174 | 168 `Acier` | 341 `Zippy` |
| 6 | 342-535 | 194 | 342 `Airain` | 535 `Zephyr` |
| 7 | 536-678 | 143 | 536 `Ardente` | 678 `Zillion` |
| 8 | 679-762 | 84 | 679 `Baroness` | 762 `Zeppelin` |
| 9 | 763-814 | 52 | 763 `Ambitious` | 814 `Wonderful` |
| 10 | 815-828 | 14 | 815 `Amatsukaze` | 828 `Turbulente` |
| 11 | 829-830 | 2 | 829 `Destruction` | 830 `Firecracker` |
| 12-14 | none | 0 | - | - |

More checks: 100 `Held`, 200 `Clair`, 300 `Queen`, 400 `Fubuki`, 500 `Silber`, 600 `Lavande`, 700 `Gagnante`, 800 `Schwarzes`.

Where the indices come from: event 823 (actor 17719570, `ROM/21/39.DAT`) carries operand tables that the `0x9D` indexed reads use.
At bytecode offsets 10521-10584 of that block, they hold pages per category (1, 1, 2, 4, 6, 7, 5, 3, 2, 1, 1, 1, 1, 1) and words per category (6, 6, 48, 108, 174, 194, 143, 84, 52, 14, 2, 0, 0, 0).
These are the 14 categories of 10696. From offset 10585, a word table lists DAT indices 0-830 in order. Each category is padded with zeros to a multiple of 8 entries.
The event therefore writes DAT entry indices into message parameters. Kuluu's VM already models parameters 0-39 (`ffxi-event/src/vm.rs` `params`).

Remaining unknowns:

- How the event fills rows past the category's last word on a partial page, and how the query hides them. The page loop was not traced.
- What the reference shows for the 12-, 13- and 14-letter categories, which have no words. A live capture answers this.
- The visible result of a formatter failure (item 5).

### 8.2 Chosen name in string slots (`<1c>`)

Static research only. Actor `implement-f6s0.27.7.8`, 2026-12-05. No client launch.
Pin and binary as in 8.1. Recomp read: `funcs_012.c` (VM `0x9D` and `0xB4` handlers, event start), `funcs_013.c` (formatter).
Event DAT: zone 230 `ROM/21/39.DAT`, SHA-256 `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81`.

Guest functions cited (provenance only):

| Address | Role |
| --- | --- |
| `0x100ba190` | `0x9D` handler. Jump table `0x100ba858` maps sub 2 to `0x100ba2c4` and sub 4 to `0x100ba435` |
| `0x100b0b16` | `0xB4` case 4. Writes string slot n in tables `0x10489eb8` and `0x10489468` (stride `0x100`) |
| `0x100b0ab0` | `0xB4` case 1. Reads table `0x10489468` |
| `0x100aed00` | Event start. Clears the 64 string-table pointers at `0x1048a9a8` |
| `0x100a0120`, `0x100a0444` | s2c `0x05D` and `0x033` handlers. Both write both slot tables |

Observable specification:

1. `<1c><n>` in 10699 (header) and 10697 ("`<1c><00> <1c><01>`? Yes!") prints event string slot n. The event writes the slots itself.
2. `0xB4 04 <ws> <n>` (6 bytes): slot `n` gets work string `ws`, byte 15 forced to NUL. An `n` outside 0..3 writes slot 0.
   The same slot of the table that `0xB4 01` reads also changes. It also sets VM byte `+0x25a`; that effect is not traced.
3. `0x9D 02 <code offset u16> <t>` (6 bytes): string table `t` (0..63) points at the executing block's event data plus the offset.
   Event start clears all 64 table pointers.
4. `0x9D 04 <t> <ws> <i>` (8 bytes): work string `ws` gets the 16 bytes of entry `i` of table `t`, byte 15 forced to NUL.
   If table `t` was not registered, nothing is written.
5. The word strings are not read from `d_msg` 55474 here. Block 226 of the zone 230 event DAT (actor 17719583) holds them.
   Its tag index 9 (code offset 305) is `9D 02 3801 0080` then END: table 0 = its event data + 312.
   From offset 312 the block holds 831 entries of 16 bytes. All 831 equal `d_msg` 55474 entries 0-830 (checked on install `30261102_0`).

Event 823 flow (actor 17719570, bytecode offsets in that block):

| Offset | Step | Slot effect |
| --- | --- | --- |
| 7902-7934 | Naming opens | Slot 3 = slot 0 (saved). Slot 0 = `???` |
| 9496-9542 | Name reset path | Slot 0 = `???`, slot 1 = empty |
| 7993-8012 | First word chosen (subroutine returns the DAT index in Z2) | Call 10403, then slot 0 = the word |
| 8761 and on | Last word chosen | Call 10403, then slot 1 = the word |
| 10403 | Word fetch subroutine | `0x2F` and `0x29` (REQSET actor 17719583, tag 9) register table 0. `9D 04 0080 3700 0210`: ws `0x37` = word Z2 |
| 9361, 9570 | Cancel paths | Slot 0 = slot 3 (restores the saved value) |
| 9404-9439 | Confirm Yes | Z2, Z3 = the two word indices, `0x40` packs, `0x43` sends to the server |

Expected text (derived from the bytecode, not observed live):

- First-name word list: "Choose a word.(???)". This matches w17.
- Last-name word list after first word "Ace": "Choose a word.(Ace)".
- Confirm after "Ace" and "Air": "Ace Air? Yes!".

Kuluu gap: the VM steps `0x9D 02`, `0x9D 04` and `0xB4 04` by width, frames carry no string slots, and `clear_event_chocobo_names` prints empty (the "???" fill is a header-only stand-in).
The REQSET child must also run in the dialog path, or table 0 stays empty.
Whether the reference needs actor 17719583 spawned for the REQSET is not traced.

## 9. Paired trial recipe

Use one leased character per side with the same staging. Do not spend irreversible resources.

1. Lease the pair (chars 15/16, or 7/8) and the ports with `scripts/lease.py` as `survey-e1c4-zd`. Stop if a lease is held by another actor.
2. With both characters logged out, dump the 32 character tables for both ids. Record the dump hashes.
3. Set both characters to zone 230 near Hantileon (`-2.675 -0.100 -105.287`). Set GM level 1 on both, only for the debug steps.
4. Give each one egg 2312 (`!additem 2312` or `stage.sql`). Use the same Vana'diel hour on both sides.
5. Trade the egg to Hantileon (event 826). Capture the trade text and any prompt.
6. Use the VCS_Debug chocobo (`17719346`) debug menu: Other, then Chick born. Capture 11101 and the hatch scene.
7. Talk to Hantileon (823). Capture 11189, 12008 (choose Skip), and 10585 with its visible rows.
8. Choose Name your chocobo: capture 10696, one 10699 word page and 10697. Accept a name.
9. Choose Ask about chocobo's condition (251). Capture the condition text.
10. Choose Set up a care schedule: capture 10626/10627, 10628 and 10630. Set one plan of one day.
11. Choose Care for your chocobo: capture 10685 and 10686. Choose Watch over the chocobo.
12. Talk again and choose a detailed report (248/246). Capture the report lines and the scene clock.
13. Open give up (11255/11259) and choose No. Open retire (11273) if it is shown, and choose Not yet!
14. Log out both characters. Restore all 32 tables for both ids from the dumps. Verify byte identity. Reset GM level to the recorded value.
15. Release all leases.

Compare text, row order, visible rows and the scene clock on each step. Record host, game hash, reference commit and settings with the captures.

## 10. `0xAA` calendar split (static, implement-ec11-w4, 2026-12-06)

Source: the `0xAA` handler `0x100babe0` and its seven field helpers `0x10103a80`-`0x10103b60` in the pinned binary.
This section is our own description of the arithmetic. It replaces the helper range in the provenance table.

Operand layout: `AA <seconds> <year> <month> <day> <weekday> <hour> <minute> <moon>`.
Each operand is a 2-byte work operand. The instruction is 17 bytes wide.

The handler reads the seconds operand once, as an unsigned 32-bit value `s`.
`s` is Earth seconds since the Vana'diel epoch. One Vana'diel day is 3456 Earth seconds.
It then writes these fields in operand order:

| Operand | Field | Value |
| --- | --- | --- |
| +3 | Year | `s / 1244160 + 886` |
| +5 | Month, 1-12 | `(s mod 1244160) / 103680 + 1` |
| +7 | Day, 1-30 | `(s mod 103680) / 3456 + 1` |
| +9 | Weekday, 0-7 | `(s mod 27648) / 3456` |
| +11 | Hour, 0-23 | `(s mod 3456) / 144` |
| +13 | Minute, 0-59 | `(s mod 144) × 60 / 144` |
| +15 | Moon step, 0-11 | `(s / 3456 / 7) mod 12` |

- All divisions are unsigned integer divisions that round down.
- A year is 360 days, a month is 30 days and a week is 8 days.
- The handler has no branch and no other side effect. It advances the pointer by 17.
- The weekday order and the moon step names are not part of this opcode. Callers interpret them.
