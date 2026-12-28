# Adventuring Fellow: static research (census gaps 411 and 412)

Worker survey-e1c4-zz8, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.15`.
Static research only. No client was launched.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game
  `30261102_0` (FFXiMain `d809ebe33301`). The DLL holds no "fellow"
  string and no reference to the field `fellow` menu layout (see
  `docs/synthetic-provider.md`, survey-e1c4-wi).
- DAT data from `build/game-installs/30261102_0`. File ids: event DAT =
  5820 + zone, dialog DAT = 6420 + zone (`ffxi-dat` `event_locate`,
  `zone_dat`). Paths are resolved through `ROMn/FTABLEn.DAT` and
  `VTABLEn.DAT`.
- Kuluu VM trace (method "VM-trace"): the Kuluu event VM
  (`ffxi-event` `DialogRunner`) ran each event block against the real DAT.
  A throwaway test chose menu rows and answered each `AwaitServerAck`
  with a synthetic `0x05C` reply. Kuluu source at `97f90558`. The test
  was deleted after use. VM-trace shows the event script's contract. It
  does not show reference rendering or timing.
- Prior passes reused: Bead `kuluu-next-f6s0.27.15` comments r3, h3, h29,
  xo, implement-9367-wk. The h29 spec file
  (`artifacts/survey-485f/h29/spec.md`) is not on this host.
- Fixture `scripts/synthetic-provider/fixtures/rendezvous-point-talk-779-781`.
- Official leads (feature existence only, not client behavior). Both
  pages were read through a summarizing fetch on 2026-12-02:
  - PlayOnline `20051011YY3BV1`: "New adventuring fellow combat styles
    have become available". New Rendezvous Point options. The fellow
    command window lists Talk, Magic, Abilities, Items, Trade, Disband.
  - PlayOnline `20051213fMt7e1`: "Several new options are available at
    the Rendezvous Point". A fix for "Fashionable equipment" making some
    slots unchangeable. Fellow equipment no longer changes in Promyvion.
- LSB `vendor/server` is a staging hint only. It has Rendezvous Point
  actors in `npcs.yaml`, but no fellow scripts or fellow packets.
  `TYPE_FELLOW` is commented out in `zone_entities.cpp`.

## Surface

### Rendezvous Point actors and events

Each block's event table is `[65535, a, b, c]`. Event `a` is the
fellow menu. Events `b` and `c` are the other two Talk branches.

| Zone | Actor | Events | Event DAT | Dialog DAT |
|---|---|---|---|---|
| 231 Northern San d'Oria | 17723650 | 779 / 780 / 781 | ROM/21/40 | ROM/25/40 |
| 236 Port Bastok | 17744036 | 347 / 350 / 351 | ROM/21/45 | ROM/25/45 |
| 238 Windurst Waters | 17752323 | 903 / 914 / 915 | ROM/21/47 | ROM/25/47 |
| 243 Ru'Lude Gardens | 17772728, 17772729 | 10069 / 10071 / 10072 | ROM/21/52 | ROM/25/52 |
| 50 Aht Urhgan Whitegate | 16982634 | 966 / 964 / 965 | ROM4/0/55 | ROM4/0/123 |

Promyvion Rendezvous Points exist for the Emptiness quest: Holla
16843081 (zone 16), Dem 16851305 (zone 18), Mea 16859510 (zone 20).
See [Promyvion events](#promyvion-events).

### Text ids (zone 231, with the matching ids in other cities)

| Text | 231 | 236 | 238 | 243 | 50 |
|---|---|---|---|---|---|
| "Call for {name}?" (per race) | 13598.. | 9305.. | 10859.. | 13029.. | 13581.. |
| Battle menu | 13950 | 9657 | 11211 | 13381 | 13933 |
| Appearances menu | 13951 | 9658 | 11212 | 13382 | 13934 |
| Style query | 13645 | 9352 | 10906 | 13076 | 13628 |
| Fashion slot query | 13976 | 9683 | 11237 | 13407 | 13959 |

Other zone 231 texts (each range has one entry per personality, 12 total):

- 13948 top menu: Never mind / Let's chat / quests / battle /
  appearances / "I need {item}". 13949 quests menu.
- 13606..13629 greetings. 13631..13642 farewells.
- 13671..13682 level and style line: "I am currently level {Num:0}. My
  combat style is {Choice:1}[non-specific / shield / attacker / healer /
  stalwart shield / fierce attacker / soothing healer]."
- 13744..13755 style intro. 13756..13767 style acks.
- 13768..13779 headwear intro. 13780..13791 change acks. 13792..13803
  keep acks.
- 13952..13963 headwear lists. Each list has 17 rows: "Your current
  headwear is fine" (id 0), nine items (ids 1-9), six "Dummy." rows
  (ids 10-15) and "No headwear at all." (id 16).
- 13964..13975 fashion intros. 13977 "Any other suggestions?".
  13978..13989 positive acks. 13990..14001 "None" acks.
- 13804..13827 lost or given key item lines. 13828..13947 chat topics.
  13683..13743 combat signals. 14002.. Emptiness quest.
- Field menu 13630 is not used by event 779.

### Dedicated client UI

None found. The flow uses only the generic event dialog and choice box.
The DLL has no fellow-specific code path for these menus. Gaps 411
and 412 need no new HUD.

## Promyvion events

Worker implement-084c-w793, 2026-12-27. Static reading of the event and
dialog DATs; nothing ran. The walk used `scripts/event_dat_flag_scan.py`
for block parsing and branch targets, with the Kuluu width table.
Everything under "Predictions" is unobserved.

| Zone | Event DAT | Dialog DAT | Rendezvous Point | "???" points | Actor that holds the scripts |
|---|---|---|---|---|---|
| 16 Holla | ROM3/0/82 | ROM3/2/26 | 16843081 | 16843082..16843086 | 16843087 |
| 18 Dem | ROM3/0/84 | ROM3/2/28 | 16851305 | 16851306..16851310 | 16851311 |
| 20 Mea | ROM3/0/86 | ROM3/2/30 | 16859510 | 16859511..16859515 | 16859516 |

- The Rendezvous Point's own block lists event 53 with an empty body.
  The "???" blocks list events 54..58, also empty. The bodies of 53..58
  are all in the block of the last actor in the table. LSB names that
  actor `blank` and gives it an equipped look.
- The three zones have the same instructions and the same text ids.
- `scripts/event_dat_flag_scan.py 16 18 20` found no set-then-clear and
  no cross-event 0x94 pair in these zones.

Work slots 2..9 hold p0..p7. p7 bits 0..3 = name, 4..6 = race, 10..13 =
personality, as in the city events. These events also read p7 bit 7,
bits 8..9 and bits 18..19 to choose the fellow's motions.

### Event 53: the Rendezvous Point

- Sets the fellow's look and position from the race, name and appearance
  words (p1, p4, p5, p6, p7).
- One greeting by personality, 7253..7264. Personalities 1, 2, 3, 4, 10,
  11, 5, 6, 7, 8, 9, 12 take the ids in that order.
- No choice box, no update, no end option.

### Events 54..58: the five "???" points

The five scripts differ only in the point number, which picks an effect.

1. One remark: 7276 + 12 * r + i. r is a random 0..2. i is the
   personality's place in the order above.
2. One "shall we go" line by personality, 7312..7323.
3. Choice 7324 "Head back?": "Yes, we're done." / "Not just yet."
   (default row 1).
   - "Not just yet" ends with end option 0.
4. "Yes" sends a c2s update with option 0 and waits for the answer.
5. Thanks by personality (7325..7336) and a warp offer (7349..7360).
6. Choice 7361 "Return to the entrance?": "Yes." / "Not yet." (default
   row 1). Both print a farewell by personality (7362..7373).
   - "Yes" plays the point's effect and ends with end option 1.
   - "Not yet" ends with end option 2.

### The Emptiness quest entry (zone 231 event 779)

- Top menu 13948 row "Let's talk about quests" sends update option 6.
- When the answer has p3 = 1, the fellow offers the quest: 14002..14013
  by personality, then an answer line 14014..14025. There is no choice
  box. The event then returns to the top menu.
- Otherwise p2 selects a line about a finished or current quest.
- Event 780 holds the reward lines 14026..14037.
- No event in zone 231 refers to text 13949, the quests submenu that the
  table above lists.
- The other four cities were not read for the offer.

### Predictions

- The server starts events 53..58 with the script-holding actor, or the
  client takes the body from it. The named actor's own body would end at
  once.
- End option 1 makes the server warp the player to the zone entrance.

### Proposed rows

- content: Promyvion Rendezvous Point greeting by personality (event 53),
  Holla, Dem and Mea
- content: Promyvion "???" remark and "Head back?" menu with "Not just
  yet" as default
- content: Promyvion "???" "Head back?" Yes: update option 0, thanks and
  warp offer
- content: Promyvion "???" "Return to the entrance?": end option 1 warps,
  end option 2 stays
- content: Rendezvous Point Emptiness quest offer after "Let's talk about
  quests" (update option 6, p3 = 1)

## Contracts

All traffic is generic event traffic. No fellow-specific packet carries
the Rendezvous menus (DLL and LSB search).

1. Start: Talk to the actor. The server starts the event with s2c
   `0x032`/`0x034` and p0..p7.
   - p7 bits 0..3 = name, bits 4..6 = race, bits 10..13 = personality
     (r3; VM-trace: 3089 gives race 1, name 1, personality 3, and 12305
     gives personality 12).
   - p1 = top-menu hide mask (VM-trace: 0x3E leaves only "Never mind.").
   - p4 bit 0 is meant to show "I need {item}" (r3). VM-trace showed the
     row even with p4 = 0. This is unresolved.
2. Update: some choices send c2s `0x05B` with `option` = `(sub << 8) |
   menu`. The client then waits for s2c `0x05C`, which replaces p0..p7.
3. End: "Not now." ends with end_para `0x40000000`. Every completed
   submenu returns to the top menu.

Update options seen in VM-trace (zone 231 event 779 and zone 236 event
347):

| Choice | c2s option | Reply used |
|---|---|---|
| Battle menu opens | 7 | none needed |
| Level and style | `0x01000007`, then `0x05000007` | p6 = level, p6 bits 8.. = style |
| Appearances menu opens | 8 | none needed |
| Combat styles opens | 10 | p2 mask 0x38 hides the three advanced styles |
| Style chosen | `(style << 8) \| 2` (Attacker 514, Shield 258) | none |
| Headwear opens | 11 | p2 mask 0xFC00 hides "Dummy." ids 10-15 |
| Headwear chosen | `(id << 8) \| 3` ("No headwear" 4099) | none |
| Headwear kept | no update | keep ack only |
| Fashion opens | 12 | none |
| Fashion slot | `(slot << 8) \| 13` (Body 269, None 1293) | none |
| Fashion "not sure" | no update | back to top menu |

The level report takes two round trips. This confirms h29 and corrects
r3's single round trip. The script copies p6 into message params 0
(level) and 1 (style). VM-trace message params were `[30, 2, 0, 0, 0,
0, 542, 3089, ...]` for p6 = 542. Kuluu `{Num:0}` therefore shows 30.
With no reply, the line shows level 0 and "non-specific".

Fellow look change: no Rendezvous packet changes a model. The new look
can only appear in a later summoned-fellow spawn (s2c `0x00E`). That
spawn is unobserved and owned by `kuluu-next-f6s0.27.2.7`.

## Mechanisms

Each mechanism reuses the existing event VM and dialog plugins. None
adds a fellow plugin or a camera writer.

1. **Rendezvous event entry selection.** Owner: session event dialog
   (`kuluu-session/src/event_dialog.rs`, event block selection). Fix
   `kuluu-next-yxn4.60` (779 and 780 run swapped). Ordering: before the
   VM starts. Cleanup: none. Check: Talk with fixture selector synS 1
   opens "Call for {name}?".
2. **Event-update round trip.** Owner: `ffxi-event` VM plus
   `ffxi-proto` `PendingNum`. Contract: c2s `0x05B` option, then s2c
   `0x05C` replaces p0..p7 before the next opcode. Already present.
   Check: packet log shows the options in the table above in order.
3. **Level and style report.** Owner: event VM and dialog substitution
   (`substitute_nums`). Contract: two updates, then 13671+personality
   with level and style word. Check: p6 = 542 shows "level 30" and
   "attacker".
4. **Combat style choice.** Owner: event VM and choice projector.
   Contract: p2 hide mask, option `(style << 8) | 2`, ack text. Check:
   mask 0x38 shows three styles; Attacker sends 514 and shows the ack.
5. **Headwear choice.** Owner: event VM and choice projector. Contract:
   one list per personality, p2 = 0xFC00 hides Dummy rows, option
   `(id << 8) | 3`, change or keep ack. Check: personality 3 and 12 lists
   show 11 rows; "No headwear" sends 4099.
6. **Fashion slot choice.** Owner: event VM and choice projector.
   Contract: 13976 rows, option `(slot << 8) | 13`, ack text; "not sure"
   sends nothing. Check: Body sends 269; None sends 1293.
7. **Top-menu masks and item row.** Owner: event VM choice masking.
   Contract: p1 hides top rows; p4 bit 0 gates "I need {item}". Check:
   p1 = 0x3E shows one row; p4 behavior matches the reference.
8. **Other city events.** Owner: same as 1 to 6, data-driven by zone.
   Check: events 347, 903, 10069 and 966 give the same option codes.
9. **Summoned fellow appearance refresh.** Owner: entity spawn and look
   (`kuluu-next-f6s0.27.2.7`). Deferred. Gaps 411 and 412 do not need it.

Lifecycle: the event dialog owner already releases the choice box and
dialog on end. No fellow state persists in Kuluu between events.

## Proposed scorecard rows

- content: Rendezvous Point "Call for {name}?" opens and "Not now." ends
- content: Rendezvous Point level and style report (two updates, line text)
- content: Rendezvous Point combat style list with advanced styles hidden
- content: Rendezvous Point combat style chosen and acknowledged
- content: Rendezvous Point headwear list per personality with Dummy rows hidden
- content: Rendezvous Point headwear changed (update and change ack)
- content: Rendezvous Point headwear kept (keep ack, no update)
- content: Rendezvous Point fashionable equipment Body chosen
- content: Rendezvous Point fashionable equipment None chosen
- content: Rendezvous Point fashionable equipment "not sure" returns to top menu
- content: Rendezvous Point top-menu hide mask
- content: Rendezvous Point fellow menu in Port Bastok, Windurst Waters, Ru'Lude and Whitegate

## Staging recipe (future paired trial)

- Lock server xi-survey:
  `python3 scripts/synthetic_provider.py lock acquire --note kuluu-next-43ya`.
  Bundle `kuluu-next-43ya` is blocked. Clear its cause first. The last
  trial failed on a stale UDP forward (implement-9367-wk).
- Fixture `rendezvous-point-talk-779-781`, zone 231, actor 17723650.
- Per-player vars with `!exec`:
  - `synS` = 1 (p7 3089) or 3 (p7 12305) selects event 779.
  - `synUA` = 1 answers every update, not only option 7.
  - `synU` = 99 uses `synU0..7`: `synU2` = 0x38 for styles or 0xFC00 for
    headwear, `synU6` = 542, `synU7` = the Talk p7.
- The fixture sends one reply per update. Set `synU2` before each
  submenu. A small overlay change that keys the reply on option & 0xFF
  would stage all branches in one session.
- Capture reference and Kuluu with the packet log on. Compare text,
  rows, defaults, update options and the return to the top menu.
- LSB has no fellow scripts. Do not expect LSB to stage this.

## Newly discovered gaps

- Fellow menus in the other four cities (236, 238, 243, 50) as a
  separate parity row, including the Ru'Lude second actor.
- "Any other suggestions?" (13977) fashion loop. VM-trace did not reach it.
- Battle submenus not in gap 411: combat signals and weapon skills.
- Quests submenu (13949), chat topics, and the lost key item row.

## Open questions

- What are the p4 bit semantics? VM-trace shows the item row with p4 = 0.
- What triggers the 13977 loop?
- Does the fellow model appear or change at the Rendezvous Point after
  "Yes."? The event script sets no model change.
- Is the new look shown on the next summon (`0x00E`), and what does
  it carry?
- Which p2 bits does each submenu read besides 0x38 and 0xFC00?
- What level and style does the retail server reply with, and does it
  reply to both level updates?
