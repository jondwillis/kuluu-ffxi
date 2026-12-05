# Domain Invasion static research (census gap 442)

Survey actor `survey-e1c4-zz15`, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.16`.
Static research only: no client launch and no live trial.
Census triage already records the `!naga` hint, the 0x075 fence, the nine `di-*` fixtures and the lock bundle. This pass does not repeat them.
It adds the decoded admission and teleport events, the Zurim redemption event, per-zone message ids, the Elvorseal status id and the GateId consumer.

## Sources

| Id | Source | Identity |
| --- | --- | --- |
| S1 | Reference recomp `reference/xi-on-anything` | pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` (submodule clean), game `30261102_0`, DLL SHA-256 retail `d809ebe3…7d48fb`, unpacked `9ffe724c…143869` |
| S2 | Escha Zi'Tah (288) event / dialog DAT | `ROM/332/104.DAT`, `ROM/332/106.DAT` |
| S3 | Escha Ru'Aun (289) event / dialog DAT | `ROM/337/61.DAT`, `ROM/337/63.DAT` |
| S4 | Reisenjima (291) event / dialog DAT | `ROM/342/79.DAT`, `ROM/342/85.DAT` |
| S5 | Norg (252) event DAT, file 6072 (5820+z) | `ROM2/13/49.DAT` |
| S6 | Norg dialog DAT, file 6672 (6420+z) | `ROM2/18/57.DAT` |
| S7 | Status-name table (`d_msg`, inverted) | `ROM/180/102.DAT` |
| S8 | Currency help strings (`d_msg`, inverted) | `ROM/165/75.DAT` |
| S9 | Auto-translate "Game Terms 2" (English) | `ROM/168/25.DAT` |
| S10 | Trust and Unity-leader speech table (file 55693) | `ROM/311/74.DAT` |
| S11 | 0x075 wire and reference cases (kuluu-next-ucg3.20) | `docs/objective-utility-0x075-observations-20261201.json` |
| S12 | Gauges survey (f6s0.27.64) | `docs/content-gauges-research-20261202.md` |
| S13 | Square Enix notes, cited in the Bead, not re-fetched this session | `https://forum.square-enix.com/ffxi/threads/56243-December-10-2019-(JST)-Version-Update` |
| H1 | LSB upstream `76de4fbc` (staging hint only) | `scripts/commands/naga.lua`, `globals/domain_invasion.lua`, Norg `Zurim.lua` (Bead notes, census triage) |

DAT root: `build/game-installs/30261102_0`. Disassembly used a scratch decoder built on `ffxi-event/src/opcode_meta.rs` sizes. Operand semantics come from `ffxi-event/src/vm.rs`.

| DAT | SHA-256 |
| --- | --- |
| `ROM/332/104.DAT` | `4c4cf29fac099c68926c16157b31390a82230e0a669b2892be02404328f22e3b` |
| `ROM/332/106.DAT` | `91a7877a092f60f753eefebbbcc8c3d556f892bb8e681318bae268e9c3281a60` |
| `ROM/337/61.DAT` | `a6f12488b56348ba4c2ba53b54cd253c2492227943e44921e9b59e20c31d907c` |
| `ROM/337/63.DAT` | `bc0214847ab7eb9f1e0250e76f20ba3b1ccad3fce0ee2570261c62d75462fc62` |
| `ROM/342/79.DAT` | `2df03a03b23a78afd459d98911f22da36ffc1f17f8c54f2ec29724fd52009535` |
| `ROM/342/85.DAT` | `197b5b70c88151b58f3318a829058c9ad9f2d5629764e9106ab529a4b40174de` |
| `ROM2/13/49.DAT` | `c0df887f9e449650b1a403f8f65368a0a2c76c506004d95585bb95ad5baf2b0b` |
| `ROM2/18/57.DAT` | `9242ceb73e593285985bf51b8fed3c9ace0008619d5c4c31c02fcb0055ba3cdf` |
| `ROM/180/102.DAT` | `d09721730c9a2b7d0f7afa426c4bb9db7a69172123a2da6d703218c24cdbf984` |
| `ROM/165/75.DAT` | `29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b` |
| `ROM/168/25.DAT` | `da32340ebfdcf1f5df4f0352867cde7ce5bf9b38f2511e089be2658f2f8fb8d6` |
| `ROM/311/74.DAT` | `37a22242748902b19c2901b8a9217bd727e2977db883cba1fc78fe92bd1fd33a` |

## Identities

| Item | Value | Source |
| --- | --- | --- |
| Status "Elvorseal" | status id **603** (d_msg record 603) | S7 |
| Status "Vorseal" | status id 602 | S7 |
| Bosses | Azi Dahaka (288), Naga Raja (289), Quetzalcoatl (291); Mireu is an extra boss in all three | S2-S4 |
| Domain Points help | "Points earned in Domain Invasion. Applicable NPC: "Zurim."" and "Points earned in Domain Invasion today. Maximum daily total: 80." | S8 |
| Auto-translate | "Domain Invasion" is a "Game Terms 2" phrase | S9 |

## Actors and events

| Zone | Actor | Id | Event block | Events | DI role |
| --- | --- | --- | --- | --- | --- |
| 288 | Affi | 17957449 | S2 block 8 (423 immediates, 10250 code bytes) | 9700-9704 | elvorseal, teleport, blessings, DI explanations |
| 288 | Register of Deeds | 17957450 | S2 | 9708 | victory tallies incl. "Defeated Azi Dahaka N times" (7685) |
| 289 | Dremi | 17961711 | S3 block 19 (439 imm., 10458 bytes) | 9700-9704 | same script, Ru'Aun ids |
| 291 | Shiftrix | 17969977 | S4 block 52 (415 imm., 10227 bytes) | 9700-9704 | same script, Reisenjima ids |
| 252 | Zurim | 17809552 | S5 block 121 (251 imm., 6379 bytes) | 9510-9512 | Domain Points redemption |

Event roles in all three Escha NPCs:
- 9700: first-talk path. Intro, then the main menu.
- 9701: repeat-talk path. It can show the elvorseal offer before the main menu.
- 9702-9704: temporary-item choice menus (7541). They have no DI content.

Zurim roles: 9510 "busy" line (12592); 9511 first talk (12593-12601); 9512 main menu.

## Event-by-event decoded flow

Notation: `p0..p7` are event params (work Z2..Z9). An option word is the value in Z1 when the event sends a tag. The VM sends option words as c2s 0x05B; s2c 0x05C replies replace p0..p7.
All three Escha NPCs run the same code with shifted message ids. Ids below are Zi'Tah ids.

### Start parameters (9700, 9701)

| Param | Use |
| --- | --- |
| p0 | bits 0-2: DI phase code (see below) |
| p1 | current escha silt |
| p2 bits 0-15 | Affi state (Geas Fete doc) |
| p2 bits 16-23 | DI spawn-site index used by the teleport (0, 1, 2) |
| p2 bits 24-31 | flags. Bit 1 (p2 bit 25): full menu. Bit 2 (p2 bit 26): blessings/teleport gate. Bit 3 (p2 bit 27): returning-visitor path |
| p4-p7 | stored; later use not traced |

DI phase code: the script computes `(p0 & 7) + 4` modulo 5.
- Raw 1 gives 0: the monster is "supposed to show up" (announced).
- Raw 2 gives 1: the monster has "shown up".
- Raw 0, 3 or 4 give 2 or more: no active DI. The elvorseal rows and the offer are hidden.

### Start sequence

1. 9700 sends option 14. The reply p0 and p1 are stored.
2. 9700 shows intro 7470-7476. Then it sends options 1 and 8. The option 8 reply p1..p7 are stored.
3. 9701 sends options 14 and 8 without the intro.
4. 9701 with flag bit 3 clear, bit 1 set and bit 2 clear runs the elvorseal offer:
   - Lines 7577, 7578 (choice = phase 0 or 1) and 7579.
   - It sends option 13. The reply p1 updates silt and p2 bits 24-31 update the flags.
5. Then the main menu opens.

### Main menu (QUERY 7560)

- Flag bit 1 clear: the hide mask is 1022. Only "Nothing" and "Hear various explanations" show. "Explanations" then asks for a 10-silt fee (7478, 7537).
- Flag bit 1 set: the client builds the mask itself:
  - It sends option 9. Reply p0 bit 31 is "holds elvorseal". Reply p0 bits 0-2 are the phase code.
  - No active DI: rows 1 and 2 are hidden.
  - Active DI and no elvorseal: row 1 shows "Receive elvorseal" and row 2 (teleport) is hidden.
  - Active DI and elvorseal held: row 1 shows "Return elvorseal" and row 2 shows.
  - The row 1 `<0c>` label uses the same p0 bit 31.
  - A gate value set at event start then applies. Value 1 hides rows 1-3. Value 2 hides rows 1-2. Value 0 adds nothing.
  - 9700 sets value 1 when flag bit 2 is clear. 9701 sets 0, 1 or 2 from flag bits 1-3 and the offer result.
- Cancel (row 0) ends with option word 0x40000000.

| Row | Text | Branch |
| --- | --- | --- |
| 1 | Receive / Return elvorseal | elvorseal flow |
| 2 | Teleport to the target monster | teleport flow |
| 3 | Check area blessings | blessings flow |
| 4-9 | KIs, trinket notes, vorseals, temporary items | Geas Fete doc scope |
| 10 | Hear various explanations | QUERY 7563; row 10 "What is this unusual monster?" opens QUERY 7564 |

### Elvorseal flow (row 1)

1. Send option 9. If the phase code is 2 or more, return to the menu.
2. Disarm cancel. Send option 10. Reply: p0 new state, p6 grant code, p7 abort.
3. p7 nonzero: end the event.
4. p6 above 0 (grant): 7580, then 7561 choice 0 ("warmth of the elvorseal"), 7037 (alter egos), 7581.
   - p6 = 1 also shows 7582, 7584 and 7585.
   - Then 7586 and the teleport prompt.
5. p6 at 0 or below (return): 7583, then 7561 choice 1 ("fades away").

The status icon (603) arrives through the normal status path. The event does not draw it.

### Teleport flow (row 2, or after a grant)

1. QUERY 7562 ("I'm ready" / "Not quite yet"), default row 1 (No).
2. No: 7587. Yes: disarm cancel, 7588, send option 11.
3. Reply p0 bit 31 = 0 or p7 above 0: end with no move. Event 9701 block 19 checks bit 31 at 0x0515 and `p7 <= 0` at 0x0523 (kuluu-next-f6s0.27.16.2).
4. Otherwise run a scheduler effect (`main` 125), fade out (`fdo1`) and wait 200 + 60 ticks.
5. Place the player at the spawn site from p2 bits 16-23:

| Site | x | y (height) | z | Heading (of 4096) | Match |
| --- | --- | --- | --- | --- | --- |
| 0 | -2.0 | 0.0 | 59.5 | 1024 | unassigned |
| 1 | 0.0 | -43.6 | -238.0 | 3072 | Ru'Aun Naga Raja (`!naga` uses -43.775) |
| 2 | 640.0 | -372.0 | -921.0 | 1536 | unassigned |

All three NPC scripts hold all three sites. The server picks the site.
6. Report the new position with option 12 through EVENTPOSSET (Kuluu `PendingTag::SendXzy`, `ffxi-event/src/vm.rs:2211`). Wait for the ack.
7. Fade in (`fdi1`), scheduler `main` 126, wait 180 ticks. End with option 12.

### Blessings flow (row 3)

1. Lines 7618 and 7619. Send option 9.
2. The hide mask is the inverse of reply p0 bits 10-20, shifted left by one. Only active blessings show.
3. QUERY 7565. Each row prints one of 7566-7576. Row 10 passes KI names 2839 and 2894 as tag params.

### DI explanations (QUERY 7564)

| Row | Lines (Zi'Tah) |
| --- | --- |
| About the monster | 7591-7602 |
| About elvorseals | 7603-7608 |
| About the dropped items | 7609, 7656, 7610 |
| What happens if we defeat it? | 7611-7614 |

### Zurim redemption (Norg event 9512)

1. Start p0 = Domain Points held. The script copies it to the query param.
2. QUERY 12603 "Whadda ya need? (N domain points)". Rows: rewards list, hear about Domain Points (12595-12601), about Zurim (12609-12613), never mind.
3. Rewards: QUERY 12604 picks a price tier: 10, 40, 80, 100, 200, 400, 600, 800, 1000 or 1200 points.
4. The item list uses 0xD4 sub-case 2 with header 12605. Per row, sub-case 3 loads the item id from an event-data table.
   - Rows 0-15 are items. Row 16 is the previous page and row 17 the next page. Row 18 goes back to the tier menu.
   - The hide mask hides empty rows, "previous" on page 0 and "next" on the last page.
5. The client compares the tier price with the held points. If they are too few, it prints 12608 and does not send anything.
6. Confirm: 12606, then 0xD4 sub-case 3 with 12607 ("Spend N pt.").
7. Yes: disarm cancel. Send option word `1 | tier << 2 | item_index << 6` (bits 0-1 = 1, bits 2-5 tier, bits 6-11 index). The reply p0 is the new balance. Re-arm cancel and redraw the list.
8. Exit ends with option word 0.

## Message ids per zone and carrier

Ids shift by +119 (289) and +49 (291) from Zi'Tah for the event block and the DI block. The shift is not uniform across the whole DAT. For example, 291's victory tally is 7831, not 7685+49. Read ids from each DAT.

Carrier rule from code references:
- "event": the NPC script prints the line with MSG or a QUERY. No packet carries it.
- "server": no event script references the id. The server must send it as a zone message (s2c 0x02A with numbers, or 0x036 without). Which opcode is used per line is unverified.

| Line | 288 | 289 | 291 | Colour | Carrier |
| --- | --- | --- | --- | --- | --- |
| Unity tabulation begun / ended | 7041 / 7042 | 7041 / 7042 | 7041 / 7042 | none | server |
| Unity rank: `<0c>` rank, `<0c>` leader | 7043 | 7043 | 7043 | none | server (inferred 0x02A with 2 numbers) |
| Alter egos have no enmity effect | 7037 | 7037 | 7037 | none | event |
| Main menu | 7560 | 7606 | 7652 | — | event |
| Elvorseal warmth / fades (`<0c>`) | 7561 | 7607 | 7653 | none | event |
| Teleport prompt | 7562 | 7608 | 7654 | — | event |
| DI explanations menu | 7564 | 7610 | 7656 | — | event |
| Blessing rows | 7565-7576 | 7611-7622 | 7657-7668 | — | event |
| NPC intro and DI talk | 7577-7619 | 7698-7738 | 7784-7818 | none | event |
| Rewards lost if you leave | 7620 | 7739 | 7669 | `{` warning | server |
| New area blessing | 7621 | 7740 | 7670 | `<a1>` blessing | server |
| DEBUG raid evaluation | 7642-7643 | 7761-7762 | 7691-7692 | none | server (debug; not expected on retail) |
| Evaluation category N | 7648-7650 | 7767-7769 | 7697-7699 | none | server |
| Overall / max evaluation | 7651-7652 | 7770-7771 | 7700-7701 | none | server |
| Now participating | 7653 | 7772 | 7702 | `y` system | server |
| Strayed warning / reset | 7654-7655 | 7773-7774 | 7703-7704 | `{` | server |
| Skirmish stopped, boss begins (`<1c>`) | 7658 | 7777 | 7707 | `y` | server (needs a name-bearing zone message; opcode unverified) |
| Reward bonus breakdown | 7659-7662 | 7778-7781 | 7708-7711 | none | server |
| `<08>` obtained N Domain Points | 7663 | 7782 | 7712 | `y` | server |
| Daily maximum / excess lost | 7664-7665 | 7783-7784 | 7713-7714 | none | server |
| Mireu bonus | 7666 | 7785 | 7715 | none | server |
| Critical mass (min, next, sec) | 7667-7669 | 7786-7788 | 7716-7718 | none | server |
| Acquired N / Held N | 7670 | 7789 | 7719 | none | server |
| Mireu ready / refused / vulnerable | 7671-7673 | 7790-7792 | 7720-7722 | none | server |
| Victory tallies (Register of Deeds) | 7685 | 7804 | 7831 | — | event 9708 |
| Zurim lines | 12592-12613 (Norg) | | | none | event |

Fixtures `di-elvorseal-receive-7607` and `di-elvorseal-fade-7607` inject 7607 as s2c 0x02A. On retail that line is event-printed. They test text rendering, not the retail carrier.

## The 0x075 fence, gauge and timer

Wire layout, flags and behaviour rules are in S11. Reader addresses are in S12 F2. This pass adds the following:
- DI uses no DI-specific gauge. No DI text names a gauge, timer or phase bar. The DLL has no DI layout string (S12 F1).
- The client draws the fence as world-space pillars (S11 `fence-blue` frames). Radius 0 removes it. Zone change clears it.
- GateId consumer (S1 `funcs_013.c:102357`, inside `f_100cd040`, call at `0x100cd304`):
  - The getter `0x10087890` returns the stored GateId only when the objective state is valid. Otherwise it returns 0.
  - With a nonzero GateId, the function compares two 4-bit values. One comes from the entity in process (`+0x13f` low nibble). The other comes from the entity returned by `0x101cdac0`.
  - When both are nonzero and differ, it sets bit 0x20 in a per-entity draw-flag byte (`+0xb2`).
  - So GateId acts as a side or team filter for entity presentation. It does not draw a gate object. The visible effect of bit 0x20 is not established.
- Countdown and rows: DI phases need no 0x075 countdown or rows unless the server sends them. The server's use on retail is unknown. LSB `!naga` sends the fence only.

## Unity-chat notices

- DAT search finds DI-specific Unity text only in the shared zone block 7041-7043. These ids are the same in all three zones.
- The Unity-leader speech table (S10) has no line that names Domain Invasion, Escha, Reisenjima or the three bosses.
- So the client has no template for a leader announcement of DI. Any Unity-channel notice must be server free text in chat kind 33. Kuluu renders that channel already.
- 7041-7043 are zone messages, not Unity-channel lines. Retail order and packet are unverified.

## Domain Points display

| Surface | Contract | Source |
| --- | --- | --- |
| Status > Currencies 2 rows "Domain Points" and "Earned Today" | s2c 0x118, i32 at packet 132 and 136 (body 128/132) | S12; Kuluu rows at `kuluu-render/src/hud/currencies.rs:510-511` |
| Help strip for those rows | S8 text, daily maximum 80 | S8 |
| Zurim menu header "N domain points" | event 9512 start p0, then reply p0 after each purchase | S5 |
| Chat "obtained N Domain Points!" and "Acquired N / Held N" | zone messages 7663/7670 (Zi'Tah ids) | S2 |
| Daily cap lines | 7664/7665 | S2 |

The client does not compute Domain Points. It shows server values in these four places.

## Kuluu today

| Area | State | Citation |
| --- | --- | --- |
| Event VM: QUERY hide mask, SENDTAG, BITTEST, SET/GETBITWORK | present | `ffxi-event/src/vm.rs:2399-2405` (QUERY hide mask), `vm.rs:2183` (SENDTAG), `vm.rs:3600` (BITTEST) |
| Teleport player placement and position tag | present in VM | `vm.rs:2835` (SET_ACTOR_POS cue), `ffxi-event/src/vm/scene.rs:1518` (x, z, y operand order), `vm.rs:2211` (EVENTPOSSET) |
| Zurim item list (0xD4 sub-cases 2/3) | partial: sub-case 2 runs the query. Sub-case 3 rows (item preview data) are skipped | `vm.rs:2924-2960`; `docs/event-map-query-observations.md` open question 3 |
| Zone messages 0x02A / 0x036 with colour tags | present (generic) | `kuluu-session/src/session/mod.rs:7074-7079`, `mod.rs:7118`, `mod.rs:7131` |
| Unity chat channel | present | `kuluu-session/src/state.rs:347-349`, `kuluu-render/src/hud/chat_panel.rs:1152` |
| Status icon 603 | present (generic DAT icon by status id) | `kuluu-render/src/hud/status_ribbon.rs:34-41` |
| Currencies 2 Domain Points rows | present; not compared with non-zero values | `kuluu-render/src/hud/currencies.rs:510-511`; opcode `ffxi-proto/src/map.rs:651` |
| s2c 0x075 fence | absent: no constant, no decode, no drawing | `ffxi-proto/src/map.rs` (no 0x075); S11 `kuluu.source_check` |
| GateId entity flag | absent | depends on the 0x075 decoder |
| DI provider (admission, phases, awards) | absent on xi-trial except `!naga` | H1 |

## Mechanisms

| Id | Mechanism | Owner | Contracts | Ordering | Cleanup | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| M1 | Affi/Dremi/Shiftrix main menu with client-built hide mask and elvorseal label | `BaselineEventDialogPlugin` + event VM (reuse) | option 9 reply p0 bit 31 and bits 0-2; flags p2 bits 24-31 | event start, then dialog | menu closes on end or cancel | For three staged replies (no DI, DI without seal, DI with seal), Kuluu shows the same rows and label as the reference |
| M2 | Elvorseal receive/return | event VM (reuse) | option 10; reply p6 grant, p7 abort; 7561 choice | after row 1 | cancel re-armed | Kuluu prints 7580/7561/7037/7581 for p6=1 and 7583/7561 for p6=0, same order |
| M3 | Teleport with fade and position report | event VM + scene cues (reuse) | option 11; site table; EVENTPOSSET option 12; fade `fdo1`/`fdi1` | after Yes; position tag before fade-in | camera and fade restored at end | Kuluu sends the same option and position values. It lands at the site and fades like the reference |
| M4 | Blessings list from a server bitmask | event VM (reuse) | option 9 reply p0 bits 10-20 | after row 3 | none | Visible blessing rows match for one staged mask |
| M5 | DI zone notices with colour and plural | zone-message chat (reuse) | 0x02A/0x036; ids per zone table | server-driven | none | Paired lines match text, colour and order for 7772, 7773, 7777, 7782, 7789 (Ru'Aun) |
| M6 | Objective fence and GateId side flag | new 0x075 decoder + world-fence plugin (owner kuluu-next-ucg3.20) | S11 layout; colour; radius 0 clears; GateId nibble compare | on receipt; zone change clears | despawn pillars on clear or zone change | Fence pillars match S11 blue and red cases; zone change removes them |
| M7 | Zurim redemption menu | event VM (reuse); add 0xD4 sub-case 3 item rows to the event query window | event 9512 p0; option `1\|tier<<2\|index<<6`; reply p0 | after confirm | cancel re-armed | Kuluu shows the same tiers, pages and refusal 12608, and sends the same option word |
| M8 | Domain Points balances | currencies plugin (reuse) | 0x118 @132/@136; help S8 | after award lines (order unverified) | none | Currencies 2 rows show staged values and help text |
| M9 | Elvorseal status icon | status ribbon (reuse) | status 603 in the normal status packets | after the grant | removed on return or zone-out | Icon 603 appears and clears like the reference |
| M10 | Synthetic staging for NPC replies and server notices | `scripts/synthetic-provider` (harness only) | fixture registry | — | restore fixtures | Both clients receive identical packet sequences |

Only M6 needs new client code beyond the 0xD4 sub-case 3 rows in M7. Composition checks: M6 must be omittable from the baseline-minus-fence profile without affecting M5 chat. The fence plugin must be the single owner of 0x075 fence state.

## Proposed scorecard rows

- `content: Domain Invasion: Affi main menu hides elvorseal and teleport rows with no active DI`
- `content: Domain Invasion: main menu row 1 label switches Receive/Return elvorseal`
- `content: Domain Invasion: elvorseal grant lines and Elvorseal status icon`
- `content: Domain Invasion: elvorseal return lines and icon removal`
- `content: Domain Invasion: teleport prompt defaults to Not quite yet`
- `content: Domain Invasion: teleport fade and landing at the spawn site`
- `content: Domain Invasion: area blessings list shows only active blessings`
- `content: Domain Invasion: DI explanations menu rows and lines`
- `content: Domain Invasion: now participating and strayed warning lines with colour`
- `content: Domain Invasion: skirmish stopped line names the actor`
- `content: Domain Invasion: evaluation category and overall lines`
- `content: Domain Invasion: Domain Points obtained, acquired/held and daily cap lines`
- `content: Domain Invasion: critical mass minute and second plural forms`
- `content: Domain Invasion: blue objective fence around the spawn site, then removal`
- `content: Domain Invasion: Unity tabulation begun/ended and rank lines`
- `content: Domain Invasion: Zurim tier menu, item pages and insufficient points refusal`
- `content: Domain Invasion: Zurim purchase option word and balance update`
- `content: Domain Invasion: Ru'Aun and Reisenjima NPC id variants`

## Staging recipe (lock server `xi-survey`)

1. Lease `xi-survey`, one trial account, the server clock and the lock bundle `kuluu-next-jo28` with `scripts/lease.py`. Stop on "held by".
2. Fence: `!zone 289`, `!pos 0 -43.775 -238 289`. Run `!naga` once (fence, Elvorseal 603, Naga Raja). Capture. Run it again to clear. Then repeat with the `di-fence-blue-naga` / `di-fence-clear` fixtures.
3. Dremi overlay (Lua overlay or synthetic-provider) for 17961711:
   - `onTrigger`: `startEvent(9701, 2, silt, (1<<16) | (0x02<<24), 0, 0, 0, 0, 0)`. Phase raw 2, site 1, flags bit 1 set, bit 2 clear, bit 3 clear.
   - Option 13: reply p1 = silt, p2 = same flags.
   - Option 9: reply p0 = 2 first, then `2 | 0x80000000` after a grant. Add bits 10-20 for blessings.
   - Option 10: reply p6 = 1, p7 = 0 for a grant; p6 = 0 for a return. Add status 603 on grant and remove it on return.
   - Option 11: reply p0 = 0x80000000, p7 = 0. Option 12 arrives as c2s 0x05C with the destination. Send no reply, so LSB applies the position and acks it.
4. Notices: inject `di-participating-7772`, `di-evaluation-7767`, `di-points-7789`, `di-critical-mass-7786` and `unity-tabulation-begin-7041`. Add new 0x02A fixtures for 7773, 7777 (with actor name), 7782 and 7783 (Ru'Aun ids).
5. Zurim: zone 252. Set `char_points.domain_points` to 50 while logged out. Start 9512 with p0 = 50. Reply to the purchase option with p0 = the new balance. Test a 10-point item and a 1200-point tier for the refusal.
6. Capture the reference first, then Kuluu, with the same scenario and the baseline profile.
7. Restore zone, status, Domain Points and KIs from the before-dump. Remove overlays. Release leases.

LSB has no admission NPC, phase or award provider (H1). The overlay is the only provider for M1-M5. Treat LSB helpers as staging hints only.

## Newly discovered gaps

- Zurim reward list needs 0xD4 sub-case 3 item rows (item preview data). Kuluu skips them (`vm.rs:2924-2960`). This also affects other item-list NPCs.
- The GateId per-entity flag (bit 0x20 at `+0xb2`) has no Kuluu counterpart and no recorded visible effect.
- Register of Deeds victory tallies show DI boss defeat counts (7685/7804/7831). That is DI presentation outside the census row.
- DI explanation dialogue (QUERY 7564 branch) is a separate presentable surface from admission.
- Fixtures for 7607 use s2c 0x02A. On retail the line is event-printed, so the fixture does not test the carrier.

## Open questions

1. Which zone owns spawn sites 0 and 2? Only site 1 matches a known position (Ru'Aun). A live reply capture of p2 bits 16-23 per zone answers this.
2. Which opcode carries each server line (0x02A, 0x036, 0x027)? Only a retail-like provider capture answers this.
3. Does retail send 0x075 countdown or rows during DI phases? No DAT text implies it.
4. What is the visible effect of GateId (draw-flag bit 0x20), and what does `0x101cdac0` return? A paired injection with two characters on different side nibbles answers it.
5. Does retail announce DI in Unity chat? If so, it is server free text, because no DAT template exists.
6. Order of 7663/7670 against the 0x118 balance update.
7. Meaning of option 14 and option 8 replies at event start (L11, L12, L73-L78, L14). Their DI use was not traced.
8. Event p0 raw phase codes 3 and 4: which server states produce them?
9. The Mireu lines 7671-7673: is there an NPC prompt, or only zone messages?
10. S13 was not re-read this session.
