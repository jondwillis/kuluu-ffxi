# Lock bundle kuluu-next-4y3c run sheet, next hold after w98

Author: survey-4ce9-w4, 2026-12-03. File-only preparation. Nothing here was run: no client, lease, lock, server or GM command.
This sheet replaces the member selection of `docs/lock-bundle-4y3c-runsheet-20261202.md`. Keep that file for the generic "Before the hold" steps, the "Capture rule", the zone coordinates of the earlier legs and the cleanup list.
All results carry the label `synthetic provider (not LSB-produced behaviour)`.

Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, LSB `73e01519`. Shim image `xi-survey-shim:73e01519` is built on this host (image `e813ab95d43c`).

## What earlier holds already covered

| Hold | Covered |
| --- | --- |
| w46 | Al Zahbi cs 5-11 text, Planar Rift 6000-6002, Proto-Waypoint menu, Reive text lines and gauge, Qufim `!setweather 0` + `!cs 1` |
| w53 | W. Adoulin Task Delegators, Forri-Porri, Ornery Dhole, Temenos furnace 1033-1039, Temenos coffers #1/#2 |
| w60, w77 | fishing casts, hook timer 300, Chenon ranking, Besieged Level 12 (zone 65 overlay), Escutcheon replay |
| w63 | Einherjar reservation, lockout, lamp entry, event 5 presets, coffers #3/#4 and Apollyon #1 (silent) |
| w81, w98 | Escutcheon on-site synthesis (W6), Fish Ranking entry (W2), fight arrow scoring and golden arrows (W5) |

Do not rerun those. Rerun a leg only where this sheet says so.

## Census scope

Open or partial gaps in `docs/feature-census-gaps.json` whose `needs` names `kuluu-next-4y3c` or a tracked member (index is the position in the `gaps` array):

| Gap | Scenario (short) | Owner / member Bead | State | Run in this hold |
| --- | --- | --- | --- | --- |
| 222 | Besieged: announcements, Imperial Standing, morale gauge, battle HUD | .27.60, .27.60.1, .27.65 | partial, static | Yes: steps A1-A3 |
| 505 | Besieged: Level 12 Region Info level field | .27.60 | open | Yes: A1 |
| 571 | Besieged: siege cutscenes with music change | .27.60, .27.57 | partial (text matched, view differs dwfc.5.1, music not observed) | Yes: A4-A5 (cs 12, 13 and music) |
| 223 | Campaign: Allied Notes, results, ops | .27.61, .27.61.5 | partial | Yes: A2 |
| 498, 499 | Campaign: physician and general NPC actions | .27.61.1 | partial (alias sample needed) | Yes: M1, M2 |
| 224 | Delve, Skirmish, Coalition assignments | .27.59, .27.59.2 | partial | Yes: B1 (Colonization mode 3 and journal) |
| 228 | Maze Monger runes and vouchers | .27.58, .27.58.7 | partial | Yes: reference only, L1 |
| 234 | Reive momentum gauge | .27.62 | partial (gauge differs, needs-fix) | No: waits on the Kuluu gauge fix |
| 235 | Voidwatch: rift, pyxis rewards, lines | .27.63 | partial | Yes: Q1 (pyxis position), Q2 (item list and lines) |
| 330 | Proto-Waypoints: cost and teleport | .20.12 | partial | No: needs new resource `kuluu-next-0616` |
| 373 | Odyssey: next enhanced amplifier | .27.10 | partial (alias) | No: belongs to bundle jo28, retail-only remainder |
| 555 | Limbus furnace: craft and reinforce | .27.40 | partial (alias) | No: reward logic not producible; w53 samples exist |
| 556 | Limbus: notorious monsters | .27.42 | partial (alias) | Yes: M3 (stand-in only) |
| 599 | Weather opcodes 0x77 and 0x78 | dwfc.6.4 | partial | Yes: W1, W2 |
| 770 | Einherjar: chamber music, re-entry, condition text, teleport line channel | .27.69.2 | open | Yes: E1 |
| 780 | Fight arrow input window | dwfc.2.9 (dwfc.2.2) | open | Yes: F1 |
| 472 | Models Displayed threshold with a crowd | gqop | partial | Yes: C1 |

Scored already, needs still names the bundle (no run): 504, 689, 694, 695, 751. Excluded: 501 (`fk50.44`, crowd is its resource, same step C1).
Owner-tracked gaps with empty `needs`: 664 weather table 2 (7m8.22, run in W3), 682 Limbus instance entry (.27.74, not ready), 753 fishing rod results (.29.4, optional F2), 791 Trust Ascension residual (.27.2.5, not ready).

## Member status

Tracked members: 38 existing. Ready 21, ready optional 1, not ready 11, closed 3, umbrella or epic 2. Two new resource Beads (`kuluu-next-0616`, `kuluu-next-4bg1`) are linked with `tracks` and raise the tracked total to 40.

Ready (21): `kuluu-next-f6s0.27.65`, `.27.60`, `.27.60.1`, `.27.61`, `.27.61.5`, `.27.59`, `.27.59.2`, `.27.57`, `.27.63`, `.27.61.1`, `.27.42`, `.27.69.2`, `.27.69.3`, `.27.69.4`, `.27.58`, `.27.58.7`, `kuluu-next-gqop`, `kuluu-next-dwfc.6.4`, `kuluu-next-7m8.22`, `kuluu-next-dwfc.2.9`, `kuluu-next-dwfc.2.2`.
Ready optional (1): `kuluu-next-f6s0.29.4` (rod results depend on luck; step F2).
Not ready (11): `.20.12`, `.27.74`, `.27.41`, `.27.22`, `.27.10`, `.27.23`, `.27.2.5`, `.27.40`, `.27.62`, `kuluu-next-dwfc.2.3`, `.29.8`. See "Not ready".
Closed (3): `dwfc.2.6`, `.29.11`, `.29.17`. Umbrella or epic (2): `.27`, `.27.69` (close from the member results).

The acceptance criterion (three members with paired results) is met by A (.27.60/.27.61/.27.59), W (dwfc.6.4) and E (.27.69.2) alone.

## Static checks done for this sheet

- `python3 -m py_compile` on `scripts/synthetic_provider.py`, `scripts/test_synthetic_provider.py`, `scripts/reference_fishing_arrow_clock.py`, `scripts/audio-event-log.py`: all compile.
- `python3 scripts/test_synthetic_provider.py`: 194 tests OK. `python3 -m unittest scripts.test_reference_fishing_arrow_clock`: 6 OK.
- Lua: no `luac` on the host. All 90 `.lua` files under `scripts/synthetic-provider/fixtures` parse with `luajit -bl` run from the shim image (`docker run --rm --network none`, fixtures mounted read-only). The two Lua templates rendered by `reference_fishing_arrow_clock.py` (install, read) parse the same way. Parse only: runtime behaviour of the arrow clock template is unverified.
- Every overlay file named below exists. Every registry fixture named below exists. `einherjar-qm2-events-5-18-19` keeps its two files under `overlays` (`qm2.lua`, `blank.lua`).
- The shim sources `scripts/synthetic-provider/lsb/synthetic_region_info.cpp` and `synthetic_fish_fight.cpp` compiled into the image (survey-962a). The Region Info shim has not run live.
- GM line lengths, bytes (limit 130; w98 showed 129 is rejected, 115 passes, so keep new lines at or under 115):

| Line | Bytes |
| --- | --- |
| `inject-command camp-0x071-z00 camp-0x071-z13 --delay 10` (the old sheet's combined line) | 132, too long. Use the two single lines below. |
| `inject-command camp-0x071-z00 --delay 10` / `camp-0x071-z13` / `camp-0x071-hdr` | 86 each |
| `inject-command music-0x05f-night-142 --delay 10` | 93 |
| `!inject synthetic/camp-0x071-z00.bin` (also z13, hdr) | 36 |
| `!inject synthetic/reive-momentum-row-candidate-0x075.bin` (longest `!inject`) | 56 |
| `!exec xi.einherjar.settings.EINHERJAR_ENABLED = true` / `= false` | 52 / 53 |
| `!exec GetNPCByID(17097390):setPos(500,-226.8,6,0)` (qm2 director) | 49 |
| `!exec player:messageSpecial(7293, 0, 12, 0)` | 43 |
| `!exec for i=1,3 do local f=player:addItem({id=4469,quantity=1}) f:setExData({size=80,weight=60,isRanked=false}) end` (not used in this hold) | 115 |

## Before the hold

Run the generic steps 1-10 of the 20261202 sheet, with these changes (w98 lessons):

1. `export BEADS_ACTOR=<actor>` in every shell, including the one that runs `shim enable` and `shim disable`; they fail without it.
2. Acquire with the shim image: `XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519 python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-4y3c`. A MacBook session must use `local lock acquire`; the map UDP port of the lock server was unreachable from MacBookPro (lb1).
3. After staging, recreate the map: `docker compose -p xi-survey up -d --force-recreate map`. `restart map` did not load the overlays in w98. Check `docker logs xi-survey-map-1` for `Cannot open file`.
4. Place Einherjar and any other staged characters while offline: `python3 scripts/synthetic_provider.py place <char> <fixture>`. `place` refuses an online character.
5. Reference clients that must read audio: launch `scripts/run-reference.py --reference-profile baseline --silent-audio` on the instrumented root `/Volumes/Kuluu/src/xi-ref-audio` with `FFXI_SOUND_LOG=1` (logs each `.bgw` open); normalise with `scripts/audio-event-log.py`. Kuluu: `--sound`, private `audio.json` master 0.0, `RUST_LOG=info,audio=info`. Method precedent: `docs/cutscene-music-paired-observations-20261201.json`. The default reference launch has dummy audio and shows no music.
6. After you SIGTERM your own Kuluu, the map keeps the session about 60 s. Wait for `Clearing map server session` in the map log (or no `accounts_sessions` row for the character) before relaunch, or the client stays `not_in_zone`.
7. Kuluu chat: open with Space (or `/` then Backspace), type the text, Enter. A text of `/` alone leaves `/!cmd`. Reference: `target {index}` then Enter once before the first Talk. Reference arrow keys: numpad4/6 through `keys`, hold 120-200 ms; arrow keys do not score. Golden chevrons are gold (R>200, G>120, B<80).
8. Chat lines at or under 115 bytes. `!pos` re-zones and clears local vars: set `synMazeProbe` and similar vars after the `!pos`.

Credentials, launch lines and the capture rule are unchanged.

## Order of work

Zone order minimises travel: 48 -> 256 -> 261 -> 126 -> 111 -> 82 -> 81 -> 37 -> 78 -> 245 -> 248. The shim legs run first because they hold for the first two zones; disable them before the Selbina fishing leg.

| # | Zone | Legs | Members |
| --- | --- | --- | --- |
| 1 | 48 Al Zahbi | A1-A5, then C1 last | .27.65, .27.60, .27.60.1, .27.61, .27.61.5, .27.57, gqop |
| 2 | 256 W. Adoulin | B1 (shim still on, then `shim disable`) | .27.59, .27.59.2 |
| 3 | 261 Ceizak | B2 optional | .27.59 |
| 4 | 126 Qufim | Q1, W1 | .27.63, dwfc.6.4 |
| 5 | 111 Beaucedine | W2 | dwfc.6.4 |
| 6 | any outdoor zone with sky | W3 | 7m8.22 |
| 7 | 82, 81 | M1, M2 | .27.61.1 |
| 8 | 37 Temenos | M3 | .27.42 |
| 9 | 78 Hazhalm | E1 | .27.69.2, .3, .4 |
| 10 | 245 Lower Jeuno | L1 (reference only) | .27.58, .27.58.7 |
| 11 | 248 Selbina | F1, F2 | dwfc.2.9, dwfc.2.2, .29.4 |

Estimated hold: about 3 h 30 min with one pair. Cut order if time runs short: F2, B2, W3, M3, L1.
Zone 111 and the weather legs change shared weather: restore with `!setweather` to the saved value before leaving each zone.

## Legs

### A. Al Zahbi (48): Besieged, Campaign, music

Start: `!zone 48`. Stand idle out of battle. Record the Vana'diel clock; day or night does not matter for the shim legs.

**A1. Besieged 0x05E (shim)** (.27.65, .27.60, .27.60.1, gaps 222 and 505)
1. `python3 scripts/synthetic_provider.py shim enable besieged-0x05e-region-info`, then `shim status`.
2. Reference: open Region Info with `/bmap` (c2s 0x05A), choose the Besieged page. Kuluu: open Region Info, Besieged page.
3. Expected (static, from the fixture): reference shows Arrapago level 12 and Imperial Standing 123456; the Conquest block is zero while the shim is on. Correction (hold 2, survey-4ce9-w11): Kuluu HAS the Besieged page (`RegionMap::Besieged`, `/besiegedmap`), but it is unpopulated: only the `Orders:` and `Battle Status:` headings and an empty Imperial Standing box. No 0x05E decoder exists in the Kuluu crates (grep, 2026-12-03). Record what is drawn. Do not predict the result in evidence.
4. Capture: reference `xi.packets.last(false, 0x5E)` and a screenshot; Kuluu event log and a screenshot. Check that the reference Imperial Standing box (packet 0xB0 `%10d`) reads the 0x05E value.
5. `shim disable`, reopen Region Info: LSB zero state returns (criterion 3 of `.27.65`).
Scores: family `content`; `docs/besieged-paired-observations-<date>.json`.

**A2. Campaign 0x071 mode 2 and Allied Notes** (.27.61, .27.61.5, gap 223)
1. Open Region Info > Campaign once and close it (registers the persistent callback).
2. Reopen the Campaign map and keep it open. Type `!inject synthetic/camp-0x071-z00.bin`, then `!inject synthetic/camp-0x071-z13.bin`. If the map must stay unfocused, print the timed line for one fixture at a time: `python3 scripts/synthetic_provider.py inject-command camp-0x071-z00 --delay 10` (86 bytes), type it, then open the map within 10 s. Repeat for `camp-0x071-z13`. `camp-0x071-hdr` refreshes only the header.
3. Read the map, results and allied pages. Stage `!addcurrency allied_notes 1234` and open the currencies menu.
4. Expected: reference shows the injected areas and nations. Kuluu has no decoder (`.61.2`) and shows nothing from the packet; record the frames.
Scores: families `content`, `menus`; `docs/campaign-paired-observations-<date>.json`.

**A3. Imperial Standing and announcements** (.27.60.1)
1. `!addcurrency imperial_standing 12345`; open the currencies menu and the Imperial Standing box in both clients.
2. Zone text lines for Al Zahbi (7773-7822) with the fixtures `zone-msg-besieged-48-7773`, `-7774`, `-7777`, `-7799`, `-7816`: one `!inject synthetic/<id>.bin` per line (under 56 bytes). Record text, colour mode and chat row.

**A4. Siege cutscenes** (.27.60, gap 571)
1. w46 matched cs 5-11 text. Run only the remaining ids: `!setmusic 0 142`, then `!cs 12`, then `!cs 13`, one per run; zone out and back between runs.
2. Record text and the scene view. The view difference is tracked by dwfc.5.1; do not rescore it.

**A5. Music slot 0x05F** (.27.57, gap 571 music part)
Use the audio launch of step 5 in "Before the hold".
1. `!inject synthetic/music-0x05f-slot8-ignored.bin` (no change expected).
2. `!inject synthetic/music-0x05f-day-142.bin`, wait 10 s, record the `.bgw` open line in each client (track, time since the inject).
3. `!inject synthetic/music-0x05f-night-142.bin`, same.
4. Zone out and back to restore.
Scores: family `audio`; `docs/besieged-paired-observations-<date>.json` or a separate audio file.

**C1. Crowd** (gqop, gaps 472 and 501) run last in zone 48
1. Read the position in each Kuluu client from the control port status call.
2. `python3 scripts/synthetic_provider.py crowd --count 48 --center X Y Z`; it prints `spawn:` and `despawn:` lines (see "Crowd fixture" in `docs/synthetic-provider.md`).
3. Type the `spawn:` line. Confirm 40 or more Crowd names show (acceptance of gqop). Open questions to answer: `!exec` loop delivery, spawn without 0x00E, direction sign.
4. If the crowd shows, set Config > Misc. Character Models Displayed to 25, 38 and 50 in each client and count bodies at each value; control: same values in an empty zone. Then type `despawn:` or zone out.
Live check never ran; if the crowd does not appear, record the failing step on gqop and stop.

### B. Western Adoulin (256) and Ceizak (261)

**B1.** (.27.59, .27.59.2, gap 224) The Adoulin menus already matched in w53. Remaining: the colonization data.
1. `shim enable colonization-0x071-mode3` (run it before leaving Al Zahbi if both shims are wanted on at once; each shim answers c2s 0x05A in any zone).
2. `!zone 256`; open Region Info, the Colonization page. Expected (from the fixture): ranks, zones and Bayld 123456. Stage `!addcurrency bayld 123456`.
3. Open the Coalition journal in both clients. Kuluu lacks the journal until `zdd.26.3`; record it.
4. `shim disable`; reopen: LSB defaults return.

**B2. optional** (.27.59): `!zone 261`, Talk to `delve-fracture-ceizak-5501` (probe fixture). Record menu rows.

### Q and W. Qufim (126), Beaucedine (111) and weather

**Q1.** (.27.63, gap 235) `!zone 126`. Talk to the Riftworn Pyxis 6003 (`voidwatch-riftworn-pyxis-6003`). Record the status-reveal position in each client (w46: Kuluu showed 0,0,0, unresolved) and the menu lines. Rewards and cruor lines are not producible by the overlay; the item list and text lines run in Q2.

**Q2.** (.27.63, gap 235, `kuluu-next-4y3c.1`, after Q1, same zone 126) Event 6003 with the item list; params and sources in `docs/voidwatch-6003-params-20261203.md` (p0..p7 are item ids). Ordered inputs, both clients:
1. `!zone 126`. Reveal the pyxis: `!exec GetNPCByID(17293811):setStatus(2)`, then `!exec GetNPCByID(17293811):setStatus(0)` (Q1 correction). The Planar Rift 17293808 sits at the same spot and wins the nearest pick: use `/targetnpc` then Enter in the reference; in Kuluu Tab and read the target id.
2. Talk 1 (step 1: p0 = 4112). Expect the menu 11665 'Which item will you obtain?': None of them, one item row (name of 4112), Relinquish all, Obtain all. Pick the item row. Expect 11631 'Obtain this item?'. Answer, then record the finish option.
3. Talk 2 (step 2: p0 = 11856, p1 = 4112). Expect the pulse-cell variant: 11667 notice ('One or more of the items you are about to obtain can be converted into pulse cells.') and 11666 rows Yes, No, Obtain as pulse cell. Choose No.
4. Talk 3 (step 3: all zero). Expect silence (the Q1 result).
5. Zone lines, one per command, in order (text only): `!exec player:messageSpecial(11633, 4112)`, `!exec player:messageSpecial(11630, 50, 1250)`, `!exec player:messageSpecial(11639, 40, 30, 20, 10)`. Expect '<name> obtains the <item>!', '<name> obtains 50 cruor. (Total: 1250)', and the alignment line with Blue 40, Red 30, Yellow 20, White 10 (Green unset).
Longest GM line is 51 bytes. Score only rows both clients show; the item names of 4112 and 11856 are recorded, not assumed. Rewards, cruor ledger and alignment logic are not produced.

**W1.** (dwfc.6.4, gap 599) Natural Qufim weather is thunder, so the 0x77 operand shows no change. Save the current weather first (`!getweather` if available, else note the zone default).
1. `!setweather 0`, `!zone 126`, `!cs 1`. Capture frames before, during and after the event, in both clients.
2. Expected (static): the reference restores the zone weather at 0x78; Kuluu does not. w46 saw no frame difference, so also read Kuluu's weather transition log (it logged a 14 minute transition for `!setweather 0`).

**W2.** (dwfc.6.4) `!setweather 12`, `!zone 111`, `!cs 151`. Record weather during and after the scene. Restore with `!setweather` to the saved value.

**W3.** (7m8.22, gap 664) Weather table 2 selection: one weather per run. In each client `!setweather <id>` for one weather, record the sky and fog; repeat for a second weather. Use a zone with a known table 2 entry (`docs/world-render-gap-routes-20261202.md` "Weather table 2"). Reference-first; the Kuluu half is the existing sky renderer.

### M. Mob overlays (82, 81, 37)

All three overlays are untested live: `castSpell` and `useMobAbility` on a passive NO_AGGRO mob, and mobs with no skill list (Achtelle, Agoge). They are stand-ins, not Campaign or Limbus rules.
For each, both clients: `!zone <id>`; one client `!despawnmob <mob id>`, then `!mobhere <mob id>`. The mob acts every 8 s on the nearest player, 12 actions at most. Capture log, target line, message and animation. Fallback `!mobskill <skill id> <mob id>`. End with `!despawnmob <mob id>`.
- **M1** zone 82, `campaign-physician-jugner-s-17113422`, mob 17113422 (castSpell 4/46/57). Gap 498. Then `campaign-battle-lines-82`: one `!exec player:messageSpecial(...)` per command in the listed order (text only).
- **M2** zone 81, `campaign-general-east-ronfaure-s-17109444`, mob 17109444 (Cerane I Virgaut, mob skills 1737, 1735). Gap 499. Chunk 2 failed with the first actor 17109673 (Achtelle), which has no `at:` spawn position in `east_ronfaure_s/mobs.yaml`, so `!mobhere` replied 'Invalid mobID.'. Mob 17109444 has `at: [315.980, -30.493, -115.970, 32]`, so `!despawnmob 17109444` (ignore 'not spawned') then `!mobhere 17109444` places it. Repair: `kuluu-next-4y3c.2`. Registry and tests pass (219 OK); a live spawn is still unrun.
- **M3** zone 37, `limbus-nm-temenos-agoge-16929222`, mob 16929222 (skills 2, 3). Gap 556 (.27.42). Real notorious monster selection is not producible.
Record a verdict on each overlay: acted or did not act. A silent mob is a valid result. Score generic NPC action rows only, and say so.

### E. Hazhalm Testing Grounds (78): Einherjar

(.27.69.2, .27.69.3, .27.69.4, gap 770) w63 matched reservation, lockout and lamp entry. This leg covers the residuals: teleport line channel (Kuluu `say` vs reference modes 151 and 190), chamber music, re-entry and battle condition text, key item names (line 8059) and the Kuluu cancel value of event 5.
Setup, per character, in order (offline `place` not needed):
1. `!exec xi.einherjar.settings.EINHERJAR_ENABLED = true`.
2. `!changejob WAR 60`; `!addmission toau immortal_sentries`; `!completemission toau immortal_sentries`.
3. `!additem 5413 1`; keep one free slot for 5414.
4. `!zone 78`, `!pos 486 -227.6 -20 78` (Entry Gate `_260`, actor 17097343).
Steps:
1. Trade the Smoldering Lamp (event 2), pick a chamber option 65-74, then trade the Glowing Lamp (event 3, option 1). At event 3 with p0 39 record the key item name line 8059 (.27.69.3: key ids 882-890 and 1261 are missing from the Kuluu table; expect a name difference).
2. Record the teleport line channel and mode; with the audio launch, record the chamber music `.bgw` open. If the chamber instance does not load, say so; music and condition text stay open.
3. `einherjar-fewer-than-six-lines` (`!exec player:messageSpecial(8078, 3)`, `(8078, 1)`, `(8079)`) only if not already matched (gap 614 is scored; skip).
4. qm2 at `!pos 500.2 -226.8 8.6 78`, preset with event 5 (presets 4-7). Press Escape on the picker. Reference: `xi.packets.last(true, 0x5b)` u32 at offset 8, expect `0x40000000`. Kuluu: no c2s capture route exists; record "not reached" for the Kuluu cancel value (.27.69.4) and keep it open.
5. Reset: `!exec xi.einherjar.settings.EINHERJAR_ENABLED = false`.
A headless partner covers the participant role if the entry needs a second member.

### L. Lower Jeuno (245): Maze Monger, reference only

(.27.58, .27.58.7, gap 228) Kuluu has no 0x0AD view and no picker (`.58.1`-`.58.5`); the Kuluu half is a `different` row at best.
1. `!zone 245`, `!pos -52.5 5.9 -108 245`.
2. `!inject synthetic/maze-0x0ad-vouchers-runes.bin` (vouchers 28736, 28737; runes 28800-28802, 28808).
3. Talk to Maze Mongers Shopfront (actor 17780944, event 20001) in the reference. Resume list from the gap: R01 view-only (OQ1), rotation key (comma untested), blocked-cell error sound, lock-server unlock lists and event view.
4. Chatnachoq 20030 and 20070 are settled (no picker, no FATAL). Do not rerun.

### F. Selbina (248): fishing

Setup from the w98 notes: bank `!pos 44.5 1.04142 -44.5 248` rotation 64; Willow Fishing Rod 17391 in range, Little Worm 17396 in ammo (several stacks), fishing skill as needed; the character must be placed offline-first only if the Faulpie overlay is wanted (not in this hold).
Enable `shim enable fishing-0x115-fight-serve-known` (shim enable needs BEADS_ACTOR); the previous region-info shims are disabled by now.

**F1. Arrow input window** (dwfc.2.9, dwfc.2.2, gap 780)
1. Launch the reference once on a control port P you own. Run `python3 scripts/reference_fishing_arrow_clock.py --port P fight --scenario 'w5-arrow-window fishing-0x115-fight-serve-known' --out docs/fishing-arrow-clock-observations-20261203.json`. The tool installs a Lua frame listener, injects planned presses with `xi.input.inject`, stamps all with `xi.clock`, casts until a 0x115 arrives, and removes the listener.
2. Accept: `counts.arrows >= 5` and every arrow has `onset_t` and `end_t`; pressed arrows have `down_t` and a resolved time or `end_reason` expired.
3. If install fails on Lua syntax or addresses, fix the template first (the code-word check refuses a wrong pin). If `intended_matches_outcome` is false for `c` presses, rerun with swapped `--dir-keys`.
4. Record window ticks against shown seconds and the latest scoring delay in scenario `w5-arrow-window`. Reference only; the Kuluu window is static knowledge.
Untested: the Lua template never ran live. Treat the first run as a check of the tool.

**F2. optional** (.29.4, gap 753) Other rod results. Casts hit only by luck. Cast 5 times on each client; record any rod break, line break or monster. Do not wait for them.
End: `shim disable`.

## Not ready

| Member | Gap | Missing resource | Bead |
| --- | --- | --- | --- |
| .20.12 Proto-Waypoint cost and warp | 330 | Overlay that charges Kinetic Units (`char_points.kinetic_unit`), decodes the 10012 params and warps | `kuluu-next-0616` (new, filed 2026-12-03, linked `tracks`) |
| .27.74 Limbus entry, time limit, floors | 682 | Instance or battlefield provider | `kuluu-next-4bg1` (new, filed 2026-12-03, linked `tracks`) |
| .27.41 Limbus matter chest | 557 | Server route for coffer open (`GP_CLI_COMMAND_BATTLEFIELD_REQ`) | `kuluu-next-f6s0.27.41.1` (existing, P2) |
| .27.22 A.M.A.N. Trove | 565, 566, 572 | Trove overlay and Greyson param presets (Greyson fixture has all-zero params) | `kuluu-next-f6s0.27.22.2` (existing) |
| .27.10 Odyssey | 373 | `instance_list` columns unverified (`DESCRIBE instance_list` first), LSB instance load in 298/279 unverified, retail-only trigger and counter | bundle `kuluu-next-jo28` carries the Odyssey fixtures; no new Bead |
| .27.23 Monstrosity | 230 | Reference-only observations done; Kuluu lacks the feature and no gap names the bundle | none needed |
| .27.2.5 Trust Ascension | 791 | c2s 0x0C5 reply fixture and Celestite registration | `kuluu-next-f6s0.27.2.5.2` (existing) |
| .27.40 Limbus furnace outcomes | 555 | No reward logic in overlays; w53 pairs exist, coordinator may name an `alias_sample` | none |
| .27.62 Reive gauge | 234 | Waits on the Kuluu gauge widget (needs-fix, design in the Bead); text lines already matched | `kuluu-next-f6s0.27.62` itself |
| dwfc.2.3 hook timer | 751 | Scored; waits on the Kuluu u16 timer fix | none |
| .29.8 Escutcheon | 689 | Scored; natural assignment remains synthetic | none |

## Cleanup

1. `!despawnmob` any mob; `!exec xi.einherjar.settings.EINHERJAR_ENABLED = false`; `!setweather` back to the saved value; `shim disable` for every enabled shim; `despawn:` the crowd or zone out.
2. Shut down both clients and the headless partner.
3. `python3 scripts/synthetic_provider.py lock release` (database restored, checksum verified, overlays and shim configs removed, lease freed). Then `python3 scripts/lease.py release`.
4. Comment each member Bead with its result path. The coordinator scores rows; do not edit `docs/parity-scorecard.json` or `docs/feature-census-gaps.json`.

## Appendix: Proto-Waypoint warp, Limbus entry and furnace settlement (survey-4ce9-w7, 2026-12-03)

Fixtures: `proto-waypoint-selbina-10012` (0616), `limbus-entry-temenos-1000-1031` and `limbus-timelimit-0x075` (4bg1), `limbus-furnace-temenos-1033-1039` (27.40). All values are probes. The registry recipes hold the exact GM lines (each at most 130 bytes).

1. Proto-Waypoint (gap 330, `kuluu-next-0616`). Stage `kinetic_unit` 500, `!pos -29.5 -0.777 -28 248`, `!exec player:setLocalVar('synWarp',1)`. Talk to actor 17793139. Cancel once, then pick Mhaura. Read the printed update and finish options. Set `synOptBase` or `synDest` if no warp follows. Expect a charge of 30 once and arrival in 249. Repeat at balance 10: no charge, no warp. Capture the menu and the cost lines.
2. Limbus entry (gap 682, `kuluu-next-4bg1`). After `lock acquire`, run `render limbus-timelimit-0x075 --set "8:u32=<now-1009810800>" --name limbus-timelimit`. `!zone 37`, `!pos 584 0.62 64 37`, `!exec player:setLocalVar('synLimbus',1)`. Talk to Operator 16929279 twice (events 1031, 1032), then to Module 16929278 (event 1000). Capture the countdown box and the floor lines. Multi-player entry is not producible here.
3. Furnace (gap 555, `kuluu-next-f6s0.27.40`). Stage `temenos_units` 100 and `!additem 16138`. `!exec player:setLocalVar('synSettle',1)`. Talk to the Furnace, pick Yes, read the printed option, set `synYes` if it is not 1. Repeat with 10 units for the shortfall line (zone text 7286). Events 1034-1039 stay unsettled.
4. Clear every `syn*` local var and `lock release` as in Cleanup.

## Remaining chunks (after hold 2)

Author: survey-4ce9-w19, 2026-12-03. File-only preparation. Nothing here was run.
Hold 2 (`docs/lock-bundle-4y3c-paired-observations-20261203.json`) ran only A1-A4: A1 and A2 `different/needs-fix`, A3 and A4 text matched. Use these chunks in place of the legs A5-F2 and the Appendix above. The leg text above still gives the exact steps; each chunk below gives the order, captures and scoring.
Each chunk is one hold for one pair. All results carry `synthetic provider (not LSB-produced behaviour)`. Run chunks in order; stop after any chunk.

### Premises re-verified (2026-12-03)

Registry (read only): every fixture named below exists, including `camp-0x071-hdr`, `colonization-0x071-mode3`, `music-0x05f-*`, `proto-waypoint-selbina-10012`, `limbus-entry-temenos-1000-1031`, `limbus-timelimit-0x075`, `limbus-furnace-temenos-1033-1039`, `fishing-0x115-fight-serve-known`. There is no `besieged-0x05e-clear` fixture: the zero state is `shim disable`. `shim enable` keeps one fixture per role, so the Besieged and Colonization shims can run together; `shim disable` clears all kinds.
Kuluu (grep of the crates):
- Region Info: Besieged, Campaign and Colonization pages exist (`kuluu/src/view_native/conquest.rs`, `kuluu-render/src/hud/region_maps.rs`); no decoder for s2c 0x05E or 0x071 (owner `.27.61.2`). Allied Notes and Kinetic Units and Temenos Units rows exist in `kuluu-render/src/hud/currencies.rs`.
- s2c 0x05F is decoded and sent as `MusicChanged` (`kuluu-session/src/session/mod.rs`), so A5 has a Kuluu half. Run it with `--sound` and `RUST_LOG=info,audio=info` (log line `0x05F MUSIC packet`).
- Weather: the event VM treats 0x77 as `OP_STOP_CLOCK` with the hour operand only; the weather half is server-driven (`ffxi-event/src/vm.rs`). Kuluu has no restore at 0x78, so expect a difference on W1 and W2.
- Character Models Displayed: slider only (`config_pages/misc.rs`); grep finds no render consumer, so expect no body-count change in Kuluu (to be observed, not assumed).
- Absent in Kuluu: Maze 0x0AD view and picker, Coalition journal (`kuluu-next-zdd.26.3` open), Einherjar, Voidwatch, Limbus, Proto-Waypoint warp, Reive gauge. Record each as the Kuluu half of a `different` row only when the frames show it.

### Map UDP check (every chunk, before any client launch)

1. After `lock acquire` and the map `--force-recreate` (never `restart`), wait for `map-server is ready` in `docker logs xi-survey-map-1`; also check there is no `Cannot open file`.
2. Read the counter: `docker exec xi-survey-map-1 grep '^Udp:' /proc/net/snmp` (second line, column `InDatagrams`). Send one datagram: `printf x | nc -u -w1 100.83.177.9 59430`. Read again. A counter that did not rise means a stale forward: force-recreate the map once more and recheck. Do not launch until it rises.
3. After you SIGTERM a Kuluu client, wait for `Clearing map server session` before relaunch.
4. Reference menus: Escape closes only when held 400 ms (`keys` with `hold_ms` 400).

### GM line byte table (limit 130; keep new lines at or under 115)

| Line | Bytes |
| --- | --- |
| `python3 scripts/synthetic_provider.py inject-command camp-0x071-z00 --delay 10` (also `-z13`, `-hdr`) | 86 |
| `!inject synthetic/camp-0x071-z00.bin` (also `-z13`, `-hdr`) | 36 |
| `!inject synthetic/music-0x05f-slot8-ignored.bin` (longest music line) | 48 |
| `!exec xi.einherjar.settings.EINHERJAR_ENABLED = true` / `= false` | 52 / 53 |
| `!exec GetNPCByID(17097390):setPos(500,-226.8,6,0)` | 49 |
| `!exec player:setLocalVar('synWarp',1)` (synLimbus, synSettle: same form) | 37 |
| `!exec player:messageSpecial(7293, 0, 12, 0)` | 43 |
| `!exec for i=1,3 do local f=player:addItem({id=4469,quantity=1}) f:setExData({size=80,weight=60,isRanked=false}) end` (not needed here) | 115 |
| `!addcurrency allied_notes 1234` / `imperial_standing 12345` / `bayld 123456` | 30 / 36 / 29 |

### Chunk 1: Al Zahbi (48), Western Adoulin (256), Ceizak (261). Gaps 802, 804, 805, 571, 472, 224 (6 gaps, 8 members)

Members: R3 (gap 805), R2 (gap 804), A4b (gap 571 cs 13), A5 (gap 571 music), C1 (`kuluu-next-gqop`, gap 472; gap 501 excluded), R1 (gap 802), B1 (gap 224), B2 (optional, no gap). Owners: `.27.61`, `.27.61.5`, `.27.60`, `.27.57`, `gqop`, `.27.65`, `.27.59`, `.27.59.2`. Zone moves: 48 -> 256 -> 261.
Pre-hold: "Before the hold" steps 1-10 with the audio launch (step 5); map UDP check; stage `allied_notes=1234`, `imperial_standing=12345`, `bayld=123456` for both characters.
Steps:
1. `!zone 48`. Stay idle.
2. R3 (gap 805): `!addcurrency allied_notes 1234`; open the currencies menu in both clients and read the Allied Notes row (Kuluu row exists; record the value shown). Read Imperial Standing in the same menu (open A3 check). Scenario text: "Campaign: Allied Notes row in the currencies menu with staged allied_notes".
3. R2 (gap 804): open Region Info > Campaign, close, reopen. Inject `camp-0x071-z00` only (ZoneOffset 0; 0+13 < 26, so the callback must not fire): record that the map stays unpopulated. Then `camp-0x071-hdr` (ZoneOffset 26, AlliedNotes 54321): record whether the Allied panel changes to 54321 without a map redraw. Then `camp-0x071-z13`: map and allied page populate. Use the 86-byte timed line if the map must stay unfocused. Scenario: "Campaign Region Info: 0x071 mode 2 partial (offset+13<26) and header-update paths". Kuluu half: nothing decoded; two frames suffice.
4. A4b: `!zone 48` again (clean run), `!setmusic 0 142`, `!cs 13`; record text, chat mode and the music line; wait for the scene to end. Then `!zone 48`, `!cs 12` for the pair of the same measure. Record camera and the first and last frame of each scene in both clients (the earlier run compared text only).
5. A5: audio launch. Inject `music-0x05f-slot8-ignored`, `music-0x05f-day-142`, `music-0x05f-night-142`, 10 s apart. Record `.bgw` opens (reference, `FFXI_SOUND_LOG=1`) and the Kuluu `0x05F MUSIC packet` and audio log lines. Zone out and back to restore.
6. C1: `crowd --count 48 --center X Y Z` with the Kuluu position from the control port; type the `spawn:` line; confirm 40 or more names; set Models Displayed 25, 38 and 50 in each client and count bodies; `despawn:` or zone out. If the crowd does not appear, record the failing step on `gqop` and continue.
7. R1 (gap 802): `shim enable besieged-0x05e-region-info`; open `/bmap` Besieged page in both clients (shim data visible); `shim disable`; then `!zone 256` (the zone change is the test); open `/bmap` Besieged page again. Expected question: the reference returns to the LSB zero state after a zone change. Scenario: "Besieged: Region Info returns to the LSB zero state after the 0x05E shim is disabled".
8. B1 (gap 224): in 256, `shim enable colonization-0x071-mode3`, `!addcurrency bayld 123456`; open Region Info > Colonization and the Coalition journal in both clients. Kuluu lacks the journal (`zdd.26.3`). `shim disable`; reopen.
9. B2 optional: `!zone 261`, Talk to `delve-fracture-ceizak-5501`; record menu rows.
Captures: frame or log line for every step, fixture id, host, Kuluu commit, pins. Evidence file `docs/lock-bundle-4y3c-paired-observations-<date>-chunk1.json`.
Cleanup: `shim disable`; `despawn:`; `!setmusic` reset by zone change; shut both clients; lock release (Cleanup section above).

### Chunk 2: Qufim (126), Beaucedine (111), any outdoor zone, 82, 81. Gaps 599, 664, 235, 498, 499 (5 gaps, 6 members)

Members: Q1 (gap 235), W1 (gap 599), W2 (gap 599), W3 (gap 664), M1 (gap 498), M2 (gap 499). Owners: `.27.63`, `dwfc.6.4`, `7m8.22`, `.27.61.1`. Zone moves: 126 -> 111 -> any outdoor zone (use 111) -> 82 -> 81.
Pre-hold: map UDP check; default launch (no audio needed). Save the current weather of each zone first.
Steps:
1. `!zone 126`. Q1: talk to `voidwatch-riftworn-pyxis-6003`; record the status-reveal position in each client (w46: Kuluu 0,0,0) and the menu lines. Then Q2 (item list 6003 and the three `messageSpecial` lines).
2. W1: `!setweather 0`, `!zone 126`, `!cs 1`; frames before, during and after in both clients; read the Kuluu weather transition log. Scenario: "Cutscene weather override with opcode 0x77 and restore with 0x78".
3. `!zone 111`. W2: `!setweather 12`, `!cs 151`; record weather during and after; restore the saved weather.
4. W3 in 111: `!setweather <id>` for one weather, record sky and fog in both clients; repeat for a second weather (table in `docs/world-render-gap-routes-20261202.md`). Restore the saved weather.
5. `!zone 82`. M1: `!despawnmob 17113422` then `!mobhere 17113422`; capture 12 actions at most (8 s each); then the `campaign-battle-lines-82` `messageSpecial` lines (text only); `!despawnmob 17113422`.
6. `!zone 81`. M2: the same with mob 17109444 (was 17109673, unplaced; see M2 in the member list).
Report each overlay as acted or silent. Score generic NPC action rows only. Evidence `...-chunk2.json`.
Cleanup: `!setweather` to the saved values; `!despawnmob`; release.

### Chunk 3: Temenos (37), Hazhalm (78), Lower Jeuno (245). Gaps 556, 682, 555, 770, 228 (5 gaps, 5 members)

Members: M3 (gap 556, `.27.42`), synLimbus (gap 682, `kuluu-next-4bg1`), synSettle (gap 555, `.27.40`), synProbe (gap 799, `.27.40`, `kuluu-next-4y3c`; see "Chunk 3 member synProbe" below), E1 (gap 770, `.27.69.2`, `.69.3`, `.69.4`), L1 (gap 228, `.27.58`, `.27.58.7`). Zone moves: 37 -> 78 -> 245.
Pre-hold: map UDP check; audio launch for E1 (chamber music); after acquire, render the timer: `render limbus-timelimit-0x075 --set "8:u32=<now-1009810800>" --name limbus-timelimit` (appendix item 2); map force-recreate after the render so the overlay loads.
Steps:
1. `!zone 37`. M3: `!despawnmob 16929222`, `!mobhere 16929222`; capture; despawn. Scenario text: "Limbus: encounter notorious monsters and receive battle feedback" (stand-in only).
2. synLimbus: `!pos 584 0.62 64 37`, set `synLimbus` local var after the `!pos`; talk to Operator 16929279 twice (events 1031, 1032), then Module 16929278 (event 1000). Capture the countdown box and floor lines. Single-player only. Kuluu has no Limbus UI (grep); record frames.
3. synSettle: stage `temenos_units` 100, `!additem 16138`, set `synSettle`; talk to the Furnace (588 0.5 60), pick Yes, set `synYes` if the printed option is not 1; repeat with 10 units for the shortfall line (7286). Events 1034-1039 run in the synProbe member (gap 799). Run synProbe after this step, in zone 37 at the furnace.
4. `!zone 78`; E1: follow leg E (setup, steps 1-5). Skip step 3 (gap 614 is scored). Kuluu cancel value stays "not reached".
5. `!zone 245`; L1 reference only: leg L steps 1-3. Kuluu half is a recorded absence.
Evidence `...-chunk3.json`. Cleanup: clear every `syn*` local var; `EINHERJAR_ENABLED = false`; release.

### Chunk 3 member synProbe: Limbus furnace events 1034-1039 (gap 799, `kuluu-next-4y3c`, owner `.27.40`)

Fixture `limbus-furnace-temenos-1033-1039`, overlay `Temenos_Furnace.lua` (probe route added 2026-12-03; stage the overlay again before the hold). Spec: `docs/limbus-furnace-event-params-20261203.md`. Every item pairing, count and unit cost is a probe, not a retail recipe. Both clients are driven by the same server, so the server lines match; the observation is each client's rendering.
Stand at the furnace (`!pos 588 0.5 60 37`). Every GM line is at most 62 bytes. Staging lines run once: `!exec player:setCurrency('temenos_units',200)`; `!additem 26624`; `!additem 9999 12`; `!additem 23063`; `!additem 26625`; `!additem 10018`; `!additem 10019`; `!additem 10020`; `!additem 10006 10`; `!additem 10007`; `!additem 10008`; `!additem 10009`; `!additem 10010`. Re-add inputs before each success leg, because a success consumes them.
Each leg: `!exec player:setLocalVar('synProbe',<id>)`, Talk to the Temenos Furnace, answer as listed, capture the text, the item card, the animation (or its absence) and the server `[synthetic provider]` line. Repeat on the other client under the same staging. Order (A = success, B = failure; B uses `!exec player:setLocalVar('synFail',1)`, cleared with 0):

| Leg | Event | Client input | Server update option | Server reply and settlement | Expected on both clients |
| --- | --- | --- | --- | --- | --- |
| 1 | 1034 A | Row 1 (Alabaster Earring), Yes | 1 | p0 1; removes 9999 x1, 20 units, gives 26119 | "Alabaster Matter detected" (7283), "Which?" (7284), "Proceed?"; furnace animation; finish option 1 |
| 2 | 1034 A | Row 2 (Alabaster Mantle), Yes | 2 | p0 1; gives 26275 | Same, mantle row; finish option 1 |
| 3 | 1034 B | Row 1, Yes | 1 | p0 0, text 7286 | No animation; 7286 line; finish option 0 |
| 4 | 1035 A | Yes | 1 | p0 1; removes 9999 x5, 30 units (item 23063 must be in the bag, is not consumed) | Item card for 23063, 7285 "Commencing enhancement" with 5 Alabaster Matter and 30 Units; animation; finish 1 |
| 5 | 1035 B | Yes | 1 | p0 0, 7286 | No animation; 7286; finish 0 |
| 6 | 1036 A | Create | 1 | p0 1; removes 10018, 10019, 10020; gives 10022 | Card of 10022, 7297 "Confirming ...", 7298 "What will you do?"; animation; finish 1 |
| 7 | 1036 A, shards | `!exec player:setLocalVar('synAlt',1)` then Create | 1 | p0 1; removes 10018, 10019 and one each of 10006-10010; gives 10022 | 7327 text "... and all five types of shards confirmed"; animation; finish 1 |
| 8 | 1037 A | Create | 1 | p0 1; removes 10018, 10019; gives 10022 | Card of 10022, 7299, 7298; animation; finish 1 |
| 9 | 1038 A | Yes | 1 | p0 1; removes 26625 (23063 must be in the bag) | Card of 23063, 7300 "Carrying over", 7301 "Your ... will be consumed"; animation; finish 1 |
| 10 | 1039 A | Row 1 (Trust), entry 3, Create | 196610 (2 + 3 x 65536) | p0 1; removes 6 of 10006, gives 3 of 10007 | Menu without Hope, 7306 "Able to change up to 5", 7307 "Changing 6 ... into 3 ...", 7298; animation; finish 1 |
| 11 | 1039 over limit | Row 1, entry 7 | none | none | Back to the menu |
| 12 | 1039 cancel | Row 1, entry 0 | none | none | Event ends, finish 0 |
| 13 | 1033 A | `synProbe` 1033, Yes | 1 | p0 1; removes 26624, 50 units, gives 26625 | 7278 "Fusing your ... with 50 Temenos Units ...", Proceed?; animation; finish 1 |

Declined legs: answer No (or "None of these.", "Do not create", "Do nothing"): no update line, finish option 0.
Failure by real shortage: set `temenos_units` to 5 instead of `synFail` for one leg of 1035 to confirm the same reply.
Unresolved here: which packet releases the reference SENDTAG wait (the server now sends both 0x05C and 0x052), the item-card dwords (sent as 0), and the retail failure text timing. Record the item-card, animation and 7286 timing frames for each client.
Cleanup: `!exec player:setLocalVar('synProbe',0)`, `synFail` 0, `synAlt` 0, `synSettle` 0, `temenos_units` back to 0 with `!exec player:setCurrency('temenos_units',0)`, remove staged items with `!delitem`.

### Chunk 4: Selbina (248). Gaps 330, 780, 753 (3 gaps, 3 members)

Members: synWarp (gap 330, `kuluu-next-0616`), F1 (gap 780, `dwfc.2.9`, `dwfc.2.2`), F2 optional (gap 753, `.29.4`). Zone move: one. Merge into chunk 3 if time remains and chunk 3 ran first.
Pre-hold: map UDP check; stage `kinetic_unit` 500 for both; gear for fishing (Willow Rod 17391, Little Worm 17396).
Steps:
1. `!zone 248`, `!pos -29.5 -0.777 -28 248`, set `synWarp`; talk to actor 17793139; cancel once, pick Mhaura; expect charge 30 and arrival in 249 (appendix item 1). Repeat at balance 10: no charge, no warp. Kuluu has the Kinetic Units row only; the warp dialog is a recorded difference.
2. Return: `!pos 44.5 1.04142 -44.5 248`, rotation 64. `shim enable fishing-0x115-fight-serve-known` (needs BEADS_ACTOR as holder).
3. F1: run `reference_fishing_arrow_clock.py` as in leg F1; the tool never ran live, so the first run checks the tool. Accept `counts.arrows >= 5`.
4. F2: five casts per client; record any rod break, line break or monster.
Evidence `...-chunk4.json`. Cleanup: `shim disable`; release.

### Not ready or not in a chunk

| Member | Gap | Reason |
| --- | --- | --- |
| Limbus furnace events 1034-1039 | 799 | Ready: layout recorded in `docs/limbus-furnace-event-params-20261203.md`; the fixture probe route is built. Run as the synProbe member of chunk 3 |
| `.27.74` multi-player Limbus entry | 682 remainder | Retail-only; chunk 3 covers single-player entry only |
| `.27.62` Reive gauge | 234 | Waits for the Kuluu gauge widget |
| `.27.41`, `.27.22`, `.27.10`, `.27.2.5` | 557, 565, 566, 572, 373, 791 | As in "Not ready" above |
| Weather table 2 (W3) | 664 | Bundle 8nbt may also claim it; run only if no other result exists |

Census check: open gaps with `needs` naming `kuluu-next-4y3c` are 224, 228, 234, 235, 330, 373, 472, 498, 499, 555, 556, 571, 599, 682, 799, 802, 804, 805 (plus scored 504, 689, 694, 695, 751 and excluded 501). Gap 802, 804, 805 are new residuals; 799 (furnace events) was missing from the sheet and is not ready. `bd children kuluu-next-4y3c` is empty: members are `tracks` links only.

## Refresh 2026-12-04 (survey-runsheet-w4, file-only; no client, lease or lock used)

Server. Run the bundle on its own local server. Acquire stages every registry overlay itself.

1. `python3 scripts/host_capacity.py`, `uptime`, then `python3 scripts/synthetic_provider.py local any lock acquire --ttl 6h --note kuluu-next-4y3c`.
   Read the printed slot and `--server-ports` values. Use `synthetic_provider.py local N place|sql|creds|inject-command` for every provider command in this sheet.
2. Release with `local N lock release`. Use `server:lock` only when no host has a free slot. Record `local server`, slot and host with the evidence.
3. Reset the runtime flag first: `EINHERJAR_ENABLED` was left false by the w32 hold (bundle Bead note). A fresh local server starts with the map default, so check it with the registry command before leg E.

Open gaps that name this bundle in `needs` (9), with the leg that runs each. Gap 837 and the three Region Info or music gaps were added after this sheet's census scope:

| Idx | Scenario (exact) | Leg | Note |
| --- | --- | --- | --- |
| 500 | Config > Misc. Character Models Displayed threshold changes named crowd membership | C1 | needs crowd provider `kuluu-next-gqop` (in progress, lease expired); run only when its fixture lands |
| 599 | Limbus matter coffer open path and reward feedback under different tally states | `lock-bundle-limbus-trove-runsheet-20261203.md` part A | needs server route `f6s0.27.41.1` for the coffer request; runnable part is the tally text |
| 607 | A.M.A.N. Trove: enter a battlefield and choose whether to exit | Limbus and Trove sheet part B | fixture ready (efcd3ee7) |
| 608 | A.M.A.N. Trove: chest feedback, appearance, rewards and failure | Limbus and Trove sheet part B | fixture ready |
| 837 | Fight arrow input window on the November pin | F1 (Selbina) | reference half recorded (w32, 18 arrows, 26-86 ticks). Needs the Kuluu capture and a fix to the `fight` subcommand of `scripts/reference_fishing_arrow_clock.py`, which misses s2c 0x115. Do this fix before the hold |
| 873 | Besieged 0x05F night music slot switches the Al Zahbi track during the Vana'diel night period | A4 | `inject-command music-0x05f-night-142 --delay 10`; audio-enabled reference launch (step 5 of "Before the hold") |
| 874 | Colonization Region Info: which page fields come from s2c 0x071 mode 3 | B | `colonization-0x071-mode3`; capture `xi.packets.last 0x071` on the reference |
| 875 | Coalition assignment journal and Delve/Skirmish entry menus (Task Delegator 2007, Forri-Porri 7600) | B | `coalition-task-delegator-2007`, `delve-forri-porri-7600`; Kuluu has no Coalition journal (`zdd.26.3`) |
| 877 | Einherjar: chamber music, key item line 8059, re-entry, battle condition text, cancel value and reservation expiry | E | needs the audio-enabled reference launch (`xi-ref-audio`, `--silent-audio`, `FFXI_SOUND_LOG=1`) for the music; run the text rows first |

`needs` corrections made 2026-12-04, by scenario text, because the gap waits for a Kuluu defect or another bundle and not for this lock:

- `Reive momentum gauge and Wildskeeper Reives`: now `kuluu-next-f6s0.27.62` (Kuluu gauge widget; the text lines are matched). Run order unchanged otherwise.
- `Odyssey: qualify for the next enhanced amplifier after three consecutive reinforcement-point battles`: now `kuluu-next-jo28` (Odyssey currency fixtures; Sheol line 7259 has no provider). Sheet row 373 already said so.

Scored since the sheet (strike them; `needs` is left as is): 232, 532, 613, 740, 745, 746, 806, 863, 865, 866. Gap 399 and 244 left the bundle.

Checker `scripts/runsheet_check.py docs/lock-bundle-4y3c-runsheet-20261203.md kuluu-next-4y3c`, 2026-12-04:
every named Bead exists and every registry fixture with `lock_bundle` 4y3c (67) has its overlay file. All 90 fixture `.lua` files parse with `luajit -bl` in the shim image (precedent in "Static checks done"). Rerun that parse on the host that starts the server.
