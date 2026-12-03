# Residual routes: Zeruhn river fade, Hot Shot WS, Selbina ferry

Author: survey-f8a8-w65, 2026-12-02 (PST; the Mac clock read 2026-12-03 05:57 UTC at the time of writing).
Static route preparation only. No client launch, no lease, no DB write. Server reads were SELECT only (`scripts/trial-staging/sql.sh`) and `docker --context xi-trial exec xi-trial-map-1` file reads under `/server/scripts`.
Beads: `kuluu-next-fk50.15.3` (route 1), `kuluu-next-dwfc.4.13` (route 2), `kuluu-next-f6s0.30.1` (route 3).
Companions: `docs/world-render-gap-routes-20261202.md`, `docs/lod-indoor-static-routes-20261202.md`, `docs/water-surface-research-20261202.md`, `docs/open-gap-routes-20261202-w36.md` section 657.

## Corrections that affect every route

- `!pos` on this server takes `x y z [zone] [player]`. The fifth argument is a player name, not a rotation byte (`/server/scripts/commands/pos.lua`). A trailing rotation byte makes the call fail with "player not found". The older `!pos ... ROT` lines in the w34, w52 and w26 routes need the byte dropped.
- Heading therefore comes from `scripts/camera_view.py` (`--look-rot`), not from `!pos`. `!pos` resets the camera, so run `camera_view.py` after it. Leave `--start-rot` out and pass `--motionlog`.
- Rotation byte: 0 is +x, 64 is -z, 128 is -x, 192 is +z.
- `!tp <amount>` sets the TP of the cursor target when that target is not an NPC. With a mob targeted it changes the mob. Always give the player name: `!tp 3000 <CharName>`.
- Reference `/attack <t>` and `/ws ... <t>` answer "Unable to see the X" when the mob is not in front of the camera or the line is blocked (`docs/combat-gm-paired-observations-20261201.json`, recipe note). That message is not an engaged-state refusal.

## Common procedure

Lease two accounts with `scripts/lease.py` (gate: acquire alone, stop on "held by"). Log out. Run `scripts/trial-staging/dump.sh` for the before-dump. Stage with GM commands on the leased characters only. Restore with `gen_restore.py` (bytes-safe restore if the chars row has a 0xff byte, as in w61). Baseline reference profile, effective settings verified. Kuluu `--graphics-profile saved` for 3D rows.

## 1. Zeruhn Mines river far-tile fade (fk50.15.3)

### Data read

Zone 172 DAT `ROM/1/11.DAT` (file 272, sha256 `31fd41f7a176e751a41ac41fc279f0370ef6f84248cb7384b366dba34fcc6432`), install `build/game-installs/30261102_0`.
Tools: `target/debug/examples/zone-generators 172 ROOT` and `collision-triangles 172 ROOT` (build with `python3 scripts/cargo.py build -p ffxi-dat --examples`). A numpy ray cast over the 160081 collision triangles did the line-of-sight test (scratch script, not committed; method below).

- River tiles are `/d_co/effe/kaw1/kw00..kw09` at y +3.1 and `kwh0..kwh9` at y -3.1, all at x -100, z -140 to 220 on a 40 yalm grid (tile centres z = -140, -100, ..., 220). Fade band `0x2E` is 80..100 (`docs/water-surface-research-20261202.md` R13).
- The collision mesh around them is one straight channel, z -160 to 240 (400 yalms). Ceiling at y -9.9, flat floor at y 5.5 on x -100 (x -112 to -88 is 5.2 to 5.5; banks rise to 1.2 at x -118). Width about 37 yalms. y is down-positive, so floor 5.5 is below the tile planes at 3.1 and -3.1.
- The fixture pose `-107.3 -1.32 18.3` stands on a bridge deck at y -1.13 (z 0 to 70 region). Its eye plane is about y -3.1, the plane of the `kwh` tiles, so those tiles are edge-on there. The bridge is a poor camera site.
- The w62 "poses sit in rock" result matches this: the channel is tight sideways but 15 yalms high. At x -100 there is no ceiling or wall on the sight line, so no pitch clamp is expected.

### Open lines (ray cast result)

Ray from eye at floor minus 1, 2 and 3 yalms, pitch 0, along z for D + 20 yalms: clear (no triangle hit) at every position below, for both camera back-distances. Lane x -100 is flat (floor 5.5 for the whole 400 yalms).

Eye-to-tile-centre distance D to the end tile: lane A looks +z at tile `kw09`/`kwh9` (centre z 220); lane B looks -z at tile `kw00`/`kwh0` (centre z -140); lane C is lane A at x -96 (floor 5.25 to 5.39, ripple).
The eye trails the player by the camera back-distance Bd. Kuluu chase distance is fixed at 4.0. The reference sits about 1.4 times farther (about 5.6; docs `distortion-river-paired-observations-20261202.json`). Read the real eye row from `FFXI_MOTIONLOG` and shift the player so the eye matches.

| Lane | Heading | look-rot | D | eye z | Reference `!pos` (Bd 5.6) | Kuluu `!pos` (Bd 4.0) |
|---|---|---|---|---|---|---|
| A | +z | 192 | 75 | 145 | `!pos -100 5.4 150.6 172` | `!pos -100 5.4 149 172` |
| A | +z | 192 | 85 | 135 | `!pos -100 5.4 140.6 172` | `!pos -100 5.4 139 172` |
| A | +z | 192 | 95 | 125 | `!pos -100 5.4 130.6 172` | `!pos -100 5.4 129 172` |
| A | +z | 192 | 105 | 115 | `!pos -100 5.4 120.6 172` | `!pos -100 5.4 119 172` |
| B | -z | 64 | 75 | -65 | `!pos -100 5.4 -70.6 172` | `!pos -100 5.4 -69 172` |
| B | -z | 64 | 85 | -55 | `!pos -100 5.4 -60.6 172` | `!pos -100 5.4 -59 172` |
| B | -z | 64 | 95 | -45 | `!pos -100 5.4 -50.6 172` | `!pos -100 5.4 -49 172` |
| B | -z | 64 | 105 | -35 | `!pos -100 5.4 -40.6 172` | `!pos -100 5.4 -39 172` |
| C | +z | 192 | 75 / 85 / 95 / 105 | 145 / 135 / 125 / 115 | `!pos -96 5.3 150.6 172`, `140.6`, `130.6`, `120.6` | z 149, 139, 129, 119 |

Rule for other D: lane A player z = 220 - D + Bd. Lane B player z = -140 + D - Bd.
Lane B is clear from eye z -100 to 50 only, so keep D 75 to 105 on lane B (eye z -65 to -35). Lane A is clear from eye z 80 to 220.

### Camera and capture

- After each `!pos`: `python3 scripts/camera_view.py reference --port P --pitch 0 --look-rot 192 --motionlog FILE` and `python3 scripts/camera_view.py kuluu --port K --pitch 0 --look-rot 192` (use 64 for lane B).
- Use `FFXI_MOTIONLOG`. Compute D from the eye row to the tile centre, not from the `!pos` step. Record the eye y. A floor of 5.5 with a 2 yalm eye is y 3.5, about 0.4 yalm below the `kw` plane at 3.1, so both clients may view the river from below. That is fine if both match. Record it, because it can look like the "river dark beyond 78 yalm" w62 saw.
- Fade adds the scaled bounding radius (fk50.71). A 40 yalm tile fades when D plus radius exceeds 80, so the visible edge can sit at D below 75. Step D in 5 yalm moves from 55 to 110 and note the step where the tile dims and the step where it vanishes. Capture the same steps in both clients.
- Daytime, same weather, same Vana hour. Zone 172 has one record per weather at 00:00, so lighting does not follow the Vana hour.
- Limits: the ray test is a thin ray at pitch 0, not the full view frustum. Standing in the channel floor is reachable only through `!pos` (the server accepted floor-level `!pos` in zone 172 poses before; verify the first frame). Tile radius and fade shape are unobserved.
- Fallback zone: not needed. Zeruhn has the line. Other `0x2E` river users are North Gustaberg 106 (`effe/kawa`, 60..100, tiles x -220 to -700 at y 101.2); not surveyed for an open line.

## 2. Hot Shot WS stage 0x75 (dwfc.4.13)

### Facts read

- Weapon skill id 208, name `hot_shot`, Marksmanship (type 26), skill level 5, range 20, no unlock (`unlock_id` 0), `main_only` 0 (xidb `weapon_skills`).
- `jobs` bytes 10 and 16 are set: RNG (11) and COR (17). Use COR.
- Script `/server/scripts/actions/weaponskills/hot_shot.lua` is a ranged weapon skill (`doRangedWeaponskill`). It needs a ranged weapon and ammo.
- Items (xidb): Troll Gun 21272 (item_weapon skill 26, delay 600, dmg 1, equip slot mask 4 = range, all jobs), Bronze Bullet 17343 (skill 26, dmg 3, slot mask 8 = ammo, all jobs), Onion Sword 16534 (main and sub, as in the cor1 trial). Light Card 2182 is not needed.
- Scheduler: Hot Shot opens with three `0x75` stages in `ROM/76/118.DAT`: slot 1 hide duration 0 if_engaged 1; slot 0 hide duration 0 if_engaged 1; slot 2 value 0 duration 15 (`docs/feature-census-gaps.json` triage for the weapon-hide gap).
- Kuluu `/ws` out of battle prints "only during battle" (`kuluu/src/view_native/slash_commands.rs` `parse_weaponskill`). The w61 "no visible effect" on Kuluu is that refusal.
- The w61 reference message "Unable to see the Mad Sheep" is a facing or line-of-sight refusal, not an engaged refusal (see Corrections).
- COR Light Shot (ability 131) with the same fixture already paired in `docs/combat-weapon-hide-paired-observations-20261203.json` (survey-19ec-cor1). Reuse its staging; Hot Shot is its case C.

### Staging (each leased character, both sides)

Replace `NAME` with the character name.

```
!exec player:changeContainerSize(0, 50)
!changejob COR 99
!changesjob NIN 49
!capallskills
!addallweaponskills NAME
!additem 16534 2
!additem 21272 1
!additem 17343 99
!zone 102
```

Then `/equip main "Onion Sword"`, `/equip sub "Onion Sword"`, `/equip range "Troll Gun"`, `/equip ammo "Bronze Bullet"` (typed through `scripts/slash_line.py`). `!additem` fails silently-looking with "Come back after sorting your inventory" when the 30 slot bag is full, hence the container line first.
Dump first, restore after (`before.sql` and `gen_restore.py`).

### Fixture and engage

Zone 102 La Theine Plateau, Vana daylight. The Mad Sheep is idx 266, id 17195274. The cor1 trial stood at (396, y, 290) with the sheep about 9 yalms away and got a clean side camera. y was not recorded: take it from `!pos` printed at that spot, or from `collision-triangles 102`.

1. Put the sheep in front of the character, 9 to 12 yalms away. Stand at the sheep point, run `!mobhere 17195274`, then `!pos X Y Z 102` to the character point (the 19ec trial used the same order). Light Shot rejected targets beyond about 18 yalms and targets behind a tree.
2. Pin the sheep: `!exec local m = GetMobByID(17195274); m:setUnkillable(true); m:setMobMod(xi.mobMod.NO_MOVE, 1)`.
3. Engage by server command: `!exec local m = GetMobByID(17195274); m:updateEnmity(player); player:engage(m:getTargID())`. This is the path that worked in zdd.108 because typed `/attack <t>` on a Tab target gives "Unable to see" when the mob is off camera.
4. Reference alternative: control-port `key` Tab until the sheep is the target, or the control "target index 266" call, then `/attack <t>` sent with `python3 scripts/slash_line.py reference --port P '/attack <t>'` while the camera faces the sheep (`camera_view.py ... --look-rot` toward it).
5. Kuluu alternative: agent action `{"cmd":"action","target_id":17195274,"target_index":266,"kind":{"kind":"attack"}}`, or `slash_line.py kuluu --key-drive PORT '/attack <t>'`.
6. Confirm status 1 (engaged) in both clients before firing: reference `game_state`, Kuluu `snapshot` or `world_input`.

### Fire

1. `!tp 3000 NAME` (name given, see Corrections). Hot Shot needs TP 1000 or more.
2. Reference: `python3 scripts/slash_line.py reference --port P '/ws "Hot Shot" <t>'`.
3. Kuluu: `python3 scripts/slash_line.py kuluu --key-drive PORT '/ws "Hot Shot" <t>'`, or the agent action `{"cmd":"action","target_id":17195274,"target_index":266,"kind":{"kind":"weaponskill","skill_id":208}}`. Use the agent action when a key-drive capture is running (the cor1 notes say `slash_line.py` times out while `capture_keydrive.py` runs).
4. Fire both on the same real second, as the cor1 trial did.
5. Burst-capture 0 to 6 s (window capture at 20 fps for the reference; `capture_keydrive.py` for Kuluu if the window capture is blank, as in cor1).

Record: frame where the main and sub swords vanish, whether they stay hidden after the action ends (duration 0 is permanent in the reference), frame where the gun appears (about 15 routine frames in), whether it stays, and the idle restart return time. Reference expectation (dwfc.4.13): engaged hides main and sub at frame 0 and keeps them hidden until the idle restart. Kuluu applies duration-0 hides only inside the stage window.

### Limits

- Reference `/ws` accepts TP 1000 or more; `!tp 3000` gives all three tiers. Hot Shot is a hybrid ranged skill. The Kuluu agent action path bypasses the Kuluu in-battle gate only if the client status shows engaged; confirm status first.
- The sheep must survive: it is unkillable with NO_MOVE, but damage still lands on it.
- Restore: jobs, items, positions, and the `chars` rows from `before.sql`.

## 3. Selbina to Mhaura ferry, route spline (f6s0.30.1)

Gap: "Ferry and airship route spline playback (kind 0x3E)". w36 section 657 names the static side (scheduler stage 0x27, handler `0x1005C954`, transport DATs 31004 to 31025, route DAT 31004 plus the selector from 0x00E).

### Clock and dock windows

- Vana clock: `vana_seconds = (unix_time - 1009810800) * 25` (`VANADIEL_EPOCH` in `/server/scripts/enum/time.lua`, same constant in `ffxi-vocab/src/vana_time.rs`). Hour = `(vana_seconds mod 86400) / 3600`.
- The xi-trial server runs the natural clock (w7 matched the reference clock with this formula on 2026-12-01). No `!addtime` was used since. Confirm before the run with `!time` from a leased character and compare with the formula.
- Selbina schedule, route `SELBINA_MHAURA` in `/server/scripts/globals/transport.lua`: the boat arrives at Vana 06:40, departs 08:00; then 14:40 and 16:00; then 22:40 and 24:00.
- The docked window is 80 Vana minutes, 192 real seconds. A cycle is 8 Vana hours, 1152 real seconds. A window opens when `(unix - 1009810800) mod 1152 = 960` and closes 192 s later (`mod 1152 = 0`).
- Every third window is Vana 14:40 (daylight at the dock, deck lit). The others are dawn (06:40) and night (22:40).
- The Humilitie timekeeper (`!pos 17.979 -2.39 -58.8 248`) reports time left; use it to cross-check the first window.

Next 12 real hours from 2026-12-03 05:57 UTC (21:57 PST on 2026-12-02). Open and close times are UTC; PST is UTC minus 8 h. Vana column is the arrival hour.

| Open UTC | Close UTC | Open PST | Vana |
|---|---|---|---|
| 05:59:12 | 06:02:24 | 21:59:12 | 14:40 |
| 06:18:24 | 06:21:36 | 22:18:24 | 22:40 |
| 06:37:36 | 06:40:48 | 22:37:36 | 06:40 |
| 06:56:48 | 07:00:00 | 22:56:48 | 14:40 |
| 07:16:00 | 07:19:12 | 23:16:00 | 22:40 |
| 07:35:12 | 07:38:24 | 23:35:12 | 06:40 |
| 07:54:24 | 07:57:36 | 23:54:24 | 14:40 |
| 08:13:36 | 08:16:48 | 00:13:36 | 22:40 |
| 08:32:48 | 08:36:00 | 00:32:48 | 06:40 |
| 08:52:00 | 08:55:12 | 00:52:00 | 14:40 |
| 09:11:12 | 09:14:24 | 01:11:12 | 22:40 |
| 09:30:24 | 09:33:36 | 01:30:24 | 06:40 |
| 09:49:36 | 09:52:48 | 01:49:36 | 14:40 |
| 10:08:48 | 10:12:00 | 02:08:48 | 22:40 |
| 10:28:00 | 10:31:12 | 02:28:00 | 06:40 |
| 10:47:12 | 10:50:24 | 02:47:12 | 14:40 |
| 11:06:24 | 11:09:36 | 03:06:24 | 22:40 |
| 11:25:36 | 11:28:48 | 03:25:36 | 06:40 |
| 11:44:48 | 11:48:00 | 03:44:48 | 14:40 |
| 12:04:00 | 12:07:12 | 04:04:00 | 22:40 |
| 12:23:12 | 12:26:24 | 04:23:12 | 06:40 |
| 12:42:24 | 12:45:36 | 04:42:24 | 14:40 |
| 13:01:36 | 13:04:48 | 05:01:36 | 22:40 |
| 13:20:48 | 13:24:00 | 05:20:48 | 06:40 |
| 13:40:00 | 13:43:12 | 05:40:00 | 14:40 |
| 13:59:12 | 14:02:24 | 05:59:12 | 22:40 |
| 14:18:24 | 14:21:36 | 06:18:24 | 06:40 |
| 14:37:36 | 14:40:48 | 06:37:36 | 14:40 |
| 14:56:48 | 15:00:00 | 06:56:48 | 22:40 |
| 15:16:00 | 15:19:12 | 07:16:00 | 06:40 |
| 15:35:12 | 15:38:24 | 07:35:12 | 14:40 |
| 15:54:24 | 15:57:36 | 07:54:24 | 22:40 |
| 16:13:36 | 16:16:48 | 08:13:36 | 06:40 |
| 16:32:48 | 16:36:00 | 08:32:48 | 14:40 |
| 16:52:00 | 16:55:12 | 08:52:00 | 22:40 |
| 17:11:12 | 17:14:24 | 09:11:12 | 06:40 |
| 17:30:24 | 17:33:36 | 09:30:24 | 14:40 |
| 17:49:36 | 17:52:48 | 09:49:36 | 22:40 |

Regenerate later: `python3 -c "import time;E=1009810800;n=int(time.time());t=n-(n-E)%1152+960;print([t+1152*k for k in range(40)])"` (open times as unix seconds; the first is the next open at or after the current window start).
Windows are 192 s. Plan the `!pos` into the area within the first 90 s: the reference zone reload takes 15 to 20 s and the event 200 plays before it.

### Key item

Key item 101 is `FERRY_TICKET` (`/server/scripts/enum/key_item.lua`, `FERRY_TICKET = 101`). It is what `zones/Selbina/Zone.lua` checks in `onTransportEvent` (event 200 with a ticket, event 204 without) and in `onZoneIn` on return.
Grant: `!addkeyitem 101 NAME` (parameters `ID (player)`; the command prints "Key item 101 was given to NAME"). Alternative in game: Selbina Lucia sells it for 100 gil (`!pos 30.552 -2.558 -30.023 248`).
Restore: remove with `!delkeyitem 101 NAME` or restore `char_unlocks` from `before.sql`.

### Boarding position

- Selbina is zone 248. The boarding trigger is a cuboid area, id 485, `zone:registerCuboidTriggerArea(485, -2.9, -6.6, -77.7, 19.6, 0.1, -59.5)` (comment: "Mhaura boat boarding area") in `zones/Selbina/Zone.lua`. Stepping into it raises `onTransportEvent`. The script has no docking-time check; whether the server core gates it on the ferry presence is unread.
- Collision floor read (`collision-triangles 248`): a deck patch at y about -2.1 over x 0 to 13, z -62 to -76 lies inside the cuboid. Floor beside it is 1.0, outside the cuboid's y range (-6.6 to 0.1).
- Stage: `!zone 248`, then `!pos 8.0 -2.1 -64.0 248` inside the window (after `!addkeyitem`). If event 200 does not start within 3 s, take a step: send one forward key tap so a position update arrives inside the area. Record whether `!pos` alone fires it.
- Event 200 ends in `setPos(0,0,0,0, zone)` to zone 221 (Ship bound for Mhaura), or the pirate variant (zone 223, 10 percent chance chosen each Vana hour; `zoneObject.onGameHour`). On arrival the character is at about (0.15 +/- 2, -2.1, 3.25).
- Zone 221 `onTransportEvent` starts event 512; event finish sets the position to Mhaura (249). Return trip lands at (32.5, -2.5, -45.5) in Selbina.
- Deck mobs spawn on a 60 s roll (`globals/ferry.lua`). They may board during the ride. Note them in the log; they are not part of the spline row.

### Capture plan

- One window per client, or both accounts in the same window. Use a daylight window (Vana 14:40) if lighting matters.
- Fixture: one account per side, gil not needed when the key item is granted.
- At the dock, before departure: capture the dock view 30 s before and during the open window to see the ship model arrive (the dock rows of the gap).
- Sample the ship entity at 1 Hz or better from the board event to the Mhaura arrival: reference with `scripts/reference_packet_tap.py` (selected 0x00E, 0x00A, 0x00B, 0x032, 0x033, 0x034), Kuluu with the agent socket `snapshot` loop and `chat_line` log. Fields: entity id and model selector (0x00E), position and heading, zone-in packet time, event 512 time, Mhaura arrival time.
- Compute ride duration in real seconds for each client. Compare the 0x3E spline list in DAT `31004 + selector` (w36). Record the selector; xidb has no ship rows.
- Capture the first rendered cabin frame after zone-in (camera distance), the deck backdrop motion, and `/map` with the compass (the Bead's other rows: route map, hidden compass, `(?-?)`).
- Gap not covered: the airship (San d'Oria-Jeuno) crossing uses the `port-jeuno-airship-crossing-observations-20261122.json` fixture; a direct `!zone 223` is not a crossing.
- Limits: ride length is unobserved here (the schedule gives dock times only). The window is 192 s and zone reload is slow, so a missed window costs 19.2 minutes. The boarding trigger behaviour outside a window is unread; record it as a side observation if the first attempt is early.
