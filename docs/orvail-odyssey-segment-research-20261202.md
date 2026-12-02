# Orvail Box Key and Odyssey Mog Segments (research, 2026-12-02)

Actor `survey-e1c4-zz22`. Census gap 515 (owner `kuluu-next-f6s0.28.14`) and gap 368 (owner `kuluu-next-f6s0.27.10`).
Static research only. No client was launched. No lease was taken.
Companion evidence, not repeated here: `docs/synthetic-provider.md` sections "Mog Segment award (gap index 368)" (survey-e1c4-wi) and the Odyssey notes of survey-e1c4-wk.

## Sources

- Host: Mac (`/Volumes/Kuluu/src/kuluu`).
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  `FFXiMain.retail.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Game: `build/game-installs/30261102_0`, read-only. Profile `retail-2026-11`, items `retail-2026-0x1400`.
- Trial server source: LSB `vendor/server` at `73e01519` (staging hints only).
- Kuluu source: `main` at `665fcae8`.
- Method: a scratch probe (not committed) parsed the pinned DATs with `ffxi-dat` and ran the retail event bytecode in the Kuluu `ffxi-event` VM.
  It injected chosen parameters, menu choices and 0x05C replies.
  Script behavior below is therefore VM-derived from retail bytecode, not reference-observed. A live reference trial must confirm it.
- `artifacts/odyssey-content-568a/pinned-text-index.json` is not on this host. It was not used.

| DAT | File id | Content | sha256 prefix |
|---|---|---|---|
| `ROM9/5/101.DAT` | 85591 | Western Adoulin (256) dialog | `9f6dfe7fa223` |
| `ROM9/5/53.DAT` | 84991 | Western Adoulin events | `1abf7514eb9b` |
| `ROM9/6/45.DAT` | 86491 | Western Adoulin NPC list | `ef8c917cb5fe` |
| `ROM2/18/52.DAT` | 6667 | Rabao (247) dialog | `9e8823357bf3` |
| `ROM2/13/46.DAT` | 6067 | Rabao events | `48f2f10b4ac1` |
| `ROM/363/103.DAT` | 68530 | Sheol dialog (first of 68530-68535, `ROM/363/103-108`) | `e53523e272d3` |
| `ROM/364/114.DAT` | 68536 | Sheol dialog (68536-68537, `ROM/364/114-115`) | `4cbc675dec89` |

Web sources (official announcements; facts only, no client behavior):

- <https://forum.square-enix.com/ffxi/threads/64574-August-12-2026-%28JST%29-Version-Update>: Shabi is in Western Adoulin (I-9). "You can only buy one Orvail Box Key per hour (Earth time)." The box despawns after 3 Earth minutes. No price is given.
- <https://forum.square-enix.com/ffxi/threads/58129> (May 2021): the Vortex award depends on segments earned in the foray. The Moogle Amplifier costs 1,500 segments at the Rabao ??? (G-6). Three consecutive RP battles give a one-time bonus, and "a message will display". A Porter Moogle was added in Gaol.

## Gap 515: Orvail Box Key from Shabi

### Q1. Game data

- NPC list slot 295, actor id `17826177`, name "Shabi". Event block 274 has events `[65535, 5300]`, 312 bytes.
- On entry the script copies p0 to local work 0. Before the first menu it sets WZ[2] = 1065 and WZ[3] = 10000.
- Item 1065 is "Orvail Box Key" (Rare, Ex, stack 1, type 1). The price is 10,000 gil, set by the client script.

| Branch | Lines (zone 256 dialog) | Result |
|---|---|---|
| p0 == 0 | 12789 "They're real hard to come across, y'see?" | end_para 0 |
| p0 != 0 | 12782 "Heheheh...", 12783 "I got a bunch of really old keys, if you're interested. Care for a trade?" | menu 12784 |
| menu 12784 "What say you?" | rows "{Item:0}: {Num:1} gil.", "　", "　", "Never mind." | row 0 hidden when p0 bit 0 is clear; rows 1-2 always hidden |
| row 0 | 12785 "{ItemArticle:0} {Item:0} will run you {Num:1} gil.", menu 12786 "What will you do?" "Purchase it." / "No thanks." (default "No thanks.") | |
| "Purchase it." | opcode 0x42, then SENDTAG end_para 1; waits for the 0x05C reply | |
| reply num[3] == 0 | item = num[4]; 12787 "Heheheh, pleasure doing business.\n(There really is one born every minute.)", 12788 "If you want another {Item:0}, you'll have to come back tomorrow." | end_para 1 |
| reply num[3] 1 or 5 | no line | silent end |
| "No thanks.", "Never mind.", cancel | no line | end_para 0 or 1<<30 |

- Hidden rows 1 and 2 would take item and price from num[2..3] and num[4..5]. Their end_para values would be 2 and 3.
- "Tomorrow" is one Vana'diel day, 57.6 Earth minutes. This agrees with the one-per-Earth-hour rule.
- The hourly refusal has no dedicated line. It must be p0 = 0 (line 12789) or p0 with bit 0 clear (menu with "Never mind." only). The retail choice is unknown.
- The client does not check gil. The server decides through num[3].

### Q2. Reference recomp

- The DLL has no string for Orvail, Shabi, Odyssey, Sheol or "amplif". The behavior is all event bytecode and dialog DAT.
- No Shabi-specific client code exists at pin 4cb22de.

### Q3. Kuluu behavior

- Kuluu runs event 5300 through the generic event VM. The p0 = 1 path and the purchase reply run to the end.
- Defect: menu rows are renumbered after blank rows are dropped.
  `ffxi-dat/src/dmsg.rs:587-600` (`StringDat::menu`) trims rows and drops empty ones; U+3000 counts as whitespace.
  `ffxi-event/src/runner.rs:590-597` (`choice_text`) numbers the remaining rows from 0.
  `ffxi-event/src/runner.rs:505-510` then applies the hide mask to the new numbers.
- Effect on Shabi: "Never mind." becomes id 1 and the mask hides it. The VM shows only the item row.
  Any later choice of a row after a blank row would send the wrong row id.
- Install-wide, 132 zone menus have an interior blank row. Example: the Adoulin "Enter which battlefield?" menu in zones 262-281.
- A Beads search ("blank row", "empty option", "U+3000", "option index", "hide mask", "ideographic") found no existing task.

### Q4. Staging

- LSB names actor 17826177 "Rewardox" and has no Shabi handler.
- Existing fixture `shabi-talk-5300` (bundle `kuluu-next-9mxi`) mounts an overlay with `onEventUpdate`. It already supports a free reply.
- Cheapest route: `python3 scripts/synthetic_provider.py place <char> shabi-talk-5300`, then:
  - Talk preset `synS` 2 (p0 = 1) for the offer, preset 1 (p0 = 0) for line 12789.
  - Set `synU` 99, `synU3` 0 and `synU4` 1065 for the success reply. Set `synU3` 1 for the silent refusal.
- The overlay does not move gil or add the item. A full purchase row also needs 0x01F/0x020 item and gil updates, for example `!additem 1065` and a gil change by GM command.
- An earlier synthetic trial covered the zero-param path only (see bundle `kuluu-next-9mxi`).

## Gap 368: Odyssey Mog Segments

### Q1. Game data

- Rabao (247) ??? actor `17789079`: event block 124, events 2000-2010. Pilgrimage Moogle `17789080`: block 125.
- Event 2001 menu 12176: "I want {KeyItemArticled:0}." (KI 3212), "Tell me more", status report, "Learn about Sheol: Gaol", Mog Segment exchange list, Equipment, Augments, Nothing.
  Kuluu's key item table returns no name for KI 3212.
- The exchange row sends SENDTAG end_para 11. The reply sets num[0] = segment balance and num[1..5] = row visibility flags.
- Menu 12208 "Which item? ({Num:0} segment{Plural:0}[/s])" rows:

| Row | Item | Cost |
|---|---|---|
| 0 | {KeyItem:1} | 3000 |
| 1 | 4086 Lustreless Scale | 500 |
| 2 | 4087 Lustreless Hide | 750 |
| 3 | 4088 Lustreless Wing | 1000 |
| 4 | 6608 "Moogle Amp." | 1500 |
| 5 | Back | |

- Item 6608: log name "moogle amplifier", type 7, Ex, stack 99, description "...Increases certain rewards earned within Odyssey."
  This corrects survey-e1c4-wk, which said the amplifier is not an item. Status effect 629 also exists.
- After a row, 12211 "You may purchase up to {Num:10}." The client script computes the cap.
  Amplifier cap = min(floor(balance / 1500), 99): 1499 gives 0, 1500 gives 1, 9999 gives 6, 200000 gives 99. The key item row cap was 0 in every probe.
- Then opcode 0x71 sub 0x13 (number input) at block offset 0x1907 for the amplifier.
- Later lines: 12212 "Purchase {Num:0} {ItemNumber:0}{Item:1}?", 12213 "Purchase." / "Do not purchase.",
  12274 "Segments owned: {Num:11}.", 12275 "Turn {Num:0} RP into segments?", 12280 "You receive {Num:0} segments.", 12273 RP exchange.
- Sheol dialog 7249 (7252 in 68537): "You receive {Num:0} moogle segment{Plural:0}[/s] for a total of {Num:1}."
  Sheol 7044: "Jump into the vortex?" / "Off we go!" / "Not just yet."
- No zone NPC list for zones 0-299 names "Otherworldly Vortex". The nearest is "Otherworldly Rimester" (zones 102, 108, 117).
  No event block references both 7044 and 7249. The Sheol zone-to-file mapping is unresolved.
- No Gaol qualification line was isolated in this pass.
- Battle message 824 "[The ]<actor> gains <number> moogle segment[s]." (file id 7027) is covered by survey-e1c4-wi.

### Q2. Reference recomp

- No Odyssey-specific DLL string or code. The 0x029 and 0x118 handler facts are in `docs/synthetic-provider.md` (survey-e1c4-wi).
- No DLL immediate maps Sheol zones to file ids 68530-68537 in this pass.

### Q3. Kuluu behavior

- Rabao menus run in the generic event VM. The exchange path stops at the number input.
  `ffxi-event/src/vm.rs:3181-3197` returns Unimplemented for input-wait subs. `ffxi-event/src/opcode_meta.rs:1665` lists sub 0x13.
  `kuluu-session/src/event_dialog.rs:117-131` then prints "Cutscene error: event 2001 in zone 247 stalled at 0x71 ..." and cancels.
  Existing Bead `kuluu-next-yxn4.7` owns number input; `kuluu-next-yxn4.48` owns string input.
- The 0x05C reply lands through `kuluu-session/src/event_dialog.rs:759` (`apply_pending_num`, base WZ[2]).
- Kuluu stores the raw 0x118 body (`kuluu-session/src/state.rs:636-640`, `2525-2530`). No Kuluu view decodes or shows the segment balance.
- 0x02A zone lines go through `kuluu-session/src/session/mod.rs:7103` (`emit_zone_message_chat`). Sheol line 7249 needs Sheol zone text, which no trial zone loads.

### Q4. Staging

- Rabao exchange: mount an overlay on actor 17789079 that starts event 2001 and answers end_para 11 with num[0] = balance and num[1..5] = 1.
  Reuse the `shabi-talk-5300` overlay pattern (`synU` 99 free reply). Number input blocks the purchase until `kuluu-next-yxn4.7` lands.
- Balance page: existing fixture `currency-mog-segments-0x118`.
- Award text: existing fixture `battle-msg-824-moogle-segments`.
- Vortex line 7249: not producible. LSB has no Sheol zones.

## Mechanisms

| # | Mechanism | Owner (current, target) | Contract |
|---|---|---|---|
| M1 | Menu row identity with blank rows | `ffxi-dat` `StringDat::menu`, `ffxi-event` runner; target event dialog menu presentation | Keep raw row indices. Hide rows by mask only. Send the raw index in 0x05B. |
| M2 | Number input (0x71 sub 0x13) | `kuluu-next-yxn4.7` | Cap from WZ, write chosen count, resume the VM. |
| M3 | Shabi purchase reply | event VM + synthetic overlay | 0x05C num[3] result, num[4] item; inventory 0x01F/0x020 and gil from the server. |
| M4 | Rabao segment exchange | event VM + overlay | SENDTAG 11, reply num[0] balance, num[1..5] flags; cap computed by script. |
| M5 | Currencies 2 segment balance | Status > Currencies 2 view | Decode 0x118 mog segment field; show it. |
| M6 | Vortex award line | 0x02A zone message in Sheol | Line 7249 with Num 0 and Num 1. |
| M7 | Moogle Amplifier item and status | inventory item 6608, status icon 629 | Item use and status icon. |

## Proposed rows

- `event-menu: Shabi offer menu shows item row and "Never mind."`
- `event-menu: Shabi purchase success lines 12787-12788`
- `event-menu: Shabi refusal line 12789 (p0 = 0)`
- `event-menu: blank-row menu keeps raw row ids (Adoulin battlefield menu)`
- `event-menu: Rabao Mog Segment exchange list with balance`
- `event-input: Rabao amplifier quantity cap and number input`
- `currency: Currencies 2 mog segment balance`
- `chat-battle: message 824 moogle segment gain`
- `chat-zone: Sheol vortex segment award line 7249`

## New gaps

- G1. Blank-row menu renumbering (M1). It affects 132 menus. No Bead covers it. Proposed Bead below.
- G2. No Kuluu view decodes the Currencies 2 segment field (M5).
- G3. KI 3212 has no name in Kuluu's key item table. Check the table range against the pinned DAT.

## Proposed Beads (not created)

1. Title: "Keep raw menu row ids when a menu has blank rows".
   Design: owner `ffxi-dat` `StringDat::menu` and `ffxi-event` `choice_text`. Return rows with raw indices; drop blank rows only at presentation; apply the hide mask to raw indices. No plugin boundary change.
   Acceptance: unit test on zone 256 entry 12784 with p0 = 1 shows rows 0 and 3 with ids 0 and 3; choice of "Never mind." ends with end_para 0. Paired reference check of one blank-row menu.
2. Title: "Decode and show the Currencies 2 mog segment balance".
   Design: owner Status > Currencies 2 view plugin; read the field from the raw 0x118 body; record the offset from the reference handler.
   Acceptance: fixture `currency-mog-segments-0x118` shows the staged balance in Kuluu and the reference.

## Open questions for a live trial

1. Which p0 does retail send during the hourly lockout: 0 (line 12789) or a value with bit 0 clear?
2. What does retail send when gil is short? The script ends silently for num[3] 1 or 5. Does a 0x02A or 0x036 line follow?
3. Does retail use hidden rows 1-2 of menu 12784 for other keys?
4. Which Sheol zones load file ids 68530-68537? Which actor offers 7044?
5. Does the Vortex award send message 824, line 7249, or both?
6. What is the retail key item row cap in menu 12208?
7. Where is the Gaol qualification message?
