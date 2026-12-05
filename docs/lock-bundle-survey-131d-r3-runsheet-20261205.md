# Lock hold run sheet: Chocobet Collect and Keep, airship clock offset, sun and lens flare, fishing DB route

Author: survey-131d-r3, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: tickets, quills and weather are GM-staged.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock` or `xi-trial`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/lock-bundle-survey-131d-r3-paired-observations-<date>-<actor>.json` and comments on each Bead. It does not edit the scorecard or the census.
Earlier recipes (read first): [vw15 sheet](lock-bundle-vw15-runsheet-20261203.md) sections B2 and B6, [Chocobet research](chocobet-research-20261202.md),
[airship attendant research](airship-attendant-research-20261202.md) sections 1 to 3 and 8, [sun research](sun-lens-flare-research-20261202.md),
[w42 sun record](sun-lens-flare-paired-observations-20261204-w42.json), [w78 Chocobet record](lock-bundle-a0a0-w78-chocobet-paired-observations-20261204.json),
[fishing fixtures](lock-fixtures-survey-5ef9-w13-20261203.md) section 2, [4y3c sheet](lock-bundle-4y3c-runsheet-20261203.md) leg F.

## Members

| Block | Bead | Gap quoted | Clock | Fixture group |
| --- | --- | --- | --- | --- |
| C | kuluu-next-f6s0.27.6 | "Chocobet: winning ticket Collect path and Keep answer" | natural | chocobo-racing-synthetic |
| A | kuluu-next-f6s0.30.6.1 | "Airship timetable attendants: reference clock offset and exact edge second at the 0x83 terminals" | `!addtime` | transport-schedules |
| S | kuluu-next-fk50.101 | "Sun disk and lens flare elements, visibility and occlusion by scenery at a centred sun" | `!addtime`, `!setweather` | outdoor-daytime-sky |
| F | kuluu-next-f6s0.29.19 | "Lock-server fishing result provider to force rare, monster and fsh7-9 results" | natural | fishing provider |

Bundle ownership: C and A are vw15 members (`kuluu-next-vw15`), S is an 8nbt member (`kuluu-next-8nbt`), F is a 4y3c member (`kuluu-next-4y3c`). One local slot serves all four; none of them needs the shared lock server.
Acceptance of the hold: a Collect and a Keep result paired (C), a recorded reference clock offset and an edge-second sample (A), one frame pair with an unoccluded sun disc (S), the `SHOW CREATE TABLE` output and a route decision (F), lock release checksum verified.

## Run order and why

1. F step 1 first. It is read-only SQL with no client. Run it while the Chocobet race slot is pending.
2. C next, at the natural clock. The race schedule must not see an offset, and the race needs a slot wait (about 15 minutes) and +555 s.
3. A after C: `!addtime` moves the clock, so nothing natural may follow it.
4. S last, with its own `!addtime`. It needs a quiet host (1-minute load under 6).
5. F steps 2 to 4 after C, before A, if time remains. They run on the natural clock.

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py`.
2. Build once with `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --note survey-131d-r3-hold`, plus one reference control port and one key-drive port.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note survey-131d-r3-hold`. Note slot N, the ports and the baseline checksum line.
   Local logins carry the `xs` prefix (see `docs/synthetic-provider.md`); take them from the pair lease.
5. `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,gil FROM chars WHERE charname IN (...)"` for both characters. Save as chars-before.
6. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/ref.json`, and the same for `nat.json`.
7. Launch with the printed `--server-ports`:
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/synthetic-provider/creds/ref.json --character <ref char> --server-ports <ports>`. Needs host WindowServer access and an unlocked screen.
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat char> --server-ports <ports>`. Private HOME per Kuluu client.
8. Record the effective settings of both sides and the Vana time (`!time`).

GM line rules: 3 s apart, one sender at a time, every `!exec` under 115 bytes (130 and up is dropped silently), read back with `printToPlayer`, nil-check every spawn.
Send with `python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`.

## Block F: fishing database route (kuluu-next-f6s0.29.19)

Needs no client for step 1. The Lua overlay route is closed: LSB fishing is C++ over database pools, so an overlay cannot pick the catch.

1. Read-only, no client. Run each line and save the full output verbatim:
   - `python3 scripts/synthetic_provider.py local N sql "SHOW TABLES LIKE 'fishing_%'"`
   - `python3 scripts/synthetic_provider.py local N sql "SHOW CREATE TABLE fishing_fish"` and the same for every table the first line lists (for example `fishing_rod`, `fishing_lure`, `fishing_bait`, `fishing_catch`, `fishing_area`, `fishing_group`, `fishing_mob`; use only the names printed).
   - `python3 scripts/synthetic_provider.py local N sql "SELECT COUNT(*) FROM fishing_catch"` if that table exists.
2. Route: fixture `fishing-monster-db-selbina-248` (`python3 scripts/synthetic_provider.py show fishing-monster-db-selbina-248`, or read its `commands` in `scripts/synthetic-provider/registry.json`). The vendor SQL has no fishing dump, so no zone with ready `fishing_mob` rows is known. Run `SELECT zoneid,COUNT(*) FROM fishing_mob GROUP BY zoneid` once. If Selbina (248) has rows, skip the INSERTs. Otherwise run the fixture commands in order on the private slot through `synthetic_provider.py local N sql`: `SHOW CREATE TABLE` for `mob_groups`, `mob_spawn_points` and `mob_pools` (use the printed column names), pick a `poolid`, then the three INSERTs for mob 17797000 and group 9248. Never touch xi-trial.
3. Restart the map server (`docker compose -p <slot project> restart map`) and relog both clients. Stage rod 17391 and bait 17396 by `!additem`, `!pos 44.5 1.04 -44.5 248`, then `/fish` in both clients and record whether the monster result occurs and the cast count. Then run injected results 61, 60, 59 in order, then controls 58 and 62, as in the fixtures sheet section 2 (`python3 scripts/synthetic_provider.py render fishing-0x037-result-61-monster --base <hex> --set 0x24:u32=<id> --name r61--<char>`; type the printed `!inject` line).
4. Time per result: server idle 0x037 minus inject time. Record the race and the rod. Revert with the fixture DELETE lines (or `lock release`).
5. If no route exists: record `no db route`, attach the schema output, and leave the Bead open with the finding. Acceptance (each forced result occurs on cast) stays unmet until a route exists.
6. Restore: `lock release` resets the database. Record the checksum line.

## Block C: Chocobet winning ticket, Collect and Keep (kuluu-next-f6s0.27.6)

Facts from w78: the winner payout is NO_BET unless the winning pair holds quills, so insert quills for all 28 pairs of the open race before any clerk talk. `addItem` needs a free slot and returns nil when the bag is full (free slots first with `!delitem`).
Race cycle (recipe `chocobo-circuit-grandstand`): bets close +47 s, start +359 s, end +555 s. The race row exists once posted, about 3 slots ahead.
Ticket item 2479. Exdata fields: `raceId`, `raceGrade`, `racePairingL`, `racePairingR`, `quills`. Ticket status: 1 winner (9483 query 9484, Collect 1 or Keep 2), 2 loser (9486, 9494, 9495: Dispose 3 or Keep 2).

1. Both characters: `!setgil 200000`, free two slots, `!gotoname Laujaquetemps` (zone 70, clerk actor 17064070). Record gil.
2. Find the open race id (read-only): `python3 scripts/synthetic_provider.py local N sql "SHOW TABLES LIKE '%choco%'"` and print the race table rows; record the id, grade and start time. If the race table is not SQL-visible, read `betting.lua` and `schedule.lua` from the map container (`globals/hobbies/chocobo_racing/`) for the lookup the clerk uses.
3. Before +47 s, insert the quills on the reference character with one line: `!exec for p=0,27 do AddChocoboRaceQuills(<raceId>,p,1) end` (under 115 bytes). Read back with `printToPlayer`. Do it once; a repeat doubles the pool.
4. Wait until +555 s. Do not stage the winner before the end. After the end read the result: first and second place pairing from the race table or the lua lookup found in step 2. Record it. If it cannot be read, use step 5b.
5. Stage the winning ticket on both characters after the end, same exdata bytes on both, one quill:
   `!exec local t=player:addItem({id=2479});t:setExData({raceId=<id>,raceGrade=<g>,racePairingL=<L>,racePairingR=<R>,quills=1})`.
   a. Dump the exdata of both tickets (`char_inventory.extra`) and confirm byte-identical.
   b. Fallback when the result is unreadable: stage one ticket per pair on several slots (free 6 or more) and trade each; the winner reports status 1. Record all statuses.
6. Reference first, Kuluu second, each with the other parked: trade the ticket to the clerk (reference `scripts/reference_trade.py`; Kuluu agent `npc_trade offer [[slot,1]]`). Read 9492, 9493, then 9483 ("worth N gil") and the query 9484.
   - Pass 1 Keep: choose Keep (2). Expect 9485 "ticket back"; ticket still in the bag, gil unchanged. Record the text, the ring (c2s 0x036; s2c event 221) and the inventory.
   - Pass 2 Collect: trade again and choose Collect (1). Record gil delta against 9483 p0 (LSB may show the per-quill payout in p0, not the total) and the ticket removal.
   - Pass 3 loser control (optional): a ticket on a losing pair, Keep then Dispose, as in vw15 B2.6.
7. Score rows (coordinator): `Chocobet ticket redeem: winner Collect, loser Keep and Dispose`. Kuluu stops at the quill entry (`kuluu-next-yxn4.7`) for purchase, so staged tickets are the only route on that side; say so.
8. Cleanup: reset gil to chars-before with `!setgil`, remove tickets (`!delitem 2479 99`). Both clients `/shutdown`.

## Block A: airship attendants, reference clock offset and exact edge second (kuluu-next-f6s0.30.6.1)

Covers the 0x83 terminals: Port San d'Oria Louis (event 763, A/D 457/607) and Kazham Majjih (event 261, A/D 257/388). Bastok Bodaway is the param 0 control. The phase is `game seconds MOD 864`; the 22-row table is already paired, so only the gap's open half runs.
The reference clock is platform seconds plus a stored offset, written by the 0x00A zone-in packet (research section 1). Kuluu follows server param 0, at minute resolution.

1. Reference clock readback. Through the reference control port read the game clock and the stored offset with `xi.memory` (addresses in research section 1 function table: the game clock read and the offset it adds). Print `clock`, `offset`, `clock MOD 864` once per second for 30 s. Record the offset in the evidence. Compare `clock MOD 864` with the Kuluu agent socket game-clock value and with server `!time`.
2. Zone both characters into Port San d'Oria (`!zone 232`, then `!pos -37.297 -8 30.338 232` for Louis). Repeat the readback after zone-in to see the offset resync.
3. Edge samples, reference clock seconds (`t = clock MOD 864`). Louis: `t` = 456 (arrival minus 1), 457 (A), 606, 607 (D). Majjih (zone 250, `!pos -6.129 -2.5 15.308 250`): 256, 257, 387, 388. Wait on the printed `t` (one-second poll through the control port, lead the talk by about 1 s of latency), talk in the reference, then talk in Kuluu within the same Vana'diel minute. Record `t` at the talk, the reference text, the Kuluu text and the Kuluu event param 0 (agent `event_start` log).
   Prediction: the reference switches branch at the exact second; Kuluu switches at the minute where param 0 crosses A or D. Record the second at which each text changes; a talk each second around the edge is enough (4 talks per edge).
4. Re-run the clock-source diagnostic once with the readback running (B6 of vw15 already paired it): `!addtime` without zoning, readback again. Expected: reference offset unchanged, Kuluu text follows the new param 0.
5. Control: Bodaway (zone 236, `!pos -29.579 7.363 -54.363 236`), the same edge samples at A 30 and D 173. Both clients read param 0, so they match.
6. Evidence: the offset before and after zone-in, `t` series, per-talk texts for both clients. The result decides the row for `kuluu-next-f6s0.30.6.2` (opcode 0x83).
7. Cleanup: `!addtime` sets an absolute offset, so `lock release` restores the clock.

## Block S: sun disc and lens flare (kuluu-next-fk50.101)

w42 found the glare overlay at `[0x104568FC]+0x324` (not the main camera). It read zero in 38 steps (15:50 to 18:09) under the cloud layer, and a centred sun is always behind the character in the third-person rig. The 11 research scenarios therefore start from a pose that frames the sun.
Reference pitch cap: about 0.24 rad (13.6 degrees). Frame a sun that sits 8 to 15 degrees above the camera axis, between about 16:00 and 16:20 with no cloud layer. Use scenario 5 (disc above frame) and the research table row numbers.

1. Setup: both characters at Selbina dock `!pos 46 1.04 -47.5 46`. Apply `!addtime` from the reference GM line, then re-zone both through Rabao (247) and back; compare HUD clocks, matched within one Vana'diel minute (w42 got about one minute).
2. Clear sky: `!setweather 0` and `!setweather 1` at 16:00, then look for a frame in which the reference shows the disc. If no disc shows in 10 min of sweeps at 8 s steps, record the weather ids tried and the HUD time, and stop S with `no unoccluded disc in reference`.
3. Matched camera: point the reference west at the pitch cap (arrow keys, record pitch). Set the Kuluu camera with the agent `camera_pose` to the same eye-to-target angle. Do not trust screen frames until a screenshot pair shows the same horizon height.
4. Reference overlay readback: install a `present` event listener (`xi.events.on('present', ...)`) that reads the four bytes at `[0x104568FC]+0x324` and the flare vertex alpha each frame; save the first 90 frames. A glare of zero everywhere is a valid finding.
5. Scenarios in order, each captured as frame pair plus overlay read (research table numbers): 1 centred at 16:00 to 16:20; 2 near an edge; 3 occluder over 25, 50, 100 percent of the 80x45 box (building edge or rigging); 4 half clipped at the top; 5 disc above frame at 16:25 (top glow); 6 horizon at 17:30 to 18:30; 7 clouds and rain at 12:00 (`!setweather` ids); 8 midnight; 9 window 1024x768 (relaunch both); 10 zone 291; 11 weather change from clear to clouds at matched delays.
   Run the scenarios the sky allows in order; skip a scenario with a reason, never silently.
6. Capture with absolute `--out` paths: `python3 scripts/pair_drive.py capture --out <abs dir>` (a relative path made the reference capture fail in w42). The reference lamp starburst near 16:45 is lamp light (`kuluu-next-45l.4`), not the sun.
7. Score rows (coordinator): glare presence and strength, horizon gate, box aspect scaling, generator fade, sun1 top glow. Link needs-fix rows to `kuluu-next-67jg` or a new implementation Bead.

## Evidence JSON

`docs/lock-bundle-survey-131d-r3-paired-observations-<date>-<actor>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair),
per block result with ids, GM answers, frame paths, crop boxes, per-talk texts, race id and pair, ticket exdata, `SHOW CREATE TABLE` output, overlay reads, verdicts and causes for anything not run, cleanup readbacks, and the `lock release` checksum line.

## Cleanup

1. Tickets removed, gil and positions back to chars-before (`!setgil`, `!pos`), `!setweather` to natural.
2. Reference `/shutdown` (SIGTERM an owned pid only after 45 s, record it); Kuluu `/shutdown`. Confirm both sessions are gone.
3. `python3 scripts/synthetic_provider.py local N lock release`. It resets the database and verifies the checksum. Paste the checksum line.
4. `python3 scripts/lease.py release --all`. Comment results on `kuluu-next-f6s0.27.6`, `kuluu-next-f6s0.30.6.1`, `kuluu-next-fk50.101`, `kuluu-next-f6s0.29.19`.

## Not runnable yet

- Block C Kuluu purchase: Kuluu stops at the quill entry (`kuluu-next-yxn4.7`). Staged tickets cover redeem only.
- Block S: needs a reference frame with an unoccluded disc. Under the cloud layer no scenario can score.
- Block F: the acceptance (each forced result occurs on cast) holds only if step 2 finds a database route.
- Port Jeuno berth 474 on-foot walk (`kuluu-next-f6s0.30.5`) is not in this hold. It waits on the harness Bead `kuluu-next-z2vt`.
