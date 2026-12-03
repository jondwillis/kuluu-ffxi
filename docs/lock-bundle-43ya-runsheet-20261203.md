# Lock hold run sheet: fellow and Mog Garden event-overlay provider (bundle kuluu-next-43ya)

Author: survey-5ef9-w41n, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-43ya-paired-observations-<date>.json` and comment on each member Bead below.
Format follows the [9mxi run sheet](lock-bundle-9mxi-runsheet-20261203.md) and the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md).
Recipes: `artifacts/survey-485f/h29/spec.md` (fellow menus, Fellow Points; source-derived, unobserved) and the registry entries in `scripts/synthetic-provider/registry.json`.
Lock bundle: `kuluu-next-43ya`. It has no children. Its members are the 11 Beads it tracks (`bd dep list kuluu-next-43ya`).

## 0. Summary

| Item | Value |
| --- | --- |
| Gaps that name this bundle in `needs` | 9 (the Bead text says 8; gap 157 was added later). Section 1 |
| READY | 8: gaps 157, 384, 385, 386, 387, 437, 438, 517 |
| NOT READY | 1: gap 518 (summon and Allied Tag). Section 7 gives the missing piece |
| Overlays | All 22 Lua files (17 for the Mog Garden, Ajahkeem and Z231 fixtures, 5 for the other city fixtures) exist under `scripts/synthetic-provider/fixtures/`. `luac -p` passes on every file. No overlay had to be drafted |
| Lock hold | About 170 min of tier A and up to 45 min of tier B. Request `--ttl 4h` |
| Restarts | One map restart, right after `lock acquire`. Every overlay loads at stage time. No block needs another restart |
| Block order | P0, Z280 Mog Garden, Z231 Northern San d'Oria, Z243 Ru'Lude Gardens, then tier B Z236, Z238, Z50, Z102, P9 |
| Beads created | None. No mechanism is missing for the 8 ready gaps |

Run the mixed2 and 9mxi sheets only for their own members. Both name bundle 43ya members in passing (mixed2 B2, B4, B9, B15 and 9mxi section 1). This sheet replaces those rows.
Read `docs/lock-bundle-mixed2-paired-observations-20261203.json` and any newer `docs/9mxi-lock-bundle-paired-observations-*.json` before the hold and strike what they scored.

## 1. Members and census gaps (matched by scenario text, indices at 2026-12-03)

Index is the 0-based position in `docs/feature-census-gaps.json` `gaps`. Re-derive it by text when the file changes.

| Idx | Census scenario text (exact) | Owner Bead | Fixtures | Status | Block |
| --- | --- | --- | --- | --- | --- |
| 157 | Mog Garden: entry, Pond/Coppice/Mineral vein gathering and Garden furrows | `f6s0.24.15` | furrow, grove, vein, pond-dredger | READY (talk and trade only; entry is already scored) | Z280 |
| 384 | Mog Garden: collect a saltwater catch from the coastal fishing net | `f6s0.24.8` | coastal-net | READY | Z280 |
| 385 | Mog Garden: collect shoreline flotsam and inspect the shore after collection | `f6s0.24.8` | flotsam | READY (shore state after collection not producible) | Z280 |
| 386 | Monster rearing: choose a creature and parenting style, then observe its growth | `f6s0.27.9` | chacharoon | READY (menu round trip only; no growth) | Z280 |
| 387 | Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars | `f6s0.27.9` | chacharoon | READY (menu and update round trip only; no star balance) | Z280 |
| 437 | Adventuring Fellow: choose a combat style (13744-13755) and its acknowledgement (13756-13767), and the post-Yes 'What do you say?' query | `f6s0.27.15` | rendezvous-point-talk-779-781 | READY | Z231 |
| 438 | Adventuring Fellow: change headwear and fashionable equipment at the Rendezvous Point | `f6s0.27.15` (trial `27.15.2`) | rendezvous-point-talk-779-781 | READY | Z231 |
| 517 | Adventuring Fellow: earn Fellow Points and exchange them for fellow items | `f6s0.27.51` (trial `27.51.1`) | ajahkeem-fellow-points-10104-10106 plus staged `char_points` | READY (menu and text only; no award, no earning) | Z243 |
| 518 | Adventuring Fellow: summon in eligible past areas and refuse while under Allied Tag | `f6s0.27.2` (mechanism `27.2.7`) | fellow-0x00e-spawn-zone102 | NOT READY | Z102 (tier B, residual only) |

Members with no open gap that needs this bundle:

| Member | State | Use in this hold |
| --- | --- | --- |
| `f6s0.27.15.2` | open | Its gaps are 437 and 438. Tier B rows run the other cities (Z236, Z238, Z243 second actor, Z50) with the same engine |
| `f6s0.27.51.2` | open | Gap 641 (speech) scored 2026-12-02. One unreached item: Kuluu chat mode for 0x036 Type 2. Optional block Z102 |
| `f6s0.27.2` | open | Gap 643 (refusal lines) is scored; gaps 712 and 713 are retail-only. Only 518 remains. Section 7 |
| `f6s0.18.11.8.2.1.3` | open | Kuluu defect (event keep flag). Not a trial. Z231 step 1 observes it |
| `f6s0.27.2.7` | open | Mechanism Bead for 518. Section 7 |

Census defect to fix after the hold: gap 157 `state` starts with the text of a chat spam row ("both spam rows send bits 11/12 ..."). It names a different feature. The 157 row covers entry only, and entry is scored. Gathering and furrows stay open. The coordinator decides the rewrite.

## 2. Evidence already stored (do not repeat)

- Rendezvous Point (zone 231, `rpScen` 1): the `Call for Feliz?` prompt rows and default cursor match (9mxi hold zz21 and mixed2 w1). The battle > level report returns to the top menu with no chat line in both clients (matched).
- Different, open: the `What do you say?` menu placement (reference: 3-row scroll menu with a green signal pearl row; Kuluu: tall titled window, top right). Kuluu faded to black after Yes in mixed2 w1 (cutscene scheduler 30904, ActorHide) and reached the menu in the 9mxi hold. Z231 step 1 settles which.
- Fellow speech 0x036 and 0x043 lines, refusal lines 6403, 6633, 8004, 12385, and the `Fellow Points.` row of the memory recall menu are scored (gaps 641, 643, 642).
- Mog Garden: Green Thumb menu, entry from the exit menu and the staged mission entry are scored. No gathering, furrow, net, flotsam or Chacharoon event has run in either client.
- Not run anywhere: combat-style choice, headwear, fashion, the Ajahkeem exchange, every Mog Garden overlay.

## 3. Before the hold (P0)

Run each step in order. Stop on `held by` at any lease or lock command. Touch no fixture before the lock holds.

1. `export BEADS_ACTOR=<your actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6; mixed2 saw load 15 to 40 and lost the hold to waiting).
2. Build: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Static checks that cost no lock time (ran 2026-12-03):
   - `luac -p` on every `.lua` under `scripts/synthetic-provider/fixtures/{rendezvous-point-talk-*,ajahkeem-*,mog-garden-*}`: no output.
   - `python3 scripts/test_synthetic_provider.py`: 229 tests; 2 failures and 3 errors that exist without any change and name no 43ya fixture (`test_door_exec_commands_parse_as_lua`, `test_ancestry_inspection_ids_match_the_registry_and_sources`, three `W17Fixtures` errors).
   - `python3 scripts/synthetic_provider.py inject-command fellow-0x00e-spawn-zone102` prints `!inject synthetic/fellow-0x00e-spawn-zone102.bin`. Pass fixtures one at a time: three fixtures in one call exceeded the 136-byte GM line limit.
4. Leases: `python3 scripts/lease.py acquire --pool pair` (an `sv*` pair), one `reference-port:<n>`, one key-drive port. Record every lease id.
5. Take the lock: `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-43ya`. All overlays stage at acquire. Exit code 75 from a launcher means the host gate queued the launch: wait and re-run.
6. Restart the map once: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1 2>&1 | grep -i -E "error|Cannot open"` is empty.
7. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/ref.json`, and the same for `nat.json`.
8. Read the ids and the GM level, read only: `python3 scripts/synthetic_provider.py sql "SELECT charid, charname, gmlevel FROM chars WHERE charname IN ('<ref>','<nat>')"`. `!exec` needs gmlevel 4 or more. Raise it offline if lower: `UPDATE chars SET gmlevel=5 WHERE charname IN (...)`.
9. Check the column before the seed: `python3 scripts/synthetic_provider.py sql "SHOW COLUMNS FROM char_points LIKE 'fellow_point'"` must print one row.
10. Offline staging, both clients stopped. `<char>` is the character name:
    - Seed Fellow Points: `python3 scripts/synthetic_provider.py sql "UPDATE char_points cp JOIN chars c ON c.charid=cp.charid SET cp.fellow_point=500 WHERE c.charname='<char>'"` (517).
    - Place both characters at the first block: `python3 scripts/synthetic_provider.py place <char> mog-garden-furrow-1012-1014`. Run `place` for each character. It refuses an online character.
11. Launch settings: baseline profile, 1280x720, no texture pack, addon or overlay, same Clipping Plane, Kuluu Minimum graphics at 30 FPS. Record the effective settings once. Run `mkdir -p "$HOME/Library/Application Support/kuluu"` first: without it Kuluu prints `Map markers: save failed` into the chat and hides dialogue (mixed2).
12. Launch both clients with `--character`:
    - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --reference-root reference/xi-on-anything --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
    - Kuluu (no `--server`: argparse reads it as a prefix of `--server-ports`): `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_AGENT_LISTEN=/tmp/<actor>.sock FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002`
    - Record both PIDs. The agent socket appears only after zone-in.

### Rules for every block

- Both clients, same inputs, same order. Reference first, then Kuluu. One GM command per line, sent once, at least 3 s apart.
- `!pos` takes `x y z zone` and no heading. A trailing number is read as a player name (`Player named 190 not found`). Face the actor with the agent `move heading` command or turn in the client. After a cross-zone `!zone` or `!pos`, send a second in-zone `!pos`.
- Keep each `!exec` line under 130 bytes. Section 4 gives the byte count of every line.
- Stop each client by its own PID: `kill <pid>`, `kill -9 <pid>` after 10 s, then `ps -p <pid>`. Never `pkill -f`. Wait 45 s or more before a relaunch: a killed Kuluu leaves a stale map session for about 4 minutes.
- The reference remembers menu cursor positions and skips disabled rows. Kuluu starts at the top. Press Up or Down to the same row before each capture and read the focused row in each frame. Do not chain Enter counts.
- Reference chat lines can drop right after `!pos`. Resend the selector and read the chat log (`chat_log`) before a capture.
- Capture a frame after each prompt and each list page in both clients. Reference packets: `xi.packets.last(false,0x32)` (event start; event id is the u16 at 0x0C), `xi.packets.last(true,0x5b)` (event update or end; option is the u32 at offset 8) and `xi.packets.last(false,0x5c)` (the overlay reply) in a control-port `lua` call. Kuluu text: frames, plus `event_dialog` lines in its log.
- Reset each `syn*` and `rpScen` variable to 0 at the end of its block. Lock release resets the database. Do not hand-restore rows it restores.

## 4. GM lines

Byte counts are UTF-8 counts of the text. `<N>` is one digit. Pace lines 3 s apart.

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| G01 | `!zone 280` | 9 | Mog Garden (skip when `place` started the character there) |
| G02 | `!exec for i=17924128,17924150 do local n=GetNPCByID(i) if n then n:setStatus(0) end end` | 87 | Reveal every Mog Garden actor. Send once, first in Z280 (registry `staging.commands`) |
| G03 | `!pos 3 0.1 2.053 280` | 20 | Furrows (actor 1 at 5.136 0.1 2.053) |
| G04 | `!pos -12 0.5 0.9 280` | 20 | Groves (17924131 and 17924132) |
| G05 | `!pos 8 -1.6 17.7 280` | 20 | Mineral veins (17924139 and 17924140) |
| G06 | `!pos 0.5 1.0 11.889 280` | 23 | Pond Dredger (17924147) |
| G07 | `!pos 18 1.883 -28 280` | 21 | Coastal Fishing Net (17924149) |
| G08 | `!pos 10.722 1.5 -18.4 280` | 25 | Flotsam (17924150) |
| G09 | `!pos -9 0.4 8 280` | 17 | Chacharoon (17924231) |
| G10 | `!exec player:setLocalVar('synS',<N>)` | 34 | Talk preset N |
| G11 | `!exec player:setLocalVar('synT',<N>)` | 34 | Trade preset N |
| G12 | `!exec player:setLocalVar('synU',<N>)` | 34 | Update reply preset N |
| G13 | `!additem 4096 4` | 15 | Trade stock (any item; the trade preset reads only the first item id) |
| G14 | `!zone 231` | 9 | Northern San d'Oria |
| G15 | `!pos 108.392 -0.199 -11.292 231` | 31 | Rendezvous Point 17723650 (actor at 108.392 -0.199 -13.292) |
| G16 | `!exec player:setLocalVar('rpScen',<N>)` | 36 | Rendezvous Point scenario N (1 to 8) |
| G17 | `!exec player:setLocalVar('synU2',64)` | 36 | Combat-style list mask override (probe: bit 6 should hide no row) |
| G18 | `!exec player:setLocalVar('rpEcho',1)` | 36 | Answer every other option (probe; use only for a stalled step) |
| G19 | `!zone 243` | 9 | Ru'Lude Gardens |
| G20 | `!pos -33.15 0 -57 243` | 21 | Ajahkeem 17772771 (actor at -33.150 0.002 -59.202) |
| G21 | `!pos -38.248 0.001 -62.122 243` | 30 | Second Rendezvous Point 17772728 (tier B) |
| G22 | `!zone 236` | 9 | Port Bastok (tier B) |
| G23 | `!pos 55.801 8.499 -238.68 236` | 29 | Rendezvous Point 17744036 |
| G24 | `!zone 238` | 9 | Windurst Waters (tier B) |
| G25 | `!pos 135.305 -0.394 -4.296 238` | 30 | Rendezvous Point 17752323 |
| G26 | `!zone 50` | 8 | Aht Urhgan Whitegate (tier B) |
| G27 | `!pos -102 0 -64 50` | 18 | Rendezvous Point 16982634 |
| G28 | `!zone 102` | 9 | La Theine Plateau (optional) |
| G29 | `!pos 345 24.1 -33.5 102` | 23 | Fellow speech stand-in position |
| G30 | `!inject synthetic/fellow-0x00e-spawn-zone102.bin` | 48 | Spawn Synthfellow (optional) |
| G31 | `!inject synthetic/fellow-speech-0x036-6574-type2.bin` | 52 | Speech Type 2 (optional) |

The city poses for G21, G23, G25 and G27 move the registry `staging.pos` two yalms along z toward the actor (actor z plus the fixture note). They are unvalidated: use `place`-style distance by eye and re-aim.

## 5. Order and why

Order: P0, Z280, Z231, Z243, then tier B Z236, Z238, Z50, Z102, P9. Each zone is entered once. The `place` step puts both characters in Z280, so no `!zone` is sent first. Ajahkeem and the second Rendezvous Point share zone 243, so tier B Z243 costs no zone change. Reference runs first at every step. Kuluu repeats the same input in the same order.
Tier A members run in full. Tier B rows run only when more than 45 min of the hold remain.

## 6. Blocks

All expected results are `unknown, observe` unless a source is named. A "(h29)" tag marks source-derived text from `artifacts/survey-485f/h29/spec.md`: Kuluu's own event VM ran the pinned bytecode, so the Kuluu leg should show the same frames and the reference leg is the unobserved part.

### Z280 Mog Garden (gaps 157, 384, 385, 386, 387; tier A; about 70 min)

Mount files, all under `scripts/synthetic-provider/fixtures/<fixture>/` and mounted into `/server/scripts/zones/Mog_Garden/npcs/` at stage time (they override the stock scripts of the same name; the stock image has none for these actors):

| Fixture | Files | Actors |
| --- | --- | --- |
| `mog-garden-furrow-1012-1014` | `Garden_Furrow.lua`, `Garden_Furrow_2.lua`, `Garden_Furrow_3.lua` | 17924128 to 17924130 |
| `mog-garden-grove-1017-1032` | `Arboreal_Grove.lua`, `_2`, `_3`, `_4` | 17924131 to 17924134 |
| `mog-garden-vein-1041-1056` | `Mineral_Vein.lua`, `_2`, `_3`, `_4` | 17924139 to 17924142 |
| `mog-garden-pond-dredger-1003` | `Pond_Dredger.lua` | 17924147 |
| `mog-garden-coastal-net-1005` | `Coastal_Fishing_Net.lua` | 17924149 |
| `mog-garden-flotsam-1065` | `Flotsam.lua` | 17924150 |
| `mog-garden-chacharoon-1075` | `Chacharoon.lua` | 17924231, 17924232 |

Start: both characters were placed here offline. Send G02 once and wait 5 s; the actors appear in both clients. Send G13 once.

| Step | Pose | Ordered inputs | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 Furrows | G03; Talk to Garden Furrow (17924128) | G10 with 1, Talk (query 7342; read rank and the growth line). G10 with 2, 3, 4, 5, 6, 8 in turn, Talk each time. Cancel at each query. Then G11 with 1 (seed trade, send after G13), Trade the first item; G11 with 2 (refusal), 3, 4 | Frame per prompt, chat log after each Talk | 157 |
| 2 Groves | G04; Talk to the grove actor 17924132 | G10 with 1 to 5 in turn, Talk each time (query 7372; rows Prune / Multiple prunings / Nothing). Choose Nothing. G11 with 1 and 2 (Trade, refusal 7378) | Frame per list and per line | 157 |
| 3 Veins | G05; Talk to the vein actor 17924139 | G10 with 1, 2, 3 (7385, 7387, serum 7386, last excavation), Talk each time. G11 with 1 and 2 | Frame per prompt | 157 |
| 4 Pond | G06; Talk to Pond Dredger | G10 with 1 (query 7399 Raise the net?, answer No, Talk again, answer Yes), G10 with 2 (bait line). G11 with 1, 2, 3 (Trade; 7403 already baited; refusal 7405) | Frame per prompt; reference `xi.packets.last(true,0x5b)` after No and after Yes (No sends 0x40000000) | 157 |
| 5 Net | G07; Talk to Coastal Fishing Net | G10 with 1 (7410 rank, 7399; No then Yes), G10 with 2 (bait line), G11 with 1, 2, 3 (Trade 1004; 7405 on refusal) | Frame per prompt | 384 |
| 6 Flotsam | G08; Talk to Flotsam | G10 with 1 (7411, query 7412 Pick it up / Leave it be; answer Leave, Talk again, answer Pick). G10 with 2 (item in p0: query 7413 Posthaste / Wait, then 7414) | Frame per prompt | 385 |
| 7 Chacharoon | G09; Talk to Chacharoon | G10 with 1 to 5 in turn (Talk 8607, query 8609; read the rows; choose Nothing). G10 with 3 then G12 with 2, Talk, choose the cheering row (8616, event update, then 8617 rank). Reply preset 1 and 3 (G12) each with one repeat of the cheer row. Cancel out of each query | Frame per prompt; reference `xi.packets.last(false,0x5c)` after the cheer row | 386, 387 |

Step 7 note: the star balance and cost slots are probes (registry `probe_variant`). Score text, row order and the update round trip. Do not score numbers. Result scenes 2047 to 2074 are not producible.
Cleanup: G10 and G11 with 0, G12 with 0.

Expected (static; unobserved): furrow Talk shows the stage text from p7 with the time line from p3 (hours and minutes for 5400 s, minutes only for 1800 s). The garden query rows come from the pinned zone 280 text file (fid 85615, text 7342, 7372, 7387, 7399, 8607 to 8628).

### Z231 Northern San d'Oria (gaps 437, 438; tier A; about 45 min)

Overlay: `scripts/synthetic-provider/fixtures/rendezvous-point-talk-779-781/Rendezvous_Point.lua`, mounted at `/server/scripts/zones/Northern_San_dOria/npcs/Rendezvous_Point.lua` at stage time. It overrides the stock script of that name. Scenario mode (`rpScen` 1 to 8) answers each event update by `option & 0xFF`, so one hold reaches every branch.
Both clients send G14, then G15 (reference first). Zone-in shows an Abyssea dialog in some zones: dismiss it (reference Enter, Kuluu `end_event`).

| Step | Ordered inputs | Capture | Scores |
| --- | --- | --- | --- |
| 1 Post-Yes query | G16 with 1. Talk. `Call for Feliz?`: answer Yes (cursor starts on Not now, press Up). Wait 20 s. Record whether `What do you say?` opens. If Kuluu faded to black and ended the event, end any leftover event, Talk a second time and wait 20 s, then record both outcomes | Frame at 2 s, 8 s and 20 s in each client; Kuluu log for scheduler 30904 and `event_ended` | 437 |
| 2 Level report | In `What do you say?` open the battle row, then `Tell me your level and combat style`, twice (two round trips; option 0x01000007 then 0x05000007) | `xi.packets.last(true,0x5b)` and `(false,0x5c)` after each (h29: slot 6 = 542, level 30, style 2) | 437 |
| 3 Combat styles | Battle > combat styles row (option 10; reply hides rows with mask 0x38, so three rows). Read the lead-in line, then `Which do you recommend?` and the rows. Pick Attacker: the acknowledgement line (13756 to 13767 range) and option 514 | Frame per list; `0x5b` option after the pick | 437 |
| 4 Full style list | Back at the top, G17, repeat step 3. Expect six style rows (probe: bit 6 hides none). Pick another row. Then G17 with value 0 is not possible: reset with G16 for the next step | Frame per list | 437 |
| 5 Headwear | G16 with 1. Appearances row, headwear row (option 11; reply mask 0xFC00 hides Dummy rows 10 to 15). Read `You don't like my headwear?` and the personality 3 list (current headwear row, nine helms, `No headwear at all`). Pick row 1: `I'll change it, then.`, option 259, return to the top menu | Frame per list; `0x5b` option | 438 |
| 6 Other personalities | G16 with 2 (personality 12), repeat step 5 and read the list (texts 13964 and following). G16 with 8 (personality 1, race 0), repeat | Frame per list | 438 |
| 7 Fashion | G16 with 1. Appearances > fashionable equipment (option 12): `So, what do you think would suit me?`, `What equipment looks best?` with `I'm not really sure. / Body / Hands / Legs / Feet / None`. Body: option 269 and the reaction line. None: `...` and option 1293. `I'm not really sure.`: no update, back to the top | Frame per list; `0x5b` option after each | 438 |
| 8 Leave | `Never mind` or the leave line: `Then I'll be leaving. See you around.` | Frame | 437 |
| 9 Hide mask (optional) | G16 with 5 (top menu hide mask 0x3E leaves only `Never mind`). Talk, Yes, read the rows | Frame | 437 |

Probes and limits: hide masks p1 and p2 are undecoded. The overlay replies only the traced options. If a step stalls with no reply in the reference, send G18 once and repeat that step, and record that the echo route was used.
Cleanup: G16 with 0.

### Z243 Ru'Lude Gardens (gap 517; tier A; about 35 min)

Overlay: `scripts/synthetic-provider/fixtures/ajahkeem-fellow-points-10104-10106/Ajahkeem.lua`, mounted at `/server/scripts/zones/RuLude_Gardens/npcs/Ajahkeem.lua` at stage time. Staging: `char_points.fellow_point` is 500 (set in P0 step 10). Prices live in the event script (h29), so the update reply preset is not needed.
Send G19, then G20.

| Step | Ordered inputs | Capture | Scores |
| --- | --- | --- | --- |
| 1 Currencies | Open Status > Currencies. Read `Fellow Points` (expect 500) and its help text (75.DAT 752). Record digit grouping and row position | Frame per client | 517 |
| 2 Exchange walk | G10 with 1 (balance 500). Talk: unlock-style lines (14296), `What would you like to do?` Nothing / Spend my fellow points; `Spend fellow points on what?` (14299). Items for myself: `Which item? (Your points: 500)` rows of 30, 30, 300, 300, 30000 x3. Items for my fellow: item types, Miscellaneous list. Modifying my fellow: five rows and the glamorize body-part list | Frame per list page, with the scroll bar and cursor row | 517 |
| 3 Confirm | Pick a 30-point row: `Is this really what you want?` then `Are you sure?` (default No). Answer No once. Repeat and answer Yes once | `0x5b` option (h29: row 1 = 17) | 517 |
| 4 Refusal | Pick a 30000-point row: expect `You do not have sufficient fellow points.` and a return to menu 14301 with no packet | Frame; `0x5b` before and after (none sent) | 517 |
| 5 Zero balance | G10 with 2 (p0 0). Talk, Spend, Items for myself, pick any row | Frame | 517 |
| 6 Other events | G10 with 4 (event 10104, unlock lines 14293, 14294), then G10 with 5 (10106, purpose undecoded) | Frame | 517 |
| 7 Currencies again | Open Currencies. Confirm the balance is still 500 (no points are spent: the overlay awards nothing and spends nothing) | Frame | 517 |

Cleanup: G10 with 0. No SQL restore: `lock release` resets `char_points`.
Limits: no item is awarded, earning is not simulated, result lines 14311 to 14324 are server-sent and are not produced.

### Tier B: other cities, same engine (member `f6s0.27.15.2`, about 25 min, no gap)

Overlay files exist: `rendezvous-point-talk-347-351` (zone 236, actor 17744036), `-903-915` (zone 238, 17752323), `-10069-10072` (zone 243, actors 17772728 and 17772729), `-964-966` (zone 50, 16982634; menu event 966). Same mechanism: G16 with 1, Talk, and the Z231 steps 1, 2 and 5 only.
Order: tier B Z243 second actor right after the Ajahkeem block (G21), then G22 and G23, then G24 and G25, then G26 and G27. Positions are unvalidated (registry `staging.pos` moved two yalms toward the actor). Record any actor that is not in range.
Scores no census gap. Record into the member Bead `f6s0.27.15.2` only.

### Tier B: Z102 La Theine Plateau (gap 518 residual and member `f6s0.27.51.2`, about 15 min)

Send G28 and G29, then G30. Next send G31 for the one unreached item of gap 641 (Kuluu chat mode for 0x036 Type 2; reference mode 144). Read the chat colour and mode in each client. Do not run the refusal lines again: gap 643 scored them.
Zone out to clear the entity. The server never knew it.

## 7. NOT READY: gap 518 (summon in eligible past areas; refuse under Allied Tag)

Missing piece: an observable source for the two half-claims. Evidence:
- The pinned DATs and DLL contain no Allied Tag refusal string and no eligible-area list. Census gaps 712 (refusal message) and 713 (eligible areas) are already `retail-only`.
- The spawn half and the zone 102 speech and refusal lines are scored by gaps 641 and 643 (survey-e1c4-zz73). The look defect of the spawned fellow is Bead `fk50.107`.
- LSB has no fellow entity, and summon is a signal pearl item use, so no Lua overlay or `!inject` reproduces the server decision.
- `!setallegiance` stages Allied Tag, but nothing in the client reacts to it for a fellow.

Nothing in this hold can move the gap. Mechanism Bead `kuluu-next-f6s0.27.2.7` stays the owner of the residual. No new Bead is created: the existing Bead already states the blocker. Suggested coordinator action: split the gap text into the scored spawn half and the retail-only refusal half, then drop `needs` from 518. The optional Z102 block above covers the only open observable (speech Type 2).

## 8. Fixture and tooling checks (all done offline, 2026-12-03)

| Item | Check | Result |
| --- | --- | --- |
| Overlay syntax | `luac -p` on 22 files (5 city files, 4 grove, 4 vein, 3 furrow, pond, net, flotsam, Chacharoon, Ajahkeem, Rendezvous Point 779-781; the city copies include the bis actor) | pass |
| Registry | each fixture above has a `lock_bundle` of `kuluu-next-43ya` | present |
| `scripts/synthetic_provider.py` | `lock acquire/release/status/baseline`, `place`, `sql`, `creds`, `inject-command`, `encode`, `render` | present (`--help`) |
| Run tools | `scripts/lease.py`, `run-reference.py`, `run-client.py`, `hub_push.py`, `slash_line.py`, `wait_for.py`, `camera_view.py` | present |
| Inject lines | `inject-command` for `fellow-0x00e-spawn-zone102` and the four refusal fixtures | prints `!inject synthetic/<id>.bin` |
| Not verifiable offline | `char_points.fellow_point` column and `gmlevel` needed for `!exec` | P0 steps 8 and 9 check them first |

## 9. After the hold

1. Run each block cleanup. Check `docker ps -a` for a looping project after the release.
2. `python3 scripts/synthetic_provider.py lock release`. Confirm the baseline checksum.
3. Stop both clients by PID. Never use `pkill -f`.
4. `python3 scripts/lease.py release <lease>` for each lease taken. Never `--all`.
5. Write `docs/lock-bundle-43ya-paired-observations-<date>.json`: per gap, status, reason class (`needs-fix`, `intentional`, `undecided`) and evidence paths. Include host, game hash, reference commit, settings, and the label `synthetic provider (not LSB-produced behaviour)`.
6. Comment the result path on each member Bead named above and on `kuluu-next-43ya`.
