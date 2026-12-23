# Campaign client surfaces: static research (2026-12-02)

Census gap 222, "Campaign battle: Allied Notes, campaign results and ops".
Family `content`. Owner Bead `kuluu-next-f6s0.27.61`. Worker `survey-e1c4-zz`.
Static research only. No client ran and no lease was taken. Nothing here is a paired observation.

## Sources

- Host: Mac mini (`JonathaMini8044`).
- Pinned reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  Read: `generated/all/funcs_010.c`, `funcs_024.c`, `funcs_034.c` and `generated/FFXiMain.unpacked.dll`.
  Addresses are guest addresses in that build. The generated C was read as evidence. No code was copied.
- Game `30261102_0` at `build/game-installs/30261102_0`. `FFXiMain.dll` SHA256 begins `d809ebe333019395`.
  Zone dialog tables resolved through `VTABLE.DAT` and `FTABLE.DAT` (file id = 6420 + zone id, XOR 0x80 body):
  - Port Bastok (236), id 6656, `ROM/25/45.DAT` (SHA256 `916ceb1213d70c16...`);
  - Bastok Markets [S] (87), id 6507, `ROM/24/24.DAT` (SHA256 `af46792092e8015a...`);
  - Jugner Forest [S] (82), id 6502, `ROM/24/19.DAT` (SHA256 `557a4e08b05ba536...`).
- Earlier static work, reused after a check of every address below:
  `docs/survey-485f-r1-content-mechanisms-20261201.json` (`mechanisms.campaign`, `fixture_recipes`);
  census gap 222 triage (`synthetic_fixtures_2026_12_01`, `static_triage_2026_12_01`);
  Bead `kuluu-next-f6s0.27.56` (closed duplicate of the trial).
- Stored reference observation: `docs/slash-command-november-followup-observations.json` `region_maps` row `/campaignmap`
  (Bead `kuluu-next-zdd.23.8`, frame `ref-campaignmap.png`, SHA256 `82eeb666...`).
  With LSB data only, the Campaign page showed front and stronghold markers and the help line "Now obtaining information from server.".
- Staging hints, not authorities: vendored LSB `vendor/server` (partial tree) `src/map/packets/s2c/0x071_influence_campaign.h`,
  `0x113_currencies_1.h`, `data/status_effects.yaml`, `scripts/zones/Port_Bastok/IDs.lua`.

## Findings

### F1. s2c 0x071 Mode 2 stores Campaign state and calls a persistent callback

- Handler `0x100998d0` (`funcs_010.c:127974`) is registered for opcode 0x71 at `0x100945e0`.
- Mode byte at packet 0x04 selects the branch. Mode 2 is Campaign. Mode 3 (Colonization) uses the one-shot pointer `[0x10489048]`.
- Mode 2 always stores the header into client state `+0x3c208`, whether or not Region Info is open:
  - packet 0x0C, signed 32-bit: Allied Notes (state +0x00);
  - packet 0x10, 32-bit: controlled-area counts (state +0x04);
  - packet 0x14-0x2F: seven 32-bit nation words (state +0x08).
- ZoneOffset byte at packet 0x09. When it is below 26, the handler copies up to 13 zone records of 12 bytes from packet 0x30.
  It writes them to state +0x24 + 12 * ZoneOffset. It never writes past record 25.
- When ZoneOffset + 13 >= 26, it calls the callback at state `+0x3c200` (argument: the stored block), if one is set.
  A header-only packet with ZoneOffset 26 or more therefore updates Allied Notes and nations and refreshes the panels.
- Interoperability layout (from the handler and the draw routines below; LSB names are labels only):

  | Packet offset | Width | Meaning used by the client |
  |---|---|---|
  | 0x04 | u8 | Mode (2) |
  | 0x09 | u8 | ZoneOffset (0, 13; 26+ for header only) |
  | 0x0C | i32 | Allied Notes |
  | 0x10 | u32 | Controlled areas: four 5-bit counts at bits 0, 5, 10, 15 |
  | 0x14 + 4n | u32 | Nation n (n = 0..6): reconnaissance bits 0-3, morale bits 18-24, prosperity bits 25-31 |
  | 0x30 + 12k | 12 bytes | Zone record k: see F4 |

### F2. Region Info request, callback registration and reset on open

- Region Info map mode lives at window `+0x160`: 0 Conquest, 1 Besieged, 2 Campaign, 3 Colonization.
  On map open, the dispatch at `0x101e9398` opens one points window and sets a title from message category 13.
  For Campaign it opens `allied` (`0x101e93ec`) with title entry 0x8F.
- `0x101e95d0` zeroes the request time stamp `0x10664744`, then calls `0x101e9600`. So each map open sends a request.
  Observed 2026-12-23 (reference packet tap, `/besiegemap`, `/campaignmap`, `/colonizationmap`): this is not what a slash open does.
  Zone-in sends 0x05A by itself. A map open sends one only when the last answer is old: none at under 30 s, one at 135 s.
  F1's 120-unit throttle fits these times.
- `0x101e9600` calls `0x10098010` with three callbacks: 0x05E `0x101e96c0`, Campaign `0x101e97d0`, Colonization `0x101e9830`.
- `0x10098010` sends c2s 0x05A (4 bytes, no body) only when no 0x05E answer is pending (`[0x10489044]` = 0).
  It stores the Campaign callback in state `+0x3c200` and its context `+0x3c204` = 0. Nothing in the build clears `+0x3c200`.
- When the request goes out, `0x101e9600` also resets the Campaign view:
  - it clears the Campaign data pointer `0x106647fc`, so the panels show the pending state;
  - it resets the 26 Campaign marker entries at `0x103828f8` (stride 0x20): battle flag off, colour 0xFF, icon 8.
- The stored block at `+0x3c208` is kept. Data reappears only after the next 0x071 Mode 2 that reaches the callback.
- The map window constructor `0x101e8580` also clears `0x106647fc`.

### F3. Map markers (callback `0x101e97d0`)

- It stores the block pointer in `0x106647fc`. Then it walks the 26 marker entries and the 26 zone records.
- Zone bit 0 set: marker flag bit 1 on and colour byte 0x16 (in battle). Clear: flag off and colour 0xFF.
- Owner = zone bits 1-3, clamped to 4. Marker icon byte = owner + 9 (icons 9-13). The reset icon is 8 (no data).

### F4. Panels and their data

- Data getter `0x101e9e50`: when `0x106647fc` is null, it writes message category 9 entry 6 to the map help line and returns null.
  The stored frame shows that line as "Now obtaining information from server.".
- Every panel draw calls the getter first. With no data, it hides its own window (`0x1015fd60`). So no panel shows while data is pending.
- Selector `0x101e9c80` runs on cursor changes. The cursor marker's info record gives a type word (+4) and an area byte (+7).
  - No marker, or type 3, or type -2: closes `campsan` and `camparea`; with data it opens `campresu` and `allied`.
  - Types 0-2 and 42-45 (table `0x101e9e14`): closes `campresu` and `camparea`; opens `campsan` with nation index type+1 (1-3) or type-38 (4-7).
  - Other types up to 0x2D, and types above 0x2D: closes `campresu` and `campsan`; opens `camparea` with the marker area byte.
  - Each path also opens `allied`. When the target window's object field +8 is already non-zero, the open and the index update are skipped.
- Layout names (table entries in the DLL): `allied` `0x10382f34`, `camparea` `0x10382f84`, `campsan` `0x10382f98`, `campresu` `0x10382fac`.
- `campresu` draw `0x101eb490` (vtable slot `0x1033ab20`): four counts from packet 0x10 bits 0-4, 5-9, 10-14 and 15-19.
  Each is printed with `%d` on its own row; rows are 16 layout units apart and right-anchored.
  LSB names the counts San d'Oria, Bastok, Windurst, Beastman. The row labels come from the layout and are not yet observed.
- `allied` draw `0x101ebc10` (slot `0x1033aa48`): Allied Notes (packet 0x0C) printed with `%10d`, one line, right-aligned.
- `campsan` draw `0x101eb720` (slot `0x1033aad8`), nation index 1-7 reads the nation word at packet 0x14 + 4 * (index - 1):
  - an emblem sprite (indexes 4-7 share one), an allegiance sprite (index below 4 or not) and a per-nation name sprite;
  - reconnaissance bits 0-3 select a text from message category 10 entry 0x59 with the rank as sub-index;
  - morale bits 18-24 and prosperity bits 25-31 each draw a bar through `0x101eb600`. Bar width = value * 0.01 (100 = full).
- `camparea` draw `0x101eb900` (slot `0x1033aa90`), area index from the marker, reads zone record k:
  - owner banner sprite from dword 0 bits 1-3 (clamped to 4);
  - Fortifications "`%d/%d`": current = dword 0 bits 4-13, maximum = dword 2 bits 0-9;
  - Resources "`%d/%d`": current = dword 0 bits 14-23, maximum = dword 2 bits 10-19;
  - four influence bars from bytes 4, 5, 6 and 7. Bar width = byte * 0.4 * 0.01 (250 = full). LSB order: San d'Oria, Bastok, Windurst, Beastman;
  - heroism = byte 3 shifted right by 1 (bits 25-31, 0-127). It draws as a small gauge next to the selected marker on the map (width = value * 0.01).
    For some marker kinds the gauge shifts 30 units left.
- All panel text uses the neutral colour `0x80808080`.

### F5. Allied Notes elsewhere

- Currencies window row label 190 "Allied Notes", help 776. Kuluu reads it from s2c 0x113 (i32 at offset 160).
  LSB fills the same field from `char_points.allied_notes`. The Region Info `allied` value comes from 0x071 instead.
- Zone dialog strings name Allied Notes in NPC exchange and reward flows, for example
  Port Bastok 12713 "You have earned [n] Allied Note[/s]!" and Bastok Markets [S] 7240 (same text), 7234, 7236.

### F6. Campaign Ops, Allied Tags, unions and results are generic event and message surfaces

- No other Campaign s2c handler exists in the pinned opcode map (survey-485f-r1). These surfaces use zone dialog tables, event menus and status icons.
- Bastok Markets [S] (id 6507) Campaign Arbiter:
  7196 menu "What can I help you with?" with Nothing, Performance assessment, New Allied Tags, Temporary items, Union registration, Teleportation, Information on the Allied Campaign;
  7197 information submenu; 7199-7203 assessment and tag lines; 7243-7250 union registration.
- Bastok Markets [S] 10977 menu "In what realm is your knowledge lacking?" lists Campaign tallies, national statistics, stronghold statistics and Campaign Ops.
- Jugner Forest [S] (id 6502) battle lines: 7302 "A Campaign battle has begun.", 7303 "The Campaign battle has ended.",
  7304 "The Beastman Confederate forces have retreated!", 7305 "The Allied Forces of Altana have retreated...".
  Also 7293-7294 unit results with "Result: [Victory/Defeat...]", 7340-7346 unit announcements, 7354-7355 fortification lines, 7369-7381 union menus.
- Allied Tags is a status effect. LSB lists it as id 267 (hint only). Its icon and name come from the status tables, not from a Campaign path.
- Chat filter "Campaign-Related Data" exists in Config > Chat Filters.

## Kuluu state (main `656f8084`)

- `kuluu-render/src/hud/region_maps.rs`: the Campaign page draws map texture 53443 `menumap m_ex4_rg` and the pending help line.
  It draws no markers, no `campresu`, `campsan`, `camparea` or `allied` panel.
- No s2c 0x071 decoder. `ffxi-proto/src/map.rs` lists no 0x071 server opcode. No Campaign snapshot exists.
- `kuluu/src/view_native/conquest.rs` `ConquestProviderPlugin` sends c2s 0x05A once per zone context until Conquest data arrives.
  The reference sends it on every map open and resets the Campaign view then (F2).
- `kuluu-render/src/hud/currencies.rs`: Allied Notes row (190, 776, i32 at 0x113 offset 160).
- NPC menus, zone messages and status icons use the generic event, message and status paths.
- Matched rows already cover Region Info's four-row list, Sigil icons and Miliart's Sigil grant and refusal.

## Staging

- Region Info Campaign panels: lock server `xi-survey` only. LSB never sends 0x071 Mode 2.
  Use bundle `kuluu-next-4y3c` and fixtures `camp-0x071-z00`, `camp-0x071-z13`, `camp-0x071-hdr`.
  `campaign-0x071-mode2-part0` and `-part1` are superseded duplicates with other values (registry field `superseded_by`).
  They still resolve by name. Do not use them in the same trial as the `camp-0x071-*` set.
- A Mode 2 injection does not need a pending request. It needs the callback, which the first map open of the session registers.
  It must arrive after the latest map open, because each open clears the view.
- Allied Notes currency row: `xi-trial` with your own leased pair. Stage the balance on your own character (LSB hint: `!addcurrency allied_notes <n>`).
- Campaign Arbiter and union menus: `xi-trial` with your own leased pair, if the deployed image ships the [S] NPC scripts.
  The vendored tree is partial, so check the image first. Otherwise use a synthetic event overlay on `xi-survey`.
- Battle start, end, retreat and unit-result lines: no LSB Campaign battle engine. Use fixture `campaign-battle-lines-82` on `xi-survey`.
  It sends GM `messageSpecial` zone messages (s2c 0x02A) in Jugner Forest [S] (zone 82).

## Paired-trial recipe (Region Info panels)

Preconditions: launcher baseline profile with verified settings, `server:lock` through `synthetic_provider.py lock acquire`, one leased pair, any town.
Use one Kuluu build and one reference per step. Capture both clients after each step.

1. Open Region Info > Campaign. Capture the pending help line and the absence of panels. Move the cursor to an area marker; expect no panel.
2. With the map open, run `python3 scripts/synthetic_provider.py inject-command --delay 10 camp-0x071-z00 camp-0x071-z13`. Keep the map open.
   Expect: marker icons by owner, battle colour on flagged areas, and `campresu` plus `allied` with no marker selected.
3. Move to a San d'Oria, Bastok or Windurst marker. Expect `campsan` with emblem, reconnaissance text, morale and prosperity bars.
4. Move to one area marker, then to a second area marker. Expect `camparea` with owner banner, fortifications and resources `n/m`, four influence bars and the heroism gauge.
   Record whether the second marker updates the panel (open question 2).
5. Inject `camp-0x071-hdr`. Expect the `allied` value to change and markers to keep their state.
6. Close and reopen the map without injecting. Expect the pending line and no panels.
7. Relog. Open the map and inject `camp-0x071-z00` alone. Expect no marker change and no panels. Then inject `camp-0x071-z13`.
8. Cleanup: relog, then `lock release`.

## Proposed rows

| Family | Scenario | Suggested status | Reason class |
|---|---|---|---|
| menus | Region Info > Campaign: marker owner icons and battle colour after a complete 0x071 Mode 2 (synthetic provider) | missing | needs-fix |
| menus | Region Info > Campaign: `campresu` controlled-area counts and `allied` Allied Notes with no marker selected (synthetic provider) | missing | needs-fix |
| menus | Region Info > Campaign: `campsan` nation panel on a nation marker (synthetic provider) | missing | needs-fix |
| menus | Region Info > Campaign: `camparea` area panel and heroism gauge on an area marker (synthetic provider) | missing | needs-fix |
| menus | Region Info > Campaign: first part only (ZoneOffset 0) leaves the pending state (synthetic provider) | untested | undecided |
| menus | Region Info > Campaign: header-only 0x071 updates Allied Notes and keeps markers (synthetic provider) | missing | needs-fix |
| menus | Region Info > Campaign: reopening the map clears panels until the next complete 0x071 (synthetic provider) | untested | undecided |
| content | Campaign Arbiter menu and information submenu, Bastok Markets [S] | untested | undecided |
| content | Campaign union registration and transfer menus | untested | undecided |
| content | Campaign battle start, end and retreat messages, Jugner Forest [S] (synthetic provider) | untested | undecided |
| status | Allied Tags status icon and name | untested | undecided |

Kuluu ignores 0x071, so the two `untested` Region Info rows may coincide by accident. Score them only from a paired trial.

## Proposed mechanism Beads

1. Decode s2c 0x071 Mode 2 into a Campaign snapshot.
   - Design: owner `kuluu-session` decode and snapshot, consumed by the Region Info plugin.
     Contract `CampaignInfluence { allied_notes: i32, controlled: [u8; 4], nations: [CampaignNation; 7], zones: [CampaignZone; 26] }`.
     Assemble by ZoneOffset; publish a refresh only when ZoneOffset + 13 >= 26. Keep the last block across map closes. Reset on logout.
     Profile: baseline.
   - Acceptance: decoder tests for each field and bit range in F1 and F4; tests for part 0 only (no refresh), part 0 then 13, and header only.
2. Region Info Campaign view lifecycle.
   - Design: owner `ConquestProviderPlugin` and `region_maps.rs`. Send c2s 0x05A on each map open.
     Clear the visible Campaign view on open; show data only after the next refresh. Order: ingest before the Region Info presenter update.
   - Acceptance: system tests for open, refresh, close and reopen; composition check that Conquest, Besieged and Colonization pages are unchanged.
3. Campaign markers and panels.
   - Design: target plugin in the Region Info presenter group (extends `kuluu-next-zdd.23.13`).
     Draw marker icon by owner and battle state; `campresu`, `allied`, `campsan` and `camparea` from the selector rules in F4.
     Use Bevy UI flexbox, shared spacing tokens and Kuluu-owned assets. Use reference frames for order, grouping and rough proportion only.
   - Acceptance: rendered checks against the paired trial steps 2-5; the pending state keeps no panel.
4. Synthetic Campaign battle messages (harness only).
   - Design: owner `scripts/synthetic-provider`. Add zone-message fixtures for Jugner Forest [S] dialog ids 7302-7305 and 7293.
     Label them "synthetic provider (not LSB-produced behaviour)". No Kuluu change.
   - Acceptance: fixtures registered with provenance; one paired trial shows both clients print the lines.
   - Status: fixture `campaign-battle-lines-82` registered (kuluu-next-f6s0.27.61.4); paired trial open.
5. Consolidate duplicate 0x071 fixtures (harness only).
   - Design: keep one set (`camp-0x071-*`) and mark `campaign-0x071-mode2-part0/1` as aliases. Update gap 222 triage references.
   - Acceptance: registry check passes; the recipe names one set.
   - Status: done (kuluu-next-f6s0.27.61.4). Gap 222 in the registry names `camp-0x071-*`; part0/1 carry `superseded_by`.

## Paired-trial recipe (battle lines)

Fixture `campaign-battle-lines-82` (gm-command, bundle `kuluu-next-4y3c`), recorded by survey-485f-h88 on 2026-12-02.
Source: zone 82 dialog table `ROM/24/19.DAT` (SHA256 `557a4e08...8c028c23`), entry index = message id.

1. `!zone 82`. Any position works; the line resolves against the current zone's table.
2. Send one GM line at a time and capture the chat log in both clients after each:
   `!exec player:messageSpecial(7302)`, `(7304)`, `(7305)`, `(7293, 0, 12, 0)`, `(7294, 1, 7, 1)`, `(7303)`.
3. Expect, in order:
   - "A Campaign battle has begun."
   - "The Beastman Confederate forces have retreated!"
   - "The Allied Forces of Altana have retreated..."
   - "San d'Orian Army Unit 12 leaves. Result: Victory"
   - "Bastokan Army freelance 7 leaves. Result: Defeat..."
   - "The Campaign battle has ended."
4. Compare text, order, chat mode and colour. Kuluu resolves the zone dialog table for 0x02A, so it should print the same lines.

Limits: text only, sent to the commanding character. No battle, troops, music or Allied Notes award.

## Open questions

1. Message texts from runtime tables are not resolved statically: category 13 entry 0x8F (title), category 10 entry 0x59 (reconnaissance ranks).
   Category 9 entry 6 is identified only through the stored frame. A live capture resolves all three.
2. When the target panel is already open, the selector skips the index update. Does `camparea` update between two area markers? Trial step 4 answers this.
3. Which marker type values map to which map positions, including nation types 42-45 for the beastman nations?
4. Retail answer to c2s 0x05A: does it always send both Mode 2 parts? LSB sends none.
5. Heroism width: the client reads bits 25-31. The LSB hint gives 8 bits from bit 24. The client contract wins for Kuluu.
6. `campresu` row labels and order come from the layout. They are not yet observed with values.
7. Does the deployed LSB image ship Campaign Arbiter and union NPC scripts for the [S] cities? Check the image read-only before staging on `xi-trial`.
8. Allied Tags status id 267 is an LSB hint. Confirm the icon and name in the status tables or in a live capture.
