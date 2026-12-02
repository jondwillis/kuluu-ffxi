# Besieged client surfaces: static research (2026-12-02)

Census gap 221, "Besieged: attack announcements, Imperial Standing, morale gauge and battle HUD".
Family `content`. Owner Bead `kuluu-next-f6s0.27.60`. Worker `survey-e1c4-zr`.
Static research only. No client ran and no lease was taken. Nothing here is a paired observation.

## Sources

- Pinned reference `reference/xi-on-anything` at `4cb22de`: `generated/all/funcs_*.c` and `generated/FFXiMain.unpacked.dll`.
  Addresses are guest addresses in that build. The generated C was read as evidence. No code was copied.
- Game `30261102_0` at `build/game-installs/30261102_0`.
  Al Zahbi (zone 48) dialog table file id 6468 resolves through `ROM4/VTABLE4.DAT` and `FTABLE4.DAT` to `ROM4/0/121.DAT` (8259 entries, XOR 0x80).
  Layout archive `ROM/119/51.DAT` (480 `menu` layout names).
- Earlier static work, reused after a check of the addresses below:
  `docs/survey-485f-r1-content-mechanisms-20261201.json` (`mechanisms.besieged`, `fixture_recipes`),
  `docs/synthetic-provider.md` "Besieged state display" (survey-e1c4-wi),
  `scripts/synthetic-provider/registry.json` fixtures `besieged-0x05e-region-info`, `zone-msg-besieged-48-*`, `besieged-cutscenes-alzahbi`, `music-0x05f-*`.
- Stored reference observation: `docs/slash-command-november-followup-observations.json` `region_maps` (Bead kuluu-next-zdd.23.8).
  A cold `/besiegemap` sent c2s 0x05A (4 bytes) and received s2c 0x05E (180) and 0x071 (204). The page showed Orders, Battle Status, markers and an Imperial Standing box.
- Staging hints, not authorities:
  LSB `vendor/server` `src/map/packets/s2c/0x05e_conquest.h` and `.cpp` (GPL, field names and bit widths);
  read-only listing of the `xi-trial-map-1` image (LSB `73e01519`) on 2026-12-02;
  Square Enix May 12, 2025 update post (https://www.playonline.com/ff11us/topics/backnumber/202505/development.html):
  "Tackle stronger beastmen threats in Besieged with the new morale gauge feature".

## Findings

### F1. s2c 0x05E carries the Besieged block (Region Info only)

- Handler `0x100998a0` is registered for opcode 0x5E at `0x100945d4` (`funcs_010.c:86908`, body `funcs_010.c:127893`).
  It calls the one-shot callback at `[0x10489044]` with packet offset 4, then clears the pointer. Without a pending request it does nothing.
- Callback `0x101e96c0` (`funcs_034.c:34605`) copies 0x2C dwords (176 bytes, packet 0x04-0xB3) to `0x1066474c`.
  It stores a time stamp in `0x10664744` and sets the received flag `0x10664740`.
  Buffer offset = packet offset - 4. The Besieged block is at buffer 0x9C-0xAF (packet 0xA0-0xB3).
- Request `0x10098010` sends c2s 0x05A. A last 0x05E 120 or fewer clock units old skips the request (`0x101e9600`, per survey-485f-r1).
- Data getter `0x101e9ad0` (`funcs_034.c:36796`), mode 1 = Besieged:
  - not received (`0x10664740` = 0): message table category 9 entry 6, returns null;
  - u32 at packet 0x9C (`0x106647e4`, LSB `Unknown9C`) = 0: category 9 entry 5, returns null;
  - otherwise returns the buffer. Mode 0 (Conquest) tests the byte at packet 0x98 (`0x106647e0`) instead.
  - Category 9 is a runtime-filled table (`0x10372df0` → `0x10579810`). Its entry texts are not resolved statically.
- Astral Candescence: when packet 0x9C is non-zero, the callback resets the 34-entry marker table at `0x103822b8`.
  It then highlights marker `(overview & 3) + 1` (flag bit 4, byte 0x13) (`0x101e9705`-`0x101e9737`).

### F2. Layouts and draw paths

- Layout table entries (name, object slot): `beseige1` `0x103757e8` → `0x10664810`, `beseige2` `0x10375814` → `0x10664814`,
  `imperial` `0x10375840` → `0x10664818`. `imperial` uses the same flag words as `conq3pts` (Conquest points box).
- The November `ROM/119/51.DAT` has no other Besieged layout. No layout name contains `sieg`, `mora` or `bsg`.
- Selection `0x101e9b40` (`funcs_034.c:37030`):
  map cursor on a marker with id 0x1E-0x20 closes `beseige1` and opens `beseige2` with stronghold index id - 0x1E (`0x101e9c27`).
  Any other marker closes `beseige2` and opens `beseige1`. When data is available it also opens `imperial` (`0x101e9c6c`).
- `beseige1` overview, draw `0x101eaf90` (`funcs_034.c:46820`), reads the overview u32 at packet 0xA0:
  Al Zahbi orders bits 2-3 select an icon (`[table + 0x5c8 + orders*4]`).
  Three rows via helper `0x101ead90`: Mamook level bits 4-7 and orders bits 16-18,
  Halvung level bits 8-11 and orders 19-21, Arrapago level bits 12-15 and orders 22-24.
- `beseige2` stronghold, draw `0x101eb210` (`funcs_034.c:48062`), reads the u32 at packet 0xA4 + 4*index:
  - header icon `[table + 0x5d8 + index*4]`;
  - Forces bits 3-10 printed with `"%d"` (`0x10353ff0`) and drawn as a bar by `0x101eb0c0`.
    The bar has three tiers: below 100, 100-199 (second segment (forces-100)/101), and 200 or more (overflow colour `0x80707000`);
  - Orders bits 0-2 and Level bits 11-14 via `0x101ead90`;
  - a 4-bit count at bits 15-18 and a 4-bit count at bits 19-22, each printed with `"%d"` (`0x101eb365`, `0x101eb3a3`).
- Bit layout difference from the LSB lead: LSB `besiegedstronghold_t` puts `MirrorDestroyed` at bit 15, `Mirrors` at 16-19 and `Prisoners` at 20-23.
  This build reads 4-bit counts at bits 15-18 and 19-22. Treat the client read as the contract. The meaning of each count needs a paired trial.
- `imperial` box, draw `0x101eb3f0` (`funcs_034.c:49073`): reads the u32 at packet 0xB0 (`[buffer + 0xac]`) and prints it with `"%10d"` (`0x10352cbc`).
  This settles the open note in fixture `besieged-0x05e-region-info`: the box reads Imperial Standing from 0x05E.
- Chat commands `/besiegemap` and `/bmap` share command id 0x51 and open Region Info mode 1 (`0x1007d330` → `0x101e8f50`), per survey-e1c4-wi.

### F3. Attack announcements are zone text

- Al Zahbi table file id 6468, decoded 2026-12-02:
  7773 "Al Zahbi is under attack!", 7774-7776 breach lines per beastman force, 7777 "They are advancing on the Imperial capital!",
  7778-7781 martial law and defence calls, 7782-7796 commander speeches, 7797-7800 general capture, fall and Candescence loss,
  7801-7816 victory lines, 7817-7821 "<general> has fallen.", 7822 "All forces to the Hall of Binding! ...".
  7823-7825 are `DEBUG:` lines. 7773-7816 have no prompt code. 7817-7822 end with the 0x7F 0x31 prompt code.
- The client prints them through the generic zone-text path (0x02A family). No Besieged-specific opcode exists. The retail opcode is unverified.
- Imperial Standing gain uses zone text 7760 "The prisoner is free. Your Imperial Standing has increased!".
  Battle message `ROM/27/72.DAT` 54 is the Besieged points line (census `battle-message.expedition`).

### F4. Imperial Standing in Status > Currencies

- s2c 0x113 Currencies page. Label 180 "Imperial Standing", help 766. Kuluu reads i32 at body offset 120 (`kuluu-render/src/hud/currencies.rs:376`).
  Accolades (label 522, help 1093) are on Currencies 2 (s2c 0x118, u16 at 144, `currencies.rs:514`).
- Scorecard rows "Status > Currencies page and row help" and "Currencies 2" are matched. No row covers a non-zero Imperial Standing value.

### F5. Morale gauge and battle HUD: no client surface found in this build

- No DLL string contains `morale` (survey-e1c4-wi). No Besieged layout exists besides `beseige1`, `beseige2` and `imperial` (F2).
- A byte scan on 2026-12-02 found no Besieged morale text. It covered files up to 6 MB, plain, XOR 0x80 and NOT.
  It scanned `ROM4`, `ROM/25`-`28`, `ROM/119`, `ROM/165`, `ROM/176`, `ROM/180`, `ROM/181` and `ROM/300`-`387`. The ToAU zone dialogs 48, 50-52, 61, 62, 65, 66, 68 and 79 were also checked.
  Hits were unrelated (Assault "Breaking Morale", NPC lore, French text).
- This contradicts the May 2025 Square Enix post. Possible explanations: the gauge reuses a generic surface (status effect, zone text, event parameters), or the text is in an unscanned DAT.
  It stays an open question, not a confirmed absence.

### F6. Trial server provider (LSB 73e01519, read-only image listing)

- 0x05E: LSB sets `Unknown9C` = 1 and fills `ImperialStanding` from the character's `imperial_standing` points. So the Besieged page and `imperial` box render on stock LSB.
  Overview and stronghold fields come from C++ `besieged::` getters, which surveys report as fixed stubs. Their exact stock bytes need a packet capture.
- `/server/scripts/globals/besieged.lua`: Astral Candescence returns 1 (Lua TODO), plus shop, badge, runic portal and assault helpers.
  The mob and ally lifecycle hooks are empty. No attack schedule, morale or battle state exists.
- GM commands present: `cs.lua`, `setmusic.lua`, `addcurrency.lua`. No `besieged` command.
- Non-zero Besieged state needs the c2s 0x05A shim (Bead kuluu-next-f6s0.27.65, in progress). Injected 0x05E is ignored outside a pending request.

## Kuluu today

| Surface | Kuluu state | Location |
|---|---|---|
| 0x05E decode | Conquest block only. No Besieged block, `Unknown9C` or Imperial Standing. | `ffxi-proto/src/decode/conquest.rs:7-47`; `kuluu-session/src/session/mod.rs:2327` |
| 0x05A request | Sent once per character and zone generation while in zone. Not on page open, and no 120-unit guard. Accepts unsolicited 0x05E. | `kuluu/src/view_native/conquest.rs:163-188`; `kuluu-session/src/session/codec.rs:1173` |
| Besieged page | Map image 53416, headings "Orders:", "Battle Status:", "Imperial Standing" box. Data-pending only: no values, markers, cursor, or beseige1/beseige2 switch. | `kuluu-render/src/hud/region_maps.rs:1-10, 77-97` |
| Unavailable messages | None (category 9 entries 5 and 6 not drawn). | — |
| `/besiegemap`, `/bmap` | Open the Besieged page. | `kuluu/src/view_native/slash_commands.rs:1026-1032` |
| Imperial Standing (Currencies) | i32 at 0x113 offset 120. Page matched. | `kuluu-render/src/hud/currencies.rs:376` |
| Attack announcements | Generic zone-text path for 0x027/0x02A. No Besieged code needed. | `kuluu-session/src/session/mod.rs:7063-7069` |
| Siege music | Generic 0x05F slot handling. | `kuluu-session/src/session/mod.rs:2149-2154` |
| Besieged nameplate markers | Team codes 0x20-0x27 return `BESIEGED_EVEN`/`ODD`. | `kuluu-render/src/nameplate_marker.rs:59-60, 182-190` |
| Morale gauge, battle HUD | None (no reference surface found). | — |

Current owners: Region Info pages kuluu-next-zdd.23.13 (`RegionInfoMenuPlugin`, `ConquestProviderPlugin`); Currencies kuluu-next-zdd.9.2.

## Trial recipe

Preconditions: `python3 scripts/hub_push.py --sync`; reference baseline profile with verified effective settings;
lease two trial characters (one per client) and the server clock with `scripts/lease.py`.
Record host, game hash, reference commit, settings and scenario.

### T1. Stock LSB (xi-trial or lock server, no shim)

1. Both characters outdoors, no party. GM: `!addcurrency imperial_standing 1000` on each.
2. Capture packets on both clients. Open Region Info > Besieged (or `/bmap`).
   Expect c2s 0x05A, s2c 0x05E (180). Save the 0x05E payload: it records the stock bytes at 0x98-0xB3.
3. Frame: `beseige1` overview (Al Zahbi orders icon, three stronghold rows) and the `imperial` box with 1000.
4. Move the map cursor to each stronghold marker (ids 0x1E-0x20). Frame `beseige2`: Forces number and bar, orders, level, two counts.
5. Escape, reopen at once. Expect no 0x05A (guard). Wait about 60 s, reopen, and record when 0x05A returns. This sizes the 120-unit guard.
6. Status > Currencies: frame the Imperial Standing row at 1000.

### T2. Lock server with the shim (needs kuluu-next-f6s0.27.65)

1. `XI_SURVEY_SHIM_IMAGE=... python3 scripts/synthetic_provider.py lock acquire --note kuluu-next-f6s0.27.60`, then `shim enable besieged-0x05e-region-info`.
2. Repeat T1 steps 2-4. Prediction from the client read: Mamook forces 200 (top tier), Halvung 120, Arrapago 50.
   Astral Candescence marker 3 highlighted. Counts at bits 15-18 and 19-22: Mamook 6 and 14, Halvung 5 and 8, Arrapago 2 and 14.
   The fixture authored mirrors 3/2/1 and prisoners 7/4/15 with the LSB layout. A match with the prediction confirms F2.
3. Variant: stage `Unknown9C` = 0 and expect the category 9 entry 5 message and no `imperial` box.
4. `shim disable`, then `lock release`.

### T3. Announcements (zone 48)

1. Both characters `!zone 48`. For each index 7773, 7774, 7777, 7799, 7816 and 7822:
   inject `zone-msg-besieged-48-<index>` per client, or use `!exec player:messageSpecial(<index>)` (LSB GM path, opcode to confirm in the capture).
2. Capture chat-log frames and packets. Compare text, colour, line breaks and prompt behaviour (7822 has a prompt code).
3. Imperial Standing gain line: `!exec player:messageSpecial(7760)`.
4. Siege music and cutscenes stay with fixtures `music-0x05f-*` and `besieged-cutscenes-alzahbi` (Bead kuluu-next-f6s0.27.57 and this Bead).

## Proposed rows

Proposals only. They are not on the scorecard. Family `content` per the census entry.
The existing row "menus-level-2: Region Info > Besieged map and status panel" stays. M1-M5 refine it.

| # | Mechanism (one implementable piece) | Proposed scenario | Proposed status / reason class |
|---|---|---|---|
| M1 | 0x05E Besieged block decode with `Unknown9C` gate and client bit layout | Besieged: 0x05E overview, stronghold and Imperial Standing fields reach Region Info | missing / needs-fix |
| M2 | Request on page open, 120-unit refresh guard, accept only a pending reply | Besieged: Region Info request timing and unsolicited 0x05E ignored | different / needs-fix |
| M3 | `beseige1` overview panel and Astral Candescence marker | Besieged: overview panel (Al Zahbi orders, stronghold levels and orders), stock LSB | missing / needs-fix |
| M4 | `beseige2` stronghold panel, cursor switch on markers 0x1E-0x20, three-tier forces bar | Besieged: stronghold panel with forces bar and counts (shim values) | missing / needs-fix |
| M5 | `imperial` box from packet 0xB0, shown only with data | Besieged: Region Info Imperial Standing box after `!addcurrency imperial_standing 1000` | missing / needs-fix |
| M6 | Unavailable messages (category 9 entries 5 and 6) | Besieged: page with no data or `Unknown9C` = 0 | missing / needs-fix (text unresolved) |
| M7 | Generic zone text in zone 48 | Besieged: attack and outcome announcements 7773-7822 in Al Zahbi | unverified, no paired trial / undecided |
| M8 | Generic zone text and Currencies value | Besieged: Imperial Standing gain line 7760 and Currencies value | unverified / undecided |
| M9 | Generic battle message | Besieged: Besieged points line, battle message 54 | unverified / undecided |
| M10 | None identified | Besieged: morale gauge and battle HUD | unverified / undecided (no client surface found; contradicts the 2025 notice) |

Architecture direction for M1-M6: extend the Region Info plugin with a `BesiegedOverview` snapshot.
Keep the 0x05E decode in `ffxi-proto`, ingest before the Region Info refresh, and clear the pending flag on receipt. Profile: baseline.
M7-M9 reuse the generic chat and battle-message plugins. They need no new boundary.

## Open questions

1. The meaning of the counts at stronghold bits 15-18 and 19-22 (mirrors and prisoners in the LSB names), and whether LSB `MirrorDestroyed` maps to anything.
2. The texts of message table category 9 entries 5 and 6, and where the client shows them (help line or chat).
3. The length of 120 clock units in seconds (T1 step 5).
4. The stock LSB values of packet 0x98-0xB3 (T1 step 2 capture).
5. The meaning of the Al Zahbi and stronghold orders codes, and of the icons at `+0x5c8` and `+0x5d8`.
6. The retail opcode for announcements 7773-7822 and whether they also appear in zones 51 and 52 (indices 7453/7643 per the census triage).
7. How retail shows the 2025 morale gauge. Next step: scan the remaining DAT folders (`ROM/1`-`299` outside the list above, `ROM2`, `ROM3`, `ROM5`-`ROM9`).
   Also trace status-effect and event-parameter paths for a Besieged gauge.
