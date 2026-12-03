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
