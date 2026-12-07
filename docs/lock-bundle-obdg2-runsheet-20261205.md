# Lock bundle kuluu-next-obdg.2 run sheet, leg P: families by native spawn, held Funguar, swing timing, foes rows

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-67d9-w6, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: mobs are GM-placed, not field spawns.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock`. Pins: reference `4cb22de1` baseline, game `30261102_0`, LSB `73e01519`.
Scorer: the coordinator. The runner writes `docs/lock-bundle-obdg2-legP-paired-observations-<date>-<actor>.json` and comments on each owner Bead. It does not edit the scorecard or the census.
Earlier recipes (read first): [20261203 sheet](lock-bundle-obdg2-runsheet-20261203.md) sections 8 and 9 (Funguar place, hold, engage lines),
[leg O](lock-bundle-obdg2-legO-runsheet-20261204.md), [leg N](lock-bundle-obdg2-legN-runsheet-20261204.md), [swing and pond sheet](lock-bundle-dwfc415-fk5015-runsheet-survey-a0a0-w84-20261204.md),
[Al'Taieu fixture facts](world-zones-paired-observations-20261205-survey-67d9-p3.json).

## Members (all ready members, one hold)

| Id | Bead | Gap or scenario quoted | Step |
| --- | --- | --- | --- |
| K | kuluu-next-ktv1 | fixture: held Forest Funguar, GM lines only | Phase 1, gates phases 2 and 3 |
| S | kuluu-next-dwfc.4.15 | auto-attack swing (at00) duration at 30 FPS, dense capture | Phase 2 |
| C | kuluu-next-1yjl.76 | "Config > Chat Filters foes rows 30-35 in the party state and for status-inflicting and defeat lines"; residual of "Config > Chat Filters foes rows 30-35: isolate the line each row hides (party and non-party fights)" | Phase 3 |
| F | kuluu-next-w7r7 | "Monster-family animation coverage beyond the sampled actors, bomb and buta: ahriman, yagudo, evil weapon, antlion (and unsampled symbols)", also "Monster-family animation coverage beyond the sampled actors" | Phase 4 |

Acceptance of the bundle: one unsampled family paired across idle, locomotion and melee in one hold; evidence JSON committed; `kuluu-next-w7r7` commented; lock release checksum verified.
Acceptance of `kuluu-next-dwfc.4.15`: swing start-to-end wall time from frames of at least 30 fps in both clients; row matched, or needs-fix with a Bead naming `SchedulerRuntimePlugin`.

## Run order and why

1. Phase 1 (K) first: it is a one-minute gate and the Funguar is the mob for phases 2 and 3.
2. Phase 2 (S) second, while the host is quiet. It needs 1-minute load under 6 and a visible Kuluu window. Earlier tries failed on load (w82, w84).
3. Phase 3 (C) on the same Funguar. Non-party samples run before any party sample: the reference crashed (SIGBUS) in the party state.
4. Phase 4 (F) last in Al'Taieu (zone 33). It stops at the first fixture failure and does not touch the Funguar state.

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py`.
2. Build once with `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --note kuluu-next-obdg.2`, plus one reference control port and one key-drive port.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-obdg.2`. Note slot N, the ports, and the baseline checksum line.
   Local servers prefix logins with `xs` (see `docs/synthetic-provider.md`); take the lease logins from the pair lease, not the shared credentials.
5. `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,mjob,mlvl FROM chars WHERE charname IN (...)"` for both characters. Save as chars-before.
6. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/ref.json`, and the same for `nat.json`.
7. Launch with the printed `--server-ports`:
   - Reference for phases 1, 2, 4: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/synthetic-provider/creds/ref.json --character <ref char> --server-ports <ports>`.
     Needs host (non-sandbox) WindowServer access and an unlocked screen.
   - Reference for phase 3 only: the chat-line build `/Volumes/Kuluu/src/xi-ref-chatwin` (commit 813fd32, same pin). It returns post-filter chat_log with mode and window. Relaunch the reference on it before phase 3.
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat char> --server-ports <ports>`.
     Saved graphics profile: fps_cap 30, vsync false, private HOME that already holds `Library/Application Support/kuluu`. Never share a HOME between two Kuluu clients.
8. Record the effective settings of both sides and the Vana time (`!time`). Do not change the clock.

GM line rules: 3 s apart (never under 2 s), one sender at a time, every `!exec` under 115 bytes (130 and up is dropped silently), read back with `printToPlayer`, nil-check every spawn.
Send with `python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`.

## GM lines

| Line | Bytes | Use |
| --- | --- | --- |
| `!pos 147 -49.7 116` | 18 | West Ronfaure spot when already in zone 100 (`!pos x y z 100` is a full zone change) |
| `!mobhere 17187262` | 17 | Funguar on a fresh slot (`!spawnmob` answers "already spawned") |
| `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)` | 103 | Funguar hold A, send before moving the mob |
| `!exec local m=GetMobByID(17187262);m:setUnkillable(true);m:clearPath()` | 70 | Funguar hold B |
| `!exec GetMobByID(17187262):setAutoAttackEnabled(false)` | 54 | Swing step: only the player swings |
| `!exec local m=GetMobByID(17187262);m:setUnkillable(false);m:setHP(0)` | 68 | Defeat line for the foes rows |
| `!mobskill 309 17187262` | 22 | Spore, status line (paralyze). `!mobskill 308 17187262` is Frogkick |
| `!pos 133 -0.5 718 33` | 20 | Al'Taieu stand spot, both characters |
| `!exec for i=16912385,16912882 do local m=GetMobByID(i);if m:isSpawned() then m:setHP(0) end end` | 95 | Kill loop over native ids, before each family |
| `!spawnmob 16912394` | 18 | Spawn a family id (Ulxzomit shown) |
| `!exec local m=GetMobByID(16912394);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true)` | 89 | Family hold |
| `!exec GetMobByID(16912394):setPos(141,-0.5,720,0,33)` | 52 | Place the mob 8 yalms from the stand spot (five-argument `setPos`; three arguments never reach the client) |
| `!exec local m=GetMobByID(16912394);m:setMobMod(xi.mobMod.NO_MOVE,0);m:updateEnmity(player)` | 90 | Release and engage for approach and melee |

The Funguar place, face and gate lines are in section 8 and 9 of the 20261203 sheet (place with 2.4, -0.8 offset, 110 bytes). Use them unchanged.
Engage Kuluu through the agent socket `engage` command, not `/targetnpc` or `/attack <t>`. The reference engages with `/targetnpc` then `/attack <t>` and guards with `!getid`.

## Phase 1: ktv1 fixture gate (K)

1. Both characters `!pos 147 -49.7 116` (zone 100). Reference character first, Kuluu parked: `!pos 387 41.014 290 107`.
2. `!mobhere 17187262`, hold A, hold B, place line (2.4, -0.8), face line, gate line. The gate must print about `2.5 true`.
3. Reference: `/targetnpc`, `!getid` prints `Forest Funguar's ID is: 17187262`, `/attack <t>`, `updateEnmity`. Hold 60 s with no refusal line (no 446, "Unable to see", "out of range").
4. Repeat for Kuluu with the reference parked.
5. Pass: both clients hold 60 s. Record the result on `kuluu-next-ktv1`. On a map-server crash or despawn, record the cause and stop phases 2 and 3.

## Phase 2: swing timing at 30 FPS (S)

1. `!changejob WAR 10` on both characters, no weapon change. Record the main-hand delay.
2. Funguar held (hold A, B, auto-attack off line), placed, faced, engaged as in phase 1. Pace: 20 s per client, about five swings.
3. `python3 scripts/wait_for.py --timeout 1200 --cmd <1-minute load under 6>` before each capture. Record the load.
4. Reference: `python3 scripts/capture_windows.py --out <dir> ref=pid:<ref> --fps 30 --seconds 20 --scale 0.5`. Proven at 33 fps alone. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
5. Kuluu, in this order, with the window visible, unoccluded and frontmost: (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
   - A. Same helper: `kul=pid:<kuluu>`. Dark frames for an occluded window (sf1). Reject under 25 fps.
   - B. Relaunch with `FFXI_WINDOW_SIZE=640x360`, then `python3 scripts/capture_keydrive.py --port <PORT> --out <dir> --fps 30 --seconds 20`. Timing only.
   - C. Log cross-check: `COMBAT_ACT` and `CLIP_OK` lines with microsecond stamps.
6. One detector for both clients (Howling thresholds: mean absolute change over 4.5 and over 700 pixels changed by more than 50). Five swings each. Report start-to-end ms, spread, swing interval.
   The reference per-frame Lua observer pattern is not in Git. Rebuild it from the Howling evidence in `docs/solo-combat-paired-observations-20261128.json`.
7. Matched when mean durations agree within one frame at the slower rate and within 10 percent. Under 25 fps: record the rate and keep the row open. Do not infer a duration from 10 fps frames.

## Phase 3: chat-filter foes rows 30-35 (C)

Reference observer on `xi-ref-chatwin`. Kuluu `chat_line` events are pre-filter, so read the Kuluu log-window screenshots (OCR) for drawn lines.
Defaults for every other row. Restore all rows to default at the end.

1. Non-party first. Reference character observes, Kuluu character fights the held Funguar (and the reverse in a second pass if time allows).
2. Baseline 60 s with all rows default. List the chat modes seen: the readies, uses, status, miss, hit and defeat lines. Add the status line with `!mobskill 309` and the defeat line with the defeat line above (respawn with `!mobhere`).
3. For each row 30, 31, 32, 33, 34, 35: turn that row ON alone, repeat the same 60 s skill sequence, list the mode that vanishes. 3 s between GM lines.
4. Party pass (after step 3): form the party (Kuluu invite, reference `/join`; if refused use reference `/pcmd add <name>` and a Kuluu `party_respond`). Repeat the baseline and per-row steps. Already known: rows 30-35 ON hide none of modes 105, 107, 63, 33, 25, 37, 121 in the party state (w17).
5. Kuluu half: open Config > Chat Filters, toggle the same rows, repeat the sequence, count drawn lines by OCR. Kuluu `ChatFilterPolicy` consumes only battle modes 20, 21, 25, 26, 28, 29, 32, 33.
6. Result: per row, the mode hidden in the reference (or none) and in Kuluu. Row 36 is not part of this phase.

## Phase 4: families by native spawn in Al'Taieu (F)

Facts from survey-67d9-p3 (local slot, same label): both characters stand at `!pos 133 -0.5 718 33`, immortal. Mob placed at (141, -0.5, 720). Zone ids run 16912385 to 16912882.
Do not use West Ronfaure or other field zones: the local baseline has no field mob rows, and Al'Taieu natives spawn without `!mobhere`.

Per family, one at a time:

1. Kill loop line. Wait 3 s. `!spawnmob <id>` and read the answer (`Spawned <name> <id>` is the gate). Family hold. Place line.
2. Idle capture on both clients (6 frames over 3 s, same camera distance and bearing).
3. Locomotion and melee: release and engage line (NO_MOVE 0, `updateEnmity(player)`), 10 s capture at 10 fps covering approach and melee. Record the received model and the swing and hit lines.
4. One signature action where reachable: `!mobskill <id of the family list> <mob id>`; record the ready and use lines.
5. Role order: reference character fights while Kuluu stands parked in the same zone, then swap. Frames from `capture_windows.py` (the `pair_drive` capture failed on the reference in p3). (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.

Families already paired in p3 (do not repeat): xzomit Ulxzomit 16912394, wynav Aerns_Wynav 16912407, aern Omaern_smn 16912475, phuabo Omphuabo 16912704, hpemde Omhpemde 16912476.
Unrun here: ufo variant 1149, Ulhpemde 16912559 (did not spawn), slow-walk samples, signature actions. The yovra difference (Omyovra 16912620, model 1148) has its own Bead, `kuluu-next-w7r7.5`.
Re-pair yovra only to check the Kuluu body draw. Ceizak and Walk of Echoes families belong to `kuluu-next-w7r7.4`; Walk of Echoes draws no terrain in Kuluu, so it is not a stage for this hold.
Target: at least one family not in the p3 list paired across idle, locomotion and melee, plus the locomotion capture the leg O families (yagudo, antlion, evil weapon, ahriman, slime) lack.
Leg O ids are West Sarutabaruta, Attohwa, Batallia, Beaucedine and Oztroja regioned mobs. They need a zone change and `!spawnmob`, so run them only if time remains, with the leg O recipe.

## Evidence JSON

`docs/lock-bundle-obdg2-legP-paired-observations-<date>-<actor>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair),
per phase result with ids, answers to spawn lines, frame paths, crop boxes, fps and load per capture, per-swing times, per-row modes hidden, verdicts and causes for anything not run, the cleanup readbacks, and the `lock release` checksum line.

## Cleanup

1. Funguar: defeat or `!despawnmob 17187262`. Families: kill loop line, then `!despawnmob <id>`. `setUnkillable(false)` on each held mob.
2. Characters back to chars-before with `!pos` and `!changejob`. Chat Filters rows back to default.
3. Reference `/shutdown` (SIGTERM an owned pid only after 45 s, record it); Kuluu `/shutdown`. Confirm both sessions are gone.
4. `python3 scripts/synthetic_provider.py local N lock release`. It resets the database and verifies the checksum. Paste the checksum line into the evidence.
5. `python3 scripts/lease.py release --all`. Comment results on `kuluu-next-w7r7`, `kuluu-next-dwfc.4.15`, `kuluu-next-ktv1`, `kuluu-next-1yjl.76` and `kuluu-next-obdg.2`.

## Not runnable yet

- `kuluu-next-dwfc.4.15` (S): runs only when the host 1-minute load is under 6 and the screen is unlocked with the Kuluu window visible. Earlier holds stopped there.
- `kuluu-next-1yjl.76` (C): the observation half is reachable. Row semantics are unknown, so a row that hides nothing in every pass stays an open residual. Its implementation (row 36 mapping) is a separate implement task, not run here.
- `kuluu-next-w7r7` (F): the yovra and Walk of Echoes cases are known Kuluu draw defects with their own Beads; they cannot be paired as matched.
