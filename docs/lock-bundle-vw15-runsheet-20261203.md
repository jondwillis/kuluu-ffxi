# Lock hold run sheet: server-clock and shared-row trials (bundle kuluu-next-vw15)

Author: survey-5ef9-w19, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-vw15-paired-observations-<date>.json` and comment on each Bead below.
Format follows the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md) and the [Limbus and Trove run sheet](lock-bundle-limbus-trove-runsheet-20261203.md).
Its section 3 (before the hold) and section 9 (after the hold) apply, with the differences in sections 3 and 9 here.
Lock bundle: `kuluu-next-vw15`. Members are the seven Beads it tracks (it has no children).

## 0. Summary

| Item | Value |
| --- | --- |
| Lock blocks | B1 Chenon, B2 Chocobet, B3 Lower Jeuno cs 104, B4 Port Jeuno berth, B5 ferry door (zone 47), B6 airship clock diagnostic |
| Lock hold total | 3 h 35 min (215 min) plus up to 20 min optional. Request `--ttl 5h` |
| Moved to `xi-trial` (natural clock, no lock) | The airship attendant phase table (22 rows) and the ferry attendant phases. See section 8 |
| Flagged | Chocobet purchase on Kuluu (`kuluu-next-yxn4.7`), Chenon Kuluu legs (`kuluu-next-yxn4.50`). See section 7 |

## 1. Members and census gaps (matched by scenario text, indices at 2026-12-03)

| Member Bead | State | Role in this hold |
| --- | --- | --- |
| `kuluu-next-f6s0.30.6.1` | open | Lock trial for airship attendants. Only the clock-source diagnostic needs the lock. The phase table moves out (section 8). Block B6 |
| `kuluu-next-f6s0.30.6` | open, assignee `survey-uncharted95` | Owner of the attendant gaps. Ask before taking it. Block B6 and section 8 |
| `kuluu-next-f6s0.30.5` | open | Port Jeuno berth boundary and missed boarding. Block B4 |
| `kuluu-next-f6s0.27.6` | open | Chocobet. Block B2 (Kuluu purchase leg flagged) |
| `kuluu-next-f6s0.29.11` | closed (all rows scored by w98 and w77) | Chenon row. Block B1 covers only the residual Kuluu legs |
| `kuluu-next-zm81.31` | open | Lower Jeuno cs 104 at other times of day. Block B3 |
| `kuluu-next-f6s0.18.53` | open | Event VM opcode qualification. Its item (4) "Rankings on vw15" is the reference-only packet capture in B1 |

| Gap index | Census scenario text | Owner | Covered by |
| --- | --- | --- | --- |
| 414 | Airship timetable attendants: remaining terminals, docked departure and imminent reports | `f6s0.30.6` | Section 8 (phase table), B6 (clock source) |
| 417 | Ferry timetable attendants: compare the named ship's arrival, departure and imminent reports in Whitegate and Nashmau (alias) | `f6s0.30.6` | Section 8 |
| 376 | Port Jeuno to San d'Oria airship: Avijit-to-berth walk, schedule boundary and dock announcements (alias) | `f6s0.30.5` | B4 (boundary and missed boarding) |
| 149 | Chocobet: view odds, purchase a ticket and redeem it | `f6s0.27.6` | B2 (needs `yxn4.7` for Kuluu purchase) |
| 160 | Cutscene and event music changes (residual: cs 104 other time of day) | `zm81` | B3 |
| 684 | Scheduler routine with a negative stage delay or duration (for example ROM4/0/1.DAT into). `needs` names vw15 | `dwfc.5.8` | B5 |
| 540, 723, 724, 725 | Fish Ranking contest: introduction and rules; entry of a catch; ranking list; award history | `f6s0.29.11` | Already scored. B1 re-trials the Kuluu side only after `yxn4.50` |

Gap 684 is the only gap whose `needs` is `kuluu-next-vw15`. The others name vw15 in `state` text or have no `needs`. Re-derive indices by text if the file changed.
Not closed here: Chocobo Circuit grandstand and race gaps (own owner `kuluu-next-f6s0.27.5`), the Port Jeuno Avijit plural row (`kuluu-next-yxn4.54`).

## 2. Evidence already stored (do not repeat)

- Louis arrival forecast, singular and plural (rows 1618, 1619): matched. Windurst Kameel arrival sample: same text in both (5 Vana'diel hours, 12 Earth minutes). `artifacts/port-timetables-568a/`, `docs/transport-paired-observations-20261128.json`.
- Ferry on the natural schedule (Whitegate Kuhn Tsahnpri arrival, imminent and docked; Nashmau Yohj Dukonlhy docked and departing; Selbina Fheli Lapatzuo): matched. Open: Nashmau arrival phase and imminent report (Kuluu-only imminent at 15:32).
- Port Jeuno berth 474 scheduled boarding with a pass: matched. No unsolicited dock announcement lines: matched. Do not repeat the staged crossing only to prove arrival.
- cs 104 once, time of day not recorded: 110, 127, 110, restore at event end, no 0x5D line, both clients (`docs/cutscene-music-paired-rerun-20261202.json`, drivers ``drv.py` in the same folder`, `summ.py`).
- Chocobet closed counter (event 217, honorific matched) and open counter first three menu rows: matched. Entrant list card and toteboard: missing on Kuluu (`f6s0.27.45`, `f6s0.27.46`).
- Chenon: examination, refusal matched. Ranking, history, registration, confirm and withdraw: reference seen, Kuluu cancels at opcode 0xB3 (`yxn4.50`).

## 3. Before the hold (differences from mixed2 section 3)

1. `export BEADS_ACTOR=survey-5ef9-w19`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6).
2. `mkdir -p ~/Library/Application\ Support/kuluu` (the Kuluu client needs it before the first launch). Build: `python3 scripts/cargo.py build`. Record the commit and SHA-256 of `target/debug/kuluu`.
3. Check the flags in section 7 with `bd show` for `kuluu-next-yxn4.50`, `kuluu-next-yxn4.7`, `kuluu-next-f6s0.30.6.2`, `kuluu-next-dwfc.5.8`. Run B1 paired legs only if `yxn4.50` is closed and the build includes it.
4. Lease a pair and ports: `python3 scripts/lease.py acquire --pool pair` (`sv*` pairs), one `reference-port`, one `kuluu-keydrive-port`, and the agent socket path.
5. `python3 scripts/synthetic_provider.py lock acquire --ttl 5h --note kuluu-next-vw15`. Stop on `held by`. Touch no fixture before the lock holds.
6. Read-only checks on the lock host (record each in the result file):
   - Betting contract: print `globals/hobbies/chocobo_racing/betting.lua` (inside the container server tree) and `schedule.lua` from the `xi-survey-map-1` container. Note the ticket exdata fields and whether the schedule reads `os.time()` or the Vana'diel clock (decides section B2 step 1).
   - `python3 scripts/synthetic_provider.py sql "SELECT * FROM fishing_contest"` and `"SELECT * FROM fishing_contest_entries"`. Save both outputs to ``<run>/contest-before.txt` under the actor artifact folder`. The first sample says status 2, fish 4469.
7. Staging while both characters are offline (use leased char ids `<ref>` and `<nat>`):
   - `python3 scripts/synthetic_provider.py sql "UPDATE chars SET pos_zone=248 WHERE charid IN (<ref>,<nat>)"` (start in Selbina; both GM level 5).
   - Free inventory slots: at least 6 each. Level 99 not needed.
8. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`. Restart the map once only if a fixture was staged after acquire: `docker compose -p xi-survey restart map`, then `docker logs xi-survey-map-1 2>&1 | grep -i "Cannot open"`.
9. Launch (both on baseline profile, 1280x720, Minimum graphics at 30 FPS for UI rows, same Clipping Plane; record effective settings):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
   - Kuluu: `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002`
   - Do not pass `--server` to the Kuluu launcher. The relay and the ports carry the route to the lock server.
   - Record both PIDs. Agent socket: one peer at a time. Close the first connection before opening another, or the second one stalls.
10. Typing GM lines: reference through control-port `chat_send`; Kuluu through the agent-socket chat command (key-drive typed `!pos` did not run in w82). `scripts/slash_line.py` is the fallback.

Rules for every block:

- Both clients, same inputs, same order. GM lines are at most 130 bytes (the longest here is 34), one command per line, sent once, 2 s apart.
- `!pos x y z zone`: no trailing rotation argument (`y` is height). After a cross-zone `!zone` or `!pos`, send a second in-zone `!pos`.
- `!addtime`, `!time`, `!setweather` and `!cs` act on the server or the sender. Send each clock line once, from one client (the reference). The clock is global. Never run `!addtime` on `xi-trial`.
- The reference client takes its game clock only from the zone-in packet. After each `!addtime`, both clients must zone before any clock-dependent step. Blocks below end each clock change with a zone change, so the resync costs nothing extra.
- The reference cursor skips disabled rows. Count only enabled rows when stepping with Down and compare row text, not index.
- If Kuluu frames come back white, capture through key-drive (`screenshot` command on `FFXI_KEY_DRIVE`) instead of the desktop or the agent socket.
- Stop each client with `/shutdown` typed in the client, not `kill`. If a client ignores it for 20 s, record the PID and use `kill <pid>` as the last resort (never `pkill -f`). Confirm with `ps -p <pid>`.
- `!immortal` and similar act on the current target: clear the target first.

## 4. GM lines

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| C0 | `!addtime 0` | 10 | Reset the clock to the real offset |
| C1 | `!time` | 5 | Print Vana'diel time (record the reply with the wall time) |
| C2 | `!addtime <N>` | 13 | Absolute offset: N = round(((target - now) mod 1440 Vana'diel minutes) x 2.4). Read `now` from C1 after C0. Aim 10 Vana'diel minutes early (24 s) |
| Z1 | `!zone 244` | 9 | Upper Jeuno (zone hop for the clock resync) |
| Z2 | `!zone 245` | 9 | Lower Jeuno |
| Z3 | `!zone 246` | 9 | Port Jeuno |
| Z4 | `!zone 47` | 8 | Open sea route to Mhaura (ship zone) |
| Z5 | `!zone 248` | 9 | Selbina |
| Z6 | `!zone 232` | 9 | Port San d'Oria |
| Z7 | `!zone 236` | 9 | Port Bastok |
| Z8 | `!zone 250` | 9 | Kazham |
| Z9 | `!zone 70` | 8 | Chocobo Circuit |
| P1 | `!pos -13.472 -8.287 9.497 248` | 29 | Beside Chenon |
| P2 | `!pos -76.8 10 69.42 246` | 23 | Port Jeuno corridor |
| P3 | `!pos -81 11.4473 116 246` | 24 | Inside berth area 474 |
| P4 | `!pos -37.297 -8 30.338 232` | 26 | Louis |
| P5 | `!pos -29.579 7.363 -54.363 236` | 30 | Bodaway (control) |
| P6 | `!pos -6.129 -2.5 15.308 250` | 27 | Majjih Bakrhamab |
| P7 | `!gotoname Laujaquetemps` | 23 | Chocobet clerk actor 17064070 |
| P8 | `!gotoname Avijit` | 16 | Avijit actor 17784851 |
| S1 | `!addkeyitem 8` | 13 | Airship Pass |
| S2 | `!delkeyitem 8` | 13 | Ashore control |
| S3 | `!givegil 1000` | 13 | Fare gil |
| S4 | `!setgil 200000` | 14 | Chocobet stake |
| S5 | `!cs 104` | 7 | Lower Jeuno cutscene (zone 245) |

Fish staging `!exec` line for B1: copy the validated line and item fields from the w98 driver in `artifacts/survey-f8a8/w98/` (git-ignored; same host). Check it is at most 130 bytes. If it is longer, split it into two lines, 2 s apart.

## 5. Order and why

Run order: B1 Chenon (zone 248) and B2 Chocobet (zone 70) first, at the natural clock. Contest timestamps and the race schedule must not see an offset, and the race needs a natural slot wait anyway.
Then the clock blocks in zone order B3 (245), B4 (246), B5 (47 and 248), B6 (232, 236, 250). Each `!addtime` is followed by a zone change that the next step needs anyway. The last step restores the clock: C0 and one zone hop.
Clock resets: B3 four, B4 three, B5 six, B6 six (two per terminal). No zone change is added only for a resync.

## 6. Blocks

All expected results are `unknown, observe` unless a stored source is named.

### B1. Chenon contest row and ranking opcode capture (zone 248) 25 min, natural clock

Fixture: recipe `fishing-bait-and-contest` (contest run), fixture group w2/w77 of the 4y3c hold. Bead `kuluu-next-f6s0.29.11` (closed), `kuluu-next-f6s0.18.53` item (4). Reference leg always runs. The paired Kuluu legs run only if `yxn4.50` is closed.

Staging (lock server only; the contest row is global):

1. Dump saved in section 3 step 6. Z5, P1, a second P1.
2. ACCEPTING: `python3 scripts/synthetic_provider.py sql "UPDATE fishing_contest SET status=2, starttime=UNIX_TIMESTAMP(), nextstagetime=UNIX_TIMESTAMP()+1209600"`.
3. Fish: the `!exec` line from the w98 driver gives each character a giant catfish 4469 (size 80, weight 60).
4. Packet tap on the reference: `python3 scripts/reference_packet_tap.py --port <P> install --ids 0x04D` (also read `xi.packets.last` for the c2s requests; the c2s request ids for the ranking kinds 1, 10, 11, 12 and 13 are unknown, observe).

| Step | Ordered inputs (reference first, then Kuluu, same order) | Capture | Expected reference result |
| --- | --- | --- | --- |
| B1.1 | Talk to Chenon (actor 17793134). Read the intro, current rules and the menu rows | Frames per line, chat log, packet ring for 5 s | Event 10006: introduction, rules, menu of View Current Rules, Ranking Results, Award History, Receive Award (stored: w77, w98) |
| B1.2 | Trade the fish. Walk through the examination, overwrite query, Yes at registration, Sure at the fee, then the registration lines | Frames, chat log, c2s and s2c ring, gil and inventory delta | Stored: examination lines match; registration lines 500 gil fee (w98). Kuluu stops at 0xB3 until `yxn4.50` |
| B1.3 | Talk again. Choose Confirm an entry, then Withdraw an entry (one per fish) | Frames, chat, ring | Stored on reference (w98); unknown for Kuluu |
| B1.4 | Set PRESENTING: `sql "UPDATE fishing_contest SET status=4"` and seed `fishing_contest_entries` with 100 rows (copy the seed from the w77 hold artifacts). Talk. Choose View ranking board, page through, close | Frames of each page, `0x04D` fragments (36-byte records, 0xE10 bytes), window open and close | Stored on reference (w77). Record request kind and args for each choice for `f6s0.18.53` |
| B1.5 | Choose Ask about award history and Receive award | Frames, chat | Stored on reference (w77) |

Scorecard rows (reuse): `Chenon Fish Ranking: actor-bound introduction and current rules`, `... ranking board list in the PRESENTING stage (synthetic provider)`, `... award history and Receive award lines (synthetic provider)`, `... entry registration after the examination ...`, `... Confirm an entry and Withdraw an entry branches ...`. All five are `missing`, `needs-fix` for Kuluu today. A paired run moves a row only after `yxn4.50` lands. New observation row if the reference capture shows it: `Chenon Fish Ranking: ranking request kinds and 0x04D reply layout` (reference-only, evidence for `f6s0.18.53`).
Restore: re-run the saved SELECT values with `UPDATE` (status, starttime, nextstagetime, fish) and delete the seeded entries: `DELETE FROM fishing_contest_entries WHERE <seed marker>`. Remove the fish with `!delitem 4469`. Compare with `contest-before.txt`. Lock release also resets the database and reports the checksum.
If `yxn4.50` is open, run B1.1 and B1.4 on the reference only (12 min) for the packet record, and write `unpaired (blocked: kuluu-next-yxn4.50)` for the Kuluu side.

### B2. Chocobet wager schedule (zone 70) 40 min, natural clock

Fixture: recipe `chocobo-circuit-grandstand` (900 s cycle: bets close +47 s, start +359 s, end +555 s), fixtures `chocobet-odds-0x073` and `chocobet-clerk-talk-212` exist but are not used (the real server race is the subject). Bead `kuluu-next-f6s0.27.6` and the paired trial `kuluu-next-f6s0.27.6.1`. Research: [Chocobet research](chocobet-research-20261202.md).
Staging: S4 on both. Z9, P7, a second P7. Walk the last metres to the clerk through the door so the interior sub-area boundary is set (gm-notes: grey shells otherwise). Clerk Laujaquetemps actor 17064070, events 212 menu, 217 closed, 221 ticket.

Step 1 slot alignment: do not use `!addtime`. Whether the schedule follows the Vana'diel clock is read in section 3 step 6. Poll the clerk by Talk every 30 s on the reference alone. Event 217 means closed, event 212 means open. Record the wall times of the transitions and compute the slot start +0. Use the wait to read the entrant card and weather lines.

| Step | Ordered inputs (both clients, same order) | Capture | Expected reference result |
| --- | --- | --- | --- |
| B2.1 | Both Talk once in the open window before any purchase: read 9449 and 9450. Choose Check the toteboard, then See a list of the chocobos, then Quit | Frames per line, countdown text, packet ring (c2s 0x05B, 0x09B kind 1; s2c 0x05C, 0x073, 0x074) | Stored: menu rows matched. Entrant list and toteboard rendered on the reference only |
| B2.2 | Pair selection: Purchase, pick Entry 1, then Entry 1 again, then Entry 2. Read 9459 and 9460, choose Proceed | Frames, ring (c2s `0x05B` option `1 \| L14<<3 \| L15<<7`, s2c `0x05C` p2) | 9459 "already selected" on the repeat. 9460 shows the quoted payout per quill. Both quote from the same empty pool: record both numbers |
| B2.3 | Quill count: 1000 (expect 9467), then 0 (9465 and 9466, answer No), then 1. 9462, 9463, buy | Frames, ring (option `2 \| ... \| quills<<11`), inventory, gil | Reference: 9464 "Best of luck!", gil down 100, item 2479 added, grandstand pass key item. Kuluu stops at the quill entry (`yxn4.7`): record the cancel line and end option 0. Buy the Kuluu-side ticket only with a staged ticket (B2.5) |
| B2.4 | After +47 s both Talk to the clerk | Frames | Event 217 or the 9469 line. The status line "Only N minute(s) remaining" path is the option-3 reply. Record which |
| B2.5 | Kuluu ticket staging: read the reference ticket's exdata layout from `betting.lua` (section 3 step 6). Stage a matching ticket for Kuluu with the same `!exec ... addItem({id=2479}) ... setExData({...})` form as the Chenon fish, using the same race, pair and one quill. If the layout cannot be set, record `unpaired (blocked: ticket fixture)` and run the reference redeem only | Exdata dump of both tickets (`char_inventory.extra`) | unknown, observe |
| B2.6 | Wait to +555 s. Trade the ticket to the clerk (reference, then Kuluu). Read 9492, 9493, then the status branch. Winner: Collect. Loser: Keep, trade again, Dispose | Frames, ring (c2s 0x036 trade, s2c event 221), gil and item delta | Winner: 9483 "worth N gil", 9484 Collect, 9485. Loser: 9486, 9494, 9495. Record 9483 p0 against the expected total (LSB may show per-quill) |
| B2.7 | Item 2479 help: open the item help for the ticket in both clients | Frame | Item DAT 73: name "Chocobet Ticket", description "This CRA-issued ticket is used for selecting the order in which chocobos will place in races. ..." (stored static) |
| B2.8 (optional, +15 min) | Second slot: buy 1-quill tickets on 3 more pairs to improve the chance of a winner, then B2.6 again | As B2.6 | |

One winner in 28 pairs: a single ticket rarely wins. Buy 4 distinct pairs on the reference in B2.3 (pairs 1-2, 1-3, 1-4, 2-3) if the bet window allows it, so the Keep, Dispose and Collect paths are all seen.
Scorecard rows (new, family `activities`): `Chocobet pair selection and odds quote lines (9457 to 9461)`, `Chocobet quill entry limits (999 and zero cancel)`, `Chocobet purchase result and bet closing line`, `Chocobet ticket redeem: winner Collect, loser Keep and Dispose`, `Chocobet ticket item help text`. Existing rows reused: `Chocobet open counter: entrant list card`, `Chocobet open counter: toteboard odds and countdowns` (both `missing`, `needs-fix`; re-observe only to record the reference side).
Restore: Kuluu and reference tickets and gil come back with the lock release (database reset). Also `!delkeyitem 908` on both and record the race pool before and after with `sql "SELECT * FROM <race pool table>"` (table name from the read-only check). Nothing changes on `xi-trial`.

### B3. Lower Jeuno cs 104 music at other times of day (zone 245) 20 min (30 with bisection)

Bead `kuluu-next-zm81.31`. Static decode: a branch at offset 8522 chooses between a plain restore and a 0x5D fade over 180 frames (about 3 s) then restore. The clock condition is unresolved.

Staging: Z2 on both, near the Lower Jeuno cs 104 trigger point used by ``cs104.marks.jsonl` in the survey-19ec-mu1 artifact folder (not in this checkout; recreate the marks if absent)`. Use its `drv.py` for the Enter pacing (every 2.5 s only while a dialog shows) and `summ.py` for the summary. Music logs: reference sound volume over the control port, Kuluu `event_dialog` debug lines.

Per sample (Vana'diel target times T1 03:00, T2 09:00, T3 15:00, T4 21:00; do them in that order, each one clock reset):

1. C0, C1 (reference). Compute N. Send C2 once. Z1 then Z2 on both (zone hop: resync, back in Lower Jeuno). C1 again; record the time at `!cs`.
2. Both send S5 (each on itself), within 1 s. Pace Enter per `drv.py`. Record the track order, the 0x5D ramp (volume line) and the restore time. Wait for session close.
3. Record Vana'diel time at `!cs` and at the restore.

Expected reference result: stored time-of-day-unknown run gave tracks 110, 127, 110 with a 1 s plain fade restore and no 0x5D. Other branch: unknown, observe.
Bisection (optional 10 min): if two adjacent samples differ, add two samples between them (1.5 h from each).
Scorecard rows: new `Lower Jeuno cs 104 music at the other time of day (0x5D fade branch)`. Reuse `Event script 0x5C song change: ...` (different, needs-fix, `zm81.30`) and `Lower Jeuno cs 104 end-of-event music restore at the current time of day (110, 127, 110)` (matched) as references.
Restore: C0 at the end of B3 is not needed (B4 sets its own clock). The next block starts with C0.

### B4. Port Jeuno berth boundary and missed boarding (zone 246) 25 min

Fixture: `airship-berth-clock-jeuno` (owner `kuluu-next-f6s0.30.5`). Berth area 474 (x -84.1 to -51.9, y 7.1 to 12.9, z 113.1 to 141.2), San d'Oria boarding event 10010, ashore event 10014. The ship is a server transport entity; the docked window follows the Vana'diel clock (864 s cycle, San d'Oria departure phase start at 614.5 s of `unix_time mod 864` on `xi-trial`; the lock clock is shifted by `!addtime`, so read it, do not assume it).
Staging: S3, S1 on both. Z3, P2, a second P2. Walk: P8 or walk to Avijit, Talk (event 10024: arrival and sailing estimate), then walk to the berth.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| B4.1 | C0, then C2 so that the ship docks about 60 s later (read the dock time from Avijit's estimate: event 10024 reports the time left). Z1, Z3, P2 | Avijit estimate lines both clients, `!time` | Estimate text matches (stored: Avijit arrival phase matched). Plural minutes row is `yxn4.54` |
| B4.2 | Walk from the corridor to Avijit, then into area 474 as the ship docks. Record the wall time of the first board event | Frame burst 6 s, chat log, packet ring (event 10010, s2c 0x00E departure animation about 0.3 s later) | Board event 10010 at the dock; stored natural run matched |
| B4.3 | Boundary: from outside 474 step in 2 s before the departure phase starts. Repeat once 2 s after | Frames, ring, chat | unknown, observe: eligibility boundary (before departure: boards; after: ?) |
| B4.4 | Missed boarding: S2 on both, stand in 474 during docked: expect event 10014 "ashore" ; then S1, step out and in again after the ship left | Frames, chat, zone ids | unknown, observe |
| B4.5 | Dock announcements: stand on the outdoor landing through one complete arrival, docking and departure; list every unsolicited chat line with timestamps | Chat log both | Stored: no unsolicited announcement lines at the berth (matched). Landing lines unknown |

Each of B4.1 to B4.3 needs one clock reset (3 total) and a zone hop (Z1 then Z3).
Scorecard rows: new `Port Jeuno berth 474: boarding eligibility at the departure edge`, `Port Jeuno berth 474: missed boarding and ashore event 10014`. Reuse `Port Jeuno berth 474: scheduled boarding from inside the berth with an Airship Pass` and `Port Jeuno berth: no unsolicited dock announcement lines during the airship arrival and departure` (matched).
Restore: S2 (delete the key item), `!setgil` to the saved value, `!zone 232` is not needed.

### B5. Ferry door at zone 47 with a negative stage delay (gap 684) 30 min

Bead `kuluu-next-dwfc.5.8`. Door `/s_gg/door/_1b0/into` in file 147 `ROM4/0/1.DAT` (SHA-256 `a7ea8f68829e34550e63bd1848e235daa81e59b31bc3e67ecda4bfab734a4a12`), ModelRotation delay -5400; Kuluu reads 60136 frames so the stage never fires. The door phase follows the ferry timetable (Zone.lua `onTransportEvent` 1028). The trial database has no zone 47 npc rows (w102).
Staging: no item needed. Both start in Selbina (Z5). Check first that `!zone 47` works. If it refuses or drops the character, record the reply and fall back to boarding the Selbina ferry with S3 gil and a Ferry Ticket (`!addkeyitem` ferry ticket id from the transport doc), then stay in the ship zone.

Samples at Vana'diel 00:00, 04:00, 08:00, 12:00, 16:00, 20:00 (the legs repeat every 8 hours, so three phases of the cycle repeat; add samples only if the door state is still unknown):

1. C0, C1, C2 once. Z4 on both together (zone-in while the ferry has the clock phase). Capture a 6 s burst at first sight of door `_1b0`, then a second burst 60 s later.
2. Z5 (back to Selbina) and next sample.
3. At the first sample where the reference shows the door open on first sight, stay 6 min. Watch Kuluu for the door stage (optional extended watch up to 20 min only if no other block waits; the static prediction is a stall of about 18 min).

Capture: frames, Kuluu scheduler start log (debug), reference door model state if the control port exposes it (unknown, observe), `!time` at each zone-in.
Expected reference result: unknown, observe. Static: signed 16-bit delay, so the reference fires the stage; Kuluu unsigned, so the door stays shut.
Scorecard rows: new `Zone 47 ship door _1b0: the negative-delay rotation stage fires after zone-in`. Gap 684 stays open if no sample shows the door in a state that depends on the delay.
Restore: C0, Z5.

### B6. Airship attendant clock-source diagnostic (zones 232, 250, 236) 30 min

Bead `kuluu-next-f6s0.30.6.1`, fixture `transport-timekeeper-clock`. Basis: [airship attendant research](airship-attendant-research-20261202.md) section 8. San d'Oria and Kazham scripts run opcode 0x83 (client game clock, `MOD 864`) in the reference. Kuluu has no handler (`kuluu-next-f6s0.30.6.2`, open) and uses server param 0. Bastok and Windurst read param 0 in both clients. So after `!addtime` without a zone change, the reference keeps its zone-in clock and Kuluu follows the new server time at Louis and Majjih, but not at Bodaway.

Per terminal (order Louis 232, Bodaway 236 as the control, Majjih 250 so zone hops are Z6, Z7, Z8):

1. C0, C1, C2 once with the arrival sample time, Z (this terminal's zone) on both, position P4, P5 or P6 plus a second in-zone `!pos`. C1.
2. Both Talk to the attendant within 1 s of each other at the first sample's Vana'diel minute. Capture the full text.
3. Without a zone change: C2 once to the second sample time. C1. Both Talk again within 1 s of each other at the target minute. Capture the full text.

| Terminal | Actor, event | First sample (zone-in) | Expected text | Second sample (no zone change) | Reference prediction | Kuluu prediction |
| --- | --- | --- | --- | --- | --- | --- |
| Louis, Port San d'Oria | 17727597, 763 | 00:28 (phase 67, 390 s left) | arrive, about 2 hours, 6 minutes (msg 7928) | 03:35 (phase 516, 91 s left) | stale clock: still an arrival interval | docked: depart, less than an hour, 1 minute |
| Bodaway, Port Bastok (control) | 17743895, 45 | 00:35 (phase 84) | depart, less than an hour, 1 minute (7238) | 02:40 (phase 384) | param 0: arrive, about 3 hours, 8 minutes | same as reference |
| Majjih Bakrhamab, Kazham | 17801250, 261 | 01:10 (phase 168, 89 s left) | arrive, less than an hour, 1 minute (9954) | 02:04 (phase 297, 91 s left) | stale clock: still an arrival interval | docked: depart, less than an hour, 1 minute |

Texts and phases are the research table (static, unobserved). Aim the Talk at the middle of the Vana'diel minute (1.2 s in), away from the minute edges.
Scorecard rows: `transport: Port San d'Oria and Kazham attendants take the phase from the client game clock (0x83), not param 0` (research proposes different, needs-fix; owner `f6s0.30.6.2`), and the control `transport: Port Bastok attendant follows param 0 after a server clock change in both clients`. Kuluu text at Louis is expected to differ after the `!addtime`; that confirms the `0x83` row.
Restore: C0, then one zone hop to Z5, `!zone 232` is not needed.

## 7. Members that cannot run (flags)

| Member or leg | Why | Needs (Bead) |
| --- | --- | --- |
| `kuluu-next-f6s0.27.6` Kuluu purchase leg (gap 149) | Kuluu stops at the quill numeric entry (opcode 0x71 sub 0x11 returns Unimplemented) and cancels the event. The reference leg and the Kuluu menu, pair selection, quote and redeem legs run | `kuluu-next-yxn4.7` (number input, open) |
| Chocobet entrant card and toteboard rows on Kuluu | Kuluu draws neither window (`B4 11/12`, `B4 0F/10` open nothing) | `kuluu-next-f6s0.27.45`, `kuluu-next-f6s0.27.46` (open) |
| Chocobet ticket for Kuluu | Kuluu cannot buy; a staged ticket needs the exdata layout from `betting.lua`, unread | Read-only check in section 3 step 6; a ticket-staging fixture if the layout cannot be set (create one: none exists) |
| `kuluu-next-f6s0.29.11` Chenon Kuluu legs (rows 540, 723, 724, 725 re-trials) | Kuluu cancels at unsupported opcode 0xB3 at offset 0 for every branch past the examination | `kuluu-next-yxn4.50` (open) |
| `kuluu-next-f6s0.18.53` | Observation only. The VM stays Unimplemented for 0xB3, 0x87, 0x88 and 0x8C by design, so B1 gives a reference-only record | none |
| Louis and Majjih in B6 | Runs, but the Kuluu difference is predicted and fixed by the 0x83 handler | `kuluu-next-f6s0.30.6.2` (open) |
| Gap 684 in B5 | Runs only if `!zone 47` (or the ferry fallback) puts both clients in the ship zone. The trigger was never traced | `kuluu-next-dwfc.5.8` (fix); a route Bead if `!zone 47` fails |
| Port Jeuno Avijit plural minutes | Known difference, not in this hold | `kuluu-next-yxn4.54` |
| Chocobo Circuit grandstand and race gaps | Own owner, not a vw15 member | `kuluu-next-f6s0.27.5` |

If `yxn4.50` stays open, drop B1 to 12 min (reference only). If a flagged Kuluu leg cannot run, record `unpaired (blocked: <Bead>)`. Do not record it as a missing feature without the reference result beside it.

## 8. Moved out of the lock hold: attendant phase table on `xi-trial` (natural clock)

[Section 13 of the xi-trial run sheet](xi-trial-groups-runsheet-survey-5ef9-20261203.md) is right: the airship attendant report is a pure function of param 0 for Bastok and Windurst, and of the client clock for San d'Oria and Kazham, and both follow the server clock. The 22 sample rows of `kuluu-next-f6s0.30.6.1` need no `!addtime`: the phase repeats every 864 s (six Vana'diel hours). One terminal and one natural cycle reach every row of that terminal. So the table is moved to `xi-trial` and is not in this hold. The `0x83` stale-clock diagnostic (B6) is the only part that needs a clock change.
The ferry attendant phases (Whitegate Kuhn Tsahnpri, Nashmau Yohj Dukonlhy) repeat every 8 Vana'diel hours (1152 s) and also need no clock change. The earlier natural run already matched four of the six ferry phases.

Procedure (one pair on `xi-trial`, no lock, one terminal at a time):

1. Both characters beside the attendant: P4, P5, P6 or Kameel (220.994 -5.834 89.828, zone 240). Ferry: Kuhn Tsahnpri (236, 16982040) at (12.082 1.999 143.392) and Yohj Dukonlhy (231, 16994324) at (10.049 1.999 -103.451), zones Whitegate 50 and Nashmau 53.
2. Read the phase `t` from Kuluu `events.jsonl` after one Talk (`event_para` numbers[0] is param 0 in seconds). From then, `t(T) = (t0 + T - T0) mod 864`.
3. Aim each sample from the research table (Vana'diel time, phase, seconds left) at the middle of a minute bucket. Talk in both clients within 1 s. The exact-edge rows (`t = A` and `t = D`) are sampled within 1 s of the edge and compared, with the edge result recorded as `unknown, observe`.
4. Per terminal, the six rows of the research table fit inside one 864 s cycle with at least 60 s between samples. Estimated 2 h for four ports plus Aigneis (fixed 3574) and ferry terminals as in section 13.

Rows: the research section 6 table, unchanged. Owner `kuluu-next-f6s0.30.6` is claimed by `survey-uncharted95`; ask before taking it.

## 9. After the hold (differences from mixed2 section 9)

1. Run each block's restore. `!addtime 0` once (C0). `!delkeyitem 8` and `!delkeyitem 908`. Restore the contest row (B1) and compare with `contest-before.txt`.
2. Stop both clients with `/shutdown` typed in the client, then confirm by `ps -p <pid>`.
3. `python3 scripts/synthetic_provider.py lock release`. Confirm the baseline checksum is verified and that `fishing_contest` and `zone_settings` are restored.
4. `python3 scripts/lease.py release <lease>` for each lease taken (never `--all`).
5. Write `docs/lock-bundle-vw15-paired-observations-<date>.json`: per gap, status, reason class (`needs-fix`, `intentional`, `undecided`) and evidence paths. Include host, game hash, reference commit, effective settings, fixture changes and the read-only checks of section 3.
6. Comment the result path on `kuluu-next-vw15` and each member Bead.

## 10. Minutes

| Block | Minutes | Clock | Notes |
| --- | --- | --- | --- |
| P0 Before the hold (steps 1 to 10, launch, settings) | 30 | natural | Includes the lock acquire and read-only checks |
| B1 Chenon and ranking capture | 25 | natural | 12 if `yxn4.50` is open |
| B2 Chocobet | 40 | natural | Slot wait up to 15 min; plus 15 optional (B2.8) |
| B3 cs 104, four samples | 20 | four resets | Plus 10 optional bisection |
| B4 Port Jeuno berth | 25 | three resets | |
| B5 Zone 47 ferry door | 30 | six resets | Plus up to 20 optional extended watch |
| B6 Airship clock diagnostic | 30 | six resets | Three terminals |
| P9 Restore, release, record | 15 | one reset | |
| Total | 215 | | 3 h 35 min. Up to 260 min with all options. Request `--ttl 5h` |

Moved to `xi-trial` (not counted above): about 2 h for the airship phase table and about 1 h for the ferry attendants (Whitegate and Nashmau at 19 min per terminal cycle, plus Mhaura and Selbina).
