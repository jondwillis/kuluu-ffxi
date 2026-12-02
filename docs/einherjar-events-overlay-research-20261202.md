# Einherjar event overlays: census gaps 607-610

Survey `survey-e1c4-zz64`, 2026-12-02, owner Bead `kuluu-next-f6s0.27.69.2`, lock bundle `kuluu-next-4y3c`.
Static research only. No client was launched. This document makes census gaps 607, 608, 609 and 610 trial-ready.
It follows [the Einherjar entry research](einherjar-entry-research-20261202.md) (survey zz47).

## Provenance

| Item | Value |
| --- | --- |
| Game | `30261102_0`, FFXiMain `d809ebe33301`, install `build/game-installs/30261102_0` |
| Reference pin | `reference/xi-on-anything` at `4cb22de1` (static reading only) |
| Event DAT | file id 5898 = `ROM4/0/83.DAT`, SHA256 `5f73ed0b181a078268e1f44f2055eddc695f2da25379f6f9e816563d163564ba` |
| Dialog DAT | file id 6498 = `ROM4/1/23.DAT`, SHA256 `b6a1fe921283896d46bf59ad794fea3c4db331be61c7293c0feff424d97353da`, 8138 entries |
| NPC name list | file id 6798 (zone 78) |
| Server staging lead | LSB image `ghcr.io/landsandboat/server@sha256:3177d4f6…`, revision `73e015192696e3208d0e3af46215db8fc79fb49c`; vendored `vendor/server/data/zones/hazhalm_testing_grounds/npcs.yaml` and `vendor/server/scripts/zones/Hazhalm_Testing_Grounds/IDs.lua` |
| Repository | `a9c05d94` plus this change |

Tools:

- `python3 scripts/event_dat_blocks.py build/game-installs/30261102_0/ROM4/0/83.DAT` lists the actor blocks.
- A scratch probe over `crates/ffxi-dat` decoded the bytecode, the dialog and the item names.
  It lives in the ignored directory `artifacts/zz64/probe`. Dumps are in `artifacts/zz64/` and are not in Git.
  - Dialog: `FFXI_DAT_PATH=$PWD/build/game-installs/30261102_0 artifacts/zz64/probe/target/release/zz64probe dlg 6498 8012 8059`
  - Item names: `zz64probe item 5431`
  - Event disassembly: `zz64probe evt`. Choice traces: `zz64probe run` with the `REPLY` variable.

Event blocks in `ROM4/0/83.DAT` that this document uses:

| Block | Actor | Events |
| --- | --- | --- |
| 0 | zone block `0x7ffffff0` | 3, 4, 5, 32000-32004 and others |
| 25 | 17097343 Entry Gate (`_260`) | 2, 19 |
| 26 | 17097389 `???` (`qm2`) | 18 |
| 27 | 17097331 unnamed (`NPC[273]`) | 17 |
| 28 | 17097390 unnamed director (`blank`) | 19 |

The LSB scripts are staging guidance. They are not an authority for client behaviour.
The recomp C was not copied. The overlays below are new synthetic-provider code.

## VM notes used in the decodes

- Work registers: p0..p7 are `0x1002`..`0x1009`. p8 and up are `0x1700`+. `0x1000` is the query result. `0x1001` is the end or update option.
- `0x24 QUERY (msg, default, hide mask)`: bit n of the hide mask hides row n. `0x25` waits for the choice. A cancel gives `0x40000000`.
- `0x43` sends an event update with the current `0x1001` value as the option and waits for the server reply.
- A dialog id that no event in the zone references is server-sent. Search: `zz64probe msgscan` over all zone 78 events.

## Gap 607: fewer-than-six-members lines 8078 and 8079

### Decode

No event in `ROM4/0/83.DAT` references 8078 or 8079. Retail sends them from the server as zone messages.

| Id | English |
| --- | --- |
| 8078 | "Your expedition currently has less than 6 members. Commencing emergency teleportation in {Num:0} {Plural:0}[minute/minutes]." |
| 8079 | "Your expedition does not meet the minimum member requirement. Commencing emergency teleportation." |

`{Num:0}` is the message's first number. `{Plural:0}` picks "minute" for 1, otherwise "minutes".
Line 8115 in event 3 shows the same quantity as `{Num:1}`, from event 3 parameter p1.

### Expected output

One system-message line per send, in the zone message colour. With number 3: "... in 3 minutes."
With number 1: "... in 1 minute." 8079 has no parameter.

### Fixture spec

A gm-command fixture. LSB `player:messageSpecial` sends the s2c `0x02A` message with the player as actor.
The provider can also inject `0x02A` directly if the trial must avoid GM chat.

```json
{
  "id": "einherjar-fewer-than-six-lines",
  "kind": "gm-command",
  "census_gaps": ["Einherjar: fewer-than-six-members lines 8078 and 8079"],
  "owner_bead": "kuluu-next-f6s0.27.69.2",
  "commands": [
    "!zone 78",
    "!exec player:messageSpecial(8078, 3)",
    "!exec player:messageSpecial(8078, 1)",
    "!exec player:messageSpecial(8079)"
  ],
  "layout_source": "Dialog ids 8078 and 8079 in zone 78 dialog ROM4/1/23.DAT (SHA256 b6a1fe92...), game 30261102_0. No event in ROM4/0/83.DAT references them, so they are server-sent. docs/einherjar-events-overlay-research-20261202.md (survey-e1c4-zz64).",
  "staging": {"zone": 78, "pos": [486.0, -227.6, -17.5, 64], "note": "Any position in zone 78 works. The ids are zone-specific, so the character must be in zone 78."},
  "limits": "No party count, timer or teleport. The retail number and send interval are unknown.",
  "probe_variant": "Numbers 1 and 3 test the plural choice.",
  "provenance": "synthetic provider (not LSB-produced behaviour)",
  "lock_bundle": "kuluu-next-4y3c"
}
```

### Trial recipe

1. `python3 scripts/synthetic_provider.py lock acquire --ttl 2h --note kuluu-next-4y3c`
2. Both clients: `!zone 78`.
3. Send the three commands in order, one second apart.
4. Capture the log window in both clients after each line. Record the line text, colour and channel.
5. `python3 scripts/synthetic_provider.py lock release`

### Readiness

Ready.

## Gap 608: gate events 17, 18 and 19

The census guessed that these were Entry Gate events. They are not.

- In the Entry Gate block, event 19 is only `4D 00` (close the door). The gate has no events 17 or 18.
- Event 17 belongs to actor 17097331. Event 18 belongs to `???` (`qm2`, 17097389). The full event 19 belongs to director 17097390.

### Event 18: feather quiz on `???` (qm2)

Decode (actor 17097389, refs `[8050, 34, 8051, 8052, 0, 1, 180, 2..9]`):

1. Keep p0 and p1. Show 8050, then wait for the advance.
2. Copy p1 into p0. Show 8051, so `{Item:0}` names item p1. Wait for the advance.
3. QUERY 8052 with default row 0 and hide mask = the original p0.
4. Row 0 ("I do not know.") ends with option 0.
5. Rows 1-9: cancel disarm (`0x42`), opcode `0xAD` (12 bytes; operands `00 02 00`, actor `0x0104e2ad` (qm2), `0x7ffffff0`), wait 180 (3 s), end with option = row.

Opcode `0xAD` is not decoded. It names qm2 and the zone actor, so it is probably a visual effect cue.

| Id | English |
| --- | --- |
| 8050 | "A booming voice resonates from the depths of your skull..." |
| 8051 | "The {Item:0} in thy possession is testament to thy worth.\nSpeak unto me my name, that thou might claimest thy reward." |
| 8052 | "My name..." rows: I do not know. / Rossweisse. / Grimgerde. / Siegrune. / Helmwige. / Schwertleite. / Waltraute. / Ortlinde. / Gerhilde. / Brunhilde. |
| 8048 (server) | "An otherworldly voice echoes faintly from the depths of your skull..." |
| 8049 (server) | "...who would...prove...thy...worth...\nDeliver...unto me...and speak...my name..." |
| 8053 (server) | "Your {Item:0} is bathed in light, and transforms into {KeyItemArticled:1}!" |

Params: p0 = row hide mask, p1 = item id. Example items: 3856 Valkyrie's Tear, 3867 Valkyrie's Wing.
Static trace: p0 = `0x3F6` shows only "I do not know." and "Siegrune." (row ids 0 and 3).

Expected output: two advance lines, then a ten-row menu, or fewer rows under the mask.
A name row gives a 3 s pause with a possible effect, then the event ends.

### Event 19: Uran-Mafran cutscene (director 17097390)

Decode:

- Camera mode on (`0x46`). Cast actors 17097391-17097394 are shown, placed and hidden.
  The cast is Uran-Mafran, Gloom Phantom, Magh Bihu and Dazbog. Their npcs.yaml status is `cutscene_only`.
- Lines 8117-8123 lead to menu 8124. The menu hides rows already answered and loops.
- Row 2 is hidden when p1 = 0. Row 1 ("Talk about Rishfee.") leads to the closing lines 8133-8136.
- The ending sets music slots 0 and 1 to 0, runs opcode `0xAB 11`, fades in (`fdi2`) and ends with option 0.
- p7 picks the scheduler variants: 3 or 4 → `s017`, 8 → `s001`, others → `s015`. Values 5 and 6 appear in later branches.
  These match race ids. That is a hypothesis.

| Id | English |
| --- | --- |
| 8117 | "Ah, it's you. I wasn't expecting to see you here." |
| 8118-8123 | Uran-Mafran on the rift, Odin, the seal, Amnaf and the war in Valhalla; 8123 "Have you heard anything about it?" |
| 8124 | "What do you know?" rows: Nothing really. / Talk about Rishfee. / Odin hasn't told me anything. |
| 8125 | "You're useless. M-m-maybe you just forgot?" |
| 8126-8130 | Rishfee lines |
| 8131-8132 | "Do you m-m-mean to say you've actually met with Odin!?" / "That m-m-must mean there's a way to break through this seal..." |
| 8133-8136 | "Hm!?" / "Hraaah!" / "How did that Goblin get in there?" / "Let's catch the fiend and find out." |
| 8137 (server) | "Follow Uran-Mafran and pursue the Destiny Destroyers to the Caedarva Mire." |

Expected output: a camera cutscene with Uran-Mafran and three actors, music changes and a fade.
The three-row menu repeats until row 1 is chosen.

### Event 17: trial review tome (actor 17097331)

This event is a Moogle trial tome with a weather almanac. It is not Einherjar content. The census row should move to its own family.

Decode (refs `[1023, 0, 15, 16, 31, 1, 2, 3..9, 1261, 6355, 6356, 10, 11, 211, 2259, 4307, 6361, 3456, 255, 6371, ...]`):

1. p0..p4 each pack two trial numbers: bits 0-15 and 16-31. A zero number hides its row.
2. Show 6355. `{KeyItem:0}` is the constant 1261 from the refs.
3. QUERY 6356: Trial `{Num:0..9}` (rows 0-9), Moogle's Almanack (row 10), Return (row 11).
4. Return or cancel ends the event.
5. Trial row r: send update option `1 + 256 * r`.
   - If reply p1 < 0, end.
   - Else keep text ids `211 + p0` and `4307 + p2`, then send option `2 + 256 * r`.
   - Show both lines. They read `{Num:0}`, `{Num:2}` and `{Choice:4}` from the second reply.
6. Almanack row: send option 3, then show 6361.
   - Reply p6 is a forecast region. p7 / 3456 is a day index (3456 s is one Vana'diel day).
   - Opcode `0x72` reads the forecast from client DATs. Lines 6362-6373 follow on the decoded weather values.

| Id | English |
| --- | --- |
| 6355 | "The shared memories of generations of mooglekind flood into your mind, granting you the ability to decipher the cryptic glyphs of your {KeyItem:0}..." |
| 6356 | "Review which trial?" rows: Trial {Num:0}. ... Trial {Num:9}. / Moogle's Almanack. / Return. |
| 212 | "Trial: Defeat a set number of {Choice:4}[experience-yielding monsters/monsters] under the prescribed conditions." |
| 4309 | "Objective: Black Triple Stars / Kills: {Num:2}/{Num:0}.\nEquipment: Target item must be equipped.\nArea: Rolanberry Fields." |
| 6361 | "You open the tome to the “Moogle's Almanack” chapter and peruse its weather prognostication pages." |
| 6362-6373 | Today, tomorrow and the day after: "{WeatherAdjective:0}", "occasional {Weather:1}" and "slight chance of {Weather:2}" variants |
| 6357-6360 (server) | "This is not your {KeyItem:0}..." / "There are no current records..." / "Access granted!" / a number grid |

### Fixture spec: `???` overlay for events 18, 5 and 19

Files:

- `scripts/synthetic-provider/fixtures/einherjar-qm2-events-5-18-19/qm2.lua`
- `scripts/synthetic-provider/fixtures/einherjar-qm2-events-5-18-19/blank.lua`

Talk on qm2 starts preset `synS`. Set a preset with, for example, `!exec player:setLocalVar('synS', 2)`.

| Preset | Start | Params | Purpose |
| --- | --- | --- | --- |
| 1 | none | sends 8048, 8049 | no-feather voice |
| 2 | event 18 | p0 0, p1 3856 | every name row, Valkyrie's Tear |
| 3 | event 18 | p0 `0x3F6`, p1 3867 | "I do not know." and Siegrune only |
| 4-7 | event 5 | see gap 609 | picker |
| 8 | event 19 | all 0 | starts 19 on qm2: tests the missing-event path |
| 9 | event 19 | p1 1, p7 race | the same, with row 2 shown |
| 99 | `synE` | `synP0`..`synP7` | free probe |

Finish replies:

- Event 18, option 1-9: `messageSpecial(8053, p1, 881 + option)`. Key items 882-890 are a probe.
  Event 3 sets p0..p8 to 882-890 for line 8059.
- Event 19, with `synObjective` = 1: `messageSpecial(8137)`.

`blank.lua` reacts only on director 17097390. Talk starts event 19 with p1 = `synRow2` and p7 = race.

```json
{
  "id": "einherjar-qm2-events-5-18-19",
  "kind": "event-overlay",
  "census_gaps": [
    "Einherjar gate events 17, 18 and 19 (possibly Odin or The Rider Cometh)",
    "Einherjar event 5 temporary item picker",
    "Einherjar feather quiz and Odin's Chamber lines (8012-8053)"
  ],
  "owner_bead": "kuluu-next-f6s0.27.69.2",
  "zone": {"id": 78, "name": "Hazhalm Testing Grounds"},
  "actor": {"id": 17097389, "name": "???", "script": "qm2", "source": "vendor/server data/zones/hazhalm_testing_grounds/npcs.yaml (at 500.157, -226.821, 11.089)"},
  "overlays": [
    {"file": "fixtures/einherjar-qm2-events-5-18-19/qm2.lua", "mount": "/server/scripts/zones/Hazhalm_Testing_Grounds/npcs/qm2.lua"},
    {"file": "fixtures/einherjar-qm2-events-5-18-19/blank.lua", "mount": "/server/scripts/zones/Hazhalm_Testing_Grounds/npcs/blank.lua"}
  ],
  "events": {
    "trigger": "Talk on qm2 starts preset synS: 1 lines 8048/8049; 2-3 event 18; 4-7 event 5; 8-9 event 19 on qm2; 99 synE with synP0..synP7. Talk on director 17097390 starts event 19.",
    "params": "Event 18: p0 name-row hide mask, p1 item id. Event 5: pN = item | count << 16. Event 19: p1 = 1 shows row 2, p7 = race."
  },
  "layout_source": "Actor blocks 26 (17097389: 18), 0 (zone 0x7ffffff0: 5) and 28 (17097390: 19) in ROM4/0/83.DAT (SHA256 5f73ed0b...), game 30261102_0, scripts/event_dat_blocks.py. Text ids from ROM4/1/23.DAT (SHA256 b6a1fe92...). Decode in docs/einherjar-events-overlay-research-20261202.md (survey-e1c4-zz64).",
  "staging": {"zone": 78, "pos": [500.2, -226.8, 8.6, 64], "note": "About 2.5 yalms south of qm2. For event 19, place the director first: !exec GetNPCByID(17097390):setPos(500,-226.8,6,0) then !exec GetNPCByID(17097390):setStatus(0)."},
  "limits": "No quiz rules, item checks, key items, mission progress or persistence. Finish lines 8053, 7999, 8000 and 8137 are probes for server-sent text. The blank.lua mount covers every blank actor in zone 78; only 17097390 reacts.",
  "probe_variant": "Whether qm2 is visible without ToAU content flags, whether the director can be revealed and targeted (entity flags 2051), and whether the cutscene_only cast appears. Presets 8 and 9 record the client response to an event id missing from the target block.",
  "provenance": "synthetic provider (not LSB-produced behaviour)",
  "lock_bundle": "kuluu-next-4y3c",
  "recipe": [
    "python3 scripts/synthetic_provider.py lock acquire --ttl 2h --note kuluu-next-4y3c",
    "Both clients: !zone 78 then !pos 500.2 -226.8 8.6 78",
    "!exec player:setLocalVar('synS', 1), Talk qm2: capture 8048 and 8049",
    "synS 2, Talk: capture 8050, 8051 with Valkyrie's Tear, the ten-row menu; choose Siegrune; capture the 3 s pause and effect, then 8053",
    "synS 3, Talk: capture the two-row menu; choose 'I do not know.' and record the end",
    "synS 4-7: see gap 609",
    "synS 8, Talk: record the client response to event 19 on qm2 (expected: no cutscene)",
    "Place and reveal 17097390, !exec player:setLocalVar('synRow2', 1), Talk it: capture the cutscene, menu 8124 in each loop and the ending",
    "python3 scripts/synthetic_provider.py lock release"
  ]
}
```

### Fixture spec: trial tome overlay for event 17

File: `scripts/synthetic-provider/fixtures/einherjar-trial-tome-17/NPC_273.lua`, mounted as `NPC[273].lua`.

| Preset | Params | Rows shown |
| --- | --- | --- |
| 1 | all 0 | Moogle's Almanack and Return |
| 2 | p0 = 2 \| 5 << 16, p1 = 0 \| 9 << 16 | Trial 2, Trial 5, Trial 9, Almanack, Return |

Update replies:

- Option 3: p6 = `synR`, p7 = `synT`.
- Option `1 + 256 * r`: p0 1, p2 2 (lines 212 and 4309).
- Option `2 + 256 * r`: p0 10, p2 3, p4 1 ("3/10", "monsters").

```json
{
  "id": "einherjar-trial-tome-17",
  "kind": "event-overlay",
  "census_gaps": ["Einherjar gate events 17, 18 and 19 (possibly Odin or The Rider Cometh)"],
  "owner_bead": "kuluu-next-f6s0.27.69.2",
  "zone": {"id": 78, "name": "Hazhalm Testing Grounds"},
  "actor": {"id": 17097331, "name": "unnamed (model 2348)", "script": "NPC[273]", "source": "vendor/server data/zones/hazhalm_testing_grounds/npcs.yaml (no position, entity flags 129)"},
  "overlay": {"file": "fixtures/einherjar-trial-tome-17/NPC_273.lua", "mount": "/server/scripts/zones/Hazhalm_Testing_Grounds/npcs/NPC[273].lua"},
  "events": {
    "trigger": "Talk starts event 17 with preset synS (1 Almanack and Return only, 2 trial rows 0, 1 and 3); 0 cycles.",
    "update": "Option 3 replies p6 = synR, p7 = synT. Option 1 + 256 * r replies p0 1, p2 2. Option 2 + 256 * r replies p0 10, p2 3, p4 1.",
    "params": "p0..p4 each pack two trial numbers (bits 0-15 and 16-31); zero hides the row"
  },
  "layout_source": "Actor block 27 (17097331: event 17) in ROM4/0/83.DAT (SHA256 5f73ed0b...), game 30261102_0. Text ids 6355-6373, 211 + n and 4307 + n from ROM4/1/23.DAT (SHA256 b6a1fe92...). Decode in docs/einherjar-events-overlay-research-20261202.md (survey-e1c4-zz64).",
  "staging": {"zone": 78, "pos": [500.2, -226.8, 8.6, 64], "note": "The actor has no published position. After each map start: !exec GetNPCByID(17097331):setPos(500,-226.8,6,0) then !exec GetNPCByID(17097331):setStatus(0)."},
  "limits": "No trial records, key item 1261 check or weather logic on the server. The region id and time are probes, so forecast text depends on synR and synT.",
  "probe_variant": "Whether the image loads a script named NPC[273], whether the actor can be revealed and targeted, and which synR value matches zone 78 weather. Try synR 0 and synT = the current Vana'diel time in seconds.",
  "provenance": "synthetic provider (not LSB-produced behaviour)",
  "lock_bundle": "kuluu-next-4y3c",
  "recipe": [
    "python3 scripts/synthetic_provider.py lock acquire --ttl 2h --note kuluu-next-4y3c",
    "Both clients: !zone 78, !pos 500.2 -226.8 8.6 78, place and reveal 17097331",
    "synS 1, Talk: capture 6355 and the two-row menu; choose Moogle's Almanack; capture 6361 and the forecast lines",
    "synS 2, Talk: capture the five-row menu; choose Trial 5; capture lines 212 and 4309 with 3/10",
    "Choose Return and record the end",
    "python3 scripts/synthetic_provider.py lock release"
  ]
}
```

### Readiness

- Event 18: ready.
- Event 17: ready. The image may not load `NPC[273]` or reveal the actor; the fallback is to record that as unreachable.
- Event 19: ready as a probe. The director route depends on revealing and targeting 17097390.
  If it cannot be targeted, record the qm2 presets 8 and 9 result and mark the cutscene blocked on a start route.

## Gap 609: event 5 temporary item picker

### Decode (zone block, event 5)

1. Lock the player (`0x20 01`). Wait 60 (1 s).
2. Unpack each param pN: item = bits 0-15, count = bits 16-31.
   Copy so that menu 7998 reads `{Item:1}` = p0 item, `{Num:2}` = p0 count, up to `{Item:15}`, `{Num:16}` = p7. Slots past p7 use `0x1700`+.
3. Visibility: row 0 always shows. Row i + 1 shows when count_i > 0. The hide mask is the inverse.
4. QUERY 7998 with default row 0. End option = row id: 0 is "Nothing.", 1-8 is param slot + 1. Cancel gives `0x40000000`.

Trace: params `(5431 | 3 << 16, 5432 | 1 << 16, 0, 5440 | 2 << 16)` show rows
"Nothing.", "Dusty Potion (3 remaining)", "Dusty Ether (1 remaining)", "Dusty Wing (2 remaining)" with ids 0, 1, 2 and 4.
The fourth visible row ends with option 4.

| Id | English |
| --- | --- |
| 7998 | "What do you take?" rows: Nothing. / {Item:1} ({Num:2} remaining) ... {Item:15} ({Num:16} remaining) |
| 7999 (server) | "Obtained temporary item: {Item:0}!" |
| 8000 (server) | "You already have that temporary item." |
| 7070 (server, generic) | "Obtained temporary item: {Item:0}." |

Items: 5431 Dusty Potion, 5432 Dusty Ether, 5433 Dusty Elixir, 5434 Fanatic's Drink,
5435 Fool's Drink, 5436 Dusty Reraise, 5437 Strange Milk, 5440 Dusty Wing.

### Expected output

A 1 s pause with the player locked, then a menu with "Nothing." and one row per item with a count above 0.
Item names are capitalised. A pick ends the event. The server then sends 7999 or 8000.

### Fixture spec

Covered by the qm2 overlay (`einherjar-qm2-events-5-18-19`), presets 4-7:

| Preset | Params | Rows |
| --- | --- | --- |
| 4 | all 0 | "Nothing." only |
| 5 | trace params above | 0, 1, 2, 4 |
| 6 | 5431-5437 and 5440 with counts 1-8 | all nine |
| 7 | 5431 count 0, 5432 count 1 | 0 and 2 (count 0 hides its row) |

Finish: option n in 1-8 sends 7999 with the item of slot n - 1. A second pick of the same slot sends 8000.
Reset with `!exec player:setLocalVar('synTaken', 0)`.

### Trial recipe

1. Lock acquire, `!zone 78`, `!pos 500.2 -226.8 8.6 78`.
2. synS 5, Talk qm2. Capture the pause, then the four-row menu. Choose Dusty Wing. Capture 7999.
3. Talk again. Choose Dusty Wing. Capture 8000.
4. synS 6: capture the nine-row menu and its scrolling. synS 7: capture the hidden count-0 row. synS 4: capture the one-row menu.
5. In one run press cancel at the menu. Record the end.
6. Lock release.

### Readiness

Ready.

## Gap 610: feather quiz and Odin's Chamber lines 8012-8053

### Decode

- 8048-8053 are the feather quiz. See event 18 under gap 608.
- 8012-8047 are Odin's speech. No zone 78 event references them, so retail sends them from the server.
- Line 8031 is "{Num:0}...". It is the countdown after 8030 ("Ten beats of a fearless heart hast thou...").
- 8040 is empty apart from its terminator.

| Id | English |
| --- | --- |
| 8012 | "In ages past, I oft journeyed the boundless aethyr to pay visit this emerald isle." |
| 8015-8020 | Challenges naming Hildulfr, Gondlir and Herjann |
| 8021-8026 | Vithurr, Ragnarok, Gungnir and the obsidian blade |
| 8027-8029 | "Ahahahahahaha!\nFate hath smiled upon the sons of Men..." / "Farewell, Einherjar!" |
| 8030-8032 | countdown lead, "{Num:0}...", "Hark, for my blade sings thy dirge!" |
| 8033-8047 | second-encounter lines, ending "Yet as long as thou drawest breath, I shall rise to this world anew!\nFarewell, Einherjar!" |

### Expected output

Each line appears in the log as Odin's speech, with the speaker name from actor 17097270.
8031 appears with numbers 10 down to 1.

### Fixture spec

Actor 17097270 is an NPC in `npcs.yaml` (script `Odin`, status `status_7`, at -280, 33.5, -40, death animation).
It is not the battle mob. LSB `IDs.lua` gets the battle Odin with `GetFirstID('Odin')`, whose id is not in the vendored data.
The overlay therefore uses the NPC as the speaker.

File: `scripts/synthetic-provider/fixtures/einherjar-odin-lines-17097270/Odin.lua`.
Talk starts the run. It speaks 8012-8047 in id order every 6 s with `npc:showText`.
At 8031 it sends `messageSpecial(8031, n)` to every zone player for n = 10 down to 1.

```json
{
  "id": "einherjar-odin-lines-17097270",
  "kind": "event-overlay",
  "census_gaps": ["Einherjar feather quiz and Odin's Chamber lines (8012-8053)"],
  "owner_bead": "kuluu-next-f6s0.27.69.2",
  "zone": {"id": 78, "name": "Hazhalm Testing Grounds"},
  "actor": {"id": 17097270, "name": "Odin", "script": "Odin", "source": "vendor/server data/zones/hazhalm_testing_grounds/npcs.yaml (at -280, 33.5, -40, status status_7)"},
  "overlay": {"file": "fixtures/einherjar-odin-lines-17097270/Odin.lua", "mount": "/server/scripts/zones/Hazhalm_Testing_Grounds/npcs/Odin.lua"},
  "events": {
    "trigger": "Talk starts one run: showText 8012-8047 every 6 s; 8031 is messageSpecial with 10..1 at 1 s steps",
    "params": "none"
  },
  "layout_source": "Dialog ids 8012-8047 in ROM4/1/23.DAT (SHA256 b6a1fe92...), game 30261102_0; no ROM4/0/83.DAT event references them. Actor from NPC list file 6798 and npcs.yaml. docs/einherjar-events-overlay-research-20261202.md (survey-e1c4-zz64).",
  "staging": {"zone": 78, "pos": [-280.0, 33.5, -37.5, 192], "note": "Reveal the NPC first: !exec GetNPCByID(17097270):setStatus(0). Without a target, speak one line: !exec local n=GetNPCByID(17097270) n:showText(n,8012)"},
  "limits": "Lines are in id order, not retail battle order. No battle, phase, timer or reward. The countdown uses the player as message actor, which may differ from retail.",
  "probe_variant": "Whether status_7 hides the NPC, whether setStatus(0) reveals it, and whether it can be targeted in its death pose. The !exec fallback needs no Talk.",
  "provenance": "synthetic provider (not LSB-produced behaviour)",
  "lock_bundle": "kuluu-next-4y3c",
  "recipe": [
    "python3 scripts/synthetic_provider.py lock acquire --ttl 2h --note kuluu-next-4y3c",
    "Both clients: !zone 78 then !pos -280 33.5 -37.5 78",
    "!exec GetNPCByID(17097270):setStatus(0); check that Odin appears",
    "Talk Odin, or use the !exec showText fallback for each line",
    "Capture the log for 8012-8016, 8030, the 8031 countdown, 8032 and 8047 in both clients (about 4 min per run)",
    "python3 scripts/synthetic_provider.py lock release"
  ]
}
```

### Readiness

- Quiz lines 8048-8053: ready, through qm2 presets 1-3.
- Odin lines: ready as a probe. The NPC reveal is unverified. The `!exec` fallback covers the text if Talk fails.

## Answers to the earlier open questions

1. Event 3 p1 is the below-six teleport delay in minutes. It is the same quantity as 8078 `{Num:0}` and 8115 `{Num:1}`. The retail value is unknown.
2. The Glowing Lamp time epoch remains open. No zone 78 event decodes it.
3. The in-chamber countdown display remains open. 8074 and 8075 are server-sent warnings. No event draws a timer.
4. Partly answered. Lines 8057 and 8058 render chamber 11 as "Odin's Chamber" (choice index 10). The lamp help line is unverified.
5. The Entry Gate event 19 is a door close. The full event 19 is the Uran-Mafran cutscene on director 17097390.
6. Event 3 ends with option 1 on Yes, refusals included, and 0 on Not yet. Reply p7 picks the result:
   0 → 8073, 1 → proceed (for p0 39 it sets p0..p8 to 882-890 and shows 8059), 2 → 8069, 3 → 8081.
   Chamber 11 has no position step and no check.

## Mechanism findings

1. Event 3 has a reply-driven refusal branch (reply p7) and key item params 882-890 for 8059. The LSB gate does not send that reply.
2. Event 5 packs rows as item | count << 16 and uses the `0x1700` parameter extension past p7. Count 0 hides a row. The end option is the row id. The event locks the player for 1 s first.
3. Event 18 uses p0 as a row hide mask and p1 as the item. A name pick runs undecoded opcode `0xAD` and a 3 s wait.
4. Event 19 loops a menu, gates row 2 on p1 and picks camera schedulers on p7 (race-like). It also changes music and fades in.
5. Event 17 sends updates `1 + 256 * r`, `2 + 256 * r` and 3. Replies pick text ids `211 + p0` and `4307 + p2`. The Almanack reply p6 and p7 feed opcode `0x72`, which reads the weather forecast from client DATs.
6. Kuluu needs zone-message and NPC-speech routing for server-sent text: 8078, 8079, 8012-8047, 8048, 8049, 8053, 7999, 8000, 8137 and 6357-6360.
7. The Entry Gate block holds door open and close events (`4C` and `4D`).
8. The `ffxi-dat` key item table lacks key items 882-890 and 1261. The 8053 and 6355 renderings need them.

## Open questions

- What does opcode `0xAD` do? It takes 12 bytes and names an actor and the zone actor.
- Does p7 of event 19 really carry the race? Values 3-8 match, but no other evidence exists.
- How does the client respond when an event id is missing from the target block (presets 8 and 9)?
- What region id does the Almanack expect for zone 78 (reply p6)?
- What are the retail interval and speaker for the 8031 countdown?
- Which mob id does LSB give the battle Odin, and does retail speak 8012-8047 from it?
- Do retail key items 882-890 match the nine valkyrie feathers named by event 18?

## Validation

`python3 scripts/test_synthetic_provider.py` validates registry entries and their overlay files.
The new fixtures have no registry entries yet, so it does not check them. `luac` is not installed, so the Lua syntax is not compiled.
