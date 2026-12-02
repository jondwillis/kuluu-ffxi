# Monstrosity species, instincts and Pankration: static reference research

## Sources

- Census gap 229: "Monstrosity: species change, instincts and Pankration participation" (family `content`).
- Owner Bead: `kuluu-next-f6s0.27.23`. Children `.1`-`.3` open, `.4` closed. Related: `kuluu-next-fk50.4` (monster form), `kuluu-next-f6s0.27.24` (Pankration).
- Actor `survey-e1c4-zs`, 2026-12-02, Mac mini. Static reading only. No client launch, no lease, no fixture edit.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game `30261102_0`.
- Binary: `generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`.
- Recomp: `reference/xi-on-anything/generated/all/funcs_*.c`. Evidence only. The rules below are our own words. No recomp code is copied.
- Kuluu read at commit `b6c3f831`.
- Prior evidence this record builds on (not repeated in full):
  - `survey-485f-h14` static spec (Bead comment on `kuluu-next-f6s0.27.23`): 0x044 MON, 0x102 MON, 0x063 types 3/4, cost limit, DAT ids, Customization tree.
  - `docs/survey-485f-w13-monstrosity-packets-20261201.json`: live reference captures of 0x102, 0x044, 0x063 and 0x037, plus the 248 name tokens.
  - `docs/survey-485f-w8-instance-paired-observations-20261201.json`, `docs/trial-instance-content-paired-observations-20261201.json`.
- DATs from `build/game-installs/30261102_0` (ids from the install VTABLE/FTABLE):

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 55651 | Menu help lines | `ROM/165/75.DAT` | `29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b` |
| 55652 | Menu row labels | `ROM/165/76.DAT` | `ebd5bea49e55e89c74b19309c60f2835fad0f6fc089846838cc8fb9a57cc8217` |
| 55653 | Menu labels (currencies) | `ROM/165/77.DAT` | `4e188fbceba49f20cc67ee8b6cf388cfc1d93abdd00ccf756dd9a4e5a8dab06d` |
| 55669 | Monipulator species records (items `0xF000`-`0xF1FF`) | `ROM/288/67.DAT` | `0338e5a4001c449c24ffc6b581d42836f78a7b4b4cd7b9884d71b8e02134ead6` |
| 55670 | Instinct records (item `0x7400` + instinct value, w13) | `ROM/288/80.DAT` | `2d73d075f25dfb039201028da68e5cf50d120988e170cb6e78f9ce6f5e0cec0a` |

- Server (staging hint only, not an authority): deployed `xi-trial-map-1` image
  `ghcr.io/landsandboat/server@sha256:3177d4f6aeffc68968a8c2405a8ccfc57068940444840f16a1d91aeb8c5d31db`, read with `docker exec` (read-only).
  The build log has no core commit. `vendor/server` (commit `15b28f45`) is a partial tree with no `monstrosity.cpp`.

## Findings

Tags: [S] static from the pinned binary or DATs; [O] observed in prior reference frames or captures; [H] hypothesis.

### 1. The monipulator predicate

- `0x10097d50` (`funcs_010.c:113414`) answers "is the local player a monipulator" [S].
  It is true when a session word at `+0x40e66` is non-zero, or when the main job byte is 23 (MON).
  The session word is set from the zone-in packet [H: the s2c `0x00A` IsMonstrosity word that Kuluu decodes as `self_login_form`].
- 54 distinct call addresses use it (56 call lines in the recomp). They are the census of monster-mode differences. Characterized sites:

| Site | Function | Difference while a monipulator |
| --- | --- | --- |
| `0x101414ee`, `0x1014156f` | `0x10141490` (`funcs_022.c:55401`), Main Menu row builder | Row 2 becomes label 165 "Customization" with help 700 "Customize monster." Row 5 (Abilities) gets help 693 "Display monster skills and abilities." Row 12 is always "Map" (label 8, help 40), never "Mog House" (label 9). |
| `0x10141893`, `0x101418d5`, `0x1014198c` | `0x10141800` (`funcs_022.c:57039`), Main Menu row action | Status opens the MON status panel (`0x10146110`, `mp_stat`) instead of `persona`. Customization opens `0x10142fa0`. Abilities opens `mp_mnabi` instead of `abimenu`. |
| `0x10134b62`, `0x10159cb7`, `0x1015a563` | `0x10134ad0`, `0x10159bc0`, `0x1015a380` | The self action menu opens layout `mp_pmode` instead of `playermo` (the Enter-on-self menu). |
| `0x10097038` | `0x10096c90` (`funcs_010.c:104877`), defeat state machine | On defeat it opens `mp_dead` (`0x10142e60`). Help lines 694 "End this bout of Monstrosity?" and 695 "Retry in the same area?" belong to it [H: by adjacency]. |
| `0x10160b11`-`0x10160b79` | `0x101609b0` (`funcs_025.c:54454`), window restore | A window flag `0x04000000` restores the window only for a monipulator. A flag `0x08000000` restores it only for a non-monipulator. |
| `0x1014a312` | Status page dispatcher | Status page 6 takes a different branch while a monipulator. |
| `0x101a7a63` | `0x101a7a60`, macro palette | Row 5 gets state 2 while a monipulator (`mcres20`/`mcrselec`) [H: meaning of the state]. |
| `0x101f45a1` | `0x101f4490`, item use (`iuse`) | Branches on the predicate. Effect not decoded. |
| `0x1011741f` | `0x101173d0`, inventory (`fe_inven`) | Branches on the predicate. Effect not decoded. |
| `0x1014fd26` | `0x1014fcf0`, `menuwind` | Branches on the predicate. Effect not decoded. |

- `0x10226500` (`funcs_038.c:43676`) closes `abiselec`, `abimenu`, `mp_abisc` and `mp_mnabi` together [S].
- The remaining 36 sites are not decoded: `0x100202ee`, `0x10020431`, `0x100813f0`, `0x10095267`, `0x100970e5`, `0x10097214`, `0x10140ba2`,
  `0x10141688`, `0x10141726`, `0x10147710`, `0x101490ed`, `0x1014a0f0`, `0x1014a12a`, `0x1014aca3`, `0x1014b75c`, `0x1014bd43`, `0x1014cd6c`,
  `0x1014d168`, `0x1019ce9c`, `0x1019cedc`, `0x101a8963`, `0x101a898c`, `0x101a9117`, `0x101a941c`, `0x101a95a0`, `0x101a9601`, `0x101afdd0`,
  `0x101affa0`, `0x101affd0`, `0x101bafea`, `0x101f446c`, `0x101f4ba3`, `0x10224af2`, `0x10224e23`, `0x102252e2`, `0x1022cf27`.

### 2. Monstrosity layouts

Layout names are `menu    <name>` strings [S]. Openers come from string references.

| Layout | Name string | Opener or user | Role |
| --- | --- | --- | --- |
| `mp_cstm` | `0x103725b4` | `0x10145260` / closer `0x10145280` | Customization: Species, Faculties, Naming [O m3] |
| `mp_mncst` | `0x1037253c` | `0x10142fa0`, `0x10142ff0` | Species list [O m4] |
| `mp_kncst` | `0x103725a0` | `0x101445b0` | Faculties (instincts) [O m8/m9] |
| `mp_mnnm` | `0x10372564` | `0x10143810` | Naming, Descriptor 1 and 2 [O w13 c2-c7] |
| `mp_invnt` | `0x10372578` | `0x101438e0`, `0x101439a0`, `0x101439b0` | Sub-list opened from Naming [H: token list] |
| `mp_mntp2` | `0x1037258c` | `0x10143f80`, `0x101445b0` | Sub-list opened from Faculties [H: Type filter] |
| `mp_stat` | `0x10372608` | `0x10146110`, `0x10146130`, `0x1014a080` | MON status side panel [O m3] |
| `mp_mnabi` | `0x10371064` | `0x10141800` (Abilities row) | MON Abilities menu. Help 705 "Use TP to activate Monster Skills.", 706 "Activate special abilities of current monster." [H: rows] |
| `mp_abisc` | `0x10371280` | `0x10142a40` | MON ability list [H] |
| `mp_pmode` | `0x10370878` | `0x101428b0`, `0x10134ad0`, `0x10159bc0`, `0x1015a380` | MON self action menu |
| `mp_dead` | `0x10371298` | `0x10142e60` | MON defeat prompt |

### 3. Packets the client decodes or sends

- s2c `0x044` MON, c2s `0x102` MON, s2c `0x063` types 3 and 4: see the h14 spec and the w13 captures. All field claims there are confirmed live [O], except the tier byte (always 0).
- Local model swap [S]: `0x100997b0` (`funcs_010.c:127456`) runs each frame. When a flag is set it clears a 16-entry model table and applies it to the local actor (`0x100e61c0`).
  If the type 3 species (low 9 bits) is non-zero, it loads item `0xF000 + species` (file 55669). Each record table entry gives model id `value + 0x600` and two bytes. It then applies the table again.
  The look does not come from the `0x051` equipment list. The deployed server also writes `GrapIDTbl[0]` = Look and `[8]` = `0xFFFF` in `0x051` (hint).
- Party list name [S]: `0x10099730` (`funcs_010.c:127180`) scans 20 party slots of 0x70 bytes (base session `+0x57d8`).
  For a slot with a non-zero u16 at `+0x4c` and an empty name buffer at `+0x50`, it loads item `(u16 + 0x7000) & 0xFFFF` from 55669.
  A value `0x8000 | species` therefore selects item `0xF000 + species`. It builds the name in a 24-byte buffer from tokens at `+0x4e` and `+0x4f` and the species record (`0x100935c0`).
  The deployed server sends this as s2c `0x0DF` GROUP_ATTR `MonstrosityFlag = 0x8000 | species` and `MonstrosityNameId` (hint; `vendor/server/src/map/packets/s2c/0x0df_group_attr.h:46-47`).
  The writer of the slot fields in the client is not identified. This matches the observed party box "A.M. La..." [O m6].
- Remote players [S+hint]: Kuluu already decodes CHAR_PC (`0x00D`) body `0x3A` `MonstrosityFlags` (`0x8000 | species`) for the nameplate marker.
  Which source the client uses for a remote monipulator model is not established.
- s2c `0x037` bytes `0x56`/`0x57` change with the name tokens [O w13]. An injected change did not alter the nameplate. Client use is unproven.
- s2c `0x009` (hint): the deployed server sends message ids `MonstrosityCheckIn`/`MonstrosityCheckOut` with `string2 <name>`
  (`vendor/server/src/map/packets/s2c/0x009_message.cpp:93-96`). Client text not traced.

### 4. Strings

- Help (55651): 693, 694, 695, 700-708 as above. 708 "Search for people who have entered, or are currently participating in Monstrosity."
  717 "Search for monipulators ready to be engaged in belligerency." 808 "Refine search by instinct cost." 761 Infamy currency text (Teyrnon).
  762 gladiator currency text ("Suspicious Elvaan," "Suspicious Galka," "Suspicious Tarutaru"). 774 "Currency earned from participating in Pankration. Applicable NPC: \"Zandjarl.\""
- Row labels (55652): 165 "Customization". Labels (55653): 175 "Infamy", 188 "Jettons".
- Name tokens: DLL table `0x103714b8`, 248 words (w13 `naming_lists`).

### 5. Entering and leaving the Feretory

- Entry from a city Odyssean Passage and the leave menu are matched rows (`kuluu-next-f6s0.27`). Arrival area line is a separate row (`kuluu-next-yxn4.61`).
- Deployed server flow (hint): `scripts/zones/Feretory/Zone.lua` forces job MON on zone-in and clears effects except Medicated.
  Feretory NPC events: Odyssean Passage event 5 (field zone list, Belligerency cap on update), Teyrnon 7, Maccus 9 (client dialogue only),
  Aengus 13 (Belligerency), Suibhne 11 and 15 (trade unlock of species or variant), Goblin Footprint 0 and 2 (introduction).
  Relinquish ability: four `FERETORY_COUNTDOWN` messages at 3 s steps, cancelled by movement or a hostile action, then return to the entry point.
  City gladiator NPCs (`scripts/globals/monstrosity/city.lua`) run intro, chatter and menu events.

### 6. Pankration

- No Pankration participation layout, menu label or help line exists in the pinned DLL or the menu DATs. Only the Zandjarl currency line and "Jettons" exist.
- The UI widget type table (`0x103900a8`, 46 names, accessor `0x1025f610`) has a type named `pankration` at index 40, between `pvp` and `statebutton_group` [S].
  No layout that uses it was found. Its behaviour is unknown.
- The deployed server has `scripts/globals/pankration.lua` (prohibited families, soul plate data) and Zandjarl. It has no cage, registration or match flow (also h8).

## Kuluu today

| Surface | Kuluu state | Location |
| --- | --- | --- |
| Feretory zone and MYROOM alias | Handled; entry row matched | `ffxi-proto/src/decode/login.rs:31`, `ffxi-dat/src/zone_dat.rs:208` |
| Zone-in IsMonstrosity word | Decoded, stored, not used as a MON predicate | `ffxi-proto/src/decode/login.rs:81`, `kuluu-session/src/state.rs:710` |
| CHAR_PC MON flag (remote) | Decoded; drives nameplate marker `0xAB` | `ffxi-proto/src/decode/entity.rs:166`, `kuluu-session/src/state.rs:231`, `kuluu-render/src/nameplate_marker.rs:62,178` |
| Belligerency allegiance bit | Documented in status decode | `ffxi-proto/src/decode/status.rs:33`, `kuluu-render/src/nameplate_color.rs:58` |
| `0x044` MON, `0x102` MON | Absent. `0x044`/`0x102` exist for BLU/PUP only | `ffxi-proto/src/self_blue_magic.rs:5-6` |
| `0x063` types 3/4 | Dropped | `kuluu-session/src/session/mod.rs:2425` |
| `0x0DF` MonstrosityFlag/NameId | Not decoded | `ffxi-proto/src/decode/party.rs:170` |
| Species/instinct DAT ids | Constants only | `ffxi-dat/src/item_dat.rs:22-23` |
| Local monster model | Absent (human model kept) | `kuluu-render/src/look_resolver.rs`; owner `kuluu-next-fk50.4` |
| Main Menu MON rows, Customization, Species, Faculties, Naming | Absent | `kuluu-render/src/hud/menu.rs:936` |
| `mp_pmode`, `mp_mnabi`, `mp_dead`, MON status panel | Absent | none |
| `/monsterskill` | Always refuses | `kuluu/src/view_native/slash_commands.rs:764` |
| Entity list job label "MON" | Present | `kuluu/src/view_native/entity_list_hud.rs:408` |

## Trial recipe

Class: `xi-trial` (shared trial server). One leased character pair (reference and Kuluu). Take a before-dump of both characters first.
Lease accounts with `scripts/lease.py` and stop on "held by". Use the baseline reference profile. Record host, pin, game hash, settings.
Capture packets on the reference with the control-port Lua hook (w13 method). Capture Kuluu with its session log.

1. GM `!addallmonstrosity` on both characters. For a purchase branch, use `!monunlock <SPECIES>` and `!addcurrency infamy 50000` instead.
2. Enter: Port Bastok Odyssean Passage (actor 17744183), Talk, "Take me now". Capture zone-in `0x00A`, `0x044`, `0x063` 3/4, `0x0DF`, `0x037`. Frame: arrival.
3. Main Menu (minus key). Frame: row list. Compare rows 2, 5 and 12 (Customization, Abilities, Map).
4. Status row. Frame: MON status panel.
5. Abilities row. Frame: `mp_mnabi` rows. Open each row once. Frame each list.
6. Enter on self. Frame: `mp_pmode` rows.
7. Customization > Species: Rabbit to Lapinion. Capture `0x102` (mask `0x01`), `0x044`, `0x063`. Frames: list, model, nameplate, party box.
8. Faculties: open "Type >" and "Refine by cost >". Frame each. Equip Rabbit Ins. I, then Remove All. Capture `0x102` (mask `0x04`).
9. Naming: Descriptor 1 = Antinomy, Descriptor 2 = Abashed. Capture `0x102` (masks `0x08`, `0x10`) and the next `0x0DF`/`0x037`. Frame: nameplate and party box.
10. Invite the second leased monipulator to the party. Frame: party list name and the remote model and nameplate. Capture `0x00D` and `0x0DF` for the member.
11. Talk to Maccus, Aengus and Suibhne. Frame each first menu.
12. Odyssean Passage in the Feretory: pick a visited field zone. Frame: zone list and Belligerency cap prompt. Zone out. Frame: model in the field.
13. In the field, let a monster defeat the character. Frame: `mp_dead` prompt. Pick "Retry" once, then end the bout. Capture outgoing packets. Stop if the server does not respond.
14. Use Relinquish. Frame each countdown line and the return.
15. Restore both characters from the before-dumps. Release leases.

Kuluu can pair steps 2, 3, 4, 10, 11, 12 and 14 today (event VM and chat). Steps 5-9 and 13 need the implementation children. Record them as `missing`.
Pankration participation is not producible on any staged server.

## Proposed rows

Proposals only. Family `content` per the census entry. Status is the expected observation after the paired trial. Existing rows are not repeated.

| Proposed row | Expected status | Reason class | Mechanism | Owner |
| --- | --- | --- | --- | --- |
| Monstrosity: Main Menu rows while a monipulator (Customization, Abilities help, Map) | missing | needs-fix | M2 + M3 | `.23.2` |
| Monstrosity: Naming descriptor lists and name change | missing | needs-fix | M6 | new child of `.23` |
| Monstrosity: Faculties Type and Refine by cost filters | missing | needs-fix | M5 | `.23.3` |
| Monstrosity: MON status panel from the Status row | missing | needs-fix | M4 | `.23.2` |
| Monstrosity: Abilities menu and monster skill lists | missing | needs-fix | M9 | new child of `.23` |
| Monstrosity: self action menu (`mp_pmode`) | missing | needs-fix | M10 | new child of `.23` |
| Monstrosity: defeat prompt (end the bout or retry) | unobserved | undecided | M11 | new child of `.23` |
| Monstrosity: party member monipulator name in the party list | different | needs-fix | M8 | `fk50.4` or new child |
| Monstrosity: another monipulator's model and nameplate | unobserved | undecided | M7 | `fk50.4` |
| Monstrosity: Maccus, Aengus and Suibhne first menus | unobserved | undecided | event VM (existing) | `.23` |
| Monstrosity: Odyssean Passage from the Feretory and Relinquish countdown | unobserved | undecided | event VM, chat (existing) | `.23` |
| Pankration: participation UI | no row yet | undecided | none found | `.27.24` |

Mechanisms (each independently implementable):

- M1 `0x044` MON, `0x063` types 3/4 decode and `0x102` MON encode (`.23.1`).
- M2 Monipulator predicate as a session contract: zone-in IsMonstrosity word or main job 23.
- M3 Main Menu row variant keyed on M2.
- M4 MON status side panel (`mp_stat`), shared by Status and Customization.
- M5 Faculties list, filters, 12-slot grid and cost limit (`.23.3`).
- M6 Naming: token table, two descriptor lists, masks `0x08`/`0x10`.
- M7 Species look override from 55669 for the local actor (`fk50.4`); remote source open.
- M8 Party-list monipulator name from `0x0DF` flag and tokens, 24-byte buffer.
- M9 Abilities menu (`mp_mnabi`, `mp_abisc`) and `/monsterskill`.
- M10 Self action menu variant (`mp_pmode`).
- M11 Defeat prompt variant (`mp_dead`).
- M12 Window restore filter for MON-only and non-MON windows (flags `0x04000000`/`0x08000000`).

## Open questions

1. Which packet sets the session word at `+0x40e66`? Expected: `0x00A` IsMonstrosity. Check by a breakpoint read during step 2.
2. Rows and packets of `mp_pmode`, `mp_mnabi`, `mp_abisc`, `mp_dead`. Step 5, 6 and 13 frames answer the rows. The `mp_dead` reply packet is not traced.
3. Does the deployed server answer the `mp_dead` choices? Unknown; no defeat handler was read.
4. Source of a remote monipulator model: `0x00D` look or the 55669 species record keyed by `0x00D` `MonstrosityFlags`.
5. Which s2c handler writes party slot `+0x4c`/`+0x4e`/`+0x4f`? Expected `0x0DD`/`0x0DF`.
6. Meaning of the tier byte (cost limit +10/+30/+50) and which unlock raises it.
7. The 36 undecoded predicate sites. Decode them before the census of monster-mode differences is complete.
8. The `pankration` widget type: find a UI layout DAT that uses widget type 40, or record that none does.
