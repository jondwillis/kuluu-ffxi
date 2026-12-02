# Erudite Moogle point exchange (research, 2026-12-02)

Actor `survey-e1c4-zz28`. Census gap 529, "Erudite Moogle: exchange Elite Adventurer points for rewards", owner `kuluu-next-f6s0.28.17`.
Static research only. No client was launched. No lease was taken. No server change was made.

## Identities

| Item | Value |
|---|---|
| Host | Mac (`/Volumes/Kuluu/src/kuluu`) |
| Game | `build/game-installs/30261102_0`, read-only. Profile `retail-2026-11`, items `retail-2026-0x1400` |
| Reference pin | `reference/xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes |
| Executable | `FFXiMain.retail.dll` and the install `FFXiMain.dll`, sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| Kuluu head | `main` at `790182dc` (research started at `957a6fdc`; the cited files did not change) |
| Trial server source | LSB `vendor/server` (staging hints only) |

Method: a scratch probe (not committed, `scratchpad/survey-e1c4-zz28/probe`) parsed the pinned DATs with `ffxi-dat`.
It ran the retail event bytecode in the Kuluu `ffxi-event` VM with chosen parameters, menu choices and 0x05C replies.
All script behavior below is VM-derived from retail bytecode. It is not reference-observed. A live trial must confirm it.

## DAT data

| DAT | File id | Content | sha256 prefix |
|---|---|---|---|
| `ROM/21/39.DAT` | 6050 | Southern San d'Oria (230) events | `9af8ffee2523` |
| `ROM/25/39.DAT` | 6650 | Southern San d'Oria dialog (16942 entries) | `d76c2d2a57fa` |
| `ROM/27/39.DAT` | 6950 | Southern San d'Oria NPC list | `877bb19e920b` |
| `ROM/21/44.DAT` | 6055 | Bastok Markets (235) events | `d4522597d725` |
| `ROM/25/44.DAT` | 6655 | Bastok Markets dialog | `9aaca73d825a` |
| `ROM/27/44.DAT` | 6955 | Bastok Markets NPC list | `620426fb327a` |
| `ROM/21/47.DAT` | 6058 | Windurst Waters (238) events | `29d756320228` |
| `ROM/25/47.DAT` | 6658 | Windurst Waters dialog | `2c6fc153f2d4` |
| `ROM/27/47.DAT` | 6958 | Windurst Waters NPC list | `6e0bfa79f3b8` |

### Actors and event blocks

A scan of the NPC lists of zones 0-299 finds "Erudite Moogle" only in zones 230, 235 and 238.
Each zone has three actors that list the same two events. Only the nameless actor holds code.

| Zone | Nameless driver (code) | "Moogle" (rod vendor) | "Erudite Moogle" | Events |
|---|---|---|---|---|
| 230 | `17719720`, block 352 | `17719721`, block 353 | `17719722`, NPC slot 424, block 354 | 3637, 3638 |
| 235 | `17740021`, block 143 | `17740022`, block 144 | `17740023`, NPC slot 242, block 145 | 694, 695 |
| 238 | `17752427`, block 269 | `17752428`, block 270 | `17752429`, NPC slot 362, block 271 | 1176, 1177 |

- Driver block: 2157 bytes of event code (2520-byte block), tag offsets `[0, 1, 632]`.
  The first event is the rod vendor dialog. The second is the registration desk and reward exchange.
- Stub blocks: tags at offsets 0, 1 and 2. Each points at one `0x00` (END) byte.
  Block 354 bytes: `aa610e01 03000000 0000 0100 0200 ffff 350e 360e 00000000 03000000 000000 ff`.
- The three zones carry the same script. Dialog ids shift per zone: zone 235 = zone 230 - 1520, zone 238 = zone 230 + 740.
- The program text exists only in these three dialog DATs (XOR scan of the whole install). The DLL has no Erudite, Elite or Moogle Rod strings.

### Dialog text (zone 230 ids)

| Id | Text (control codes in braces) |
|---|---|
| 16732 | "Happy {Num:2}th Vana'versary, kupo!" |
| 16736 | "You must be wearing {ItemArticle:0} {Item:0}." |
| 16742 | Rod vendor repeat line |
| 16743 | "The Academy President can tell you more, kupo." |
| 16744 | "H-how did you like the training program, kupo?" (no path found) |
| 16745 | "Did you lose your {Item:0}, kupo? ..." |
| 16746 | "This is the registration desk for the Elite Adventurer Training Program, kupo." |
| 16747 | "I'm going to need you to head over to the graduate moogle over there, kupo." |
| 16748-16763 | Program explanation. 16761: "You will receive points based on how well you did, which can then be exchanged for all manner of prizes, kupo." |
| 16764 | "What do you need, kupo?" |
| 16765 | Menu "Ask about which? ({Num:1} pt.)": "I want to participate." / "I want to view/purchase prizes." / "I want to learn more." / "Nothing for now." |
| 16766 | "Best of luck, kupo!" |
| 16767 | "If you want to participate, you'll need to put on {ItemArticle:0} {Item:0}." |
| 16768 | Menu "Purchase which? ({Num:1} pt.)": 11 reward rows and "Back." Row 0 reads "{Capitalize}{Item:2}: {Num:3} pt. {Choice:27}[/(★)]". Rows 2-4 read "{Item:6} x {Num:24}: {Num:7} pt." and similar |
| 16769 | "You do not have enough points." |
| 16770 | "You already have {ItemArticle:2} {Item:2}." |
| 16771 | "You may only purchase one {Item:2} each day (Earth time)." |
| 16772 | "You may only purchase one {Item:2}." |
| 16773 | "Purchase the {Item:32} for {Num:33} points, kupo?" |
| 16774 | "You may only purchase the {Item:32} once per day (Earth time), kupo. Purchase it for {Num:33} points, kupo?" |
| 16775 | "You may only purchase one {Item:32}. Purchase it for {Num:33} points, kupo?" |
| 16776 | Menu "Purchase the {Item:32}? ({Num:1} pt.)": "Yes. (Cost: {Num:33} points)." / "No." |
| 16777 | "Purchase {Num:34} {ItemPlural}{Item:32} for {Num:33} points?" |
| 16778 | Menu "Purchase {Num:31} {ItemPlural}{Item:29}? ({Num:1} pt.)": "Yes. (Cost: {Num:30} pt.)" / "No." |
| 16779 | "An error has occurred. Please try again." |
| 16780-16792 | Trap minigame system lines (gap 528). 16787: "Results: {Num:0} points acquired for a total of {Num:1}." 16788: "You have reached the point limit of {Num:0}. Any excess points have been discarded." |

The driver's immediate table holds 16732-16778. It does not hold 16779-16792.

## Recomp contracts

- No Erudite-specific code exists in the DLL. The event runs on the generic event VM.
- Relevant generic contracts are in `docs/event-map-query-observations.md`:
  - R4: the query formats the message first and then splits it into option lines. A `0x07` operand byte inside `{Num:7}` therefore never splits a row in the reference.
  - R5: message parameters 8-39 come from work `0x1700 + n`. The reward list uses parameters up to 34.
  - R7: sub-case 2 sets a secondary row-hover callback. It passes descriptor bytes 4..31 to another window. The window kind is open.
- `f_1013e690` (generated `funcs_022.c`) formats a string with `0x101cbc20` and draws it at row offset `(row << 4) + 4` with `0x1012b390`.
  It did not identify the hover window. The kind stays open (Q4).

## Event contracts (VM-derived)

### Event 3638: registration desk and exchange

Start parameters:

| Param | Meaning |
|---|---|
| p0 bits 0-1 | State. 0 or 1: 16746, 16747, end_para 0. 2: first visit. 3: registered |
| p0 bits 4-17 | Point balance, maximum 16383. Copied to message parameter 1 (`{Num:1}`) |
| p1 bit 0 | Moogle Rod worn (item 21949) |
| p2 | Owned-reward flags: bit 0 row 0, bit 4 row 1, bit 1 row 8, bit 2 row 9, bit 3 row 10 |

Flow:

1. State 2: 16746, explanation 16748-16763, SENDTAG end_para 1 (waits for a reply), then menu 16765.
2. State 3: 16764, then menu 16765 (default row 0).
3. Menu 16765:
   - Participate with p1 bit 0 set: 16766, end_para 2. Without it: 16767, end_para 0.
   - Purchase: reward list 16768.
   - Learn more: explanation, then menu 16765 with default row 1.
   - Nothing: the event ends with the current end_para. That is 0 after state 3, but 1 after the state-2 tag (end_para is work zone 1 and stays set).
   - Cancel: end_para `1 << 30`.
4. Reward list 16768. The script writes each row's item id into a sub-case 3 row descriptor and opens a sub-case 2 query.

| Row | Item | Cost | Limit |
|---|---|---|---|
| 0 | 21951 Sh. Moogle Rod +1 (Rare, Ex) | 50 | owned flag, refusal 16770 |
| 1 | 6717 Trust Tome (Ex) | 5 | one per person, refusal 16772 |
| 2 | 5724 Pungent Powder x12 | 10 | none |
| 3 | 6535 Pungent Powder II x12 | 10 | none |
| 4 | 6537 Pungent Powder III x12 | 10 | none |
| 5 | 8711 Copper Voucher | 30 | none |
| 6 | 8973 SP Gobbie Key | 30 | none |
| 7 | 9218 Dial Key #Fo | 30 | none |
| 8 | 9277 Silver Voucher | 50 | daily, refusal 16771 |
| 9 | 9274 Dial Key #ANV | 50 | daily, refusal 16771 |
| 10 | 2517 FES Gobbie Key | 50 | daily, refusal 16771 |
| 11 | Back | | returns to 16765, default row 1 |

5. A starred row shows ★ (`{Choice:27..31}`). Choosing it gives its refusal line, then the list again. The refusal sets `{Item:2}` to the chosen item.
6. A cost above the balance gives 16769, then the list again.
7. Confirm:
   - Rows 0, 1 and 5-10: 16773 (16775 for row 1, 16774 for rows 8-10), then menu 16776 with default "No."
   - Rows 2-4: 16777, then menu 16778. Parameters 29-31 stay 0 in the static run, so 16778 may show 0 values (Q3).
8. "Yes" sends SENDTAG end_para `row * 8 + 3` and waits. Examples: row 0 = 3, row 1 = 11, row 8 = 67, row 10 = 83.
9. Reply 0x05C: num[0] = new p0, num[1] = p1, num[2] = flags.
   - num[7] = 0: the list returns with the new balance and stars. Example: reply `1523,1,16` shows 95 pt and ★ on Trust Tome.
   - num[7] != 0: the event ends with end_para `row * 8`.
   - The script prints no "obtained" line. The server must send it (Q1).

### Event 3637: Moogle Rod vendor

| p0 | p1 | Lines |
|---|---|---|
| 0 | any | 16732-16742 (`{Item:0}` = 21949), end_para 0 |
| 1 | any | 16742 |
| 2 | nonzero | 16743 |
| 2 or more | 0 | 16745 (rod lost) |

No path reaches 16744 (Q6).

### Point balance display

- The balance travels only in event parameters (p0 bits 4-17 and reply num[0]). It shows only as `{Num:1}` in the event menus.
- No key item, 0x113 or 0x118 field and no DLL code carries it. No currency row is expected.

## Kuluu state

| Mechanism | State | Evidence |
|---|---|---|
| Multi-participant start on the visible NPC | Works. A Talk on 17719722 runs block 352 | `ffxi-event/src/vm.rs:945` `EventVm::driving_block` selects the sole non-END participant |
| Event parameters, 0x05C reply and SENDTAG | Works in the VM run | `ffxi-event/src/vm.rs:1847` `apply_pending_num`; `kuluu-session/src/event_dialog.rs:759` |
| Menu rows with an operand byte `0x07` | Defect. Row split on `{Num:7}` | `ffxi-dat/src/dmsg.rs:587` `StringDat::menu` splits raw bytes on every `0x07` |
| Menu row numbering | Numbers the split rows | `ffxi-event/src/runner.rs:586` `choice_text`; hide mask at `runner.rs:508` |
| Sub-case 3 row descriptor | Not modeled. Skips 6 bytes | `ffxi-event/src/vm.rs:2924` `OP_MAP_QUERY` arm 3 |
| Sub-case 2 hover window | Not modeled | same arm; R7 window kind open |
| Point balance | Event text only, as in the reference | `kuluu-render/src/hud/currencies.rs` has no Elite Adventurer row (none expected) |
| Event-menu presentation | Uses `dat.menu` | `kuluu-session/src/event_dialog.rs:1278-1358` |

Menu defect detail:

- 16768 row 2 contains `0a 07` (`{Num:7}`). Kuluu shows 13 rows. Row 2 ends at "{Num}" and a "pt." pseudo-row appears at index 3.
- Every later row sends an id one higher than its retail row. UI row 5 (shown as Pungent Powder III) sent end_para 43 (Copper Voucher, row 5) in the VM run.
- "Back." gets id 12. Choosing it drove the VM into a bogus daily confirm.
- A heuristic scan finds 1850 menu entries in the 299 zone dialog DATs with a parameter code and a `0x07` operand after the Selection code.
  Examples: entry 86 (fewell menu) and entry 6356 "Review which trial?", present in most zones. The count is an upper bound.
- Retail formats first (R4), so retail keeps 12 rows.

## Staging scenarios

Fixture `erudite-moogle-talk-3637-3638` in `scripts/synthetic-provider/registry.json` (lock bundle `kuluu-next-9mxi`) now carries the decoded layout.
Overlays: `scripts/synthetic-provider/fixtures/erudite-moogle-talk-3637-3638/blank.lua` (driver 17719720) and `Erudite_Moogle.lua` (17719722).

| synS | Event | Start params | Expected lines |
|---|---|---|---|
| 1 | 3637 | 0, 0 | 16732-16742 |
| 2 | 3637 | 1, 0 | 16742 |
| 3 | 3637 | 2, 1 | 16743 |
| 4 | 3637 | 2, 0 | 16745 |
| 5 | 3638 | 0 | 16746, 16747, end 0 |
| 6 | 3638 | 1602, 1 | first visit, explanation, tag 1, menu 16765 (100 pt) |
| 7 | 3638 | 1603, 1, 0 | 16764, menu 16765, list 16768 without stars |
| 8 | 3638 | 67, 1 | 4 pt: 16769 on every row |
| 9 | 3638 | 1603, 1, 31 | ★ on rows 0, 1, 8-10; refusals 16770, 16772, 16771 |
| 10 | 3638 | 1603, 0 | Participate gives 16767 |
| 11 | 3638 | 262131, 1 | 16383 pt (field maximum) |

- With synU 0 the overlay answers tag 1 with the start state and each purchase tag with the deducted balance and owned flag.
- synEEnd 1 sets num[7]. synU 1-4 send fixed replies. synUOff 1 sends nothing.
- The fixture gives no item, obtain message, daily reset or persistence.
- The campaign ended on 2026-06-09, so retail cannot produce the exchange now. A paired trial needs this provider on both clients.
- Checks: `python3 scripts/test_synthetic_provider.py` passes (132 tests, 6 skipped).
  The Lua mock test skips without `lua`. The same calls ran under Lua 5.4 (scratch `lupa`) with the expected replies.

## Proposed mechanisms and plugin owners

| Id | Mechanism | Plugin owner | State |
|---|---|---|---|
| M1 | Format a menu message before it splits option rows | `ffxi-dat` `StringDat::menu` and the event-dialog menu presentation plugin | Defect (G1) |
| M2 | Multi-participant start resolves the coded block | `ffxi-event` VM | Works |
| M3 | Exchange script, start layout and 0x05C reply contract | `ffxi-event` VM; server or provider for state | Works in the VM; server side is a provider |
| M4 | Sub-case 3 row descriptors and the sub-case 2 hover window | event-dialog menu presentation plugin | Missing (G2) |
| M5 | Point balance in event text only | none (no currency row) | Matches by design |
| M6 | Rod vendor event 3637 | `ffxi-event` VM | Works in the VM |
| M7 | Trap minigame lines 16780-16792 | gap 528 owner `kuluu-next-f6s0.27.33` | Out of scope here |

## Proposed scorecard rows

- `event-menu: Erudite Moogle main menu 16765 with point balance`
- `event-menu: Erudite reward list 16768 rows, costs and item names`
- `event-menu: Erudite owned and daily rows show a star and refusal lines 16770/16771/16772`
- `event-menu: Erudite insufficient points line 16769`
- `event-menu: Erudite purchase confirm 16773/16775/16774 and menu 16776`
- `event-menu: Erudite stack purchase confirm 16777 and menu 16778`
- `event-menu: Erudite list refresh after purchase reply`
- `event-menu: Erudite participate refusal 16767 without the rod`
- `event-dialog: Erudite first-visit explanation 16748-16763`
- `event-dialog: Moogle Rod vendor 3637 intro and repeat lines`
- `event-menu: menu row with {Num:7} keeps its row id (fewell menu)`
- `event-menu: reward row hover shows the item preview window`

## New gaps

- G1. Menu operand split. `StringDat::menu` splits on a `0x07` operand byte. Up to 1850 menus are affected, including the fewell menu. Row ids shift after the split row.
- G2. Sub-case 3 row descriptors and the sub-case 2 hover window are not modeled. The Erudite list sends item ids through them.
- G3. Possible reference defect: 16778 reads parameters 29-31, which the stack path leaves at 0.

## Open questions

- Q1. Which obtain message or packet does the server send after a purchase? What is the retail meaning of num[7]?
- Q2. Does the server start the event on the visible Erudite Moogle (17719722) or on the driver (17719720)? Does the reference run block 352 for a start on 17719722?
- Q3. What does 16778 show in the reference for a stack purchase?
- Q4. What window does the sub-case 2 hover callback open (R7)?
- Q5. Which NPC sends state 0 or 1 players to the "graduate moogle"? Is that 17719721?
- Q6. Which path shows 16744?
- Q7. Does retail clear the end_para 1 after the first-visit tag before "Nothing for now."?

## Web sources

- <https://www.playonline.com/pcd2/topics/ff11us/detail/40225/detail.html> (24th Vana'versary, May 15 to June 9, 2026).
  Erudite Moogle at Southern San d'Oria (J-9), Bastok Markets (F-8) and Windurst Waters (F-9). Commands /stare, /slap and /poke. 16 traps.
  Rewards named: Sh. Moogle Rod +1, Trust Tome, #FES dial key "and more". "You can only acquire one Trust Tome per person." One #FES dial key per day (Earth time).
  No costs are listed. These facts are discovery leads, not client behavior.
- Upstream LSB lists npc 17719722 `Erudite_Moogle` without a script (from Bead notes).
