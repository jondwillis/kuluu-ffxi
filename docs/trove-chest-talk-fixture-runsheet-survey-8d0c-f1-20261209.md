# Trove chest Talk and area-2 count fixture runsheet (kuluu-next-f6s0.27.22.4)

Actor survey-8d0c-f1, 2026-12-09. Static work only: no server, client or game window ran.
Label for every result: synthetic provider (local slot, not LSB-produced behaviour).
Fixture: `aman-trove-horlais-139` (shared module `scripts/globals/aman_trove.lua`). Unblocks kuluu-next-wn9a.

## Problem (survey-a0a0-w20, 2026-12-04)

- Enter on a Chest_OPlenty at 2 yalms opened the friendly-target Commands menu in the reference. No Talk was sent.
- The map log showed `aman trove battlefield 24 area 1: 10 chests` and `area 2: 9 chests`. Id 17347055 was missing.

## Causes (from the pinned LSB checkout 73e01519 in `build/lsb-server`)

1. Allegiance. `onChestSpawn` called `setAllegiance(xi.allegiance.PLAYER)`.
   `src/map/packets/entity_update.cpp` writes allegiance to 0x00E byte 0x29 for mobs.
   PLAYER is 1, the player's own team, so the client treated the chest as an ally.
   The shipped `scripts/zones/Ilrusi_Atoll/mobs/Cursed_Chest.lua` is a mob chest that players Talk to.
   It sets model, mob flags 4227 and status NORMAL, and keeps allegiance MOB (0).
   Status NORMAL clears the 0x00E monster bit and sets the 0x28 bit 0x40 for mobs.
2. Area split. `newContent` set `groups = { { mobs = { 'Chest_OPlenty' } } }`.
   `CLuaBattlefield::addGroups` (`src/map/lua/lua_battlefield.cpp`) then splits the named entities into equal id ranges.
   It takes 30 chests / 3 areas = 10 ids per range, from the lowest id.
   Area 2 range is 17347045-17347054. Id 17347045 is the area 1 Terminal Coffer (an NPC), so area 2 gets 9 chests.
   Area 3 range is 17347055-17347064: one area 2 chest and 8 of its own.
   Only an NPC named `Armoury_Crate` widens the stride. The same split hits Venus and zones 144 and 146.

## Fixture change (this commit)

- `onChestSpawn`: `setMobFlags(4227)`, `setStatus(NORMAL)`, `setAllegiance(MOB)`, and `NO_LINK` so idle chests do not join the mimic fight.
- `newContent`: `groups = { { mobIds = { area1, area2, area3 } } }`, ten ids per area that skip each Terminal Coffer id.
- Setup log line: `aman trove battlefield <id> area <n>: <count> chests, ids <low>-<high>`.
- Registry note `chest_fix` on the fixture. Mock test in `scripts/test_synthetic_provider.py` checks the ids and the spawn calls.

## Live check for a paired worker

Lease gate: acquire the leases alone, and stop on `held by` before any launch.

1. `python3 scripts/hub_push.py --sync`. Confirm `aman_trove.lua` holds `setAllegiance(xi.allegiance.MOB)` in `onChestSpawn`.
2. `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.27.22.4 --from trove-chests`.
   The acquire stages the overlays from this checkout. Without the snapshot, apply the fixture `sql_staging` with `local N sql`, then `docker restart xi-local-N-map-1` (slot 0: `xi-local-map-1`).
3. `docker logs xi-local-N-map-1 2>&1 | grep -i -E "aman|lua|error"`. Expect no Lua error that names `aman_trove`.
4. Launch both clients on the slot ports. Both level 99. `!additem 9275` on each.
5. Reference enters first (area 1), Kuluu second (area 2). Trade the orb to Burning Circle 17347120 and pick A.M.A.N. Trove (Mars).
6. Map log check, expected lines:
   - `aman trove battlefield 24 area 1: 10 chests, ids 17347035-17347044`
   - `aman trove battlefield 24 area 2: 10 chests, ids 17347046-17347055`
7. Reference: `!exec player:setPos(-397.5,94.2,-71.5,64)` (area 1, 2 yalms from chest 17347036 at -397.5, 94.21, -69.5).
   Do not use `!pos`; it leaves the battlefield.
   Set the mimic away from the test chest: `!exec player:getBattlefield():setLocalVar('MimicId',17347044)`.
8. Reference: target chest 17347036, press Enter.
   - Pass: no Commands menu. c2s 0x01A goes out, the chest plays the open glow, and a tier line shows.
   - Fail: the Commands menu still opens. Record the 0x00E bytes 0x20, 0x28 and 0x29 of the chest (packet tap), and stop.
9. Kuluu in area 2: `!exec player:setPos(-151.8,-26.3,120.5,64)`. Check that entity 17347055 is listed at (-151.8, -26.33, 122.5).
   Its place comes from `data/zones/horlais_peak/mobs.yaml` in the pinned LSB checkout.
10. If 6, 8 and 9 pass, save the state: log both clients out, then `local N snapshot save trove-chests --force`.
11. Release: `local N lock release`.

## Ka-thwack trigger (kuluu-next-f6s0.27.22.8, fixture staging, not retail truth)

The reveal and each HP step call `useMobAbility(4167, target)`. The server prints `mimic <id> Ka-thwack step <n> at <hpp> percent HP` per step.
The stage (local var `KaThwackStage`, 0 to 3) resets at the reveal and when the mimic disengages. The steps 75, 50 and 25 percent are a probe: retail steps are unverified (JP wiki 25 percent, BG 69/39/9).
Cause of the earlier silence: the staged `mob_skills` row 4167 had valid targets 3 (self and party), so the skill state refused an enemy target without a message. The row is now `REPLACE INTO` with valid targets 4 (enemy) and flag 0. A restored snapshot keeps the old row, so run the `sql_staging` statement and restart the map.

1. After step 7, open the mimic chest (Enter). Expect Ka-thwack at the reveal and a map log line for the reveal.
2. `!exec GetMobByID(<mimicId>):setHP(math.floor(GetMobByID(<mimicId>):getMaxHP()*0.70))`. Expect one `step 1` line and one Ka-thwack.
3. Repeat at 0.45 (step 2) and 0.20 (step 3). Setting the same HP again must not repeat a step.
4. Capture both clients' chat log for the ability line, or its absence.

## Results to record

- Map log lines of step 6, verbatim.
- Step 8 outcome with the packet log, and the step 9 entity listing.
- If all pass: close kuluu-next-f6s0.27.22.4, then run blocks B4-B7 of `docs/lock-bundle-limbus-trove-runsheet-20261203.md` as a paired trial (kuluu-next-wn9a).
- If step 8 fails, the next lead is the client's use of the 0x00E monster bit and 0x28 bit 0x40. Read it in the reference, do not guess.
