# Two-client-social fixtures

Author: survey-5ef9-w48, 2026-12-03. Read-only research. No client, lease or lock was used and no database was written.
Why: nine open gaps of fixture group `two-client-social` failed in survey-5ef9-w20, w33, w37 and w42 because each needs a resource nobody built.
Sources read: `xi-trial-map-1` `/server/scripts/commands`, the LSB source `build/lsb-server` (commit `73e01519`, on the mini at `/Volumes/Kuluu/src/kuluu/build/lsb-server`), and the `xi-trial` database (SELECT only).
GM line limit is 130 bytes (115 is safe). Send one line per 3 s or more; see [GM notes](trial-server-gm-notes.md).

## Summary

| Gap (owner) | True need | Route |
| --- | --- | --- |
| chatfilters_1 bits 0-1, foes rows 30-35, System Lv. 3 lot results (`1yjl.20`, `1yjl.76`) | A mob that stays in reach and sight | F1 held Forest Funguar, GM lines only (Bead `kuluu-next-ktv1`) |
| Log Window For Self resist rows (`vxne.47`) | A resist line plus the chat-line-windows build | F1 with `!mobskill 309` (Spore), and F2 |
| Log Window System rows (`vxne.47`) | The chat-line-windows build only | F2, no mob |
| Assist warnings and blocks, 317 and 318 (`1yjl.35`) | Database staging of two char vars | F3, no build. Reply 316 does not exist in LSB |
| Assist Mute success, Mute List entry and removal (`1yjl.35`) | A server that grants mastery rank 6 and sends notices 311, 313 | Blocked: Bead `kuluu-next-njac` |
| Observer /aim (`1yjl.13`) | A second reference account | F4: `lease.py acquire --pool reference`; no build |

## F1. Held mob for melee lines (Bead kuluu-next-ktv1)

Why the earlier route failed: `mob_spawn_points` and `mob_groups` hold no field mobs on `xi-trial` (6642 spawn rows, 21 zones, all instance, Assault or Abyssea-era; none for zone 100 or 107).
Field mobs exist only as unspawned entities. `!spawnmob` and `!mobhere` work on probed ids (vt3, vt4: `docs/world-zones-paired-observations-20261202-vt4.json`).
South Gustaberg (107) has no probed ids. The w42 hornets flew and wandered. Use West Ronfaure (100), as `docs/lock-bundle-obdg2-runsheet-20261203.md` does.

Mob: Forest Funguar, id 17187262 (ground, slow family; its skills are Frogkick 308 and Spore 309).
Spore inflicts Paralysis (`actions/mobskills/spore.lua`), so repeated `!mobskill 309` produces resist lines on a high-level target.
The Lua entity calls below exist in `lua_base_entity.cpp`: `setPos`, `setMobMod`, `setUnkillable`, `updateEnmity`. `NO_MOVE` is mob mod 65 in `enum/mob_mod.codegen.lua`.

Fixture, with two leased characters (pair pool: Surveyref reference, Surveynat Kuluu). Run each step from one character at a time.

1. Both: `!pos 147 -49.7 116 100` (open ground, no natural actor in w3). Wait for the zone-in.
2. Fighter (the character that attacks): `!mobhere 17187262`. This spawns the mob on the caller.
3. Fighter: `!exec local m=GetMobByID(17187262);local p=player;m:setPos(p:getXPos()+2,p:getYPos(),p:getZPos(),128)` (101 bytes).
4. Fighter: `!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true)` (89 bytes). Do steps 2 to 4 in under 10 s: a roaming mob can crash the map server (`RoamRegion::contains`, runsheet pitfall 10), which drops every session on `xi-trial`.
5. Fighter: face the mob, `/targetnpc`, then `!getid` and check it prints 17187262. Engage with `/attack` or `!exec GetMobByID(17187262):updateEnmity(player)` (47 bytes).
6. Observer: stand within a few yalms in the same zone, not partied, for modes 40 and 41 (`chat-filters` w99 baseline). Party them for modes 25 and 26 only after the non-party samples (the reference crashed in the party state in w2).
7. Mob skills for foes rows and resist lines: `!mobskill 309 17187262` (Spore) and `!mobskill 308 17187262` (Frogkick), one per 3 s, up to 10 tries.
8. Defeat line: `!exec local m=GetMobByID(17187262);m:setUnkillable(false);m:setMobMod(xi.mobMod.NO_MOVE,0)` (90 bytes), then kill it.
9. Cleanup: `!despawnmob 17187262`, then `!pos` both characters back. No database row changes.

Fallback if the map server crashes or the mob is not found: run the same lines inside lock bundle `kuluu-next-obdg.2` and add a `tracks` link. Restore needs no SQL because the entity state lives in memory.
Not run: no client was launched. The first paired worker proves the lines and comments the result on `kuluu-next-ktv1`.

Lot results (System Lv. 3): party both characters, then `!exec player:addTreasure(4096)` from one of them. `addTreasure` needs a party pool (`lua_base_entity.cpp`, `PTreasurePool != nullptr`). It was proven for solo only.
Second actor tool (`kuluu-next-9ko5`): `python3 scripts/two_actor_pool.py pool|recipes|synth` prints the party and pool lines, a read-only recipe query and the crafter's `!additem` lines. It is untried on a live server; the first paired worker confirms the recipe and comments on `kuluu-next-9ko5`.
Countdown: `!exec player:countdown(20)` pushes the countdown bar through `GP_SERV_COMMAND_BATTLEFIELD::addCountdown`. Whether it prints a chat line is unobserved.

## F2. Chat-line-windows reference build

For Log Window 1/2 gaps the reference must report which window gets each line.
Patch: `scripts/reference-patches/chat-line-windows.patch`, sha256 prefix `7c0c9737d6cceb15`, commit `813fd3286cd9c1948229e7e3435040977b18b6db`, branch `kuluu/chat-line-windows-20261203`, on top of `34d136d` and the plain pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
Build: `/Volumes/Kuluu/src/xi-ref-chatwin` (the mini volume), app `build/Final Fantasy XI.app`, executable sha256 `e098cdd3512ca14289aa1d33335bff6fb444738467c0955706414c3256cec65d`, built 2026-12-02 20:54 PST.
Launch: `scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-chatwin --reference-profile baseline` with the usual flags. Record the executable hash in the evidence file.
`chat_log` lines then carry `windows` and `split`. Smoke test and limits: [reference patches](../scripts/reference-patches/README.md#chat-line-log-windows).
The w33 and w37 reference drops were not this build. The cause was leftover clients on the leased reference account. Check `ps` and `accounts_sessions` for the account before launch.
Kuluu has one log window, so its half is one screenshot of the lines.

System rows gap needs no mob: produce a mode 122 line (`/tell` to an unknown name) and a mode 157 command echo, with Log Window 1 and 2 System rows flipped.

## F3. Assist staging without a build

Server facts (`aman.cpp`, `0x0b5_chat_std.cpp`, `0x0b7_assist_channel.cpp`):

- Eligibility is computed at login and zone-in. It needs RoE 1448 (`!completerecord 1448 <name>`) and an Assist zone such as Bastok Markets 235.
  With `mentor=0`, char var `[ASSIST]Eligible` holds an expiry in playtime seconds. Case 4 sets it to 864000 for characters under 240 playtime hours (chars 9 and 10 have 371410 and 412149 s).
- Reply 317 (expiring) shows at zone-in when the var minus current playtime is under 86400 s. Reply 318 (expired) shows at login when the var is set and below current playtime.
  Both need the login zone to be an Assist zone. The text id `ASSIST_CHANNEL` must exist for 317.
- A muted sender is silently dropped for Assist J/E (no reply). Mute needs `char_flags.muted=1` and a non-zero char var `[ASSIST]Muted`; login clears `muted` when the var is 0.
- Reply 316 ("Only mentors may chat in this channel") has no `MsgStd` value in LSB. The server never sends it, so it needs a provider or an injected packet.

Staging with the characters offline (leased pair, Surveyref 9 for the reference):

```sql
-- save first: SELECT playtime,pos_zone,pos_x,pos_y,pos_z FROM chars WHERE charid=9; and the [ASSIST] rows of char_vars.
-- 317: eligible, 30 min left
INSERT INTO char_vars (charid,varname,value,expiry) VALUES (9,'[ASSIST]Eligible',371410+1800,0)
  ON DUPLICATE KEY UPDATE value=VALUES(value);
-- 318: expired var, log in directly in zone 235
UPDATE char_vars SET value=1000 WHERE charid=9 AND varname='[ASSIST]Eligible';
-- muted drop
UPDATE char_flags SET muted=1 WHERE charid=9;
INSERT INTO char_vars (charid,varname,value,expiry) VALUES (9,'[ASSIST]Muted',1,2147483647)
  ON DUPLICATE KEY UPDATE value=1;
-- restore
DELETE FROM char_vars WHERE charid=9 AND varname LIKE '[ASSIST]%';
UPDATE char_flags SET muted=0 WHERE charid=9;
```

Set `chars.pos_zone=235` offline, run `!completerecord 1448 Surveyref` once online, then re-zone one client at a time (two simultaneous same-zone re-zones stalled both in w2). Put the playtime value in the INSERT after reading it. Remove the RoE 1448 completion on restore (see [assist research](assist-channel-research-20261202.md#restore)).
Not run. The first worker records which lines appear and comments on `kuluu-next-1yjl.35`.

## F4. Second reference account for /aim

`scripts/lease.py acquire --pool reference` leases one reference-side account on its own. A worker that holds a pair can lease a second reference account and run performer and observer as two reference clients. Kuluu's observer half is already paired (w28).
Admission is by host load: use `python3 scripts/host_capacity.py` and launch only when the load rule admits two reference clients. Give the second account a character with a ranged weapon staged by `!additem`. Not run.

## Blocker: Assist Mute success (Bead kuluu-next-njac)

`CAMANContainer::getMasteryRank()` is a stub that returns 1 (`aman.cpp`: "Not implemented"). Adding to or removing from the Mute list needs rank 6 or more, so the server answers `An error has occurred.` to every mentor (survey-19ec-as1, `assist-moderation-paired-observations-20261202.json`).
Even with rank 6 the server does not send notices 311 and 313: `aman.cpp` says "TODO: MsgStd::AddedToMuteList is sent to all players in assist", and the same for removal. No server code lists the Mute List.
No GM command or Lua call reaches `getMasteryRank`, and `!exec` cannot patch C++. The success path therefore needs the synthetic provider: a patched lock-server image or injected s2c packets (0x01B mastery rank byte, 0x009 notices 311 and 313, and the Mute List source).
