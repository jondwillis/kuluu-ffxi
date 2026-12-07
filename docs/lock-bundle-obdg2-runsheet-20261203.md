# Lock bundle kuluu-next-obdg.2 run sheet: mob spawn staging for monster-family pairs and the swing timing

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-4ce9-w9, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result from this hold carries the label `synthetic provider (not LSB-produced behaviour)`: the mobs are GM-spawned, not field spawns.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`, source `build/lsb-server`).
Scorer: the coordinator. Do not edit the scorecard or the census. Write results to
`docs/lock-bundle-obdg2-paired-observations-<date>.json` and comment on each owner Bead.

## Scope

| Id | Member | Gap | Needs a mob because |
| --- | --- | --- | --- |
| M1 | kuluu-next-w7r7 | census 475, monster families beyond the sampled actors | xi-trial has no field mob rows (`mob_groups` and `mob_spawn_points` are empty for zones 100, 151, 105, 114) |
| M2 | kuluu-next-dwfc.4.15 | census 673, auto-attack swing (at00) wall time at 30 FPS | a mob to swing at; Kuluu needs a dense capture route |
| C1 to C3 | candidates, see the last section | 769, 214, 760 | a spawned, held mob. Add the `needs` link only if the coordinator agrees |

Acceptance (from the bundle Bead): at least one unsampled family paired across idle, locomotion and melee in one hold; evidence JSON
committed; `kuluu-next-w7r7` commented; the `lock release` checksum verified.
M2 acceptance: swing start-to-end wall time measured in both clients from frames of at least 30 fps; row scored matched, or needs-fix with a
Bead naming `SchedulerRuntimePlugin`.

## What the LSB source says (verified in build/lsb-server at 73e01519)

Files: `scripts/commands/<name>.lua`. Permission is the `cmdprops.permission` value. The trial characters have gmlevel 5, so every line works.

| Command | Permission | Syntax and behaviour |
| --- | --- | --- |
| `!spawnmob` | 1 | `!spawnmob <mob ID> (despawntime) (respawntime)`. Answers `Spawned <name> <id>.`, `Invalid mob ID.` (no entity), or `Mob is already spawned`. |
| `!mobhere` | 1 | `!mobhere (mobID) (noDepop)`. Spawns the mob if it is not spawned, then `setPos` to the caller. Without an id it uses the cursor target. If the caller is in another zone it despawns the mob and says so, unless `noDepop`. The mob lands on the caller's own position. |
| `!despawnmob` | 1 | `!despawnmob (mobID)`; cursor target if no id. |
| `!mobskill` | 1 | `!mobskill <skillID> {mob ID} {tp}`. Sets TP to at least 1000, then `useMobAbility(skillID)`. The mob id is optional; without it the cursor target is used. The mob should be engaged on the caller. |
| `!exec` | 4 | `!exec <Lua>`. Sandbox: `player` is the caller, `target` is the cursor target; `GetMobByID` and `xi` are reachable. |
| `!immortal` | 1 | Toggles `setUnkillable` on the cursor target mob (local var `Immortal`), or on the caller. It needs the cursor target. Prefer the id form below. |
| `!setmobmod` | 3 | Cursor target only: `!setmobmod NO_MOVE 1`. Prefer the id form below. |
| `!getid` | 1 | Prints `<name>'s ID is: <id>` for the cursor target. Use it to guard the target before every trial (batch 5 hit a wrong target). |
| `!getmobaction` | 1 | `!getmobaction <id>` prints the mob's action id. |
| `!setmoblevel` | 1 | Cursor target only. Not needed. |
| `!hp`, `!godmode` | 1 | Not used. `!godmode` adds visible effects and would change the capture. |

Id forms (all through `!exec`, bytes in the table below). `player:` calls need the caller to be the engaged character.
No command makes a mob passive by itself. A mob that is not engaged and has no roam region stays put. Hold it with `NO_MOVE`.

- Place: superseded by the section 8 place line. The old line put the mob 4 yalms east, which is behind the player unless the heading is 0, and beyond melee range (survey-obdg2-w6).
- Hold and protect: superseded by section 8 hold A and hold B (survey-ktv1-w14). A field mob moved out of its roam region is despawned within about 20 s unless `NO_DESPAWN` is set. Send both before the mob is moved.
- Release hold: `!exec GetMobByID(ID):setMobMod(xi.mobMod.NO_MOVE,0)`
- Engage on the caller: `!exec GetMobByID(ID):updateEnmity(player)`
- Silence the mob's own swings if a pure idle-while-engaged pose is wanted (as in the Howling timing, survey-8409-d): `!exec GetMobByID(ID):setAutoAttackEnabled(false)`
- Force a skill with a fresh TP: `!mobskill <skill id> <mob id>` or `!exec local m=GetMobByID(ID);m:setTP(3000);m:useMobAbility(SKILL,player)` (proven in `docs/solo-combat-paired-observations-20261128.json` howling_timing).
- Force a spell: `!exec GetMobByID(ID):castSpell(SPELL,player)` (`lua_base_entity.cpp` `castSpell(spell, entity)` exists; not yet run here).
- Clear: `!exec local m=GetMobByID(ID);m:setUnkillable(false);m:setMobMod(xi.mobMod.NO_MOVE,0)`, then `!despawnmob ID`.

GM line lengths (ids are 8 digits). Limit 130 bytes; w98 saw 129 rejected and 115 pass, so keep every line at or under 115.

| Line | Bytes |
| --- | --- |
| `!spawnmob 17187262` | 18 |
| `!mobhere 17187262` | 17 |
| `!despawnmob 17187262` | 20 |
| `!mobskill 308 17187262` | 22 |
| `!getid` | 6 |
| place line (section 8) | 110 |
| heading readback (section 8) | 54 |
| face line (section 8) | 50 |
| facing and distance check (section 8) | 115 |
| hold A, NO_MOVE and NO_DESPAWN (section 8) | 103 |
| hold B, unkillable and clearPath (section 8) | 70 |
| face and clearPath (section 8) | 74 |
| mob state readback (section 8) | 113 |
| mobmod readback (section 8) | 114 |
| server-side engage `!exec player:engage(446)` | 24 |
| hold and protect (old, do not use) | 89 |
| engage | 47 |
| release hold | 57 |
| clear | 90 |
| force skill with TP | 76 |
| `!pos 147 -49.7 116 100` | 23 |

Pace: one line per 3 s or more. The map drops or doubles bursts. Send each GM line once, with `scripts/slash_line.py`:
`python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`.
Kuluu in world mode: a text that starts with `/` opens the chat line; `!` lines go through the same helper. Never press Enter first (it opens the Commands menu).
Wait 3 s, then read `chat_log` (reference) or the agent socket `chat_line` (Kuluu) for the answer.

## Pitfalls folded in (vt3, vt4, w3, sf1)

1. Reference launch needs `--reference-root reference/xi-on-anything`, `--reference-profile baseline`, `--window 1280x720 --ui 1280x720`. Kuluu: `FFXI_WINDOW_SIZE=1280x720`, `--graphics-profile saved`, `--menu-profile baseline`.
   Kuluu key-drive screenshots at that size are 2560x1440 (Retina, same 16:9); compare by ratio. Record the effective settings of both sides once.
2. Saved graphics profile with an isolated HOME that already holds `Library/Application Support/kuluu` (an absent folder floods the log with `markers.json save failed`, kuluu-next-bx7b). Use `graphics.json` with fps_cap 30, vsync false, and `KULUU_UNFOCUSED_CONTINUOUS=1` (sf1). Never share a HOME between two Kuluu clients.
3. `!pos` takes four arguments `x y z zone`; a fifth is read as a player name. The recipe spot `!pos 147 -49.7 116 100` is open ground in West Ronfaure. `!pos -126 -62 340` and `285` are void.
4. `!mobhere` puts the mob on the character. Offset it with the place line, or the camera sits inside the model.
5. After a zone change a mob must be spawned again. Use `!spawnmob`, then section 8 hold A and B. A spawn resets every mobmod (`CalculateMobStats` calls `restoreMobModifiers`), so send the hold lines again after each spawn.
6. Reference `Unable to see` on a target in a tree line or behind the player (w97). Superseded: place, target and engage with section 8. "4 yalms east" is not "ahead", and 4 yalms is out of melee range.
7. Natural mobs near the spot may aggro. Stay in the recipe spot; it had no actor besides the player in w3.
8. Kuluu `/shutdown` over key-drive can time out. End an owned pid with SIGTERM only after the 45 s wait; record the forced exit.
9. After killing a Kuluu client, wait about 100 s before relaunching the same character (FFXI-3201).
10. The map server can crash in a mob roam tick (`RoamRegion::contains`) and then restart; clients time out (FFXI-4001). Keep mobs NO_MOVE except in the locomotion step. If it happens, relaunch and re-spawn.
11. Build first, then lease and stage. A cargo build of 10 minutes ate a dawn window in vt3.
12. Check `uptime` (load under 6) before the hold. The 30 FPS swing timing is wrong under load 14 to 19 (sf1).

## Fixture

- Pair: one `sv*` pair (`python3 scripts/lease.py acquire --pool pair --note kuluu-next-obdg.2`). The lock server holds private copies named `xs<login>`. Also lease one reference port and one key-drive port.
- Job: both characters `!changejob WAR 10` for the swing step so the engaged melee is slow and readable and the same on both sides. Record main-hand and delay readback. Use WAR 99 for the family steps if the mob is level 35 or higher.
- Own-role pairing (batches 3 to 5): the mob is engaged on one character at a time. Run the reference character's fight with the Kuluu character parked in another zone (`!pos 387 41.014 290 107`), then the reverse. Each client frames its own character fighting. Use the same camera distance and bearing on both clients.
- Mob placement: the character at the recipe spot, the mob 2.5 yalms ahead along the character's heading (section 8). Not 4 yalms east.
- Kuluu build: current main, `python3 scripts/cargo.py build`, record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs; launch with `scripts/run-client.py --executable`.

## 1. Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py`.
2. Build once. Record commit and SHA-256.
3. Lease the pair, a reference port and a key-drive port.
4. `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note kuluu-next-obdg.2`. Another worker held `server:lock` when this sheet was written, so this queues. The acquire records the baseline checksum; keep its output.
5. Read-only database check on the lock host (this is the gate for the id lists below):
   `docker --context xi-survey exec -i xi-survey-database-1 sh -c 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" xidb --batch -e "select count(*) from mob_spawn_points where mobid between 16777216+100*4096 and 16777216+101*4096-1"'`
   (adjust the context name to the real one in `docs/hosts.md`). On xi-trial this was 0 for zone 100. The ids below come from the earlier probes, not from SQL, so the in-game answer to `!spawnmob` is the real gate.
6. Credentials: `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`.
7. Launch (leased ports):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/synthetic-provider/creds/ref.json --character <ref char> --server-ports 59431,59430,59001`
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/synthetic-provider/creds/nat.json --character <nat char> --server-ports 59431,59430,59001,59002`
8. Verify the effective settings (baseline profile, no texture pack, addon or overlay, Kuluu 30 FPS cap, 1280x720). Record the unmatched ones.
9. `!time` once; write the Vana time to the evidence file. Do not change the clock in this hold.

## 2. Family steps (M1)

One family at a time, one id at a time. Replace `ID` with the id that answered `Spawned`.

### Candidate ids per family

Zone of an id is `(id - 16777216) >> 12`. Probes: `survey-vt4` (12-02, valid on xi-trial), `survey-vt3` (12-02), inventory
`docs/monster-animation-resource-inventory-20261127.json` (November ids, now partly stale).

| Family (skeleton) | Zone | First id | Source and note | Skill ids (LSB lists) |
| --- | --- | --- | --- | --- |
| bomb (`bomb`) | West Ronfaure 100 | 17187061 Bomb | vt3: `!spawnmob` then `!mobhere` worked in both clients | Bomb list 56: 509 Self-Destruct (ends the mob), 510 Berserk. Use 510. Bomb Toss 591 is not in list 56 |
| buta (`buta`, buffalo) | West Ronfaure 100 | 17187350 Calf [Herd2] | vt4 valid. `Bull_[Herd1]` 17187333 was not found. Confirm the received model is the buta bucket | Buffalo list 57: 493 Rampant Gnaw, 494 Big Horn, 495 Snort, 496 Rabid Dance, 497 Lowing. Use 494 |
| ahriman (`ahri`) | West Ronfaure 100 | 17187373 Pyracmon | vt3: `Invalid mob ID`; vt4: Pyracmon 17093288 is an instance zone 77 mob. Probe neighbours 17187365 to 17187381 one by one | Ahriman list 4: 550 Hypnosis, 548 Blindeye, 549 Eyes On Me. Use 550 |
| yagudo (`yagu`) | Castle Oztroja 151 | 17395713 Yagudo Votary | inventory; vt4 saw 17305659 only in instance zone 129. `!zone 151`, probe | Yagudo list 270: 764 Howl, 620 Sweep. Use 620 |
| evil weapon (`evil`) | Batallia Downs 105 | 17207635 Evil Weapon | inventory; vt4: not found by name in WR. `!zone 105`, probe | none found in the trimmed `mob_skill_lists`; run melee only and record the family action as not reachable |
| antlion (`arij`) | Attohwa Chasm 7, or Abyssea Attohwa 215 | 17657980 Funnel Antlion (215) | inventory; field ids in zone 7 are unknown. Probe by name in Attohwa Chasm, else `!zone 215` | Antlion list 26: 275 Sand Blast, 276 Sand Pit, 277 Venom Spray, 279 Mandibular Bite. Use 275 |
| bat, single (`bat `) | West Ronfaure 100 | 17187127 Mouse Bat | vt4 valid. Batch 2 sampled the November single bat; this is a re-pair on the current ids | Bat list 46: 394 Blood Drain, 392 Ultrasonics. Use 394 |
| bat, flock (`bat2`, three bodies) | West Ronfaure 100 | 17187235 Ding Bats | vt4 valid. Three-body class named by survey-e1c4 | Bats list 47: 395 Jet Stream, 393 Sonic Boom. Use 395 |
| slime (`slim`) | Gusgen Mines 196 | 17580118 Jelly | batch 3 id; zone 196 has no `mob_groups` row on xi-trial now, so probe. Place after `!zone 196` and `!pos -60.1 -59.14 -180.37 196` | Slime lists 228 to 230: 432 Fluid Toss, 431 Fluid Spread, 433 Digest. Use 432 |
| skeleton (`skel`) | Gusgen Mines 196 | 17580045 Gusgen skeleton | batch 4 and 5 id (batch 5 had the target-guard failure: 17580047 was selected instead). West Ronfaure also has Enchanted Bones 17187084 and 17187040 as November ids | Skeleton list 227: 478 Hell Slash, 479 Horror Cloud. Use 478 |

Unsampled classes named for this hold by survey-e1c4 and w13: the bat classes (`bat `, `bat2`), slime, skeleton, and the motion-only and shared-skeleton
variants. Recommended order: bat2 and bat (same zone, no re-zone), then bomb, buta, ahriman (West Ronfaure), then slime and skeleton (Gusgen),
then yagudo, evil weapon, antlion. Stop a family at the first `Invalid mob ID` after the neighbour probe and record it as not reachable; do not guess ids.

Neighbour probe: ids of one name are contiguous. For a stale id, send `!spawnmob` for the id minus 8 up to plus 8, 3 s apart (17 lines, about 51 s).
The answer names the species. Despawn the wrong ones with `!despawnmob`. Record the id that matched.

### Steps for one family (both roles)

Run the reference role first, then the Kuluu role. Waits are real seconds.

1. Both clients zoned to the family zone; the observer character parked in zone 107 (`!pos 387 41.014 290 107`). Active character at the recipe spot (`!pos 147 -49.7 116 100` in West Ronfaure).
2. `!spawnmob ID`. Read the answer. If `Invalid mob ID.`, apply the neighbour probe, then stop the family.
3. Do not use `!mobhere`. Send section 8 hold A, then hold B, then the place line (2.5 yalms ahead), then the face line, 3 s apart.
4. Camera: `python3 scripts/camera_view.py reference --port <P> --pitch 0 --look-rot 0 --motionlog <file>` and the `kuluu` form with `--port <key-drive port>`. Read both poses back and use the reference value on Kuluu if it clamps.
5. Record the received model look and skeleton: reference `entities` for the id, Kuluu agent `world_input` or entity query. Compare against the inventory model index. A family is identified by the skeleton symbol in the table, not by the name.
6. Idle: unengaged, held, 8 s capture. Reference `scripts/capture_windows.py --out <dir> ref="Final Fantasy XI" --fps 30 --seconds 8 --scale 0.5`; Kuluu `scripts/capture_keydrive.py --port <PORT> --out <dir> --fps 10 --seconds 8` or the visible-window route in section 3. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
7. Locomotion (walk or run): release the hold, engage (`updateEnmity`), then walk the active character 12 yalms west with the keys for 3 s so the mob chases. Capture 10 s. Re-hold the mob afterwards and replace it with the place line. If the mob refuses to move, record that as the result (mob AI), not as a client difference.
8. Melee: section 8 steps 4 to 9 (heading readback, place ahead, face, check, `/targetnpc`, `!getid`, `/attack <t>`). Capture 12 s (at least three swings). Auto-attack stays on.
9. Family action: with the mob engaged, `!mobskill SKILL ID`, or the force skill line with TP 3000. Burst capture 6 s at 30 fps, started 1 s before the line is sent. Read the chat log lines (readies, damage) in both clients.
10. Clear: the clear line, `!despawnmob ID`, wait 3 s. For the second role, repeat from step 1 with the roles swapped. Observer parking changes with the roles.

Expected captures per family: idle clip, locomotion clip, melee clip, family action clip, per client, with the id, the received model, skeleton symbol, Vana time, camera pose and crop box.
Classification is the coordinator's. A pair is comparable only when camera, distance, light and weather match. Record the Vana time; no clock changes in this hold.
Pairs the clients cannot present equally (the mob refuses to chase, the target is hidden) are recorded as results with the cause.

## 3. Swing timing at 30 FPS (M2, gap 673)

Use the first family that spawned (a low-level WR mob: Wild Rabbit 17186866 or Forest Funguar 17187262 from vt4). Both characters `!changejob WAR 10`, no
weapon change. Reference at the baseline 30 FPS (`fps_divisor 2`), Kuluu `fps_cap 30`.

1. Fixture as in section 2, steps 1 to 5, mob held and unkillable, auto-attack off for the mob (`setAutoAttackEnabled(false)`) so only the player swings.
2. Place, target and engage with section 8 steps 4 to 9. Let it run 20 s per client (about five swings at hand-to-hand delay). Record the weapon delay.
3. Reference: capture 30 fps from the window and, in the same helper process, run the per-frame Lua observer used for Howling
   (`artifacts/survey-8409-d/howl/observer.lua` pattern): entity fields and every 0x028 with the player as actor, stamped with `xi.clock`.
   33 fps alone is proven for the reference (sf1).
4. Kuluu, dense route, in this order:
   - A. Visible window: bring the Kuluu window on screen, unoccluded and frontmost, and capture both clients in one helper:
     `python3 scripts/capture_windows.py --out <dir> ref="Final Fantasy XI" kul=kuluu --fps 30 --seconds 20 --scale 0.5`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
     sf1 saw dark frames for an occluded saved-profile window; a visible one is the fix to test. Reject a run whose frame stamps show less than 25 fps.
   - B. Smaller capture size: relaunch Kuluu with `FFXI_WINDOW_SIZE=640x360`, then
     `python3 scripts/capture_keydrive.py --port <PORT> --out <dir> --fps 30 --seconds 20 --query-first`. The tool prints achieved fps and the largest gap; accept at 25 fps or better. Only timing is read from this run; record the size change.
   - C. Log route (cross-check, already proven for Howling): `COMBAT_ACT` and `CLIP_OK` log lines with microsecond stamps for the swing, plus
     pipelined key-drive screenshots with receipts (every 60 ms), same detector on both clients.
5. Detector, one for both clients: crop around the player; swing start is the first frame after the combat action packet whose luminance change exceeds the
   threshold (use the Howling thresholds: mean abs change over 4.5 and over 700 pixels changed by more than 50), swing end is the first later frame below
   the settle threshold. Five swings per client. Report start-to-end wall time (ms), the spread, and the interval between swings.
6. Result: matched when the mean durations agree within one frame at the slower capture rate and within 10 percent; otherwise needs-fix on `SchedulerRuntimePlugin`
   with a Bead. If neither dense route reaches 25 fps, record the achieved rate and keep the row open; do not infer a duration from 10 fps frames.

## 4. Evidence JSON

`docs/lock-bundle-obdg2-paired-observations-<date>.json` with: identity (host, game, reference pin and app sha, Kuluu commit and executable SHA, settings,
pair, ports), per family `{family, skeleton symbol, zone, id, answer to !spawnmob, received model, role order, idle, locomotion, melee, action, frame paths and
timestamps, crop boxes, verdict, cause for not reachable}`, the M2 table (frames per second achieved per route, per-swing times), the cleanup readbacks, and the
`lock release` checksum line.

## 5. Cleanup

1. Every spawned id: the clear line, `!despawnmob ID`.
2. Characters back to the pre-run position (`before-chars` taken at the start: zone, x, y, z for both) with `!pos`; job back to the recorded one with `!changejob`.
3. Both clients shut down with `chat_send /shutdown` (reference) and the Kuluu `/shutdown`; confirm the sessions are gone. SIGTERM an owned pid only after 45 s.
4. `python3 scripts/synthetic_provider.py lock release`. It resets `xidb` from the baseline and verifies the table checksum; paste its checksum line into the evidence.
   Lock release resets every mob, character and flag change made here. No other restore is needed.
5. `python3 scripts/lease.py release --all`. Comment results on `kuluu-next-w7r7`, `kuluu-next-dwfc.4.15` and `kuluu-next-obdg.2`.

## 6. Other open gaps that need a spawned mob (candidates)

Scan of `docs/feature-census-gaps.json` (open and partial rows). xi-trial has no field spawns, so earlier workers could not stage these.

| Index | Scenario | Owner | Recommendation |
| --- | --- | --- | --- |
| 769 | Screen-space distortion on enemy-target effects (Slow, Silence, Paralyze, Bind) and a confirmed ring-class draw | fk50.31 | Add `needs kuluu-next-obdg.2`. The row says "no rendered mob fixture on xi-trial". Held mob 6 yalms ahead; cast each spell from the character; capture the mob and the screen. Reuse the hold and protect line. |
| 214 | Weapon Effect ON/OFF during a weapon skill (Fast Blade with a glowing weapon) | vxne.6.5 | Add `needs kuluu-next-obdg.2`. A weapon skill needs an engaged target in reach; w97 could not target a Forest Hare in the reference. A held, placed mob fixes it. Needs the relic weapon recipe in the Bead. |
| 760 | Breakga (spell 365) cast by a monster | dwfc.4.7 | Add as an alternative to `ak76`: `!exec GetMobByID(ID):castSpell(365,player)` on a spawned mob replaces the injected 0x028. The binding exists; the call has not been run, so a failed cast sends the row back to `ak76`. |
| 591 | Self knockback from a mob move | dwfc.7.7 | No. It is already linked to `kuluu-next-yzry`, which takes a spawned mob with a knockback skill. |
| 630 | Party battle music for a party-claimed monster inside and beyond 45 yalms | zm81 | Yes (2026-12-04, survey-party-w10). Route w36 failed: zone 93 is an instance zone, `!zone 93` places both characters in zone 0 and spawns no quadav. Two characters in one party, spawned mob held in a field zone, A engages, B stands at 30 and 60 yalms. Gap now has `needs` obdg.2. |
| 784, 786 | Chat filter foes rows with a readied skill; log routing of resist rows | 1yjl.20 | No. Both say reachable with the w99 fixture (South Gustaberg natural mobs). A held mob would help only if that fixture is gone. |
| 625, 645, 623, 725 | Particle and generator gaps | dwfc.5.x | No. None needs a mob. |

Other mob-related rows in the census (monster death, `/check`, claim colour, battle music, nameplate colours, mob casts, enmity lines) are scored; they stay with their scores.
Index 475 (M1) and 673 (M2) are the two rows this bundle serves.

## 7. Refresh 2026-12-04 (survey-runsheet-w4, file-only; no client, lease or lock used)

Server. Replace section 1 steps 3 to 6 and section 5 step 4 with a local server:

1. `python3 scripts/host_capacity.py` and `uptime` (load under 6). Lease the pair, a reference port and a key-drive port.
2. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-obdg.2`. Read the printed slot and `--server-ports`; slot N adds 10 x N to each port.
   Launch the reference with `--server-ports <auth>,<data>,<view>` and Kuluu with the same list plus the search port, as the acquire prints them.
3. Credentials: `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`.
4. The database check in step 5 runs against `xi-local-N-database-1`, not `xi-survey-database-1`. Zone 100 `mob_spawn_points` is still empty on the baseline.
5. Release: `local N lock release`. Fallback only when no host has a free slot: `lock acquire` on the shared lock.

Members. Section 6 is out of date. Census gaps that name this bundle in `needs` (9), by scenario text:

| Idx | Scenario (exact) | Owner | Step here |
| --- | --- | --- | --- |
| 503 | Monster-family animation coverage beyond the sampled actors | `w7r7` | section 2, the family steps (M1) |
| 673 | not a `needs` row; swing timing `dwfc.4.15` | `dwfc.4.15` | section 3 (M2) |
| 221 | Config > Misc. 3: Weapon Effect ON/OFF during weapon-skill action visuals (Fast Blade with a glowing weapon) | `vxne.6.5` | W1 below |
| 826 | Screen-space distortion on enemy-target effects (Slow, Silence, Paralyze, Bind) and a confirmed ring-class draw | `fk50.31` | W2 below |
| 815 | Breakga (spell 365) effect, cast by a monster | `dwfc.4.7` | W3 below |
| 811 | Locked-on analog stick travel at 150 degrees and its mirror in open ground | `dwfc.7.1` | W4 below |
| 840 | Config > Chat Filters: System Lv. 3 Countdowns, lot results and others' synthesis/fishing results filters | `1yjl.20` | W5 below (held mob `ktv1`) |
| 869 | Config > Chat Filters: chatfilters_1 bits 0-1 suppression of others' melee lines | `1yjl.20` | W5 |
| 870 | Config > Chat Filters foes rows 30-35: isolate the line each row hides (party and non-party fights) | `1yjl.76` | W5 |
| 871 | Config > Log Window 1/2 routing of For Self resist rows | `vxne.47` | W5 |

Section 6 rows 784 and 786 said "No" because South Gustaberg hornets worked. They flew out of range in w42, so the held West Ronfaure mob replaces them (`kuluu-next-ktv1`, `docs/two-client-social-fixtures-20261203.md` F1).
Section 6 rows 769, 214 and 760 are now the census gaps 826, 221 and 815. Gap 815 keeps `needs obdg.2`: a monster caster is the only route, because the ak76 injected 0x028 used an NPC and the reference drew nothing.

Steps added after the family steps. All use the held mob at the recipe spot (section 2 steps 1 to 3) and the section 2 camera and capture rules.

- W1 (221). Equip a relic or empyrean weapon with `!additem`. Config > Misc. 3 Weapon Effect ON. Engage the held mob, use Fast Blade from the weapon-skill menu once TP is 1000 or more (melee to build TP; `!mobskill` is for mobs only). Burst-capture 6 s at 30 fps in both clients. Set Weapon Effect OFF and repeat. Restore the option.
- W2 (826). Held mob 6 yalms ahead. Cast Slow, Silence, Paralyze and Bind from the character with `!changejob BLM 99` (record any spell the job does not know). One burst per spell per client, with the draw log in the reference.
- W3 (815). Done by survey-obdg2-w17 (scored). Line: `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_SPELL_COST,1);m:castSpell(365,player)` (99 bytes). Without NO_SPELL_COST the Funguar has no MP and the cast is refused silently.
- W4 (811). Needs a held mob to lock on to. Reference launched with the virtual gamepad build (`--virtual-gamepad --controller-trial-seed`, root `/Users/jon/src/xi-ref-vpad`, verified by `lg9.18.7`). Start 6 yalms from any wall, lock on, hold the stick at 150 and -150 degrees from facing for 1.0 s in both clients.
- W5 (840, 869, 870, 871). Run the F1 recipe lines of the fixtures document: `!mobskill 309` Spore and `308` Frogkick, 60 s per toggle, one chat-filter or log-row toggle at a time (staging text in each gap's `triage.staging_w48`). Lot results: party both characters, then `!exec player:addTreasure(4096)`. Resist rows need the chat-line-windows reference build `/Volumes/Kuluu/src/xi-ref-chatwin` (commit 813fd32, F2).

Also the earlier hold-level note: run `kuluu-next-ktv1` first. Its acceptance (mob held in reach for 60 s) gates W1 to W5. When the map server crashes, move on and record the cause (pitfall 10).

Checker `scripts/runsheet_check.py docs/lock-bundle-obdg2-runsheet-20261203.md kuluu-next-obdg.2`, 2026-12-04: every Bead exists. The sheet cites `artifacts/survey-8409-d/howl/observer.lua` as a pattern. That file is not in Git (artifacts stay out of Git), so a worker must rebuild the per-frame observer from the Howling evidence in `docs/` or recapture it on the host that holds it.

## 8. Melee targeting recipe for the held mob (survey-ktv1-w9, 2026-12-04; corrected by survey-ktv1-w14; file-only, not run)

Status: survey-obdg2-w12 ran the w9 lines. The gate and `/targetnpc` passed, then `/attack` gave "You cannot attack that target." (msg 446).
The w14 subsection below gives the cause and replaces the w9 lines. Use the w14 lines.

Why survey-obdg2-w6 failed (comment on `kuluu-next-ktv1`): the mob was not in front of the character, and 4 to 5.4 yalms is out of melee range.
This recipe does not turn the character. It puts the mob where the character already faces, at a distance inside melee range.
Every server fact below was read in `build/lsb-server` at `73e01519`, the source of the lock and local server image. LSB Lua paths are relative to its `scripts` folder.

### Server rules (LSB 73e01519)

| Rule | Value | Source |
| --- | --- | --- |
| Engage refusal order | claim, then 30 yalm "lose sight", then facing ("Unable to see"), then range ("out of range") | `src/map/entities/char_entity.cpp` `CCharEntity::CanAttack` |
| Facing | `facing(player, mob, 64)`: the bearing to the mob is within 31 rotation units (under 45 degrees) of the player's rotation | `src/common/utils.cpp` `facing`, `infront`, `facingAngle` |
| Player rotation | The last `dir` byte in the client's 0x015 position packet. The server does not turn the player to its target | `src/map/packets/c2s/0x015_pos.cpp` |
| Melee range | 3D origin distance at most player hitbox + 2.0 + mob hitbox | `src/map/entities/battle_entity.cpp` `GetMeleeRange` |
| Hitboxes | Forest Funguar 1.2 (`hitbox: 12`); Hume, Elvaan, Mithra 0.4; Tarutaru 0.3; Galka 0.8 | `data/zones/west_ronfaure/mobs.yaml` `Forest_Funguar`; `src/map/utils/charutils.cpp` `SetRaceHitbox` |
| Range for this pair | 3.6 yalms (Hume, Elvaan, Mithra), 3.5 (Tarutaru), 4.0 (Galka). w6 was refused at 5.4, as these predict | as above |
| Rotation byte | 0 is +x; 64 is -z. A point ahead at distance d is `x + d*cos(r*pi/128)`, `z - d*sin(r*pi/128)` | `src/common/utils.cpp` `worldAngle`; LSB `utils/utils.lua` `utils.getNearPosition` |
| `!pos` heading | `!pos x y z` calls `setPos(x, y, z, 0)` and sends 0x05B with `dir` 0. `!pos x y z zone` calls `setPos(x, y, z, 0, zone)`: a full zone change, also into the current zone (w14 correction). The reference-client skill says it "sets no rotation"; the script disagrees | LSB `commands/pos.lua` lines 118 and 120; `src/map/lua/lua_base_entity.cpp` `setPos`; `src/map/packets/s2c/0x05b_wpos.h` |
| Why `!spawnmob` says "already spawned" | LSB 73e01519 spawns field mobs from `data/zones/*/mobs.yaml`. 17187262 is a live Forest Funguar (region `se_445`, level 5 to 6). `!mobhere` moves it | `data/zones/west_ronfaure/mobs.yaml` entry `17187262` |

Mob target index: 17187262 minus zone base 17186816 (16777216 + 100 x 4096) is 446.

### Client facts and open points

- Reference: the arrow keys orbit the camera only (`scripts/camera_view.py`). The character turns only when it moves, so no key or camera command sets its heading. Do not use keys.
- Reference `/targetnpc` selected an enemy, and Attack confirmed at 2.5 yalms (`docs/quick-commands-observations.json` `target_contexts`; older pin `feca21f`, South Gustaberg). Its eligibility rule (view cone, occlusion, distance floor) has no recorded specification. w6 saw no selection for a mob behind the character or inside about 3.5 yalms at an unrecorded bearing.
- Kuluu `/targetnpc` picks the nearest non-PC entity with no view test (`kuluu/src/view_native/slash_commands.rs` `cycle_npc`). A nearer natural mob would win, so `!getid` stays the guard.
- Kuluu takes the heading from a 0x05B for its own character (`kuluu-session/src/session/mod.rs`, `s2c::WPOS`). Whether the reference takes `dir` from 0x05B is unverified. Step 4 below reads it back.

### Window

- Distance: 2.5 yalms, origin to origin, same y. Allowed 1.6 to 3.4 (above the touching hitboxes, 0.1 below the Tarutaru range).
- Bearing: 16 rotation units (22.5 degrees) off the heading. The offset moves the mob 0.96 yalm sideways so the character model does not hide it from the camera. The facing cone allows 31.
- Checked for all 256 headings with the LSB `worldAngle` formula: the facing difference is 16 for every heading.

### w9 lines (superseded by the w14 lines below; kept as the record of the w12 run)

1. `!pos 147 -49.7 116 100`. Wait 5 s. This resets the camera behind the character.
2. `!mobhere 17187262` (17 bytes). Wait 3 s.
3. Hold and protect, within 10 s of step 2: `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true)` (89 bytes). Wait 3 s.
4. Heading readback: `!exec player:printToPlayer('rot '..player:getRotPos())` (54 bytes). Record `rot R`.
   Cross-check the client: reference `game_lua` `xi.game.entity(1024,'Heading')` (recomp notes, observation techniques); Kuluu agent `world_input` heading.
   R is 0 if the client took the `!pos` heading. Any other value is the client's own heading, which is still correct for step 5. Do not move after this step.
5. Place ahead: `!exec local p=player:getPos();GetMobByID(17187262):setPos(utils.getNearPosition(p,2.5,(p.rot+16)*math.pi/128))` (110 bytes). Wait 3 s.
6. Mob faces the character: `!exec GetMobByID(17187262):lookAt(player:getPos())` (50 bytes). Wait 3 s.
7. Gate: `!exec local m=GetMobByID(17187262);player:printToPlayer(player:checkDistance(m)..' '..tostring(player:isFacing(m)))` (115 bytes).
   It must print about `2.5 true`. `isFacing` calls the same `facing(…, 64)` as `CanAttack`. If it prints `false`, the heading changed: repeat steps 4 to 7.
8. `/targetnpc`, wait 2 s, then `!getid`. It must print `Forest Funguar's ID is: 17187262`.
   If the reference selects nothing: use the control `target` call with index 446 (as in `docs/combat-gm-paired-observations-20261201.json`, index 274). Record that `/targetnpc` failed with the gate true.
   If Kuluu selects another entity: agent `{"cmd":"set_cursor_target","zone_id":100,"target_index":446}`.
9. `/attack <t>`. Expect status 1 (engaged) and swing lines, with no "Unable to see" (facing) or "out of range" (distance) line. Hold 60 s for the `kuluu-next-ktv1` acceptance.
10. Roles swap: `!despawnmob 17187262`, park the first fighter in zone 107, and repeat steps 1 to 9 on the other character. `!mobhere` spawns the mob again.

Optional explicit heading (not needed above): `!exec local p=player;p:setPos(p:getXPos(),p:getYPos(),p:getZPos(),R)` (68 bytes) sends 0x05B with `dir` R and resets the camera. Use it only after step 4 has shown the client takes `dir`.

### w9 next check (superseded by the w14 next check)

Run steps 1 to 9 on the reference, then on Kuluu. Record R, the client heading, the step 7 output, the step 8 path, and the step 9 lines.
Pass: step 7 prints `true` and a distance under 3.4, `!getid` prints 17187262, and the fight holds 60 s with no refusal line in each client.
If the reference `/targetnpc` still selects nothing while step 7 is true, the cause is client-side eligibility. Record the motion-log camera eye and the `game_entities` row for index 446, continue with the control target, and create a reference-research Bead for the `/targetnpc` rule.
Then run W1 to W5 and the section 2 melee steps with these lines.

### w14 correction: msg 446 and the drifting mob (survey-ktv1-w14, 2026-12-04; read in LSB `73e01519`, not run)

Server path for msg 446 on `/attack`. The 0x01A Attack handler calls `PAI->Engage(EntityId(GetEntity(ActIndex)))` (`src/map/packets/c2s/0x01a_action.cpp`).
`CPlayerController::Engage` calls `CCharEntity::IsValidTarget(target, TARGET_ENEMY)`, then `applyTargetRestrictions` (`src/map/entities/char_entity.cpp`).
It sends msg 446 when `CTargetFind::getValidTarget` returns null (`src/map/ai/helpers/targetfind.cpp`). That happens when one of these is true:

| Condition | Source | Our lines |
| --- | --- | --- |
| ActIndex is 0 or names no mob, PC, pet or trust | `CBaseEntity::GetEntity`, `EntityId::resolveEntity` | not ours; a client-side target index fault |
| Player and mob battle ids differ | `getValidTarget`; mob `Spawn` sets 0; only battlefields set it | not touched |
| Confrontation effects differ | `CMobEntity::ValidTarget` | not touched |
| Mob `isDead()`: HP 0, status DISAPPEAR (2), or state `CDeathState` (action 22) or `CDespawnState` (action 24) | `src/map/entities/battle_entity.cpp` `isDead` | yes, see the cause below |
| Allegiances equal, or not both at most player (1) | `CBattleEntity::ValidTarget` | not touched: field mob 0, player 1 |

Not causes: `setUnkillable` (it only stops HP at 1), `NO_MOVE`, and `updateEnmity` (mob-side engage).
A claim by another player gives msg 12 (already claimed). Facing and range are checked later in `CanAttack` and give other lines.

Cause of w12 run 1 (read from source, to be confirmed by step 13 below):
Forest Funguar 17187262 is a region mob (`se_445`, x -125 to 9, z -535 to -429, `data/zones/west_ronfaure/regions.yaml`). The recipe spot is about 600 yalms outside it.
In `CMobController::DoRoamTick`, an idle mob checks home once `ROAM_COOL` (default 20 s, `src/map/utils/mobutils.cpp`) has passed since its last action. A moved mob checks at the next tick.
`IsFarFromHome()` is true outside the region. `CMobEntity::CanRoamHome()` returns false when `NO_MOVE` is above 0, and for every region mob.
Then, unless `NO_DESPAWN` is set, the mob is despawned and set to respawn in 60 s inside its region.
In w12, the w9 lines took about 20 s from `!mobhere` to `/attack`. The mob was despawning or gone when `/attack` arrived.
w6 held the mob for 60 s because its `updateEnmity` engaged the mob. An engaged mob runs the combat tick, not the roam tick. The w9 lines sent no `updateEnmity` before `/attack`.

Cause of the w12 run 2 drift:
- Stale roam path. `CPathFind::FollowPath` does not check `NO_MOVE`, and Lua `setPos` does not clear the path. A roam path started before the hold continues from the new spot toward its old waypoints. The w12 readback (127.6, 58.8) is on the line from the spot toward `se_445`.
- Despawn and respawn, as above. A spawn (also `!mobhere` on a despawned mob) resets every mobmod (`CalculateMobStats` calls `restoreMobModifiers`), so an earlier hold is lost.
- `getCurrentAction` returns 16 whenever the state stack is empty. A despawned mob also reads 16, so action 16 alone does not prove the mob is alive.

What keeps the mob still: `NO_MOVE` 1 stops new roam, home and chase paths. `NO_DESPAWN` 1 stops the far-from-home and off-navmesh despawn. `clearPath()` ends a path in progress.
`setSpawn` does not help a region mob: `DistanceFromHome` measures from the region, not from `m_SpawnPoint`. `!spawnmob` without a despawn time sets no despawn timer.

### w14 lines (fighter only; `slash_line.py`, one line per 3 s or more; every line at most 115 bytes)

1. In zone 100: `!pos 147 -49.7 116` (18 bytes). This sends 0x05B with `dir` 0 and no zone change.
   From another zone: `!pos 147 -49.7 116 100` (23 bytes), a full zone change. Wait for the zone-in to finish. Then wait 5 s.
2. `!spawnmob 17187262` (18). Both `Spawned Forest_Funguar 17187262.` and `Mob is already spawned` are good. The mob stays in `se_445`. Do not use `!mobhere`.
3. Hold A (103): `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)`
4. Hold B (70): `!exec local m=GetMobByID(17187262);m:setUnkillable(true);m:clearPath()`
5. Mobmod readback (114): `!exec local m=GetMobByID(17187262);player:printToPlayer(m:getMobMod(65)..' '..m:getMobMod(17)..' '..m:getStatus())`
   It must print `1 1 0` (`no_move` 65 and `no_despawn` 17 in `data/enums/mob_mod.yaml`; status 0 is normal). Otherwise repeat steps 3 to 5.
6. Heading readback (54), as w9 step 4. Do not move after this step.
7. Place (110), as w9 step 5.
8. Face (74): `!exec local m=GetMobByID(17187262);m:clearPath();m:lookAt(player:getPos())`
9. Gate (115), as w9 step 7. It must print about `2.5 true`.
10. State readback (113): `!exec local m=GetMobByID(17187262);player:printToPlayer(m:getStatus()..' '..m:getCurrentAction()..' '..m:getHP())`
    It must print `0 16 <HP above 0>`. Status 2, action 22 or action 24 means dead or despawning: go back to step 2.
11. `/targetnpc`, wait 2 s, then `!getid`. It must print `Forest_Funguar's ID is: 17187262`. Fallbacks as in w9 step 8.
12. `/attack <t>`. Pass: engaged, swing lines, no refusal line, held 60 s. After the engage, `!exec GetMobByID(17187262):updateEnmity(player)` (47) makes the mob fight back.
13. If step 12 gives msg 446 while step 10 is good: send step 10 again, then `!exec player:engage(446)` (24).
    `CLuaBaseEntity::engage` runs the same server path with index 446. If it engages, the client sent another target index or refused by itself; record it as client-side.
    If it also gives msg 446, record `!exec player:printToPlayer(GetMobByID(17187262):getBattleID()..' '..player:getBattleID())` (89) and the step 5 and 10 output.

Cleanup: the clear line (90), then `!despawnmob 17187262`. The next spawn resets the mobmods. `lock release` resets the database, not the running map process.
Role swap: despawn, park the first fighter in zone 107, and repeat steps 1 to 12 on the other character. The spawn resets the mobmods, so send hold A and B again.

### w14 next check (one local-slot hold, reference fighter first, then Kuluu)

1. Steps 1 to 10. Then wait 30 s (more than `ROAM_COOL` 20 s) and send steps 9 and 10 again. Both must still pass. This confirms the despawn cause and the fix.
2. Steps 11 to 12. Record the step 5, 6, 9 and 10 output, the targeting path, the step 12 lines, and the time from step 2 to step 12.
3. Pass: as in the w9 next check, plus the 30 s recheck. On msg 446, run step 13 and record which branch it took.

### w17 result (survey-obdg2-w17, 2026-12-04, local slot 0; evidence `docs/lock-bundle-obdg2-paired-observations-20261204-w17.json`)

The w14 next check passed on the reference and on Kuluu. No msg 446 occurred. Corrections to the w14 lines:

- The state and mobmod readbacks print status 1 (not 0) for a held spawned mob. Only status 2, or action 22 or 24, means dead.
- A GM line over 130 bytes is dropped. Keep every line at or under 115 bytes.
- After `/attack off` the held mob left the hold within about 2 min (respawned in `se_445`, every mobmod 0). Send hold A, hold B, place and face again after any disengage.
- `!despawnmob 17187262` then `!spawnmob 17187262` answers `Spawned` and is the role swap.
- Reference `/shutdown` closed the control port but the app kept running. Use SIGTERM on the owned pid after the 45 s wait.
- A mob needs the `NO_SPELL_COST` mobmod to cast (see W3).

Party battle music (gap Party battle music for a party-claimed monster): form the party with the Kuluu agent `party_invite` and the reference `/join`, read `getPartySize()` back, move the observer with `!pos 147 -49.7 Z` (z 146 is about 31 yalms, z 160 about 45 to 46, z 176 about 61). Reference music opens come from `FFXI_SOUND_LOG=1` on `xi-ref-audio`; Kuluu logs `audio::bgm` engage signals with `party_claim_near`.

Residual member gaps from that hold (steps: the party music paragraph above, with the Kuluu debug log or the solo control):

| Scenario (exact) | Owner | Step |
| --- | --- | --- |
| Party battle music: Kuluu played track (103 or 109) at each observer distance from a party-claimed monster | `zm81` | repeat the observer steps with a track-level Kuluu audio log |
| Party battle music: solo control (observer not in the party) plays slot 2 track 101, and the reference boundary at 44.6 and 45.57 yalms | `zm81` | observer leaves the party at 31 yalms; reference at 44.6 and 45.57 yalms |

## 9. Corrections from the first run (survey-a0a0-w14, 2026-12-04, local slot 3)

Evidence: `docs/lock-bundle-obdg2-paired-observations-20261204-w14.json`. The section 8 place line and the NO_MOVE hold both fail.

- Place: `!exec local p=player:getPos();GetMobByID(ID):setPos(p.x+DX,p.y,p.z+DZ,0,100)`. Use DX 2.4 and DZ -0.8 for melee, DX 4 and DZ -1.5 to view. Heading after `!pos` reads 0, so +x is ahead.
  A three-argument or table `setPos` moves the server mob and never reaches the client. Five arguments with the zone id work, as in `!mobhere`.
- Hold: NO_MOVE alone does not stop an unengaged Bomb or Ding Bats; they drift away. Use `m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true);m:updateEnmity(player)` in one line.
  An engaged mob swings at the player at 2.4 and 4 yalms. The "idle" clip is therefore an engaged-hold pose.
- `!exec` lines of 130 bytes or more are dropped without an error. Read back every staging line with `printToPlayer`.
- Kuluu: `/targetnpc` selected nothing and `/attack <t>` after the agent `set_cursor_target` did not engage. The agent `engage` command did. Reference `/targetnpc` and `/attack <t>` engaged.
- Kuluu windows give dark frames under `capture_windows.py`; use `capture_keydrive.py` (no `--query-first`).
- Skill 510 Berserk is valid for the Bomb; the held mob can despawn without a line after a skill and a disengage. Run `!mobhere` and the hold line again.

## 10. Plan for the third hold (survey-a0a0-w23, 2026-12-04)

Run order: M2 swing timing (dwfc.4.15) on the Forest Funguar with section 8 and 9 lines, then W1 to W5 as listed in section 7.
Engage Kuluu through the agent socket `engage` command, not `/targetnpc` or `/attack <t>` (tracked under f6s0.22).
Pace GM lines 2 s apart. Keep every `!exec` line under 130 bytes.
