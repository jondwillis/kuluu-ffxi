# Run sheet: Buburimu Peninsula and Valkurm Dunes monster families, fixture `kuluu-next-6gss`

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-131d-r19, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Bead: kuluu-next-6gss (fixture). Consumer: kuluu-next-w7r7 (monster family pairs). Failure notes: [w22 evidence](world-zones-paired-observations-20261205-survey-131d-w22.json).
Method rules: [verify](../.agents/skills/verify/SKILL.md), [bead-cycle](../.agents/skills/bead-cycle/SKILL.md). Staging recipe: `build/survey-131d-w22/fam.py` (fam.py, git-ignored).
Provider: `lsb` local slot. Pins: reference `4cb22de1` baseline, game `30261102_0`. The runner writes a paired-observations file and comments on kuluu-next-w7r7. The scorer decides rows and reason classes.

## Why the w22 spot failed and what changed

The spot `!pos -129 15 -254 118` has region mobs all round it, and trees hid the placed mob. Regions cover nearly all low land in both zones, so no spot has zero region mobs within 60 yalms. The spots below have the fewest. Each despawn list is one id range, so one line clears it.
Both spots were checked with `scripts/emitter_sightlines.py` code (`evaluate`) over the zone collision and visual meshes. The check put the mob 10 yalms away on 8 headings (every 45 degrees). All 8 headings gave a clear chase-camera view of the mob, with flat floor within 12 yalms and no wall or tree faces within 20 yalms. The `!pos` has no rot arg, so any facing works. Heights are zone coordinates (negative is up).

| Zone | Zone id | Standing `!pos` (both characters) | Region and fixed mobs within 60 yalms | Despawn range (ids) |
| --- | --- | --- | --- | --- |
| Buburimu Peninsula | 118 | `!pos -78 -7.9 -114 118` | 22 | 17260696 to 17260717 |
| Valkurm Dunes | 103 | `!pos -506 -7.5 126 103` | 11 | 17199481 to 17199491 |

Send `!pos` to both characters, each with the zone id. A `!pos` without a zone moves only the Kuluu character (w21 note).
Region mobs respawn on a timer. Send the despawn line again after every `!pos`, `!zone` or kill, and before each leg.

## Per-leg commands

Send every line from the Kuluu agent only. `ID` is the representative id of the leg, `D` is the distance in the leg row. Each line is under 130 bytes.

Buburimu Peninsula, once per leg, in order.

```
!exec for i=17260696,17260717 do DespawnMob(i) end
!exec player:setHP(99999)
!exec DespawnMob(ID)
!spawnmob ID
!exec local m=GetMobByID(ID);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)
!exec local m=GetMobByID(ID);m:setUnkillable(true);m:clearPath()
!exec local p=player:getPos();GetMobByID(ID):setPos(utils.getNearPosition(p,D,(p.rot+16)*math.pi/128))
```

Then capture idle frames on both clients, start both captures, and release the mob:

```
!exec local m=GetMobByID(ID);m:setMobMod(xi.mobMod.NO_MOVE,0);m:updateEnmity(player)
```

After the melee capture, clean up with `!despawnmob ID` and `!exec player:setHP(99999)`. The same lines apply in both zones.
Spawn placement: the mob stands D yalms ahead and 22 degrees to the left of the Kuluu character heading, on the flat floor of the spot. D is 10 yalms, or 14 for large bodies (marked in the table). The reference character stands at the same spot, so it sees the same mob. Hold the mob with NO_MOVE until the release line.
If `!spawnmob` answers 'Mob is already spawned', the despawn range did not cover the id: send `!exec DespawnMob(ID)` again and wait 2 s.

## Families to pair

A family is a render model (`look.model` in `mobs.yaml`, read with `ruby build/survey-131d-w22/ids.rb <zone>`). Each model is listed once, in the zone where it has the best representative. Tier A is a fixed-position mob, tier B a region mob (despawn it first, then `!spawnmob` it), tier C a placeholder stored at 1 1 1.
Tier C mobs came back hidden (status 3) in w21 and no client drew them. Try once per id: after the spawn line, send `!exec GetMobByID(ID):setStatus(0)`, then the placement line. If neither client draws the body, record the leg as not reachable. Do not score it.

Skipped, already paired in the world-zones evidence (models 256, 260, 264, 272, 276, 280, 292, 308, 336, 348, 352, 364, 368, 392, 395, 424, 441, 442, 444, 448, 451, 485, 526, 528, 530, 572, 580, 614, 645, 708, 1148, 1151, 1154, 1347, 1372, 1788, 2030): bat, flock bat, pugil, leech, ghost (Bogy), zombie and ghoul 572, bomb, pixie, fly and goblin 485. Mandragora model 2352 is a different model from Buburimu's 300. `docs/parity-scorecard/world-render.json` has no row for these families, so no scorecard row is matched for them.
Not in scope: hidden or unreachable families with no model (3 ids in Valkurm, 17199659 and neighbours).

### Buburimu Peninsula (118), standing `!pos -78 -7.9 -114 118`

| Leg | Model | Rep id | Name | Level | Source | D |
| --- | --- | --- | --- | --- | --- | --- |
| 118-01 | 445 | 17261050 | Abyssdiver | n/a | A fixed 446 0 -319 | 10 |
| 118-02 | 484 | 17261007 | Goblin_Digger_far | 20-21 | A fixed 221 -10 103 | 10 |
| 118-03 | 489 | 17261028 | Goblin_Thespian | 30-35 | A fixed -488 -32 68 | 10 |
| 118-04 | 490 | 17261030 | Goblin_Furrier | 30-35 | A fixed -477 -32 69 | 10 |
| 118-05 | 491 | 17261034 | Goblin_Guide | 35-35 | A fixed -452 -32 84 | 10 |
| 118-06 | 492 | 17261026 | Goblin_Swordmaker | 30-35 | A fixed -494 -30 59 | 10 |
| 118-07 | 497 | 17261085 | Goblin_Bounty_Hunter | 18-18 | A fixed 356 0 328 | 10 |
| 118-08 | 507 | 17261032 | Goblin_Shaman | 30-35 | A fixed -468 -31 64 | 10 |
| 118-09 | 2060 | 17261047 | Botulus_Rex | 94-95 | A fixed 80 0 -195 | 14 |
| 118-10 | 269 | 17260554 | Mighty_Rarab | 15-16 | B region w_6 | 10 |
| 118-11 | 300 | 17260550 | Sylvestre | 15-16 | B region w_6 | 10 |
| 118-12 | 332 | 17260702 | Bull_Dhalmel | 21-22 | B region s_152 | 10 |
| 118-13 | 396 | 17260760 | Carnivorous_Crawler | 20-21 | B region s_213 | 10 |
| 118-14 | 438 | 17260717 | Air_Elemental | 28-30 | B region s_152 | 14 |
| 118-15 | 440 | 17260740 | Water_Elemental | 28-30 | B region s_194 | 14 |
| 118-16 | 486 | 17260561 | Goblin_Ambusher | 17-18 | B region w_6 | 10 |
| 118-17 | 495 | 17260563 | Goblin_Butcher | 17-18 | B region w_6 | 10 |
| 118-18 | 564 | 17260611 | Ghoul_blm | 20-21 | B region sw_47 | 10 |
| 118-19 | 10 | 17261024 | Yagudos_Elemental | 28-30 | C hidden placeholder 1 1 1 | 14 |
| 118-20 | 499 | 17261014 | Hobgoblin_Ranger | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-21 | 504 | 17261011 | Hobgoblin_Red_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-22 | 508 | 17261008 | Hobgoblin_Warrior | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-23 | 509 | 17261013 | Hobgoblin_Dark_Knight | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-24 | 583 | 17261018 | Theoyagudo_White_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-25 | 584 | 17261019 | Theoyagudo_Black_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-26 | 588 | 17261022 | Theoyagudo_Ninja | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-27 | 590 | 17261017 | Theoyagudo_Monk | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-28 | 591 | 17261020 | Theoyagudo_Bard | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-29 | 596 | 17261023 | Theoyagudo_Summoner | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-30 | 598 | 17261021 | Theoyagudo_Samurai | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 118-31 | 791 | 17261025 | Yagudos_Avatar | 28-30 | C hidden placeholder 1 1 1 | 10 |

### Valkurm Dunes (103), standing `!pos -506 -7.5 126 103`

| Leg | Model | Rep id | Name | Level | Source | D |
| --- | --- | --- | --- | --- | --- | --- |
| 103-32 | 356 | 17199604 | Heike_Crab | 22-22 | A fixed -163 4 -133 | 10 |
| 103-33 | 488 | 17199595 | Goblin_Leecher_2 | 30-35 | A fixed 139 -7 85 | 10 |
| 103-34 | 494 | 17199599 | Goblin_Gambler_2 | 30-35 | A fixed 151 -8 102 | 10 |
| 103-35 | 543 | 17199566 | Marchelute | 41-41 | A fixed -720 -8 75 | 10 |
| 103-36 | 552 | 17199567 | Doman | 52-52 | A fixed -772 -4 191 | 10 |
| 103-37 | 1299 | 17199602 | Houu_the_Shoalwader | 24-24 | A fixed -164 4 -133 | 10 |
| 103-38 | 2059 | 17199612 | Ig-Alima | 95-95 | A fixed 720 -9 195 | 14 |
| 103-39 | 268 | 17199110 | Sand_Hare | 15-16 | B region ne_6 | 10 |
| 103-40 | 328 | 17199242 | Hill_Lizard | 16-17 | B region se_138 | 10 |
| 103-41 | 340 | 17199125 | Brutal_Sheep | 21-22 | B region ne_17 | 10 |
| 103-42 | 436 | 17199186 | Fire_Elemental | 38-40 | B region nw_388 | 14 |
| 103-43 | 439 | 17199249 | Earth_Elemental | 38-40 | B region se_138 | 14 |
| 103-44 | 24 | 17199585 | Orcs_Wyvern | 28-30 | C hidden placeholder 1 1 1 | 14 |
| 103-45 | 620 | 17199584 | Halforc_Dragoon | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-46 | 621 | 17199580 | Halforc_Black_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-47 | 623 | 17199583 | Halforc_Ranger | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-48 | 624 | 17199579 | Halforc_Monk | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-49 | 627 | 17199578 | Halforc_Warrior | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-50 | 629 | 17199581 | Halforc_Paladin | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-51 | 630 | 17199582 | Halforc_Dark_Knight | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-52 | 649 | 17199586 | Metaquadav_Warrior | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-53 | 655 | 17199592 | Metaquadav_Dark_Knight | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-54 | 656 | 17199591 | Metaquadav_Paladin | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-55 | 660 | 17199590 | Metaquadav_Thief | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-56 | 668 | 17199587 | Metaquadav_White_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-57 | 669 | 17199588 | Metaquadav_Black_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |
| 103-58 | 670 | 17199589 | Metaquadav_Red_Mage | 30-33 | C hidden placeholder 1 1 1 | 10 |

Order: run the tier A and B legs first for each zone, then tier C. Each leg is idle, approach and melee, as in survey-131d-w20 (idle frames at equal time, 8 fps Kuluu capture, `capture_windows` for the reference). (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
Check for a dark rectangle at lower left of Kuluu frames (kuluu-next-w7r7.6 and kuluu-next-w7r7.7). The w22 lead saw one on mandragora 300, skeleton 564 and air elemental.
Record in the evidence: the spot, the range line, and any leg where a natural mob still appeared. Release leases and end clients by PID.
