# Lock hold run sheet: combat log mode, Curaga range and self knockback (bundle kuluu-next-yzry)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-runsheet-w23, 2026-12-04; Y3 corrected by survey-knockback-w28 from the LSB source. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)` for packets, and `lock server GM command` for `!mobskill` and `!mobhere`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`). Kuluu: any build at or after `a01b7b07`.
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to `docs/lock-bundle-yzry-paired-observations-<date>.json` and comment on each Bead below.
Shared steps come from the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md): section 3 (before the hold), section 4 (GM lines) and section 9 (after the hold).
Earlier recipe and evidence: `artifacts/lockhold-572a-20261201/README.md` (leg A there is the reference half of Y1).
Lock bundle: `kuluu-next-yzry`.

## 0. Summary

| Item | Value |
| --- | --- |
| Legs | Y1 Whirlwind colours, Y2 Curaga out of range, Y3 self knockback, Y4 swing duration (optional), Y5 K.O. sound (optional) |
| Party | Two characters per client pair (four characters), one party per side, West Ronfaure (zone 100) |
| Hold length | about 70 min plus 25 min optional. Request `--ttl 3h` |
| Local-server route | Preferred: `local any lock acquire`. Use the mini's `lock acquire` only when no host has a free paired slot |
| Missing tools | The knockback watcher `watch_a.py` of survey-485f-w66 is not in this checkout. It is optional (section 3); owner `kuluu-next-dwfc.7.7` |

## 1. Members and open census gaps

| Idx | Census scenario text (exact) | State today | Leg |
| --- | --- | --- | --- |
| 635 | Self knockback: movement lock and displacement on the knocked-back player | open; no Full-Force Blow seen in 7 min per client on xi-trial (w66) | Y3 |

Gap 635 is the only open gap whose `needs` is `kuluu-next-yzry`. Re-derive its index by text if the file moved.

| Member Bead | Leg | Acceptance in one line |
| --- | --- | --- |
| `kuluu-next-f6s0.19.2` | Y1 | Kuluu Whirlwind: skill line, self damage in mode 28, other member in mode 32 (reference: self red/pink, other white) |
| `kuluu-next-f6s0.19` | Y2 | Kuluu Curaga cast with a member truly out of range, and the reference with the same member |
| `kuluu-next-dwfc.7.7` | Y3 | Reference input lock duration and displacement; Kuluu comparison |
| `kuluu-next-dwfc.4.15` | Y4 | Swing animation start-to-end from at least 30 fps frames in both clients |
| `kuluu-next-zm81.6` | Y5 | K.O. cue timing from the confirmed state, level-up gain and pan |

## 2. Commands (local server)

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6); `python3 scripts/cargo.py build`. Record the commit and SHA-256 of `target/debug/kuluu`.
2. `python3 scripts/lease.py acquire --pool pair` twice (two pairs, four characters) and two key-drive ports. Stop on `held by`.
3. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note yzry`. Note slot N and the ports.
4. Offline staging: `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone FROM chars WHERE charname IN (<names>)"` to `artifacts/<actor>/yzry/chars-before.txt`. Put all four characters in zone 100 by `local N sql` or `local N place`. Set WHM main job on the Curaga casters. Level 99 for Y1 and Y2, level 1 for Y3 with `!immortal` sent first (restore the saved level at the end; `chars-before.txt` has it).
5. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/<role>.json` for each character.
6. Launch both pairs with the mixed2 section 3 step 8 command lines and its fixture corrections (omit `--server`; add `--reference-root reference/xi-on-anything`; set `FFXI_AGENT_LISTEN=/tmp/<actor>.sock`). Fixtures from w25: reference `chat_send` takes `{"line": ...}` (`{"text": ...}` is ignored); Kuluu walks on key `w` only; the map server drops GM lines over 136 bytes; after a `!pos` zone reload wait 12 s.
7. After the hold: `local N lock release`; release the leases; section 9 of mixed2.

## 3. Fixture and tool prerequisites

| Item | Needed by | Exists |
| --- | --- | --- |
| Registry fixtures | none: every leg uses GM commands, no packet fixture | not applicable |
| `!mobskill`, `!mobhere`, `!spawnmob`, `!hp`, `!immortal` GM commands | Y1, Y3, Y4, Y5 | yes, on the lock server only (not `xi-trial`) |
| `scripts/capture_windows.py` | Y3 video at 60 fps, Y4 | yes (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`. |
| `scripts/capture_keydrive.py` | Kuluu capture fallback (about 10 fps only) | yes |
| `scripts/burst_capture.py` | Y1, Y2 frames | yes |
| Knockback watcher that holds Up at the Full-Force Blow ready event (`watch_a.py`, survey-485f-w66) | Y3 optional | no in this checkout; the lock-server `!mobskill` removes the long wait, so key-drive by hand is enough. Owner `kuluu-next-dwfc.7.7` for any rewrite |
| Dense Kuluu capture of a small or visible window | Y4 | no tool of its own; use `capture_windows.py` with the Kuluu window visible. Owner `kuluu-next-dwfc.4.15` |

No new Bead is needed. No gap `needs` change is needed.

## 4. GM lines (all under 130 bytes, 3 s apart, one sender at a time)

| Id | Sender | Line | Bytes | Use |
| --- | --- | --- | --- | --- |
| G01 | each | `!setplayerlevel 99` | 18 | Level 99 (Y1, Y2) |
| Y-1 | each | `!setplayerlevel 1` | 18 | Level 1 (Y3) |
| Y-2 | each | `!zone 100` | 10 | West Ronfaure |
| Y-3 | each | `!pos -252 -34 -57 100` | 22 | Tunnel Worm area only (Y1, Y2). GM y is height, about -34 (w25 corrected 317). `!pos` with a zone reloads the zone: wait 12 s before the next line |
| Y-4 | one | `!mobskill 463 17187108` | 23 | Whirlwind on the Forest Hare; verify the live id first |
| G31 | - | `!mobskill 424 17186834` | 22 | Superseded for Y3 by section 5a. It gives the mob no target, so nothing happens (w25) |
| G35 | each | `!immortal <own character name>` | 20 | Toggles. Without a name it acts on the cursor target, which can be a mob. Required before any level 1 leg (w25: an Orcish Fodder killed the level 1 reference character). Read `Immortal` back before sending it again |
| Y-5 | one | `!hp 0` | 6 | Y5 only, after the K.O. state anchor is read |

## 5. Ordered legs

Order: Y1 then Y2 (same zone and party), Y3 (needs level 1 and a move), then optional Y4 and Y5.

### Y1 Whirlwind colours (`kuluu-next-f6s0.19.2`)

1. Party of two per side; both at level 99; both in zone 100 near the Forest Hare 17187108.
2. Engage the hare from the Kuluu character with the party member standing next to it.
3. Send Y-4 from the reference character (say line). Wait 3 s.
4. Capture the chat log of both members in both clients (`ref-aoe-log.json` form: line text and mode) and a screenshot per client.
5. Expected: three lines in order (readies, self damage mode 28, other member mode 32); compare colours with Config > Font Colors.
6. Repeat once with the roles swapped so each client sees self and other.

### Y2 Curaga out of range (`kuluu-next-f6s0.19`)

1. One member is a WHM, in party with the second member.
2. Move the second member more than 10 yalms away (position via `!pos`, second `!pos` after 3 s). Check the distance from the pose of both in `world_input` or the control-port status call.
3. Cast Curaga on the caster (Kuluu: spell menu; reference: same menu). Record the lines: "starts casting", "casts Curaga", "recovers N HP" and any line for the member out of range. Capture the party window HP of both members before and after.
4. Repeat once with the member inside range for the baseline difference (reference showed an extra "recovers 0 HP" line, mode 23).
5. Evidence: `artifacts/<actor>/yzry/Y2/{ref,kul}-curaga-oor.png`, chat logs.

### Y3 Self knockback (`kuluu-next-dwfc.7.7`, gap 635)

1. Use the section 5a recipe (held Forest Funguar, explicit target). Send `!immortal <name>` first, then Y-1 (level 1) as in 5a.
2. Place and face the mob as in 5a steps 4 to 9. Do not use the Tunnel Worm: it is not drawn in Kuluu, cannot be engaged, and leaves its spot (w25).
3. Hold key `w` on the character under test (Kuluu walks on `w`; `numpad8` and `Up` do not move it; the reference walks on `w` or `numpad8`). Send the 5a fire line. Hold through the shove.
4. Capture at 60 fps with `scripts/capture_windows.py` (saved graphics) and the position per frame (control-port status for the reference, agent `world_input` for Kuluu). Measure input lock duration and displacement. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
5. Repeat on both clients. Alternative if skill 424 shows no shove: another skill with `knockback` 3 or more (5a fallback).
6. Restore the saved level in cleanup from `chars-before.txt`.

### Y3 recipe 5a: deterministic self knockback (survey-knockback-w28, read in LSB `73e01519`, not run)

Why `!mobskill 424 <id>` did nothing (w25). `commands/mobskill.lua` calls `targ:useMobAbility(skillID)` with no target. `CLuaBaseEntity::useMobAbility` then uses `GetBattleTarget()`, and a worm without enmity has none, so it returns without a skill. The mob was also about 26 yalms away, over the skill range of 7.0, and the default path checks that range (`src/map/lua/lua_base_entity.cpp`).
Fix. `useMobAbility(skillId, target, castTimeOverride, ignoreDistance)` takes an explicit target and skips the battle-target and range checks when `ignoreDistance` is true. Engagement is not needed. The mob state must accept a skill (idle is fine); `CMobSkillState::init` only needs a valid enemy target (`mobskill_state.cpp`).
Skill 424 Full-Force Blow: `mob_skills` row `424,168,'full-force_blow',aoe 0,distance 7.0,anim 2216,prepare 1000,valid targets 4 (enemy),knockback 1`. `xi.combat.knockback.calculate` returns the row level (1) minus the target `KNOCKBACK_REDUCTION`. A miss, parry, shadow absorb or evade sets it to 0, so repeat the shot if no shove shows. Level 1 on the wire is Vec 0.083, damper 0.075, timer 5.0 (`enums/action/knockback.h`).
Mob. Use the held Forest Funguar 17187262 (already proven in the obdg.2 section 8 recipe: it stays in West Ronfaure, is drawn in Kuluu and can be engaged). Hold A and B stop roaming and despawn. After a spawn, every mobmod is reset, so send hold A and B after each `!spawnmob`. The held mob leaves its hold within about 2 min after a disengage.
Aggro. The mob needs no aggro and no `updateEnmity`. Do not send `updateEnmity`: a mob fighting back adds melee damage and TP use that blur the measurement. With `NO_MOVE` it stays still either way.
Distance. Place the mob 2.5 yalms ahead at bearing +16 units (section 8 place line). The shove direction is away from the mob, so it must not sit on the player (`!mobhere` puts it on top: zero distance, undefined direction).
Both characters can be shot from one sender: the fire line names the victim with `GetPlayerByName`. Character names come from `chars-before.txt` (w25 pair: `Shadecheck` reference, `Shadenative` Kuluu). Each character needs its own `!immortal` first.

Lines (all under 130 bytes; 3 s apart; wait 12 s after the `!pos` line). F is 17187262.

| Step | Sender | Line | Bytes |
| --- | --- | --- | --- |
| 1 | each | `!immortal <name>` | about 20 |
| 2 | each | `!setplayerlevel 1` | 18 |
| 3 | tested character | `!pos 147 -49.7 116 100` (wait 12 s, then 5 s) | 22 |
| 4 | tested character | `!spawnmob 17187262` | 18 |
| 5 | same | hold A `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)` | 103 |
| 6 | same | hold B `!exec local m=GetMobByID(17187262);m:setUnkillable(true);m:clearPath()` | 70 |
| 7 | same | heading `!exec player:printToPlayer('rot '..player:getRotPos())`; do not move after it | 54 |
| 8 | same | place `!exec local p=player:getPos();GetMobByID(17187262):setPos(utils.getNearPosition(p,2.5,(p.rot+16)*math.pi/128))` | 110 |
| 9 | same | face `!exec local m=GetMobByID(17187262);m:clearPath();m:lookAt(player:getPos())` | 74 |
| 10 | same | gate `!exec local m=GetMobByID(17187262);player:printToPlayer(player:checkDistance(m)..' '..tostring(player:isFacing(m)))` | 115 |
| 11 | same | state `!exec local m=GetMobByID(17187262);player:printToPlayer(m:getStatus()..' '..m:getCurrentAction()..' '..m:getHP())` | 113 |
| 12 | same | player `!exec player:printToPlayer(player:getCharVar('Immortal')..' '..player:getHP()..' '..player:getMainLvl())` | 104 |
| 13 | tested character | fire, reference character: `!exec local m=GetMobByID(17187262);m:setTP(3000);m:useMobAbility(424,GetPlayerByName('Shadecheck'),nil,true)` | 108 |
| 13 | tested character | fire, Kuluu character: same with `'Shadenative'` | 109 |

Readbacks and pass rules.
- Step 7 to 10 as in obdg.2: distance about 2.5, `isFacing` true. Step 11 prints status 1 or 0, action 16 or 0, HP above 0 (not 22 or 24). Step 12 prints `1 <HP> 1`: `Immortal` 1 and level 1. If `Immortal` is 0, the toggle ran twice: send step 1 again.
- Fire: the chat log must show `Forest Funguar readies Full-Force Blow.` about 1 s after the line and then `... takes N points of damage` (or `Full-Force Blow ... miss`). A miss gives no shove: send the fire line again after 3 s.
- Packet check: a 0x028 action packet with action category 11 (mob skill), skill 424, and the knockback field 1 for the victim (`reference_packet_tap.py`, or the Kuluu session log). Kuluu then shows its shove (`view_native/input.rs` lock). The position poll at 30 Hz (`y3.py` of w25, local in `artifacts/survey-yzry-w25/yzry/tools`) gives displacement and lock time.
- Compare the paired runs: displacement along the bearing away from the mob, lock duration while `w` is held, and whether the reference input resumes at the timer end. Gap 635 is matched only when both clients are within the 0.9 tolerance.
- Fallback if the shove does not appear after three hits: a stronger skill with a known level, found by `SELECT mob_skill_id,mob_skill_name,knockback FROM mob_skills WHERE knockback>=3` via `local N sql`, fired with the same line and a new id. Record the id and the level.
- Cleanup: `!despawnmob 17187262`; clear `Immortal` with a second `!immortal <name>` (read step 12 first: it must then print `0`); restore the level from `chars-before.txt`.

### Y4 Swing duration (`kuluu-next-dwfc.4.15`, optional)

Spawn a weak mob with `!mobhere` or `!spawnmob`, engage in both clients at Isolated Minimum 30 FPS, capture 30 fps or more with `capture_windows.py` (Kuluu window visible, not occluded: occluded windows give dark frames). Measure one swing start to end. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.

### Y5 K.O. sound (`kuluu-next-zm81.6`, optional)

At level 1 near a mob: read the state anchor (HP 0 confirmed in `world_input` or status call), then log music 111 and the cue requests from that timestamp. Revive before the cue to test cancellation.

## 6. Evidence files

`docs/lock-bundle-yzry-paired-observations-<date>.json`, plus `artifacts/<actor>/yzry/<leg>/` with `ref-` and `kul-` prefixes and the chat logs. Record settings once: baseline profile, 1280x720, Isolated Minimum 30 FPS unless a leg says saved graphics; `local server` and the host.
Comment on each member Bead with a result or a `not run` line with its next check.
