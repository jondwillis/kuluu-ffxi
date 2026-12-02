# Adventuring Fellow: fellow points and summoning (census gaps 488 and 489)

Worker survey-e1c4-zz46, 2026-12-02. Owner Beads `kuluu-next-f6s0.27.51`
(gap 488) and `kuluu-next-f6s0.27.2` (gap 489).
Static research only. No client was launched.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game
  `30261102_0` (FFXiMain `d809ebe33301`). The DLL holds no "fellow"
  string (see `docs/adventuring-fellow-research-20261202.md`).
- DAT data from `build/game-installs/30261102_0`. Event DAT = 5820 +
  zone, dialog DAT = 6420 + zone. Zone 243 Ru'Lude Gardens: event DAT
  6063 (`ROM/21/52.DAT`), dialog DAT 6663 (`ROM/25/52.DAT`).
- Item data: `ffxi-dat` `item_dat` (layout `retail-2026-0x1400`).
  Message DATs: basic messages 7027 (`ROM/27/72.DAT`), system messages
  7031 (`ROM/27/76.DAT`).
- Method "VM-trace": the Kuluu event VM (`ffxi-event` `DialogRunner`)
  ran each event block against the real DAT. A throwaway probe chose
  menu rows, set p0..p7, and answered updates. Kuluu source at
  `4c26ab6e`. The probe is outside Git. VM-trace shows the event
  script's contract. It does not show reference rendering or timing.
- Method "DAT scan": a byte scan of every `ROM*` DAT for "fellow point",
  "Allied Tag" and "signal pearl" in plain and both XOR forms. Hits
  were then read through the dialog decoder.
- Recomp reading (behaviour only): the s2c `0x113` currency value
  switch, row to field mapping. No generated code is quoted.
- Prior passes reused: `kuluu-next-f6s0.27.51` comment survey-485f-h29;
  `kuluu-next-f6s0.27.2` comments r3, wl, h29, wp, xe.
- LSB `vendor/server` is a staging hint only. It has
  `FELLOW_MESSAGE_OFFSET` in many zone `IDs.lua` files, and no fellow
  scripts, packets or Signal Pearl use.

## Gap 488: Ajahkeem and fellow points

### Actor and events

| Field | Value |
|---|---|
| Zone | 243 Ru'Lude Gardens |
| Actor | Ajahkeem, id 17772771, block 195 |
| Event table | `[65535, 10106, 10104, 10105]`, offsets `[0, 1, 37, 1481]`, 22920 bytes |
| Fixture | `scripts/synthetic-provider/fixtures/ajahkeem-fellow-points-10104-10106` |
| Staging position | (-33.15, 0, -57), rotation 64 (registry fixture `ajahkeem`) |

No event uses an update round trip (`0x05B`/`0x05C`). Every server
decision arrives in the start parameters. Prices are constants in the
script.

### Event 10106: idle

One line, 14295 ("The market is saturated with biographies..."), then
end with option 0. All parameters are ignored.

### Event 10104: unlock scene

| Step | Text id | Notes |
|---|---|---|
| 1 | 14241 "It...it's you!" | |
| 2 | 14242 | `{PlayerName}` |
| 3 | 14243 + race | fellow name, from p7 |
| 4 | 14251 | |
| 5 | 14252 "Lend a hand?" | menu Certainly. / Sorry..., default row 0 |
| 6 | 14253 or 14254 | Certainly or Sorry ack |
| 7 | 14255..14265, 14266 + race, 14274, 14275 + race, 14283, 14284 + race, 14292, 14293 | same for both rows |
| 8 | 14294 | "You now have access to "fellow points"! ..." |

- p7 bits 0..3: fellow name index (copied to message param 0).
- p7 bits 4..6: race 0..7 = Hume M, Hume F, Elvaan M, Elvaan F, Taru M,
  Taru F, Mithra, Galka.
- Pronoun param 39 is "she" for races 1, 3, 5 and 6, else "he".
- End option 0 after step 8. Cancel at step 5 ends with `0x40000000`.

### Event 10105: exchange

Opening lines 14296, 14297, 14298 always run. Then menu 14299 "What
would you like to do?": Nothing. / Spend my fellow points. Default 0.
Nothing shows 14300 and ends with 0. Cancel ends with `0x40000000`.

Menu 14301 "Spend fellow points on what?": Nothing. / Items for myself.
/ Items for my fellow. / Modifying my fellow. Default 0.
Every list below opens on row 0 (None. or Nothing.). The balance shows
as `{Num:0}` = p0.

Items for myself (14302):

| Row | Item | Price |
|---|---|---|
| 1 | Meta. Balsam (2646) | 30 |
| 2 | Meta. Perfume (2647) | 30 |
| 3 | 10x Meta. Balsam | 300 |
| 4 | 10x Meta. Perfume | 300 |
| 5 | T.M.: Fortitude (1820) | 30000 |
| 6 | T.M.: Might (1839) | 30000 |
| 7 | T.M.: Endurance (1876) | 30000 |

Items for my fellow, type menu 14303: None. / Miscellaneous. /
Headgear. / Equipment sets. / Weapons.

| List | Rows and prices |
|---|---|
| Misc 14304 | Miratete's Mem. 10000 |
| Headgear 14305 | Shaded Specs. 35000, Magnifying Specs. 35000, Protective Specs. 35000, Spelunker's Helm 35000, Chef's Hat 20000, Dandy Spectacles 50000, Opo-opo Crown 20000, Eyepatch 50000, Lilac Corsage (female only) |
| Sets 14306 | Argent Attire (male) or Opaline Dress (female) 100000; "Restore default gear." |
| Weapons 14307 | Chocobo Wand 20000, Ibushi Shinai 15000, Shinai 15000, Club Hammer 35000, Caver's Shovel 35000; "Restore default item." |

Modifying my fellow (14308):

| Row | Price | Next |
|---|---|---|
| Glamorize | 8000 | part menu 14321 |
| Deglamorize | 1000 | part menu 14321 |
| Change equipment style | 10000 | part menu 14321, then style menu 14325 |
| Increase max. active time | 30000 | confirm |
| Increase fashion advice | 60000 | confirm |

- Part menu 14321: Don't change. / Torso. / Arms. / Legs. / Feet.
  "Don't change." returns to 14308.
- Style menu 14325: Don't change. / Heavy armor. / Light armor. / Mage
  gear. / Freestyle.

### Affordability, confirm and end

- The script compares price with p0 on the client. When price > p0 it
  shows 14326 "You do not have sufficient fellow points." and returns
  to menu 14301. No packet is sent.
- When affordable: 14309 "Is this really what you want?", then 14310
  "Are you sure?" Yes. / No. The default row is 1 (No.). No returns to
  the previous list.
- Yes on an item ends the event with no client line. The result lines
  14311..14318 ("I'll have it sent to {name}") need a server message.
- Yes on a modification shows 14320 "Understood. I'll pass on the
  message for you." and ends.
- "Restore default gear." and "Restore default item." show 14319 and
  end.

### End option contract

| Branch | Encoding | Examples |
|---|---|---|
| Items for myself | `(row << 4) \| 1` | 17, 33, ... 113 |
| Items for my fellow | `(row << 8) \| (type << 4) \| 2` | Misc 274, headgear row 1 290, set 306, weapon row 1 322, Lilac Corsage 2338, restore gear 818 |
| Modifying | `(style << 12) \| (part << 8) \| (row << 4) \| 3` | Glamorize Torso 275, Freestyle on Arms 16947, max time 67, fashion advice 83 |
| Nothing / idle / unlock | 0 | |
| Cancel | `0x40000000` | |

### Parameter masks (event 10105)

| Param | Bits | Effect |
|---|---|---|
| p0 | all | fellow point balance, shown and compared |
| p1 | 0 | hide "Increase fashion advice" |
| p2 | 0..3 | current headgear id; hide that row |
| p2 | 4..7 | current set id; hide that row; nonzero shows "Restore default gear." (id 3); value 3 hides the restore row |
| p2 | 8..11 | current weapon id; same rule; "Restore default item." is id 6 |
| p2 | 14 | hide "Increase max. active time" |
| p3 | 0 | hide type "Miscellaneous." |
| p3 | 1, 2, 3 | hide T.M.: Fortitude, Might, Endurance |
| p3 | 4 | hide all three T.M. rows |
| p3 | 5 | hide "Increase fashion advice" |
| p3 | 6 | hide type "Equipment sets." |
| p4 | 0..3 | hide Torso/Arms/Legs/Feet under Glamorize |
| p4 | 4..7 | hide Torso/Arms/Legs/Feet under Deglamorize |
| p4 | 8 + 2*(part-1), 2 bits | current style per part; style menu hides row (value + 1) |
| p5, p6 | | no effect found |
| p7 | 4..6 | race; female races swap in Lilac Corsage and Opaline Dress |

### Fellow points currency field

- s2c `0x113` (currencies, page 1) carries Fellow Points as a u32 at
  packet offset `0x54`. The reference value switch maps currency row 39
  (id 30) to the dword at `+0x54`. Row 38 (Ballista) reads `+0x50`.
- Label: `ROM/165/77.DAT` entry 166 "Fellow Points". Help:
  `ROM/165/75.DAT` entry 752 "Currency earned from participating in the
  fellow system. Applicable NPC: "Ajahkeem."".
- The packet is accepted only while the currencies request is armed.
- Points-gained message: none. The DAT scan finds "fellow point" only in
  zone 243 dialog (14294, 14299, 14301, 14326) and in the memory-recall
  row 12941. Basic (7027) and system (7031) messages hold no fellow
  text. The client shows the balance only in Currencies and in this
  event. A server could still send a generic line; none exists for
  this currency.

### Kuluu today (read-only, `4c26ab6e`)

- `kuluu-render/src/hud/currencies.rs:357` has the Fellow Points row:
  label 166, help 752, `CurrencyField::i32(80)`. Body offset 80 = packet
  `0x54`. Matches the reference field. The reference signedness and
  digit grouping were not checked.
- Events 10104..10106 run through the generic event VM and dialog
  plugin. No fellow-specific code exists. The VM-trace above used this
  VM, so the script contract is reachable in Kuluu.

## Gap 489: summoning and spawn presentation

### Signal and Tactics Pearl

| Field | Signal Pearl | Tactics Pearl |
|---|---|---|
| Item id | 14810 | 14811 |
| Type, flags | 5, `0xfc40` (Rare, Ex) | 5, `0xfc40` |
| Slots | `0x1800` (Ear 1, Ear 2) | `0x1800` |
| Level, jobs, races | 5, all jobs, all races | 5, all, all |
| Charges | 1 | 50 |
| Reuse field | 21600 | 180 |
| Preparation byte | 12 | 12 |

The units of the reuse field and the preparation byte follow the
existing usable-equipment contract in `ffxi-dat` `item_dat`. They were
not checked against a reference display for these two items.

Summoning is generic usable equipment: equip the pearl in an ear slot,
then use it as an item (c2s `0x037`). The DLL holds no fellow-specific
check. Charge and reuse display and any local "not ready" refusal come
from the generic usable-equipment path.

### Client text found for summoning and its rules

| Text | Location | Speaker or use |
|---|---|---|
| 8386 "You can now summon your adventuring fellow to certain areas of past Vana'diel!" | zone 98 dialog 6518 (`ROM/24/35.DAT`) | quest unlock, events 109/110/113 |
| 9187 "An adventuring fellow can only be called when the total number of current party members and adventuring fellows is five or less." | zone 244 dialog 6664 (`ROM/25/53.DAT`) | quest NPC rule text |
| 9185, 9186 "You can now call on {name} as your adventuring fellow!" | zone 244 dialog | quest unlock |
| 9442..9449 "... try contacting him/her with your signal pearl" | zone 244 dialog | NPC hint |
| 9299 "... giving you the signal pearl ..." | zone 245 dialog 6665 | quest |
| 8050..8061, 8098..8109 rescue lines "through the signal pearl" | zone 151 dialog 6571 (`ROM/24/88.DAT`) | rescue quest |
| 7551 "Oh, hello. The signal pearl is flashing." | zone 184 dialog 6604 | quest |
| 6403 "A party member has an NPC called up. You cannot take part in this event." | zone 102 dialog 6522 (and other zones) | server refusal for content |
| 6633 "You are unable to disband with your fellow at this time." | zone 102 dialog | server refusal |
| 8004 "One or more party/alliance members has a fellow active." | zone 102 dialog | Wanted battle refusal |
| 12385 "You must dismiss your fellow first." | zone 102 dialog | battle entry refusal |

No client text names Allied Tag together with a fellow. "Allied Tag"
appears only in campaign NPC dialog, the status name table
(`ROM/180/102.DAT`) and a glossary (`ROM/168/25.DAT`, which also has a
"Fellow" term). No line says the fellow cannot be called in this zone.
Candidate generic lines a server could choose:

- basic 40 "You cannot use {item} in this area."
- basic 445 "You cannot use items at this time."
- basic 801 "You cannot use the {item} until the {status} effect expires."
- basic 316 "That action cannot be used in this area."
- system 256 "You cannot use that command in this area."

Which one the retail server sends is server behaviour. The client only
formats the id it receives.

### Per-zone fellow speech block

Each field zone dialog holds a fellow speech block. LSB names its
second line `FELLOW_MESSAGE_OFFSET` (6424 in zone 102). The block is a
run of 15-line groups. Line 0 of a group is a template with a
`{Choice:0}` list. Lines 1..14 are one line per personality.

| Base (zone 102) | Category |
|---|---|
| 6423 | weapon skill ready |
| 6438 | low HP |
| 6453 | low MP |
| 6468 | MP recovered |
| 6483 | enough for today |
| 6498 | time is late |
| 6513 | leaving |
| 6528 | dismissed (short) |
| 6543 | dismissal cancelled |
| 6558 | provoke |
| 6573 | arrival ("You called?") |
| 6588 | nearly time to go |
| 6603 | one more battle |
| 6618 | dismissed (long) |
| 6633.. | disband refusal, then weapon-skill shouts and status reports |

The base differs by zone (for example 6446 in East Ronfaure, 6583 in
Dangruf Wadi). The server sends the message id. The client resolves it
against the current zone dialog. The personality and category to
message id choice is server behaviour.

### Spawn and party presentation

- Kuluu decodes s2c `0x00E` look data by `look.size & 7`. SubKinds 1 and
  7 carry an equipped look: face, race, head, body, hands, legs, feet,
  main, sub, ranged (`ffxi-proto/src/decode/entity.rs`). A fellow uses a
  PC-style look, so this path applies. The fellow equipment rows from
  event 10105 change these slots.
- Flags3 bit 0 (trust) and bit 6 (pet) exist in the decoder. No fellow
  bit is known. The DLL holds no fellow string. A fellow is probably an
  NPC entity with a name, an equipped look and an owner.
- Nameplate colour follows allegiance from Flags3 (comment wp).
- The party list (`0x0DD`, `0x0DF`) has a kind byte. Rule text 9187
  says a fellow takes a party slot. The fellow entry and its kind value
  were not traced.
- Kuluu has no fellow entity code. A fellow arriving as a normal
  `0x00E` NPC with an equipped look would render through the generic
  path.

### Server rules versus client presentation

| Piece | Owner |
|---|---|
| Fellow point earning and award amounts | server |
| Item delivery, result lines 14311..14318 | server |
| Summon eligibility: zone, party size, Allied Tag, cooldown | server |
| Refusal message id choice | server |
| Fellow speech line choice | server |
| Event 10104/10105 menus, masks, affordability, confirm, end options | client script (generic event VM) |
| Currencies row value and label | client (currencies HUD) |
| Charges and reuse display of the pearl | client (generic usable equipment) |
| Fellow model, nameplate, party entry | client, from `0x00E` and party packets |

## Contracts

1. Event 10105 start parameters: p0 balance; p1..p4 hide masks as in
   the table; p7 race in bits 4..6. No updates. End option per the
   encoding table.
2. Event 10104 start parameters: p7 name in bits 0..3, race in bits
   4..6. End option 0.
3. Affordability is a client check: price > p0 shows 14326 and returns
   to 14301 without a packet.
4. Confirm 14310 opens on row 1 (No.).
5. s2c `0x113`: Fellow Points u32 at packet `0x54` (body offset 80).
6. Signal Pearl 14810: ear slot, 1 charge, reuse field 21600. Tactics
   Pearl 14811: 50 charges, reuse field 180.
7. Fellow speech: server-chosen zone dialog ids in 15-line groups.

## Mechanisms

Each mechanism reuses existing plugins. None adds a fellow plugin.

1. **Ajahkeem unlock scene (10104).** Owner: session event dialog and
   `ffxi-event` VM. Contract 2. Check: p7 = 0x61 shows Mithra name
   index 1 with "she", ends 0.
2. **Exchange menus and masks (10105).** Owner: event VM choice
   masking and choice projector. Contract 1. Check: p2 = 0x11 hides
   headgear id 1 and set id 1, and shows "Restore default gear.".
3. **Client-side affordability refusal.** Owner: event VM comparison
   opcodes. Contract 3. Check: p0 = 0, choose Meta. Balsam, see 14326
   and menu 14301; packet log shows no `0x05B`.
4. **Confirm default row.** Owner: choice projector default cursor.
   Contract 4. Check: 14310 opens with No. selected.
5. **End-option encoding.** Owner: event VM end. Check: packet log
   shows 17, 274, 275, 16947, 83 for the listed paths.
6. **Client acks 14319 and 14320.** Owner: dialog plugin. Check: text
   shows before the event ends.
7. **Fellow Points currency row.** Owner: `kuluu-render` currencies HUD
   (`currencies.rs`). Already present. Check: fixture
   `currency-fellow-points-0x113` or staged `char_points.fellow_point`
   shows the same value in both clients.
8. **Pearl charges and reuse display.** Owner: generic usable
   equipment (item detail and use). Contract 6. Check: equip Signal
   Pearl and compare the item detail line with the reference.
9. **Fellow speech lines.** Owner: chat message routing for zone
   dialog ids. The server opcode is unknown (open question 6). Contract 7. Check: a synthetic
   message id 6573 + personality in zone 102 shows the same line and
   chat mode in both clients.
10. **Fellow spawn presentation.** Owner: entity spawn and look
    (`kuluu-next-f6s0.27.2.7`). A `0x00E` replay with an equipped look,
    name and allegiance. Check: model, nameplate and target name match.
11. **Fellow party entry.** Owner: party list HUD. Needs a party packet
    capture first (open question 3).

Lifecycle: the event dialog owner releases menus on end. Kuluu keeps no
fellow state between events.

## Proposed scorecard rows

- content: Ajahkeem idle line (10106)
- content: Ajahkeem fellow points unlock scene with race and name (10104)
- content: Ajahkeem exchange top menu and "Nothing." (10105)
- content: Ajahkeem items for myself list and prices
- content: Ajahkeem items for my fellow type menu and four lists, male and female
- content: Ajahkeem modify fellow list, part menu and style menu
- content: Ajahkeem hide masks for owned headgear, set, weapon and T.M.
- content: Ajahkeem insufficient fellow points refusal returns to menu
- content: Ajahkeem confirm opens on No. and Yes sends the end option
- content: Ajahkeem restore default gear and modify acks
- currencies: Fellow Points row value from 0x113
- items: Signal Pearl and Tactics Pearl detail with charges and reuse
- chat: fellow speech line from zone dialog id
- entity: summoned fellow model, nameplate and name (owned by f6s0.27.2.7)
- party: fellow entry in the party list

## Staging recipe (future paired trial)

- Lock server xi-survey:
  `python3 scripts/synthetic_provider.py lock acquire --note kuluu-next-43ya`.
  Bundle `kuluu-next-43ya` must be unblocked first. The last trial
  failed on a stale UDP forward (implement-9367-wk).
- Seed the balance:
  `UPDATE char_points cp JOIN chars c ON c.charid=cp.charid SET cp.fellow_point=500 WHERE c.charname='<char>'`.
- Place the overlay:
  `python3 scripts/synthetic_provider.py place <char> ajahkeem-fellow-points-10104-10106`.
  Stand at (-33.15, 0, -57) in zone 243.
- Talk presets (`!exec player:setLocalVar('synS', n)`): 1 = 10105 p0 500;
  2 = 10105 p0 0; 3 = 10105 p0 500, p7 16; 4 = 10104; 5 = 10106.
- Free probe: `synS` 0, `synE` = event, `synP0..synP7` = parameters.
  Use it for masks: `synE` 10105, `synP0` 200000, `synP2` 0x31 (value 3 also hides the restore row),
  `synP3` 0x10, `synP4` 0x101. Use `synP2` 0x11 for the restore row.
- Capture both clients with the packet log on. Compare text, rows,
  defaults, the refusal path and the end options.
- Open Currencies in both clients after seeding to score the currency
  row.
- Spawn and summon rows need a `0x00E` fellow recipe (registry gap 37,
  not yet producible). LSB has no fellow scripts.

## Newly discovered gaps

- Memory recall row "Fellow Points." in zone 243 dialog 12941 (a
  cutscene replay menu). Check whether the census covers it.
- Fellow speech block in every field zone dialog (15-line groups). No
  census row covers fellow chatter.
- Fellow refusal lines in content entry: 6403, 8004, 12385, and 6633
  for disband.
- Tactics Pearl (14811) and fellow signals. Gap 489 names only the
  Signal Pearl.
- Fellow-only items: "Hmd." meals 5221..5229 and 5705..5707, Hydra
  fellow gear 14518, 14927, 15263, 15598, 15683.

## Open questions

1. Which generic message does the retail server send when the pearl is
   used outside an eligible zone or under Allied Tags? No client text is
   specific. Needs a retail capture or another authority; LSB is silent.
2. Is there a fellow bit or SubKind in `0x00E`? No fellow string exists
   in the DLL. A recomp trace of the `0x00E` flag readers against a
   known fellow capture would settle it.
3. How does the fellow appear in `0x0DD`/`0x0DF`, and what kind value
   does it use? Needs a capture.
4. Reference display of the pearl reuse value (21600) and preparation
   byte (12). Compare with the item detail window.
5. Signedness and digit grouping of the Fellow Points value in the
   Currencies list.
6. Chat mode of fellow speech lines. It depends on the server opcode.
