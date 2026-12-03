# Lock bundle kuluu-next-4y3c run sheet

Author: survey-f8a8-w43, 2026-12-02. File-only preparation. Nothing here was run.
All results from this hold carry the label `synthetic provider (not LSB-produced behaviour)`.
Fixtures are already in `scripts/synthetic-provider/registry.json` (330 fixtures, survey-485f-h1 and later).
No registry or overlay edit was needed. See "Registry check" at the end.

Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`.
2. Build Kuluu once at current `main`: `python3 scripts/cargo.py build`.
3. Lease one pair: `python3 scripts/lease.py acquire --pool pair`. Use only `sv*` pairs; `tp*` credentials are absent here.
   The lock server holds private copies named `xs<login>` (for example `xssv3ref1114`). Shared account leases do not apply on it, but keep the pair leased so no other session uses the characters.
4. Optional second pair for the two-client members (Einherjar, Limbus entry). Run sides in sequence; one pair plus one headless partner is enough.
5. Take the lock. The queue was empty when this sheet was written.
   `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-4y3c`
   - A MacBook session can use `synthetic_provider.py local lock acquire` instead when `server:lock` is held (not on the Mac mini).
6. After `lock acquire` finishes staging, restart the map once so overlays load: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1` for `Cannot open file`.
7. Write credentials for both clients:
   `python3 scripts/synthetic_provider.py creds <ref-login>.json build/synthetic-provider/creds/ref.json` and the same for `nat.json`.
8. Launch (each client, leased control and key-drive ports):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref char> --server-ports 59431,59430,59001`
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat char> --server-ports 59431,59430,59001,59002`
9. Verify effective settings (baseline profile, no texture pack, no addon) and record them once per hold.
10. Move characters with `!zone <id>` and `!pos x y z <zone>` (a bare `!pos x y z` failed in zone 103). Use `place` only while the character is offline.
11. GM level is already set by the seed (`gmlevel >= 1`).

## Capture rule for every member

For each step record, for both clients: frame, log or packet line, fixture id, label, host, Kuluu commit, reference pin, game hash.
Write results to the per-family JSON named in each member's acceptance criteria. Comment the result on the member Bead.
The coordinator scores rows. Do not edit the scorecard.

## Order by zone

Order: Lower Jeuno, any zone (Region Info, Mog House), Al Zahbi, Western Adoulin, Ceizak, Qufim, Selbina, Hazhalm, Limbus zones, mob zones, Walk of Echoes.
The "Type" column: R = reachable in both clients, P = partly reachable, X = reference only (Kuluu lacks the feature), U = under-specified or blocked.

### 1. Lower Jeuno (245)

Group start: `!zone 245`, then `!pos -52.5 5.9 -108 245` (Chatnachoq at -53.457, 5.899, -109.398).

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.58 (Maze 0x0AD) | X | Kuluu has no 0x0AD view and no picker (`.58.1` to `.58.5` open). Reference shows the lists. |
| kuluu-next-f6s0.27.58.7 (paired trial) | X | Event path only. Item path runs on xi-trial, not here. |
| kuluu-next-f6s0.27.22 (A.M.A.N. Trove) | U | See section 8. Greyson events 20082-20085 are here but the trove script is absent. |

Steps (both clients, one after the other):
1. Type `!inject synthetic/maze-0x0ad-vouchers-runes.bin`. Expected state only: vouchers 28736, 28737; runes 28800-28802, 28808.
2. Talk to Maze Mongers Shopfront (actor 17780944, fixture `maze-picker-shopfront-20001`, event 20001 with tabula and exdata params). Prefer this fixture; `.58.6` retargeted it.
   Record the picker, the voucher and rune lists, the grid, and the reply on Cancel.
3. Talk to Chatnachoq (fixture `maze-picker-chatnachoq-20030`, probe). Events 20030, then 20070 on the second Talk. Record whether either opens prvdungp. A negative result is a valid result.
4. Capture: menu frames, log lines, c2s packets on choosing a row or Cancel.
Scores: family `items` and `content`; `docs/maze-monger-paired-observations-<date>.json`.

### 2. Any zone: Region Info, currencies, Mog House

Use Lower Jeuno or any quiet zone. Do the Mog House items last in this group (enter the Mog House from a nation city or use the current zone's Mog House door).

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.61 (Campaign 0x071 mode 2) | X | Kuluu has no decoder (`.61.2` open) and the lifecycle bug `.61.3` is open. Reference shows the data. |
| kuluu-next-f6s0.27.61.5 (paired trial) | P | Both clients open the map. Kuluu shows no injected data. |
| kuluu-next-f6s0.27.60, .60.1 (Besieged) | P/U | See below. Non-zero 0x05E needs the shim. Zero state is observable now. |
| kuluu-next-f6s0.27.65 (provider answers 0x05A) | U | In progress. Shim image not built or trialled. |
| kuluu-next-f6s0.27.59 (colonization data) | U | Mode 3 needs the shim. Stage Bayld with `!addcurrency bayld <n>`. |
| kuluu-next-f6s0.27.2.5 (Trust Ascension 0x08F) | X | Kuluu has only the row label (`.2.5.1` to `.2.5.5` open). |

Steps, Campaign:
1. Open Region Info > Campaign once, close it (registers the persistent callback).
2. Reopen the Campaign map and keep it open. Preferred timed line (fits 136 bytes):
   `python3 scripts/synthetic_provider.py inject-command camp-0x071-z00 camp-0x071-z13 --delay 10`. Type the printed line, then open the map within 10 s.
   Fallback: `campaign-0x071-mode2-part0.bin` then `-part1.bin` (too long for one line; type two `!inject` lines while the map stays open).
3. `camp-0x071-hdr` refreshes only the header and fires the callback (ZoneOffset 26).
4. Read the map, results and allied pages. Stage `!addcurrency allied_notes 1234` and `!addcurrency imperial_standing <n>`; open the currencies menu and the Imperial Standing box.
5. Record the zero-state Besieged pages first (LSB answers c2s 0x05A with zero data). Do not inject 0x05E: the handler ignores it unless a request is pending.
6. Optional shim leg (only if the shim image `xi-survey-shim:73e01519` exists): `XI_SURVEY_SHIM_IMAGE=<tag>` at acquire, then `synthetic_provider.py shim enable besieged-0x05e-region-info` and `colonization-0x071-mode3`. Commands are in each member Bead. Run `shim disable` after, then release.

Steps, Trust Ascension (reference only):
1. Level 99 with key items 3361 and 3375. Inside the Mog House first.
2. Inject `trust-ascension-points-0x08e`, open Status > Trust Ascension. The first open should log c2s 0x0C6 with no 0x08F.
3. Inject `trust-ascension-equipment-0x08f-zero`, then `-probe`, then `-slots`. Repeat outside the Mog House.
Scores: families `content`, `menus`, `status`; `docs/campaign-paired-observations-<date>.json`, `docs/besieged-paired-observations-<date>.json`.

### 3. Al Zahbi (48)

Group start: `!zone 48`, stand idle out of battle. Check the Vana'diel clock first (audible change only 06:00-17:59).

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.60 (cutscenes part) | R | Generic `!cs`. Use only DAT-confirmed ids. |
| kuluu-next-f6s0.27.60.1 (announcements part) | P | Announcements need zone text; no siege state. |
| kuluu-next-f6s0.27.57 (music 0x05F) | R | No Kuluu change expected. Needs audio evidence. |

Steps:
1. `!setmusic 0 142`, then `!cs 5`, one per run, up to `!cs 13`. Restore with a zone out and back.
2. Inject in order: `music-0x05f-slot8-ignored` (no change expected), `music-0x05f-day-142`, `music-0x05f-night-142`. Record the track change delay and audio state. Zone out and back after.
Scores: family `content`, `audio`.

### 4. Western Adoulin (256)

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.59 | P | Menus reachable. Colonization data not producible (section 2). |
| kuluu-next-f6s0.27.59.2 | P | Coalition journal needs `zdd.26.3` (open) in Kuluu. Currencies reachable. |

Stage `!addcurrency bayld <n>`. Then Talk to each, both clients:
1. Task Delegator (`coalition-task-delegator-2007`, by npc id 17825848, 17825849, 17825850, 17825851 for events 2007, 2009, 2011, 2012) at `!pos -86.6 3.324 18 256`.
2. Forri-Porri (`delve-forri-porri-7600`; alternate event 7548) at `!pos 59.3 -0.75 -68.5 256`.
3. Ornery Dhole (`skirmish-ornery-dhole-7599`).
4. Record menu rows, order and reply values. Open the currencies menu and the Coalition journal.
Scores: families `status`, `quests-roe`, `content`; `docs/adoulin-paired-observations-<date>.json`.

### 5. Ceizak Battlegrounds (261)

Group start: `!zone 261`.

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.62 (Reive text) | R | Generic zone text. Fixtures are text injections. |
| kuluu-next-f6s0.27.59 (Delve fracture, extra) | R | Fixture `delve-fracture-ceizak-5501` (probe). Add if time allows. |

Steps, each client: type one `!inject` per run and record text and colour:
`reive-momentum-score-7194`, then probes `reive-momentum-text-7176`, `-7207`, `-7209`, `reive-wildskeeper-ineligible-7177`, `-started-7492`, `-strayed-7178`, `reive-momentum-row-candidate-0x075`.
Open question: whether a real reive draws any gauge widget (not producible here; record as unresolved).

### 6. Qufim Island (126)

Group start: `!zone 126`.

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.63 (Voidwatch) | R | Fixtures `voidwatch-planar-rift-6000` (rifts 6000-6002) and `voidwatch-riftworn-pyxis-6003`. |
| kuluu-next-dwfc.6.4 (event weather 0x77/0x78) | P | Kuluu lacks the override (this Bead is the bug). The trial records the difference. |

Steps:
1. Talk to the rift and pyxis actors. Record menus, alignment text, cruor and voidstone rows. Planar Rift actor visibility at its published position is unresolved; note it.
2. Weather leg (w24 route): `!setweather 0`, then `!cs 1` here (0x77 thunder, 0x78 restore). Expected: reference restores clear weather; Kuluu does not.
3. Second leg: `!setweather 12`, `!zone 111`, `!cs 151` (Beaucedine blizzard fog). Record weather during and after.
4. Restore weather before moving on.
Do not use the Qufim end position as evidence; it is in `kuluu-next-yxn4.90`.

### 7. Selbina (248)

Group start: `!zone 248`.

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.20.12 (Proto-Waypoint) | R | Fixture `proto-waypoint-selbina-10012`, no warp. |
| kuluu-next-dwfc.2.3 (0x037 hook timer) | R | Timing. Use the lock server clock lease. |
| kuluu-next-dwfc.2.2 (fight arithmetic) | R | Same cast as .2.3. |
| kuluu-next-f6s0.29.4 (rod results) | P | Rod break, line break, monster and other rods need luck or staging; keep unobserved branches open. |
| kuluu-next-f6s0.29.11 (Chenon contest) | U | See section 8. Same zone (actor 17793134). |

Proto-Waypoint: `!pos -29.5 -0.777 -28 248`. Talk (event 10012), then Talk again (10013). Record choices, costs, travel. The overlay does not warp. Branches that need warp stay open with the blocker.
Fishing: bank at (44.5, 1.04142, -44.5) rotation 64. Willow Fishing Rod 17391 and Little Worm 17396 in ammo (several stacks). Set fishing skill as needed.
1. Capture s2c 0x037 (u16 at +0x4A on entry to status 0x32 or 0x38), s2c 0x115 and c2s 0x110 with timestamps in both clients.
2. Measure hook delay from the cast, the fight warning ("You don't know how much longer..."), the timeout (about 30 s unattended in the reference) and the 3.25 s release delay.
3. Run several casts per client for the delay spread.

### 8. Hazhalm Testing Grounds (78): Einherjar

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.69 (epic), .69.2 (paired trial) | P | Kuluu lacks the temporary-item picker (`.69.4`), lamp help (`.69.1`) and key item names (`.69.3`). Differences expected. |
| kuluu-next-f6s0.27.69.3 | R | Check line 8059 at event 3 (p0 39) against the reference text. |
| kuluu-next-f6s0.27.69.4 | R | Presets 4-7 on the qm2 overlay. |

Setup, each character, in this order:
1. `!exec xi.einherjar.settings.EINHERJAR_ENABLED = true` (runtime flip; default false; reset at the end).
2. `!changejob WAR 60`; `!addmission toau immortal_sentries`, then `!completemission toau immortal_sentries`.
3. `!additem 5413 1` (Smoldering Lamp); keep one free slot for the Glowing Lamp 5414.
4. `!zone 78`, `!pos 486 -227.6 -20 78` (Entry Gate `_260`, actor 17097343).
Steps:
1. Trade the Smoldering Lamp: event 2. Pick a chamber option 65-74. Record the menu and the issued lamp. Read the Glowing Lamp item help in both clients.
2. Trade the Glowing Lamp back: event 3, option 1 enters. Record the chamber menu mask, rank, and refusal texts.
3. Fewer-than-six warnings: `einherjar-fewer-than-six-lines` (`!exec player:messageSpecial(8078, 3)`, `(8078, 1)`, `(8079)`).
4. qm2 at `!pos 500.2 -226.8 8.6 78`: Talk for presets 1-9 (`einherjar-qm2-events-5-18-19`); events 18, 5 and 19. For event 19 place the director first (see the fixture note).
5. Trial tome (`einherjar-trial-tome-17`) and Odin lines (`einherjar-odin-lines-17097270`): reveal Odin with `!exec GetNPCByID(17097270):setStatus(0)`, `!pos -280 33.5 -37.5 78`, Talk.
6. Reset the flag: `!exec xi.einherjar.settings.EINHERJAR_ENABLED = false`.
A second client (participant) is needed only for the reservation-to-entry handoff; use a headless partner.

### 9. Limbus: Temenos (37), Apollyon (38)

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.40 (furnace) | P | Event overlay only. Params 16138, 42, 16139 are probes. |
| kuluu-next-f6s0.27.41 (coffer) | P | Four Temenos overlays and one Apollyon overlay; candidate events (probes). |
| kuluu-next-f6s0.27.42 (NM encounters) | U | No spawn fixture except the mob overlay below. |
| kuluu-next-f6s0.27.74 (entry, time limit, floors) | U | No instance provider. |

Steps:
1. `!zone 37`. Talk to the furnace actors (`limbus-furnace-temenos-1033-1039`; events 1033 to 1039, 1033 carries the probe params). Record menus and refusals.
2. Talk to each coffer (`limbus-coffer-temenos-1027` to `-1030`). Then `!zone 38` and `limbus-coffer-apollyon-124-127` (coffer 1 only).
3. Record which events open a menu. A silent event is a result.
The furnace trade, creation and reinforcement outcomes are not producible (no reward logic in overlays). Keep them open.

### 10. Mob overlay zones: 82, 81, 65, 37

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.61.1 | P | Overlays untested live. Scores generic NPC action rows, not Campaign, Besieged or Limbus rules. |
| kuluu-next-f6s0.27.42 | P | Reuses the Temenos overlay. |

For each fixture (`campaign-physician-jugner-s-17113422` zone 82, `campaign-general-east-ronfaure-s-17109673` zone 81, `besieged-level12-mamool-ja-savant-17043472` zone 65, `limbus-nm-temenos-agoge-16929222` zone 37):
1. Both clients: `!zone <id>`.
2. One client: `!despawnmob <mob id>`, then `!mobhere <mob id>`. The mob stays passive and acts every 8 s on the nearest player, 12 actions at most.
3. Capture the log, target line, message and animation in both clients. Fallback: `!mobskill <skill id> <mob id>`.
4. `!despawnmob <mob id>`.
Campaign battle lines (text only): `campaign-battle-lines-82` in zone 82, one `!exec player:messageSpecial(...)` per command, in the listed order.

### 11. Walk of Echoes (298 or 279) and Rabao

| Bead | Type | Notes |
| --- | --- | --- |
| kuluu-next-f6s0.27.10 (Odyssey) | U | See section 12. |

### 12. Members that are under-specified or blocked

| Bead | Why not ready |
| --- | --- |
| kuluu-next-f6s0.27.22 (A.M.A.N. Trove) | The images have no `aman_trove` script or setting. Upstream scripts are not in the image. Only text lines are producible: `aman-trove-tier-lines-139` (zone 139, lines 7989-8001). No chest, entry or exit. Entry, chest and failure branches stay open. |
| kuluu-next-f6s0.27.74 (Limbus entry, time, floors) | No instance or battlefield provider. Needs a separate overlay Bead. |
| kuluu-next-f6s0.27.42 (Limbus NM) | The only fixture is the passive Agoge stand-in. Untested live: `castSpell` and `useMobAbility` on a passive mob. Real notorious monster selection is not producible. |
| kuluu-next-f6s0.27.10 (Odyssey) | `odyssey-*` fixtures need `INSERT INTO instance_list` with unverified columns (run `DESCRIBE instance_list` first). Whether 0x02A uses the overlay table is unverified. Kuluu does not decode the 0x118 segment balance. The Rabao exchange stalls at `0x71` sub `0x13` (`yxn4.7`). Fixture `rabao-segment-exchange-2001` (zone 247) belongs to `kuluu-next-f6s0.28.14.1`. |
| kuluu-next-f6s0.27.23 (Monstrosity) | The staging recipe is on xi-trial (`docs/monstrosity-research-20261202.md`). Species and instinct steps were observed in survey-485f-w8. Naming and Faculties filters remain. No lock-server fixture exists and none is needed unless the species list needs staging. Not planned for this hold. |
| kuluu-next-f6s0.29.8 (Escutcheon) | Natural customer-order assignment needs a provider that holds order state. Only the forced replay works: Faulpie 17719379, event 3581, zone 230, `!cs 3581 851 1 1 0 0 0 0 1`. Request-index and customer params are unknown. |
| kuluu-next-f6s0.29.11 (Chenon contest) | Needs a hand-written UPDATE of `fishing_contest` (uncomment from the saved SELECT), `!addfish`, and a restore of both contest tables before release. Chenon menu event 10006 is cancelled by Kuluu today (`yxn4.50`). Run only if the hold has time. |
| kuluu-next-f6s0.27 (umbrella register) | Not a scenario. It closes from the per-gap results. |
| kuluu-next-f6s0.27.60.1, .61.5, .27.65 (non-zero Besieged and Colonization) | Need the shim image (`build-image`, not built or trialled). Without it only zero-state pages are observable. |

## Next hold (w69 prep)

Author: survey-f8a8-w69, 2026-12-02. File-only preparation. Nothing here was run.
Sources: the `xi-trial-map-1` image (LSB `73e01519`, read with `docker exec`), the prior hold reports w46, w53, w60 and w63, and `docs/fishing-gap-research-20261202.md`.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Use "Before the hold" steps 1 to 10 and the "Capture rule" unchanged. This section covers only the gaps below.

What earlier holds showed:
- w46, w53 and w63 did not run fishing, Chenon, mob overlays or the hook timer. They ran out of time.
- w60 ran fishing. Unattended casts worked (server timer 9 s on every cast). The injected timer 264 trial gave no result:
  the reference had no server fishing state, so no server reply showed when it sent CheckHook. A timer 8 control gave no reply either.
  Rule for this hold: always make a real `/fish` cast first, so the server holds fishing state.
- c2s `0x110` is not visible on either side. Infer send times from the server reply time.

| Gap | Owner | State for this hold |
| --- | --- | --- |
| Besieged Level 12 beastmen and battle feedback | f6s0.27.60 | Ready. Encounter leg needs no shim. The Region Info level field needs the shim image. |
| Fish Ranking: ranking list, award history, entry of a catch | f6s0.29.11 | Ready. SQL and GM commands only. |
| Hook delay: timer above 255 | dwfc.2.3 | Ready. Real cast plus two rendered 0x037 files. |
| Fight arrow scoring | dwfc.2.2 | Not ready. Needs a 0x115 fixture. `needs` is now `kuluu-next-dwfc.2.6`. |
| Escutcheon natural order and on-site synthesis | f6s0.29.8 | Ready with fixture `faulpie-escutcheon-order-3581` (f6s0.29.17). See W6. |

Order of work: Selbina ranking leg, Selbina hook timer, Mamook, then the Selbina entry leg last (it restarts the map).

Character ids (both sides, once, after `lock acquire`):
`python3 scripts/synthetic_provider.py sql "SELECT charid, charname FROM chars WHERE charname IN ('<ref char>', '<nat char>')"`.
Call them REF and NAT below. Replace them in each statement.

### W1. Fish Ranking: ranking list and award history (f6s0.29.11, two gaps)

Server facts (LSB image): Chenon is actor 17793134 in Selbina (248) at `-13.472 -8.287 9.497`. The script is `scripts/zones/Selbina/npcs/Chenon.lua`, then `scripts/globals/fishing_contest.lua`.
The seed database already holds `fishing_contest` row status 4 (PRESENTING), criteria 0, measure 0, fishid 4469, and zero rows in `fishing_contest_entries`.
So the ranking leg needs no map restart. The list is an empty list until you seed entries.

Setup (one statement per `sql` call; the tool runs on the private database only):
1. `python3 scripts/synthetic_provider.py sql "SELECT * FROM fishing_contest"`. Write the row in the notes. Confirm status 4.
2. Seed 30 ranked entries from other characters:
   `INSERT INTO fishing_contest_entries (charid, mjob, sjob, mlevel, slevel, race, allegiance, fishrank, score, submittime, contestrank, share, claimed) SELECT charid, 1, 2, 75, 37, 1 + (charid MOD 8), charid MOD 3, charid MOD 10, 1000 - 10 * ROW_NUMBER() OVER (ORDER BY charid), UNIX_TIMESTAMP(), IF(ROW_NUMBER() OVER (ORDER BY charid) <= 20, ROW_NUMBER() OVER (ORDER BY charid), 0), 1, 0 FROM chars WHERE charid NOT IN (REF, NAT) LIMIT 30`
3. Add the two test characters at rank 3, unclaimed:
   `REPLACE INTO fishing_contest_entries VALUES (REF, 1, 2, 75, 37, 1, 0, 3, 975, UNIX_TIMESTAMP(), 3, 1, 0), (NAT, 1, 2, 75, 37, 1, 0, 3, 975, UNIX_TIMESTAMP(), 3, 1, 0)`
4. Seed the award history for both:
   `REPLACE INTO char_fishing_contest_history VALUES (REF, 2, 1, 3, 4), (NAT, 2, 1, 3, 4)`
5. `!setgil 5000` on each character.

Inputs, one client at a time (reference first):
1. `!zone 248`, then `!pos -13.5 -8.287 11.5 248`. Face Chenon.
2. Talk to Chenon. This starts event 10006 with params status 4, fish 4469, criteria 0, measure 0. Record each intro line and the menu rows in order.
3. Choose Ranking Results. Wait for the list. Record the title, the row count, the columns, the paging keys and the own-row marker. Keep the packet tap on: expect s2c 0x04D fragments (6 blocks at most per fragment) and c2s 0x04B requests.
4. Back out. Choose Award History. Expected params: rank counts 2, 1, 3 and 4 in the history box (param 5 = `4<<24 | 3<<16 | 1<<8 | 2`). Record the rows.
5. Choose Receive Award last. The own rank is 3, so the server gives 10000 gil, a Pelican Ring and the Silver Hook title. Record the lines. Choose it once only.
6. Repeat the same inputs on Kuluu.

Expected observations:
- Reference: a 100-row ranking window (0xe10 bytes, 36 bytes a row), the award history box and the award lines.
- Kuluu: event 10006 cancels at the unsupported opcode 0xB3 (kuluu-next-yxn4.50). No ranking window and no history box. Record the intro lines before the cancel and the event close. These rows stay `different`.
- A shorter list than 100 rows is a valid result. Record the row count shown.

Cleanup: none for the database. `lock release` resets it. Do not run the entry leg (W2) before this leg ends.

### W2. Fish Ranking: entry of a catch (f6s0.29.11)

Run after W1 because it needs a map restart.

Setup:
1. `python3 scripts/synthetic_provider.py sql "UPDATE fishing_contest SET status = 2, starttime = UNIX_TIMESTAMP(), nextstagetime = UNIX_TIMESTAMP() + 1209600"`.
2. `python3 scripts/synthetic_provider.py sql "DELETE FROM fishing_contest_entries"`.
3. `docker compose -p xi-survey restart map`. The contest row loads when Selbina starts, so the restart is required.
   Wait for the login probe (about 150 s). Check `docker logs xi-survey-map-1` for `Cannot open file`. Log in both characters again.
4. In Selbina: `!setgil 5000`. Do not use `!addfish`: in w77 the map server crashed at it (see "addfish crash" below). Stage the fish with `!exec`, which passes a numeric item id, as the Chenon script does. Keep each chat line under 130 bytes (a 140-byte 0x0B5 was rejected in w77).
   Three unranked: `!exec for i=1,3 do local f=player:addItem({id=4469,quantity=1}) if f then f:setExData({size=80,weight=60,isRanked=false}) end end`.
   One ranked: `!exec local f=player:addItem({id=4469,quantity=1}) if f then f:setExData({size=80,weight=60,isRanked=true}) end`.
   Use the fish id from the saved SELECT if it differs. If the map server dies again, stop the leg, record the last parsed packet, and do not retry.
   Check with `!exec local f=player:getItemCount(4469) print(f)`; the map log prints it.
5. `!pos -13.5 -8.287 11.5 248`.

Inputs, one client at a time:
1. Talk to Chenon. Event 10006 now has status 2. Record the intro and the rules text (View Current Rules, option 149).
2. Trade one unranked fish to Chenon. Event 10007 starts with the score params. Answer No once and record the close.
3. Trade the fish again and answer Yes. Record the 500 gil charge, the returned ranked fish, and the lines.
4. Talk to Chenon and choose Confirm an Entry (option 151). Record the score line.
5. Trade the ranked fish. Expected: the refusal branch (param 4 = 1). Record the line.
6. Talk to Chenon and choose Withdraw an Entry (option 152). Record the lines.
7. Repeat on Kuluu.

Expected observations: reference shows the entry prompt, the 500 gil confirmation and the refusal. Kuluu trade to Chenon is unobserved: record whether the trade menu opens, whether event 10007 starts, and any cancel. Do not guess the Kuluu result.

Cleanup: `lock release` resets `fishing_contest`, `fishing_contest_entries`, `char_fishing_contest_history` and the inventory. Write the pre-image SELECT of `fishing_contest` into the notes first.

addfish crash (static, survey-f8a8-w80, 2026-12-03). The w77 map log (`docker logs xi-survey-map-1`, tombstone 08:46:37) shows the last parsed packet 0x00B5, a stack that ends in `MapApplication::run`, and no Lua error line from `cmdhandler::call`. So the fault is outside the Lua error path, in the packet or command thread. The image holds Lua but not the C++ source, so the cause is not proven. The likely trigger is the command itself: `scripts/commands/addfish.lua` declares `parameters = 'siii'`, so the item id arrives as the string "4469". The script passes that string unchanged into `player:addItem({ id = itemToGet, ... })` and then into `setExData`. Chenon's `giveFish` passes a number for the same two calls and has no known fault. `!additem` converts with `tonumber` first. The exec lines above use a number and reproduce the Chenon call pair. A second contributor in w77: a 140-byte 0x0B5 chat packet was rejected 2 minutes earlier, so the command line may have been over the 136-byte chat limit; keep lines short.

### W3. Hook delay: timer above 255 (dwfc.2.3)

Server facts: the server timer is 9 s on every cast. The client reads the timer as u16 (reference) at packet offset 0x4A and arms it only on a change into status 56. A repeat of status 56 does not rearm it.
So the injected timer must follow a status change. The server must hold a real cast, or no reply shows.

Setup, both characters (as in the fishing notes of "7. Selbina"): zone 248, `!pos 44.5 1.04142 -44.5 248`, heading 64. Willow Fishing Rod 17391 in the ranged slot, Little Worm 17396 in ammo, fishing skill 20.0 (`!setskill 48 20` if needed; read the command usage first).
Packet files, once per client (a live 0x037 of that character is the best base):
1. Reference: `xi.packets.last(false, 0x37)` on the control port returns the last 0x037. Kuluu: the zeroed recipe is the fallback; it clears other status fields for the short test.
   Press the base up while the character is in status 0 (idle) for the status-0 file, and from a cast for the status-56 file.
2. Status-0 file, then status-56 file, with `ServerId` the character id (REF or NAT). The fixtures `fishing-0x037-hook-idle` and `fishing-0x037-hook-timer` (dwfc.2.6) are neutral: they set only the status byte at 0x30 and the u16 timer at 0x4A.
   `python3 scripts/synthetic_provider.py render fishing-0x037-hook-idle --base <hex> --set 0x24:u32=<ServerId> --name hook-s0-<side>`
   `python3 scripts/synthetic_provider.py render fishing-0x037-hook-timer --base <hex> --set 0x24:u32=<ServerId> --set 0x4A:u16=300 --name hook-s56-300-<side>`
   Without `--base` leave the option out. Check the output bytes before use: byte 0x30 is 56, bytes 0x4A and 0x4B are `2c 01`.
   Timer 300 is `0x2C 0x01`. The low byte is 44. A client that reads u8 waits 44 s. A client that reads u16 waits 300 s.
3. Print the delayed line: `python3 scripts/synthetic_provider.py inject-command hook-s0-<side> hook-s56-300-<side> --delay 3`. It prints one `!exec` line.

Inputs, one client at a time:
1. Start the packet tap on the reference. On Kuluu start the agent event collector.
2. Type the printed `!exec` line. Within 2 s type `/fish`. The real server 0x037 (status 56, timer 9) arrives first and arms the client.
3. Three seconds after the `!exec`, the status-0 file and then the status-56 timer-300 file arrive. This is a status change into 56.
4. Do not press any key. Record these times against the real 0x037: the first fight line or status 62 (no bite) from the server, and any later change.
5. Wait up to 330 s. Stop when a server reply arrives.
6. Control run: the same inputs with `--set 0x4A:u16=8` in place of 300. Expect a reply at about 8 s from the rearm in both clients.
7. Repeat with timer 264 (low byte 8) once. This is the w60 case, now with server state.

Expected observations:
- Kuluu (u8 read): CheckHook at about 44 s after the rearm for timer 300, and about 8 s for timer 264. It logs `hook_delay`.
- Reference (u16 read, static finding): CheckHook at about 300 s and 264 s.
- If the server replies to neither, the server dropped the cast after its own timeout. Record the time. Then the gap needs a reference-side send tap. File that as a Bead and do not guess.
- A repeat of status 56 without the status-0 step should not rearm in the reference (static rule 4). The control step 6 proves the transition works.

Cleanup: press Esc to give up if a fight starts. Wait for status 0. No server state to restore. Zone out and back in if either client stays in status 56.

### W4. Besieged Level 12 beastmen and battle feedback (f6s0.27.60)

Server facts: fixture `besieged-level12-mamool-ja-savant-17043472` mounts an overlay on Mamook (65) mob 17043472 (Mamool Ja Savant). The overlay keeps it still and passive, and it uses skill 1923 (Firespit), 1925 (Stave Toss) and 1921 (Forceful Blow) every 8 s, 12 times at most. It sets no level. The Savant is level 74 to 75 by default.
The overlay is not a Besieged rule. State this in the result. The `setmoblevel` step makes the mob level 12, as the Aug. 12, 2025 update describes.

Setup: no SQL. `!zone 65` on both clients. Both characters stay near each other, out of the mob's reach until it spawns.

Inputs:
1. Both clients: `!zone 65`.
2. One client: `!despawnmob 17043472` (ignore "not spawned"), then `!mobhere 17043472`.
3. Both clients: target the mob with the in-game target key. On the commanding client type `!setmoblevel 12` while it targets the mob. The server prints the old and new level.
4. Record on both clients: the name line, the level shown on the target and check lines, the `/check` text if available, the target colour.
5. Wait for the first action. Record the message line, the animation, the damage line and the target hit. Record two more steps.
6. Optional: attack the mob. Record the defeat line, experience line and the lack of a Besieged reward. The overlay holds no Besieged reward logic.
7. `!despawnmob 17043472`.

Expected observations: both clients print the same ordinary action and damage lines (generic 0x028 and 0x029). The name and level text come from generic actor data. No Besieged HUD appears. Report "no visible Level 12 specific feedback" if both clients agree.

Region Info level field (optional, needs the shim image `xi-survey-shim:73e01519`, which does not exist today; `kuluu-next-f6s0.27.65` is its owner and its lease expired):
1. Only with the image: `XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519` at `lock acquire`, then `python3 scripts/synthetic_provider.py shim enable besieged-0x05e-region-info`.
2. Open Region Info > Besieged (or `/bmap`) on each client. Arrapago level is 12 in the fixture. Record the level text.
3. `shim disable` before release. If the image is absent, record "level field not run" and keep that leg open.

Cleanup: `!despawnmob 17043472`. `lock release` removes the overlay.

### W5. Fight arrow scoring (dwfc.2.2, fixture dwfc.2.6)

Fixtures: `fishing-0x115-fight-known` and `fishing-0x115-fight-golden-intuition100` (inject), and the shim fixtures `fishing-0x115-fight-serve-known` and `fishing-0x115-fight-serve-golden-intuition100` (dwfc.2.7). Synthetic provider packets, not LSB-produced behaviour.
Layout (body offsets after the 4-byte header, LSB 76de4fbc `0x115_fish.h`): u16 stamina 0, delay 2, regeneration 4 (128 = zero), rate 6, success damage 8, miss heal 10, time limit seconds 12, u8 flags 14 (bit 0 size, bit 1 cue), u32 intuition 16. Known values: stamina 1000, delay 4, regen 128, rate 5, damage 200, heal 100, time 30, flags 0, intuition 0 (golden variant 100).
Fight-start answer (static, recomp 4cb22de1): the client 0x115 handler does not check status or server state. It builds the fight record only when none exists, and a later 0x115 is ignored. The fight loop scores only in status 56 or 57 after the client itself sent CheckHook, so the client needs a hook countdown, not the 0x115.
w77 correction (survey-f8a8-w80, from the w77 reference tap `w5_ref_f1.json`): the injected 0x115 landed 1.6 s after status 56. The client then sent c2s 0x110 mode 2 (CheckHook) at 13.5 s, the server 0x115 followed 40 ms later (stamina 1854, delay 15, regeneration 123, rate 3, damage 570, heal 140, time 30, intuition 33), and status 57 came 0.4 s after that. The warning (mode 5 para 6) came 22.8 s and the time-out (mode 3 para 300) 29.4 s after the server 0x115. So the reference fight clock and fight state started at the server record, and the early injected record did not take effect there. Whether the fight start clears an early record, or the first-wins check reads other state, is not proven. Do not rely on the first-wins claim on the reference. Kuluu applied the injected record and then replaced it with the server record, so an early injection fails on both clients.
Shim procedure (dwfc.2.7, survey-f8a8-w91; built statically, not yet run). Use it when the hold runs the shim image. It replaces the corrected and older procedures below:
1. Before `lock acquire`, build once: `python3 scripts/synthetic_provider.py build-image xi-survey-shim:73e01519` (full LSB compile; needs a `vendor/server` checkout with `73e01519`). Acquire with `XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519`.
2. `python3 scripts/synthetic_provider.py shim enable fishing-0x115-fight-serve-known`. The map module gives the server's own 0x115 the fixture body: stamina 1000, delay 4, regeneration 128, rate 5, damage 200, heal 100, time 30, flags 0, intuition 0. It writes the same values into the server hooked-fish record, so the end-of-fight intuition check still passes.
3. Setup as in W3. Start the packet tap on the reference and the event collector on Kuluu. Type `/fish`. Do not inject. The 0x115 still arrives about 40 ms after CheckHook, at the server time.
4. Check acceptance 2 of dwfc.2.7 on the reference: `lua` `xi.packets.last(false, 0x115)` must show those fields, and the tap must show one 0x115 for the cast. Kuluu: one `fish_hooked` event with the same fields. If the fields are random LSB values, record `shim status` and the map log line `[SYNTHETIC FISH FIGHT]`; do not score.
5. Score as in steps 3 to 6 of the corrected procedure: a correct arrow removes 200, a wrong one adds 100, and Fight A expects mode 5 para 6 at 23 s and mode 3 para 300 at 30 s.
6. Golden: `shim enable fishing-0x115-fight-serve-golden-intuition100` (it replaces the first fixture), then cast again. Intuition 100 is above two draws of 1 to 50, so every arrow is golden: correct removes 400, wrong adds 25.
7. `shim disable` before other fishing work. `lock release` deletes `fish-fight.cfg` and checks the database checksum (acceptance 3).
A cast that hooks nothing sends no 0x115; cast again. The catch, messages and lose, snap and break rolls stay LSB.
Corrected procedure (without the shim image), one client at a time, reference first. Score against the real server 0x115, not an injected one:
1. Setup as in W3. Start the packet tap on the reference and the event collector on Kuluu. Do not inject. Skip `inject-command`.
2. Type `/fish` and wait for the hook. At the server 0x115 read stamina, delay, regeneration, rate, damage, heal, time and intuition from the tap (Kuluu: the `fish_hooked` event). These are the record for this fight. Expected gauge: 100 percent at start, correct arrow lowers stamina by damage (twice when golden), wrong arrow raises it by max(heal, 1) (a quarter of heal when golden).
3. Press one direction per arrow with the control port: `game_keys` or `keys` with `["left"]` or `["right"]`, hold 100 to 150 ms (3 to 4 frames at 30 FPS), one call per press. The first frame with a direction decides the arrow. Never send both directions in one batch. Release with `game_release_keys` after a hold that is interrupted.
4. Read the gauge before and after each press (reference screenshot or `game_state`; Kuluu event log). A fall of damage means correct; a rise of heal means wrong; no change means no arrow was showing or the key did not register.
5. First validate the key route on the reference: press `left`, then `right`, in turn for 20 s. If the gauge never moves, try the SDL key route through the `lua` command (the chat note in the reference-client skill: `keys` and `key` set DirectInput state, SDL events are separate) and record which route moved the gauge. Do not score before one route is proven.
6. Fight A (press nothing): expect mode 5 para 6 at (time minus 7) s and mode 3 para 300 at time seconds after the server 0x115 (w77 reference: 22.8 s and 29.4 s for time 30). Compare dwfc.2.5.
7. Golden: the golden variant needs intuition at or above two draws of 1 to 50, so it cannot be set without a record the client takes first. Without the shim image record "golden not run"; the shim procedure above covers it.
8. If injection is retried, first prove the order on the reference: send the injected 0x115 with a timer set from the CheckHook line, not from `/fish`. Record whether stamina 1000 or 1854 appears at the gauge start.
The older procedure below stays for reference. It did not work in w77.
Procedure, one client at a time, reference first:
1. Setup as in W3 (Selbina bank, rod, worm). Start the packet tap on the reference, the event collector on Kuluu.
2. Print the line: `python3 scripts/synthetic_provider.py inject-command fishing-0x115-fight-known`. Check `render` output first if values are changed.
3. Type `/fish`. The real server 0x037 (status 56, timer 9 s) arms the countdown. Within 5 s of that line type the `!inject synthetic/fishing-0x115-fight-known.bin` line. It must land before the server timer ends. The server 0x115 that follows is ignored (first record wins).
4. Do not inject while idle: no countdown runs, so the client never enters the fight sub-state.
5. Record the gauge at start. Expected 100 percent (1000 of 1000). Press the shown direction five times, then the wrong direction five times. Record the gauge after each press (video on the reference, event log on Kuluu).
6. Fight A: press nothing. Expect mode 5 para 6 near 23 s after the 0x115 and mode 3 para 300 at 30 s (compare dwfc.2.5).
7. Repeat with `fishing-0x115-fight-golden-intuition100`: every arrow is golden (correct removes 400, wrong adds 25).
8. If the gauge does not start from the injected stamina on either client, record that and the server 0x115 values from the tap. Do not guess. File the cause on dwfc.2.6.
The server answers Enter, Esc and timeouts with its own random fish state, so only the gauge and the c2s 0x110 modes and parameters compare. Press Esc at the end; wait for status 0.

### W6. Escutcheon natural order and on-site synthesis (f6s0.29.8, two gaps)

Fixture: `faulpie-escutcheon-order-3581` (`kuluu-next-f6s0.29.17`, synthetic provider behaviour, not LSB-produced). It overlays `Faulpie.lua`, keeps the guild master handlers, and holds the order in char vars.
Without the overlay LSB has no customer-order logic, and the GM replay `!cs 3581 851 1 1 0 0 0 0 1` shows text only. The user decision of 2026-12-01 authorizes the private handler.
Stage it with `python3 scripts/synthetic_provider.py place <char> faulpie-escutcheon-order-3581` while the character is offline (the overlay is mounted at stage time like every overlay).
`place` also writes Records of Eminence record 57 into `chars.eminence` (staging `roe_active`, f6s0.29.18). The next login makes it active. Lua cannot add a record (w81: `setEminenceProgress` changed nothing), and the zone-out save overwrites an online edit, so `place` refuses an online character. Run it before each client logs in.
Probes, not retail rules: the 50 yalm radius, the request-index slot (`synEscSlot`, default 2) and the printed lines. Record them as such.

Per client, reference first, then Kuluu:
1. `!zone 230`, `!pos -177.0 -1.0 9.891 230`, face Faulpie. `!exec player:setCharVar('synEscIdx', 1)`. Talk: event 3581 starts without `!cs`. Record the lines, the choice and the close.
2. If Talk printed `[synthetic provider] Record 57 is not active...`, log out, run `place` again and log in. Take the ordered item materials with `!additem` (item in `synEscItem`, default 851) and `!setskill` for the craft. `!zone 100`, then `!pos` within 10 yalms of Diadonour (-263.472, -71.999, 414.459).
3. Synthesise the ordered item inside the radius. Expect one `[synthetic provider] Order done. Synthesis at the customer...` line and `synEscState` 2. Check with `!exec print(player:getCharVar('synEscState'))` if needed.
4. `!exec player:setCharVar('synEscState', 1)`, move beyond the radius (or set `synEscRadius` to 5), and synthesise again. Expect the reminder line and state 3.
5. Return to Faulpie and Talk: the delivery line prints and the order clears.
6. Control: `!exec player:setCharVar('synEscIdx', 10)` (10 to 12 are proximity-exempt), repeat steps 1 to 3 from any distance. Expect state 2.
7. If no order line appears after a synthesis, check in this order and record each answer; do not guess:
   a. `!exec print(player:hasEminenceRecord(57))` must print true after login. The map server calls the roe hook for a synthesis only for an active record with trigger SUCCESSFUL_SYNTHESIS. The w77 and w81 holds had none. If false, check `sql "SELECT HEX(SUBSTRING(eminence,1,8)) FROM chars WHERE charname='<char>'"` (record 57 is `3900` in a u16 slot), then log out, `place`, log in.
   b. A `[synthetic provider] Synthesis record seen for item N.` line must follow a successful synthesis. A failed synthesis sends no record event. If a success prints nothing with record 57 active, record the map log and stop; do not guess.
   c. If the line shows a different N than `synEscItem`, set `synEscItem` to N.
   d. To test the wrapper without a synthesis: `!exec xi.roe.onRecordTrigger(player, 57, { itemid = 851 })` must print the two lines.

Retail-only check: the order is server state. No retail account is used. This fixture is the only route.

## Hold plan

Reachable in both clients, ready for the hold: `.27.57`, `.27.60` (cutscene part), `.27.62`, `.27.63`, `.27.59` and `.27.59.2` (menus), `.20.12`, `dwfc.2.2`, `dwfc.2.3`, `.29.4` (partial), `.27.40`, `.27.41`, `.27.69.2`, `.27.69.3`, `.27.69.4`, `dwfc.6.4`, `.27.61.1`.
Reference only (Kuluu lacks the feature; pair only the reachable half): `.27.58`, `.27.58.7`, `.27.61`, `.27.61.5`, `.27.2.5`.
The acceptance criterion needs three members with paired results. Zones 48, 126, 248 and 261 give four of them in under an hour.

## Cleanup

1. `!despawnmob` any mob; `!exec xi.einherjar.settings.EINHERJAR_ENABLED = false`; `!setweather` back; `shim disable` if enabled.
2. Shut down both clients.
3. `python3 scripts/synthetic_provider.py lock release` (resets the database, verifies the checksum, removes overlays, frees the lease).
4. `python3 scripts/lease.py release`. Comment each member Bead with its result path.

## Registry check

- Every recipe in `docs/survey-485f-r1-content-mechanisms-20261201.json` `fixture_recipes` has a registry entry (14 of 14). Two are `not-yet-producible` and have shim entries (`besieged-0x05e-region-info`, `colonization-0x071-mode3`).
- Overlay files exist under `scripts/synthetic-provider/fixtures/` for every event and mob overlay named above.
- `python3 scripts/test_synthetic_provider.py`: 169 tests, 2 failures. Both are `test_remaining_provider_group_gaps_wait_for_a_lock_bundle_and_route_to_the_registry` (checked 27, expected at least 28). The cause is a gap rename by another session, not this change. A related report (renamed Escutcheon gap) is in the `kuluu-next-f6s0.29.8` comments.
