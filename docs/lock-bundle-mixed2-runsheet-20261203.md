# Mixed lock hold 2 run sheet: ak76, jo28, 9mxi, 43ya, sgqb, 2xn8, yzry

Author: survey-4ce9-w14, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-mixed2-paired-observations-<date>.json` and comment on each bundle Bead and owner Bead.
Predecessor: [first mixed run sheet](lock-bundle-mixed-runsheet-20261202.md). Its census indices are stale. This sheet matches gaps by scenario text.
Excluded on purpose: `kuluu-next-8nbt` (claimed by another session), `kuluu-next-obdg.2` and `kuluu-next-4y3c` (own run sheets).

## 1. What the first hold left undone

Source: [first hold results](lock-bundle-mixed-paired-observations-20261203.json).

| Result | Items |
| --- | --- |
| Matched, do not repeat | Maintenance messages (`messageSystem` 8, 35, 257-259), Master Level sync lines (0x061 plus std 324), Venture Roll vrScen 1 to 3 |
| Needs-fix, no repeat until the Kuluu fix lands | 0x027 title announce (title token not substituted), 0x075 objective HUD (countdown box, phase help rows) |
| Partial | Target header glyph per BallistaInfo (reference captured, Kuluu header missing) |
| Not run | Lobby (gap 273), fault proxy (gap 790), Venture Roll vrScen 4 to 8, Mog Segments, fellow points, Stinknix, Smithy, Geas Fete, Mog Cowboy, Style Lock (since scored by w103), ballista injections, and every other member below |

## 2. Open gaps per bundle (current census indices, matched by scenario text)

Index is the 0-based position in `docs/feature-census-gaps.json` `gaps` at 2026-12-03. Re-derive it by text if the file changed.
Gaps with `needs` naming a bundle: ak76 10, 9mxi 15, 43ya 9, jo28 4, sgqb 4, 2xn8 1, yzry 1 (44 gaps).
Status: Ready = fixture present and the route is runnable. Partial = runnable for part of the scenario. Missing = fixture missing.

| Bundle | Idx | Census scenario text | Status | Block |
| --- | --- | --- | --- | --- |
| ak76 | 797 | Target header icon for remote BallistaInfo 0-7: Kuluu header capture with id-based target selection | Ready (plus T7) | B1 |
| ak76 | 791 | Trust Ascension: Faith Points, Celestite registration and slot expansion | Partial (display ready; reply fixture missing) | B1 |
| ak76 | 792 | Vana'Bout: personal reward selection and full-hold removal (c2s 0x10D) | Partial (selection ready; removal reply missing) | B1, B19 |
| ak76 | 793 | Temenos Limbus: ??? marker models 2424 and 2422 and the 2423 to 2424 in-place change | Ready | B18 |
| ak76 | 221 | Ballista/Conflict match: Petra, Gate Breach, chevrons and results | Partial (0x053 messages 219/227 carrier missing) | B20 |
| ak76 | 702 | Ballista: Scout location with and without a Petra | Partial (Sprint/Scout entries ready) | B20 |
| ak76 | 790 | Network indicator: percentage under jitter, upstream loss, blackholes and zone change | Ready | L2, L3 |
| ak76 | 760 | Breakga (spell 365) effect, cast by a monster | Missing: s2c 0x028 mob-cast fixture | section 8 |
| ak76 | 655 | Motion stage loop count and half-clip mode (for example ROM/192/98.DAT main) | Skip: Kuluu draws no injected actor (w103) | section 8 |
| ak76 | 772 | Style Lock: server-initiated automatic unlock after an equipment-removal attack (s2c 0x11B) | Scored by w103: no rerun | none |
| jo28 | 232 | Odyssey, Sortie and Domain Invasion gauges | Ready (reference-only rows; Kuluu has no 0x075 HUD) | B1 |
| jo28 | 371 | Odyssey: collect the additional Mog Segment award at the Otherworldly Vortex | Partial (award event not producible) | B5 |
| jo28 | 446 | Domain Invasion elvorseal admission, Unity notices, battle phases and Domain Points | Ready | B11 |
| jo28 | 796 | Status > Master Levels panel with master-level state set by 0x061 (locked and highlight variants) | Ready | B1 |
| yzry | 591 | Self knockback: movement lock and displacement on the knocked-back player | Ready (GM `!mobskill`, no fixture) | B14 |
| sgqb | 619 | La Theine waterfall spray (effe/wata) sway | Ready (no gate; 30-yalm camera cull, faint mist) | B15 |
| sgqb | 622 | Particle distance fade (op 0x2E) route R2: Kazham windows br00 and br01 beside br02 and br03 | Ready (needs night) | B21 |
| sgqb | 646 | Generator kinds 0x23, 0x2C, 0x5A and 0x5C (including ROM/0/27.DAT dam0/cur0/mis0) | Ready (poses from DAT) | B15, B16 |
| sgqb | 725 | Effect stop (0x2D) on a live generator or haze field | Ready | B17 |
| 2xn8 | 273 | Expansion entitlement and update notices in the lobby | Partial (per-mask fixtures are copies, not in repo) | L2, L3 |
| 43ya | 362 | Mog Garden: collect a saltwater catch from the coastal fishing net | Ready | B9 |
| 43ya | 363 | Mog Garden: collect shoreline flotsam and inspect the shore after collection | Ready | B9 |
| 43ya | 364 | Monster rearing: choose a creature and parenting style, then observe its growth | Partial (menu only) | B9 |
| 43ya | 365 | Monster rearing: select, replace and stop Chacharoon's cheer using shining stars | Partial (menu only) | B9 |
| 43ya | 414 | Adventuring Fellow: choose a combat style and ask the fellow to report its level and style | Ready | B2 |
| 43ya | 415 | Adventuring Fellow: change headwear and fashionable equipment at the Rendezvous Point | Ready | B2 |
| 43ya | 494 | Adventuring Fellow: earn Fellow Points and exchange them for fellow items | Ready (no award) | B4 |
| 43ya | 495 | Adventuring Fellow: summon in eligible past areas and refuse while under Allied Tag | Partial (spawn recipe unvalidated) | B15 |
| 43ya | 152 | Mog Garden: entry, Pond/Coppice/Mineral vein gathering and Garden furrows | Scored 2026-12-02: no rerun | none |
| 9mxi | 389 | Venture Roll: double up, hold fast, bust and collect the table payout | Ready (vrScen 4 to 8) | B5 |
| 9mxi | 529 | Stinknix: Celestite stock, purchase and refusal | Ready | B5 |
| 9mxi | 372 | Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | Ready | B6 |
| 9mxi | 522 | Orvail Box Key: purchase and one-per-hour refusal | Ready (Rabao exchange not run) | B6, B7 |
| 9mxi | 523 | Adoulin notorious monsters: reward-box eligibility, opening and expiry | Partial (opening motion only) | B8 |
| 9mxi | 692 | Smithy Moogle: ordinary Talk, eligibility, valid and invalid trade and Moogle Iris settlement | Ready (synthetic settlement) | B3 |
| 9mxi | 536 | Erudite Moogle: exchange Elite Adventurer points for rewards | Ready (synS 6, 8 to 11 left) | B1 |
| 9mxi | 409 | Gobbie Mystery Box: trade items for tally and redeem a dial key | Ready (one alias sample) | B1 |
| 9mxi | 448 | Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending | Ready (one alias sample) | B12 |
| 9mxi | 552 | Ancestry Moogle: inspect equipment affected by a gender change | Missing: update reply for item list 12258-12261 | section 8 |
| 9mxi | 583 | Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them | Missing: working spawn route | section 8 |
| 9mxi | 444 | Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards | Ready (synthetic payout) | B10 |
| 9mxi | 445 | Escha Ru'Aun Vorseal eligibility, purchase, activation and reactivation | Ready (Kuluu legs need `kuluu-next-n2df.17`) | B11 |
| 9mxi | 150 | National Chocobo Races: registration, Official Race and Private Race | Ready (events 421-429, 450, 0x073/0x074) | B13 |
| 9mxi | 538 | Mog Cowboy: exchange bovine brands for rewards | Ready (synthetic award) | B14 |


## 3. Before the hold

Run each step in order. Stop on `held by` at any lease or lock command and do not touch a fixture before the lock holds.

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6).
2. Build once: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Lease a pair and ports: `python3 scripts/lease.py acquire --pool pair` (use `sv*` pairs), one reference control port and one key-drive port.
   For block L2 also lease `proxy-port:54310`.
4. Take the lock alone: `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note mixed2-ak76-jo28-9mxi-43ya-sgqb-2xn8-yzry`.
5. Offline staging, both characters offline:
   - `python3 scripts/synthetic_provider.py sql "UPDATE char_points SET fellow_point=500 WHERE charid IN (<ref>,<nat>)"` (494).
   - Mog Segments 6789 (371, 232): run `python3 scripts/synthetic_provider.py encode currency-mog-segments-0x118`, read its `staging` field, run that SQL for both charids.
   - `python3 scripts/synthetic_provider.py place <char> erudite-moogle-talk-3637-3638` for both characters (start in zone 230).
6. Restart the map once: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1` for `Cannot open file`.
7. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`.
8. Launch L1:
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
   - Kuluu: `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002 --server 127.0.0.1`
   - Record both PIDs now (`ps` by the launcher output, or `lsof -nP -iTCP:<port> -sTCP:LISTEN`).
9. Record effective settings once: baseline profile, no texture pack, addon or overlay; 1280x720 and the same Clipping Plane. Record unmatched ones.
10. `python3 scripts/synthetic_provider.py inject-command <fixture ...> [--delay S]` prints GM lines. `render` fills live ids ([run-time values](synthetic-provider.md#run-time-values-render)).

Rule for every row: both clients, same inputs, same order, GM lines 3 s apart (never closer). After a cross-zone `!zone` or `!pos`, send a second in-zone `!pos`.
`!immortal` acts on the current target: clear the target first. Isolated Minimum graphics at 30 FPS is the default; the saved-graphics rows say so.

### Targeting a remote PC by id (lesson from the first hold)

Tab picks the nearest NPC. `set_cursor_target` did not open the Target window. `/target <name>` in Kuluu matches Npc, Mob and Pet kinds only (`NPC_TARGET_KINDS` in `slash_commands.rs`), so it cannot select a PC.
Try in order for Kuluu:

1. Agent socket `{"cmd":"set_cursor_target","zone_id":<zone>,"target_index":<ActIndex>}`, then key-drive `{"query":"world_input"}`. The reply `target.id` must equal the injected UniqueNo.
2. If `target` is null: stand so the injected PC is the only candidate inside 6 yalms and nearer than every NPC, face it, press Tab, check `world_input` again.
3. If both fail, record a tooling gap (Kuluu id-target command) and do not score a missing Target window as a header difference.

Reference: select by id and verify with `lua game.entity(idx,'ServerId')` before each capture.

### Stopping clients (lesson from the first hold)

Kuluu `/shutdown` may not close the client. Stop each client by its own PID with `kill <pid>` (`kill -9 <pid>` after 10 s). Never use `pkill -f`. Confirm with `ps -p <pid>`.

## 4. GM chat lines

Every line is under 130 bytes (UTF-8 count of the text after the backtick; the longest is 87). Pace them at least 3 s apart.
`<char>` is counted as 15 bytes. Packet lines (`!inject synthetic/<name>.bin`) come from `inject-command`. Placeholders N and the item ids change per row, with no length change over 3 digits.

| Id | Sender | Line | Bytes | Use |
| --- | --- | --- | --- | --- |
| G01 | all | `!setplayerlevel 99` | 18 | Level 99 for G796, G371 and Trust Ascension. Restore the saved level in cleanup. |
| G02 | all | `!setallegiance 6` | 16 | 797 stage; sent by each character on itself. |
| G03 | all | `!setallegiance 1` | 16 | 797 and 221 restore. |
| G04 | each viewer | `!inject synthetic/nb0-Abcdefghijklmno.bin` | 41 | 797 header injection, one line per BallistaInfo 0 to 7 (name `nb<N>-<char>`). |
| G05 | each viewer | `!inject synthetic/nbt7-Abcdefghijklmno.bin` | 42 | 797 T7 injection (GM-hide Flags2 b28 with Flags3 b23). |
| G06 | all | `!exec player:setLocalVar('synS',7)` | 34 | Selector preset N (Erudite, Rendezvous Point, Chacharoon, Ajahkeem, Stinknix). |
| G07 | all | `!exec player:setLocalVar('synS',0)` | 34 | Selector cleanup. |
| G08 | all | `!exec player:setLocalVar('vrScen',5)` | 36 | Venture Roll scenario N (5 to 8). |
| G09 | all | `!exec player:setLocalVar('synPrice',1000)` | 41 | Stinknix probe price. |
| G10 | all | `!exec player:setLocalVar('synC',4096)` | 37 | Stinknix probe item id. |
| G11 | all | `!additem 2677 12` | 16 | Mog Cowboy cards. |
| G12 | all | `!exec player:setLocalVar('synAward',1)` | 38 | Mog Cowboy award route. |
| G13 | all | `!exec player:setLocalVar('synSettle',1)` | 39 | Smithy settlement route. |
| G14 | all | `!additem 9949 2` | 15 | Smithy Moogle Iris. |
| G15 | all | `!additem 20663` | 14 | Smithy valid weapon. |
| G16 | all | `!exec for i=17924128,17924150 do local n=GetNPCByID(i) if n then n:setStatus(0) end end` | 87 | Reveal Mog Garden actors. |
| G17 | all | `!addcurrency escha_silt 1000` | 28 | Geas Fete payout stage. |
| G18 | all | `!exec player:setLocalVar('gfReward',2)` | 38 | Geas Fete payout route. |
| G19 | all | `!addkeyitem 2895` | 16 | Geas Fete key item. |
| G20 | all | `!exec player:setLocalVar('vsScen',12)` | 37 | Dremi and Shiftrix scenario N (1 to 12). |
| G21 | all | `!pos -499.454 0 -371.542 70 64` | 30 | Example pose line with heading; a second in-zone `!pos` follows every `!zone` or cross-zone `!pos`. |
| G22 | all | `!zone 289` | 9 | Zone change. |
| G23 | all | `!pos 0 -43.775 -238 289` | 23 | Escha Ru'Aun pose. |
| G24 | all | `!naga` | 5 | Domain Invasion naga scene. |
| G25 | all | `!addkeyitem 3361` | 16 | Trust Ascension Cipher Bracelet. |
| G26 | all | `!addkeyitem 3375` | 16 | Trust Ascension Celestite Case. |
| G27 | all | `!delkeyitem 3375` | 16 | Trust Ascension cleanup. |
| G28 | all | `!delkeyitem 3361` | 16 | Trust Ascension cleanup. |
| G29 | GM | `!exec GetNPCByID(17797321):setStatus(0)` | 39 | Reveal the Coordinator Moogle (zone 249). |
| G30 | GM | `!exec GetNPCByID(17846757):setStatus(0)` | 39 | Reveal the Ceizak NM box (zone 261). |
| G31 | all | `!mobskill 424 17186834` | 22 | Knockback skill on the Tunnel Worm id; verify the live id first. |
| G32 | all | `!exec GetNPCByID(16843054):openDoor(20)` | 39 | Promyvion-Holla door _0g1. |
| G33 | all | `!addtime 3600` | 13 | Absolute Earth-second offset (see 622 route); zone out and in after each use. |
| G34 | all | `!exec player:messageSystem(8,30)` | 32 | Maintenance check (already matched; not repeated). |
| G35 | all | `!immortal` | 9 | Clear the target first. |
| G36 | all | `!setplayerlevel 1` | 17 | 591 setup (restore to 99 after). |
| G37 | all | `!exec player:setLocalVar('synU',1)` | 34 | Reply preset N. |
| G38 | all | `!exec player:setLocalVar('rpScen',1)` | 36 | Rendezvous Point scenario N (1 to 8). |
| G39 | all | `!exec player:setLocalVar('gfRefuse',2)` | 38 | Geas Fete refusal route. |
| G40 | all | `!exec player:setLocalVar('synT',1)` | 34 | Coastal net trade preset N (1 to 3). |
| G41 | all | `!exec player:setLocalVar('synE',0)` | 34 | Smithy override clear. |

## 5. Run order (L1, zones in this order)

Order: 230, 231, 234, 237, 243, 245, 247, 256, 261, 280, 288, 289, 291, 70, 100, 102, 191, 16, 37, 249, 104, 250. Each zone is entered once.
Packet-only members (797, 791, 792 panels, 796, 232) run in B1, with no zone move. Night-clock work (622) is last, because `!addtime` shifts the clock for the rest of the hold.
Tier A blocks come first. Tier B blocks run only if more than 60 minutes of the 4 h lock remain. Tier A: B1 to B6, B9, B12 to B14, B18, B20. Tier B: B7, B8, B10, B11, B15 to B17, B19, B21.
Every row needs a screenshot per prompt or list page in both clients unless noted. "SQL" cleanup means that `lock release` resets the database.

### B1 Zone 230 Southern San d'Oria and packet-only members (tier A)

| Idx | Fixture and pose | Ordered inputs, both clients | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 797 and T7 | `nameplate-0x00d-remote-alleg6-bi0` to `bi7`, T7 by `render` bits. Section 6.1 | Section 6.1 | Target header crop per BallistaInfo, `world_input` readback | 797: Target header icon for remote BallistaInfo 0-7 | G03 on both |
| 796 | Party of two. `master-level-locked-0x061`, `-highlight-0x061`, `-unlocked-0x061`, `std-message-324-master-level-sync` | 1. G01. 2. Form a party. 3. Inject locked, open Status > Master Levels, read rows. 4. Inject highlight, reopen. 5. Inject unlocked, reopen. Key-drive Status with `{"key":..}`; take a screenshot after each step | Screenshot per state | 796: Status > Master Levels panel with master-level state set by 0x061 (locked and highlight variants) | Disband |
| 536 | `erudite-moogle-talk-3637-3638`, actor 17719720, placed `!pos 26 2.1 -5.1 230 216`. Reveal: `!exec GetNPCByID(17719720):setPos(24.0, 2.1, -4.0, 216)`, `:setUntargetable(false)`, `:setStatus(0)` | For N in 6, 8, 9, 10, 11: G06 with N, Talk, read lines, open the list, pick rows 0, 1, 8 on synS 9. synS 6 first-visit lines 16746 to 16763 | Screenshot per prompt and list | 536: Erudite Moogle: exchange Elite Adventurer points for rewards (synS 6, 8 to 11) | G07 |
| 409 | `gobbie-mystrix-presets-4000-4014`, `!pos 106 4 53.5 230 128` | Trade the tally item, step presets 4000 to 4014 | Screenshot per preset | 409: Gobbie Mystery Box: trade items for tally and redeem a dial key (one alias sample) | SQL |
| 791 | Mog House of 230. `trust-ascension-points-0x08e` and its variants. Section 6.2 | Section 6.2 | Screenshot per menu | 791: Trust Ascension display part only | G27, G28 |
| 792 | Any zone. `roe-activelog-0x111-slots-43-62`, `vanabout-plaudits-0x110`, `roe-plaudits-0x110` and `-zero`. Section 6.3 | Section 6.3 | Screenshot per page, c2s log | 792: Vana'Bout: personal reward selection and full-hold removal (panel half) | Inject `roe-activelog-0x111-empty`, `roe-plaudits-0x110-zero` |
| 232 | Reference rows: `objective-rows-ffff`, `objective-rows-fffe-negative`, `objective-scoreboard`, `objective-help-behemoth`, then `objective-help-close`, `objective-clear-empty` | `inject-command` each, 3 s apart; read the HUD. Kuluu draws no 0x075 HUD (first hold): take one screenshot per injection to confirm | Screenshot per injection | 232: Odyssey, Sortie and Domain Invasion gauges | Inject `objective-clear-empty` |

### B2 Zone 231 Northern San d'Oria (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 414, 415 | `rendezvous-point-talk-779-781`, actor 17723650, `!pos 108.392 -0.199 -11.292 231 190` | 1. Talk, answer Yes. 2. Battle, then level and style (twice). 3. For N in 1 to 8: G38 with N, Talk. 4. Appearances > Combat styles, pick one. 5. Headwear, change, keep. 6. Fashion: Body, None, not sure. Use G06 and G37 for presets | Screenshot per prompt and list; `xi.packets.last(true,0x5b)` and `(true,0x5c)` on the reference | 414: choose a combat style and ask the fellow to report its level and style. 415: change headwear and fashionable equipment | G07 and `rpScen` 0 |

### B3 Zone 234 Bastok Mines, Zone 237 Metalworks (tier A)

Zone 234 first, then 237.

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 448 (B12) | `keturah-talk-546-550`, `!pos 26.761 0.871 -92.187 234 44` | Talk, record every menu | Screenshot per menu | 448: Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending (one alias sample, menu part) | SQL |
| 692 (B3) | `smithy-moogle-talk-1057`, actor 17748198, `!pos -82.82 2.0 -28.5 237 64` | 1. Talk. 2. Trade Hume M Boots (1058 p0 0). 3. G14, G15, G13. 4. Trade 20663 with Iris (valid). 5. Trade Hume M Boots (invalid). 6. `!delitem 9949`, trade 20663 (no Iris). Read the printed option; if not 1 set `synYes` to it and repeat step 4 | Screenshot per prompt | 692: Smithy Moogle: ordinary Talk, eligibility, valid and invalid trade and Moogle Iris settlement | `synSettle` 0, G41 |

### B4 Zone 243 Ru'Lude Gardens (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 494 | `ajahkeem-fellow-points-10104-10106`, actor 17772771, `!pos -33.15 0 -57 243 64`; `currency-fellow-points-0x113` | 1. G06 with 1, G37. 2. Talk, Spend, Items for myself, read the 500 balance, pick a row, confirm. 3. G06 with 2, repeat (balance 0 refusal). 4. Inject 0x113, open Currencies | Screenshot per page | 494: earn Fellow Points and exchange them for fellow items (menu and text only; no award) | G07, SQL |

### B5 Zone 245 Lower Jeuno (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 389 | `venture-roll-game-table-talk-10073-10075`, actor 17780925, `!pos -55 4.999 -69.3 245 227`; `venture-roll-seat-names-0x05d` | For N in 4 to 8 (wait/Esc, double up, hold fast, bust, collect): G08 with N, Talk, answer every prompt. Then inject 0x05D. Vana time-independent | Screenshot per prompt | 389: Venture Roll: double up, hold fast, bust and collect the table payout | `vrScen` 0 |
| 529 | `stinknix-shop-20070-20071`, actor 17780841, `!pos -51.072 5.149 -119.2 245 177` | 1. Talk with synS 0, record the seven rows. 2. G09, G10, Talk, buy, then try with too little gil. 3. G06 with 1, then 2 (events 20070, 20071) | Screenshot per page | 529: Stinknix: Celestite stock, purchase and refusal | G07 |
| 371, 232 | `currency-mog-segments-0x118`, `battle-msg-824-moogle-segments`, `odyssey-sheol-segment-award-7249` | 1. Open Status > Currencies 2 (6789 from SQL). 2. Inject message 824. 3. Inject 7249. Award event is unidentified (limit): record the lines | Screenshot and chat log | 371: Odyssey: collect the additional Mog Segment award at the Otherworldly Vortex (currency half) | SQL |

### B6 Zone 247 Rabao, B7 Zone 256 Western Adoulin (tier A for B6, tier B for B7)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 372 and 522 (exchange) | `rabao-segment-exchange-2001`, actor 17789079, `!pos 3 8 117.5 247 64`; `odyssey-gaol-amplifier-line-7259` | 1. Talk (events 2000 to 2010). 2. Amplifier menu (12208, 12239). 3. Inject line 7259 | Screenshot per page | 372: Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points. 522: Orvail Box Key (Rabao Mog Segment exchange) | SQL |
| 522 (B7) | `shabi-talk-5300`, actor 17826177, `!pos 26 -0.15 -99 256 128` | 1. Talk. 2. Buy a key. 3. Talk again at once and record whether Kuluu offers a refusal choice (reference is silent) | Screenshot per prompt | 522: Orvail Box Key: purchase and one-per-hour refusal (refusal half) | SQL |

### B8 Zone 261 Ceizak Battlegrounds (tier B)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 523 | `adoulin-nm-box-ceizak-5005`, actor 17846757. `!additem 1065`. G30, then place with `!exec GetNPCByID(17846757):setPos(<x>,<y>,<z>,0)` next to the player | Talk (event 5005). Capture the opening motion with `scripts/capture_windows.py` at 30 fps for 5 s on saved graphics | Burst and screenshot | 523: Adoulin notorious monsters: reward-box opening (eligibility and expiry not producible) | `setStatus(xi.status.DISAPPEAR)` |

### B9 Zone 280 Mog Garden (tier A)

Run G16 first. All actors reveal at once.

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 362 | `mog-garden-coastal-net-1005`, actor 17924149, `!pos 18 1.883 -28 280 0` | G06 with 1, Talk (7410, 7399, No then Yes); G06 with 2 (bait line); G40 with 1, 2, 3 (Trade, baited, refusal 7405) | Screenshot per prompt | 362: collect a saltwater catch from the coastal fishing net (Talk and Trade only) | G07, SQL |
| 363 | `mog-garden-flotsam-1065`, actor 17924150, `!pos 10.722 1.5 -18.4 280 0` | Talk (1065) with an item in p0, Dispose, read the result | Screenshot per prompt | 363: collect shoreline flotsam and inspect the shore after collection | SQL |
| 364, 365 | `mog-garden-chacharoon-1075`, `!pos -9 0.4 8 280 0` | G06 with 1 to 5 in turn (talk 8607, query 8609). G06 with 3 then G37 with 2 (cheer row 6: 8616, update round trip, then 8617) | Screenshot per prompt; `xi.packets.last(true,0x5c)` | 364 and 365: menu round trip only (no creature, stars or growth) | G07 |

### B10 Zone 288 Escha Zi'tah (tier B)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 444 | `grimslight-talk-900`, actor 17957420, `!pos -494.02 -0.34 136.41 288 64`; `geas-fete-qm-affi-register-9200-9708`, actor 17957437, `!pos -238 0 609.5 288 64` (use `place` or `!pos`) | 1. G19, Talk Grimslight (event 900). 2. Talk the ??? 17957437, proffer menu, Yes. 3. G39, repeat (refusal reopens menu after 7689). 4. G17, G18 before the Yes; read 7713 and 7715 and Status > Currencies 2. 5. Talk Affi 17957449 with `synS` path `vsXSilt` 30 for the 7483 refusal. 6. `rdS` 1, Talk 17957450 | Screenshot per prompt | 444: Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards (synthetic payout) | `gfReward` 0, `gfRefuse` 0, SQL |

### B11 Zone 289 Escha Ru'Aun and Zone 291 Reisenjima (tier B)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 445 | `dremi-talk-9700-9704`, actor 17961711, `!pos -10 -34 -457 289 64`. Zone 291 `vorseal-shiftrix-9700-9704`, actor 17969977, `!pos -502 -19.4 -484 291 128` | For N in 1 to 12: G20 with N, Talk Dremi (state initialises at Talk; set `vsReset` 1 to repeat). Then repeat at Shiftrix in 291. Kuluu legs need `kuluu-next-n2df.17`: record Kuluu failures against it | Screenshot per prompt | 445: Escha Ru'Aun Vorseal eligibility, purchase, activation and reactivation | `vsScen` 0 |
| 446 | G23, G24; `di-fence-blue-naga`, `di-fence-clear`, `di-participating-7772`, `di-elvorseal-receive-7607`, `di-elvorseal-fade-7607`, `di-evaluation-7767`, `di-points-7789`, `di-critical-mass-7786`, `unity-tabulation-begin-7041` | G22 (289), G23, second G23, G24. Inject the fence, then each text fixture 3 s apart; read chat | Screenshot and chat log | 446: Domain Invasion elvorseal admission, Unity notices, battle phases and Domain Points | Inject `di-fence-clear` |

### B12 to B14 Chocobo Circuit, West Ronfaure (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 150 (B13) | Zone 70 `alangriche-talk-420-429-450`, actor 17063941, `!pos -499.454 0 -371.542 70 64`; zone 70 `chocobet-clerk-talk-212`, `!pos -311.232 -4 -428 70 130`; `chocobet-odds-0x073` | 1. Talk, events 421 to 429, 450 (420 is scored). 2. Registration prompts. 3. Chocobet clerk, inject odds | Screenshot per prompt | 150: National Chocobo Races: registration, Official Race and Private Race | SQL |
| 538 (B14) | Zone 100 `mog-cowboy-talk-71-78`, actor 17187573, `!pos -143.343 -59.835 233.347 100 193` | G11, G12, Talk, pick a prize, answer Giddy-up; read `Event 72 ended with option N.` | Screenshot per page | 538: Mog Cowboy: exchange bovine brands for rewards (synthetic award) | `synAward` 0, SQL |
| 591 (B14) | Zone 100, Tunnel Worm id 17186834 (check live), pose near (-252, 317, -57) | 1. G36. 2. Engage the worm. 3. Clear the GM target. 4. G31 (skill 424). 5. Hold a movement key during the shove. 6. Repeat on both clients. Alternative: skill 685 Sprout Spin in zone 106 or 107 | 60 fps video, saved graphics | 591: Self knockback: movement lock and displacement on the knocked-back player | Restore the level with G01 |

### B15 Zone 102 La Theine and B16 Zone 191 Dangruf Wadi (tier B)

Camera method: `scripts/camera_view.py` on both clients, then `scripts/capture_windows.py` at 30 fps, 10 s per pose, saved graphics.
Poses are from [emitter positions](emitter-positions-20261202.md). The Kuluu side has no 0x2C parser (`dwfc.5.6`): expect a difference with no geyser drawn.

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 619 (B15) | `!pos 379.45 51.86 294.24 102 139` (wta4, first), `!pos 364.07 67.65 306.87 102 11` (wta2), `!pos 405.37 70.68 318.05 102 96` (wat7) | No gate except a 30-yalm camera cull ([w25](sgqb-spray-gate-research-20261203.md)). Any Vana time; no `!addtime`. Any weather; if rain (6, 7), `!setweather 0` and zone in. Per pose: camera eye within 25 yalms, pitched at the emitter; wait 7 s; 10 s burst. Find the faint grey mist by frame differencing | Burst per pose | 619: La Theine waterfall spray (effe/wata) sway | Natural weather returns |
| 646 (B16) | `!pos -426.21 4.1 -4.3 191 171` (kan1, NPC 17559913), `!pos -236.07 4.0 527.13 191 11` (kan2, 17559914), `!pos -472.81 4.43 192.19 191 192` (kan3, 17559915) | Walk each pose once first (poses use collision floor, not navmesh). The 0x2C `wave` plays only in server-triggered kan1..kan3; LSB never sends them ([w29](sgqb-spray-gate-research-20261203.md#kan-scheduler-trigger)). Per pose: camera at the wave; t0 = `!exec GetNPCByID(<npc>):entityAnimationPacket('kanN')` (fallback: type `!inject synthetic/dangruf-kan1-0x038.bin`, `-kan2-`, `-kan3-` on the matching pose; fixtures `dangruf-kan1-0x038`, `dangruf-kan2-0x038`, `dangruf-kan3-0x038`, layout in w29); 30 fps from t0 to t0 + 48 s, wave expected t0 + 15..24 s; wait 50 s before the next. Also cast Cure on self for 0x5C. Steam bursts: with GM protection, enter `!pos -133.1 3 133.2 191`, `!pos -213.1 3 93.3 191`, `!pos -66.8 3 533.4 191` ([w25](sgqb-spray-gate-research-20261203.md)) | 48 s burst per kan pose, 0x038 log times | 646: Generator kinds 0x23, 0x2C, 0x5A and 0x5C | none |
| 495 (B15) | `fellow-0x00e-spawn-zone102`, `!pos 345 24.1 -33.5 102 64`; `zone-msg-fellow-refusal-102-6403`, `-6633`, `-8004`, `-12385` | `!zone 102`, second `!pos`, inject the 0x00E fellow, then each refusal 3 s apart | Screenshot per line | 495: Adventuring Fellow: summon in eligible past areas and refuse while under Allied Tag (spawn recipe unvalidated) | `!setallegiance 0` per the fixture |

### B17 Zone 16 Promyvion-Holla (tier B)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 725 | Door `_0g1` (npc 16843054). `promyvion-door-0g1-open-close-exec`; fallback `promyvion-door-0g1-0x00e-open-8`, `-close-9`. `!pos -279.97 0.54 274 16 64` | 1. Check `!exec player:printToPlayer(tostring(GetNPCByID(16843054)))` does not print nil. 2. Idle 10 s. 3. G32 on both clients within 1 s (t0). 4. Burst from t0 + 19 s to t0 + 27 s. Fallback: inject open-8, wait 20 s, inject close-9 | 30 fps burst, 0x00E log times, close sound | 725: Effect stop (0x2D) on a live generator or haze field. Kuluu is expected to draw no swirl: `needs-fix` | none |

### B18 Zone 37 Temenos (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 793 | `temenos-qqq-0x00e`, actor 16929269, `!pos 588 0.5 57.5 37 64` | 1. Zone, second `!pos`. 2. Inject. 3. `render temenos-qqq-0x00e --set 32:u8=<A> --name tq-<A>` for animation bytes A in 0, 1, 2, 3. 4. Model variants: `--set 52:u16=2422` and `--set 52:u16=2424`. 5. In-place change: inject the 2423 packet, wait 3 s, inject the same actor rendered with 2424. 6. Compare to a stock ??? in another zone | Still frame per variant, saved graphics | 793: Temenos Limbus: ??? marker models 2424 and 2422 and the 2423 to 2424 in-place change | `!zone 230` |

### B19 Zone 249 Mhaura (tier B)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 792 | `coordinator-moogle-talk-404`, actor 17797321, `!pos -22 -8 92 249 64`. G29 after each map start | 1. Talk 1 (p0 1029): 8405 round 5, query 8408; overall rewards (8429); exemplar row (8420, 8422); No, then Yes. 2. Read `xi.packets.last(true,0x5b)`: bits 0 to 5 = 2, bits 16 to 31 = 2. 3. Talk 2 (p0 5), Talk 3 (p1 499), Talk 4 (all zero) | Screenshot per prompt, c2s log | 792: Vana'Bout: personal reward selection | none |

### B20 Zone 104 Ballista (tier A)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 702, 221 | `ballista-0x0e6-mode2-petra3`, `-petra0`, `ballista-0x0e6-mode3-rook`, `zone-msg-ballista-104-7389`, `-7390` | 1. `!zone 104`, `!setallegiance 3`. 2. Inject petra3, type `/echo <petra>`, try Sprint and Scout. 3. Inject the mode 3 Rook fixture, try Scout. 4. Inject petra0, repeat 2 and 3. 5. Observe the Petra-held command gate (code 0x17) and the Petra list column (`kuluu-next-f6s0.27.2.15`). A character with Sprint is required | Chat and screenshot per step | 702: Ballista: Scout location with and without a Petra (command entries). 221: Petra-held Sprint gate | G03 |

### B21 Zone 250 Kazham, night (tier B, last)

| Idx | Fixture and pose | Ordered inputs | Capture | Scores | Cleanup |
| --- | --- | --- | --- | --- | --- |
| 622 | No fixture. Windows br00 and br01 (flag set, singleton) beside br02 and br03 (flag clear) near (-3, -8, -99.5 to -114.5); floor y -5.5 over x 0..30; verify the pose with world input | 1. Read the Vana'diel clock (`!time`). 2. `!addtime N` (absolute Earth seconds; 1 Vana minute is 2.4 s) so the clock reads 19:20 to 05:05; zone out and in after each use (the reference resyncs at zone-in only). 3. Walk away from the windows from 30 to 40 yalms; note the distance where each fades | 30 fps burst per distance | 622: Particle distance fade (op 0x2E) route R2: Kazham windows br00 and br01 beside br02 and br03 | Release the lock; the clock resets |

## 6. Procedures

### 6.1 Target header glyph for remote BallistaInfo 0 to 7, and T7 (ak76, gap 797)

Source: first hold observation (reference header varies per BallistaInfo; bi1 red, bi2 blue, bi3 and bi4 yellow-green, bi5 purple, bi0, bi6 and bi7 green-brown) and the [gap 731 run sheet](gap-731-header-icon-runsheet-20261203.md).
Each client views the other character as the remote. So render one set of packets per viewer, with the other character's ids.

1. Place both characters in zone 230, within 6 yalms, with no NPC nearer. Do not zone after staging.
2. Read each remote's UniqueNo and ActIndex: reference `lua game.entity(idx,'ServerId')`, Kuluu `{"cmd":"snapshot"}`.
3. G02 on both characters.
4. For each viewer V and N in 0 to 7: `python3 scripts/synthetic_provider.py render nameplate-0x00d-remote-alleg6-bi<N> --id <remote id> --index <remote index> --name nb<N>-<remote char>`.
5. T7 (GM-hide Flags2 b28 with new adventurer Flags3 b23): `render nameplate-0x00d-remote-alleg6-bi0 --id .. --index .. --bit 39:4=1 --bit 42:7=1 --name nbt7-<remote char>`.
   Also T7g (GM-hide alone): `--bit 39:4=1 --name nbt7g-<remote char>`. Byte 39 bit 4 is Flags2 b28 at offset 36. Byte 42 bit 7 is Flags3 b23 at offset 40.
6. On V, for N in 0 to 7, T7, T7g: type G04 (or G05), wait 3 s, select the remote by id (section 3), wait 2 s, capture the Target window header crop. Clear the target between steps.
7. Capture the last 0x00D in the reference (`scripts/reference_packet_tap.py --port <P> install --ids 0x00D,0x037`). A real server General update restores allegiance and BallistaInfo: re-inject if one arrives.
8. G03 on both. Expected T7 header: `?` (0xA2 or `?` per the remaining flags); the 0x037 self case (pkt 0x2c b31) needs a 0x037 base fixture and is listed in section 8.
9. Score: matched when each BallistaInfo gives the same glyph and colour in both clients. A difference gets a reason class. A missing Target window is a tooling result, not a header result.

### 6.2 Trust Ascension display (ak76, gap 791)

Mog House of zone 230, level 99.

1. G01, G25, G26. Enter the Mog House. Open Status > Trust Ascension (row 13).
2. Inject `trust-ascension-points-0x08e`; open each alter ego points menu. Inject `-after-spend`, `-cap`, `-empty` in turn; screenshot each.
3. Inject `trust-ascension-equipment-0x08f-zero`, `-probe`, `-slots`; open the equipment view in and out of the Mog House.
4. Inject `trust-ascension-celestite-0x08f` before opening the Celestite row; pick the tank type. The pick sends c2s 0x0C5; LSB ignores it. Record the c2s log.
5. Cleanup: inject `trust-ascension-points-0x08e-cleanup` and `trust-ascension-equipment-0x08f-zero`; G27, G28; restore the level; zone out and in.
Not producible: Faith Points, Celestite registration reply and slot expansion (section 8).

### 6.3 Vana'Bout panels (ak76, gap 792)

1. Open Records of Eminence. Inject `roe-activelog-0x111-slots-43-62` (a full hold of 20 objectives); screenshot the list order.
2. Inject `vanabout-plaudits-0x110` and `roe-plaudits-0x110`; open the Vana'Bout row and detail; screenshot the Plaudits header.
3. Try the removal action on a row. Record the c2s 0x10D packet on both clients. LSB sends no reply (section 8).
4. Inject `roe-plaudits-0x110-zero` and `roe-activelog-0x111-empty`.

## 7. Lobby and fault proxy (separate launches, after L1)

### L2 Lobby entitlement notices (2xn8, gap 273)

Stop L1 clients by PID first. Tools: `python3 scripts/lobby_provider.py run --fixture <fixture>.json --listen 54310,54311,54312,54313 --upstream 59431,59430,59001,59002`
([lobby provider](lobby-provider.md)). Scenario table S1 to S13: [lobby notices research](lobby-expansion-notices-research-20261202.md#staged-paired-scenarios).
Fixtures: S1 to S9 need a copy of `scripts/lobby-provider/two-worlds.json` with `accounts."*".login` `expansions` and `features` set per row. Keep the copies under `build/`, not in the repository (per-mask fixtures are missing; see section 8).
S10 and S11 use `scripts/lobby-provider/lobby-error.json` with `--select-error 214|215` and `--login-error 214|215`. S12 and S13 are re-login and search-comment rows.
Per scenario: start the provider, launch both clients at `--server-ports 54310,54311,54312,54313`, screenshot login and select screens, read the reference words `[0x10457B44]` and `[0x10457B48]` over the control port. Restart each client between masks.
Cleanup: stop the provider, release `proxy-port:54310`.

### L3 Network indicator (ak76, gap 790). Run last

Follow [network indicator research](network-indicator-research-20261202.md) (schedule file and steps).

1. Place both characters in zone 230 at `159 -2 158.7` (heading 227).
2. `python3 scripts/synthetic_provider.py sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310"`.
3. `python3 scripts/fault_proxy.py run ... --schedule sched.json`; drive it with `fault_proxy.py ctl`.
4. Launch both clients on saved graphics at 30 FPS; capture the indicator per loss step.
Expected: same percentage and colour per step. Restore: stop the proxy; `lock release` restores `zone_settings`.

## 8. Fixture missing, skipped and out of scope

| Gap idx | Member | Status | Missing | Recommended Bead |
| --- | --- | --- | --- | --- |
| 760 | Breakga cast by a monster | fixture missing | s2c 0x028 Breakga cast from a mob (no fixture; `!spawnmob` caster is in obdg.2, `castSpell` untested) | Synthetic fixture: s2c 0x028 mob Breakga cast packet, owner ak76 |
| 791 | Trust Ascension Faith Points, Celestite registration, slot expansion | fixture missing (display half runs in 6.2) | Reply to c2s 0x0C5 and Faith Points staging; Kuluu builds the request in `kuluu-next-f6s0.27.2.5.2` | Synthetic fixture: s2c reply for c2s 0x0C5 and Faith Points staging |
| 792 | Vana'Bout full-hold removal reply (c2s 0x10D) | fixture missing | No s2c reply for the removal request | Synthetic fixture: s2c reply for c2s 0x10D removal |
| 552 | Ancestry Moogle item list 12258 to 12261 | fixture missing | Update reply that returns the item list (`kuluu-next-f6s0.28.22`) | Overlay update reply for the Ancestry Moogle inspect list |
| 583 | Valentine's Day decorations and Valentione NPCs | fixture missing | The registry route did not spawn a visible actor at the reference | Fixture: working Valentione NPC spawn route (gap 576 trial `kuluu-next-f6s0.27.1.1`) |
| 797 (T7 self) | 0x037 pkt 0x2c b31 self case | fixture missing | 0x037 base fixture with that bit | Fixture: s2c 0x037 base for GM-hide and new-adventurer bits |
| 273 | Per-mask lobby fixtures S1 to S9 | partial | Copies of `two-worlds.json` are made at trial time | none (made under `build/`) |
| 221 | 0x053 messages 219 and 227 carrier | fixture missing | Carrier unidentified (`kuluu-next-f6s0.27.2.20`) | Existing Bead covers it |
| 655 | Motion stage loop count | skipped | Kuluu draws no injected 0x00E actor, so no pairing (w103). Fixtures `turnclip-0x00e-*` exist | none until Kuluu draws it (`kuluu-next-dwfc.5.10`) |
| 619, 646 | Wata spray gate and Dangruf geyser | low yield | No time or weather gate found; Kuluu has no 0x2C parser | none |
| 772 | Style Lock 0x11B | scored by w103 | none | none |
| 797 (tooling) | Kuluu id-based target for a remote PC | tooling gap | `set_cursor_target` and Tab fail for the injected PC; `/target` skips PCs | Kuluu: id-target agent command that opens the Target window |

Excluded bundles and members: `kuluu-next-8nbt` (another session), `kuluu-next-obdg.2` (mob spawn, swing timing, Weapon Effect), `kuluu-next-4y3c`.

## 9. After the hold

1. Run every cleanup in the block tables. Reset the level (G01) and GM state.
2. `python3 scripts/synthetic_provider.py lock release`. Confirm the baseline checksum and that `zone_settings` is restored.
3. Stop both clients by PID (section 3). Never use `pkill -f`.
4. `python3 scripts/lease.py release <lease>` for each lease taken. Never use `--all`.
5. Write `docs/lock-bundle-mixed2-paired-observations-<date>.json`: per gap, status, reason class (`needs-fix`, `intentional`, `undecided`) and evidence paths. Include the host, game hash, reference commit, settings and fixture changes.
6. Comment the result path on each bundle Bead and each owner Bead named in the tables.
