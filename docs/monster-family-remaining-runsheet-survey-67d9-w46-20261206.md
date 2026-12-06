# Monster families: runsheet for the remaining skeleton groups (kuluu-next-w7r7)

Author: survey-67d9-w46, 2026-12-06. File-only preparation. No client, server or lease was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Evidence base: [inventory](monster-animation-resource-inventory-20261127.json), [p110](monster-family-omaern-av-slowga-paired-observations-20261206-survey-67d9-p110.json) and [p108](monster-family-aern-jailer-av-bomb-paired-observations-20261206-survey-67d9-p108.json).
Gaps: "world-render: Monster-family animation coverage beyond the sampled actors" and its bomb variant, owner `kuluu-next-w7r7`; the bomb variant also carries `kuluu-next-obdg.2`.

## 0. Count and method

The inventory lists 770 exact skeleton groups. Its `paired_status` field is `not-yet-qualified` for all 770, so it cannot be the paired list.
Paired groups were found by matching, in 531 paired-observation and family-trial files, each group's representative actor id, model indices and fixture template name.
This match found 65 paired groups (57 skeleton symbols) and 705 remaining groups (381 symbols, 346 with no paired group at all).
The match is a lower bound on paired groups: prose evidence that names only a species is not counted. A worker who finds a remaining group already paired drops it from the lists and records the pair.

- Remaining with a fixture actor: 282 groups in 86 zones (section 3). One hold per zone pairs all of its groups.
- Remaining without a fixture actor: 423 groups (section 4). Most are likely NPC, player, pet or object models, not monsters.

## 1. Alias decision

The census completion audit lets an `alias` gap close only when its `alias_sample` row comes from a paired trial of this feature's own content.
A static claim that two groups share a skeleton does not close the gap. The groups here are exact skeleton resource groups, with motion variants kept apart.
So alias sampling cannot close any remaining group today. It can close a group only after a paired trial of a sibling group in the same skeleton symbol exists and a trial shows the sibling's motion set is shared.
Plan: pair one representative per skeleton symbol first. That is the 346 symbols with no paired group. Then pair one group per extra motion variant in a symbol, and alias the rest to that sample.
Both gaps stay `partial`. Neither takes `alias`.

## 2. Method per hold

| Item | Value |
| --- | --- |
| Gate | `python3 scripts/host_capacity.py reserve --actor <actor> --pair`, then `python3 scripts/hub_push.py --sync` |
| Lease | `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-w7r7`. Acquire alone and stop on `held by` |
| Method | The p110 method: both characters in the zone, `setUnkillable(true)`, `!spawnmob`, NO_MOVE, `setPos` 9 yalms ahead, both windows at 8 to 10 fps |
| Per group | model and idle, approach, melee, one signature action, damage, death. A group with no spawn gets a `!spawnmob` try, then the zone DAT spawn list |
| Record | `docs/monster-family-remaining-<zone>-paired-<date>.json` with the identity block of p110. One scorecard row per group, `matched` only from a paired comparison |
| Release | Stop clients by own PID, release the slot lock and the capacity reservation |

## 3. Remaining groups with a fixture actor, by zone

Order is by group count, so the first holds pair the most groups. Counts are skeleton groups. Species are the inventory fixture species.

| Zone | Groups | Fixture species (actor id of the first group) |
| --- | --- | --- |
| abyssea_altepa | 21 | amoeban, baelfyr, bishop, byrgen, chariot, clionid, cockatrice, doll, dragon, gefyrst, ladybug, limule, manticore, mimic, murex, orthrus, puk, sabotender, scorpion, ungeweder, wyvern (17670547) |
| abyssea_altepa (re-run) | 1 | clionid (17670155): w48 crop audit found the mob out of frame in the damage and death captures of both clients; re-run with the camera or mob position kept in view |
| abyssea_misareaux | 13 | apkallu, bird, cluster, colibri, crab, flock_bat, flytrap, leviathan, orobon, peiste, rabbit, raptor, spider (17662451) |
| escha_ruaun | 13 | black_waktza, defiant, elvaan, galks, gallu, gnat, humes, mithra, phuabo, porxie, tarutaru, yovra, zdei (17961592) |
| abyssea_konschtat | 12 | amphiptere, ash_lizard, bugard, clot, flan, garuda, goobbue, imp, morbol, psychopomp, rafflesia, tonberry (16838674) |
| abyssea_attohwa | 10 | chigoe, coeurl, eft, eruca, gnat, hecteye, iron_giant, scorpion, slug, wamouracampa (17657958) |
| abyssea_uleguerand | 10 | acrolith, diremite, gargouille, gear, golem, khimaira, marid, monoceros, omega, shiva (17813932) |
| ceizak_battlegrounds | 9 | blue_velkk, bztavian, chapuli, green_mantid, heartwing, lapinion, leafkin, unclassified (17846295) |
| abyssea_grauberg | 7 | ajattara, armored_goblin, bugard, diabolos, goblin, magic_pot, uragnite (17818070) |
| abyssea_la_theine | 7 | elasmoth, gigas, gnole, green_poroggo, opo_opo, ram, toad (17318354) |
| abyssea_tahrongi | 7 | adamantoise, black_wyrm, corse, qutrub, sandworm, titan, weeper (16961904) |
| bastok_markets_s | 7 | belfrys, fortifications, humes, quadav_turret (17133838) |
| abyssea_vunkerl | 6 | monoceros, pugil, ramuh, soulflayer, taurus, vampyr (17666474) |
| batallia_downs | 5 | batons, earth_elemental, fire_elemental, ice_elemental, water_elemental (17207718) |
| cirdas_caverns | 5 | acuex, dullahan, funguar, marolith, umbril (17883220) |
| rala_waterways_u | 5 | collared_lynx, humes, yggdreant (17838311) |
| throne_room | 5 | galks, moogle, shadow_lord (17453063) |
| arrapago_reef | 4 | doomed, draugar, leech, medusa (16998484) |
| caedarva_mire | 4 | automaton, experimental, khimaira, meeble (17101244) |
| dynamis_beaucedine | 4 | carbuncle, goblin_statue, orc_statue, yagudo_statue (17326092) |
| empyreal_paradox | 4 | humes, promathia (16924680) |
| kamihr_drifts | 4 | cehuetzi, raaz, unclassified (17871084) |
| marjami_ravine | 4 | blue_velkk, inguza, tulfaire, unclassified (17866790) |
| promyvion_dem | 4 | gorger, receptacle, seether, wanderer (16850972) |
| rakaznar_inner_court | 4 | dvergr, iron_giant, naraka, unclassified (17907838) |
| sealions_den | 4 | humes, omega, ultima (16908311) |
| stellar_fulcrum | 4 | belfrys, elvaan, galks, humes (17510406) |
| al_zahbi | 3 | destroyer, unclassified (16974022) |
| alzadaal_undersea_ruins | 3 | alexander, qiqirn, triple_cog (17072277) |
| balgas_dais | 3 | humes, mimic (17375257) |
| beaucedine_glacier_s | 3 | gigas, manifest, ruszor (17334338) |
| dho_gates | 3 | craklaw, eft, unclassified (17891365) |
| escha_zitah | 3 | mosquito, snapweed, yztarg (17957224) |
| feiyin | 3 | shadow (17612870) |
| halvung | 3 | bomb, general, wamoura (17031369) |
| mamook | 3 | blue_sahagin, warrior, yellow_sahagin (17043598) |
| moh_gates | 3 | matamata, panopt, unclassified (17879055) |
| outer_rakaznar | 3 | fluturini, sculptures, unclassified (17899568) |
| reisenjima | 3 | lucani, siren, skeleton (17969709) |
| west_ronfaure | 3 | crab, sheep (17187215) |
| batallia_downs_s | 2 | orc_s, orcish_turret (17121651) |
| castle_oztroja_s | 2 | yagudo_s, yagudo_turret (17182722) |
| dynamis_bastok | 2 | quadav_statue (17539118) |
| dynamis_xarcabard | 2 | animated_weapons (17330290) |
| eastern_altepa_desert | 2 | antica, beetle (17244172) |
| foret_de_hennetiel | 2 | rockfin, unclassified (17850783) |
| morimar_basalt_fields | 2 | gabbrath, rocks (17863277) |
| mount_zhayolm | 2 | cerberus, plated_troll (17027474) |
| nyzul_isle | 2 | alexander, skeleton (17093053) |
| provenance | 2 | provenance_watcher, unclassified (17686529) |
| rakaznar_turris | 2 | humes (17911891) |
| ruhotz_silvermines | 2 | atomos, cait_sith (17158294) |
| the_celestial_nexus | 2 | belfrys, humes (17518596) |
| walk_of_echoes | 2 | humes (17523185) |
| abyssea_empyreal_paradox | 1 | shinryu (17821697) |
| arrapago_remnants | 1 | rampart (17080321) |
| aydeewa_subterrane | 1 | marolith (17056364) |
| beadeaux_s | 1 | quadav_s (17154049) |
| bhaflau_thickets | 1 | odin (16990423) |
| bibiki_bay | 1 | pteraketo (16793932) |
| castle_zvahl_baileys | 1 | kindred (17436845) |
| castle_zvahl_baileys_s | 1 | kindred (17342632) |
| chamber_of_oracles | 1 | mithra (17465415) |
| crawlers_nest_s | 1 | quadav_s (17477679) |
| dangruf_wadi | 1 | harpeia (17559871) |
| davoi | 1 | orcish_warmachine (17387582) |
| den_of_rancor | 1 | kingberry (17432609) |
| dynamis_buburimu | 1 | carbuncle (16941096) |
| dynamis_jeuno | 1 | goblin_statue (17547265) |
| dynamis_san_doria | 1 | orc_statue (17534977) |
| dynamis_valkurm | 1 | hippogryph (16936962) |
| dynamis_windurst | 1 | yagudo_statue (17543169) |
| east_sarutabaruta | 1 | grimoire (17252816) |
| gwora_throne_room | 1 | bahamut (18001941) |
| jade_sepulcher | 1 | sage (17051802) |
| la_vaule_s | 1 | orcish_warmachine (17125662) |
| maquette_abdhaljs_legion_b | 1 | unclassified (17952776) |
| newton_movalpolos | 1 | bugbear (16826372) |
| outer_horutoto_ruins | 1 | skeleton (17571903) |
| phanauet_channel | 1 | orc (16781327) |
| promyvion_holla | 1 | thinker (16842779) |
| promyvion_mea | 1 | craver (16859153) |
| psoxja | 1 | magic_pot (16814115) |
| qubia_arena | 1 | anansi (17621199) |
| reisenjima_sanctorium | 1 | cloud_of_darkness (17977400) |
| wajaom_woodlands | 1 | hydra (16986355) |
| yorcia_weald | 1 | unclassified (17854798) |

## 4. Remaining groups without a fixture actor

423 groups have no representative fixture. Plan: static pass over zone DAT actor lists and the model table to classify each as monster, NPC, player, pet or object.
Monster groups get a spawn route (`!spawnmob` or a synthetic provider overlay) and join section 3. Non-monster groups move to `excluded` with the reason.
This pass needs no client. Record the result as `docs/monster-family-nofixture-classification-<date>.json`.

## 5. Close-out

Rewrite the gap `state` after each hold with the groups paired and the groups left. Never drop a group from the list. Never write matched from one run.
Known different rows stay linked to their Beads: Sandblast ready line `kuluu-next-w7r7.1`, Evil Weapon and Ooze skill visuals `kuluu-next-w7r7.2`, mandragora model 2352 `kuluu-next-w7r7.6`, Pashhow light column and dusk ground slab `kuluu-next-w7r7.7`, Burst effect `kuluu-next-fk50.116`.

## 6. Static classification of no-fixture groups (survey-67d9-w47)

Result file: [classification](monster-family-nofixture-classification-survey-67d9-w47-20261206.json). Static evidence only: skeleton name prefixes. The repo has no model-index class table, so index ranges were not used.
The file lists 428 families with no representative fixture, not 423. The 5-group difference is the paired groups that section 0 removes. The pairing match was not reproducible from the files here, so those 5 are not identified.
Counts (428): player-race 71, npc 24, pet 6, object 34, monster 23, unknown 270.
Next: a client observation pass or a name table is needed to resolve the 270 unknown groups.

## 7. escha_ruaun re-run (survey-67d9-p122 residue)

- phuabo (Eschan_Phuabo 17961012, model 1155): Kuluu drew the body at idle, the reference only the name label. Repeat with a 10 s settle after spawn before idle capture. Its row stays undecided until this run.
- zdei (17960961) and black_waktza (Palila 17961415): both clients refuse the attack. Find an attackable state (for example a different mob id or a scripted trigger) to reach approach, melee, damage and death.
- hpemde: in the zone fixture list but not in the 13-group hold.

### Re-run result (survey-67d9-p125, 2026-12-06)

- phuabo: zone cleared first, 10 s settle. Both clients draw the same cyan body at idle, so the p122 difference was load timing. Row matched on the phases both reach (the mob refuses melee and vanishes in both).
- hpemde (17961120): five phases paired. Idle, hover and damage match. Death differs: the reference holds the body lying flat then dissolves it, Kuluu stands it back in the hover pose. Row different, needs-fix, owner kuluu-next-fk50.120.
- zdei and black_waktza: no attackable state found. The zone has no mob_groups rows or scripts for them. With setUntargetable(false) and setStatus(UPDATE) the zdei body appeared late at the platform edge and neither client let the attack proceed. Both rows stay partial. Evidence: docs/monster-family-escha-ruaun-rerun-paired-observations-20261206-survey-67d9-p125.json.

## 8. abyssea_grauberg (survey-67d9-p128, 2026-12-06)

- 6 of 7 groups matched (ajattara, armored_goblin, bugard, goblin, magic_pot, uragnite). Evidence: `docs/monster-family-abyssea-grauberg-paired-observations-20261206-survey-67d9-p128.json`.
- diabolos (Maere 17818070): the mob does not spawn on the local server, so it stays in the remaining list. It needs a server mob row or another diabolos actor.

## 9. ceizak_battlegrounds (survey-67d9-p127, 2026-12-06)

- 10 groups run (the nine listed plus twitherym). 9 matched (lapinion, green_mantid, chapuli, leafkin, heartwing, blue_velkk, twitherym, bztavian, blossom). Evidence: `docs/monster-family-ceizak-paired-observations-20261206-survey-67d9-p127.json`.
- wasp_nest (unclassified, Wasp_Nest 17846604) differs: a gradient quad behind the nest and no removal after death. Needs-fix beads `kuluu-next-fk50.122` and `kuluu-next-fk50.123`.
- The client names mobs from its own zone table, so nameplates differ from the server template names for four groups, the same in both clients.

## 10. abyssea_tahrongi (survey-67d9-p130, 2026-12-06)

- All 7 groups spawned and ran. 4 matched (sandworm, black_wyrm, adamantoise, weeper). Evidence: `docs/monster-family-abyssea-tahrongi-paired-observations-20261206-survey-67d9-p130.json`.
- 3 differ, all needs-fix: titan body tone (`kuluu-next-fk50.126`), corse stance (`kuluu-next-fk50.125`), qutrub half-disc quad (`kuluu-next-fk50.124`).
- Large mobs need 14 yalms of room: the camera looks down the slope and frames only their feet closer in.

## 11. abyssea_vunkerl (survey-67d9-p131, 2026-12-06)

- 5 of 6 groups spawned and ran. 4 matched (pugil, taurus, soulflayer, vampyr). Evidence: `docs/monster-family-abyssea-vunkerl-paired-observations-20261206-survey-67d9-p131.json`.
- Monoceros (Karkadann 17666502) differs: Kuluu draws a black rectangle behind the mob (needs-fix, `kuluu-next-fk50.127`). The reference draws the monoceros model here, so the Uleguerand Indrik no-model result (`kuluu-next-fk50.121`) is specific to that actor.
- Ramuh (Fulmotondro 17666474) has no mob on the local server, so it stays in the remaining list.
- Stand on flat ground. The first position sat below a ridge and the mob stood on the ridge in the reference; that run was discarded.

## 12. Replacement actors for unspawnable groups (survey-67d9-w49, 2026-12-06)

Method: read-only `SELECT` through `python3 scripts/synthetic_provider.py local 1 sql` on the local stack's `xidb` (the same data the lock server loads). No client, staging or lease. The actor ids in sections 8 to 11 come from the client's zone DAT through the inventory, as `spawn_type: scripted`, not from server rows.

### Finding: no real mob exists for these three models

| Group | Inventory model indices (skeleton, variants) | Zone (id) | `mob_spawn_points` rows in zone | `mob_groups` rows in zone | Pools with the same model |
| --- | --- | --- | --- | --- | --- |
| shiva (Chione 17813932) | 22, 797 (skeleton `73686562`, 2 motion variants) | abyssea_uleguerand (253) | 0 | 0 | 4586 `Pet_Shiva` (model bytes 2-3 = 22) |
| ramuh (Fulmotondro 17666474) | 23, 798 (skeleton `72616d75`, 2 variants) | abyssea_vunkerl (217) | 0 | 0 | 4587 `Pet_Ramuh` (model 23) |
| diabolos (Maere 17818070) | 25, 1145 (skeleton `64696162`, 1 variant) | abyssea_grauberg (254) | 0 | 0 | 4590 `Pet_Diabolos` (model 25) |

- Sources: inventory `monster-animation-resource-inventory-20261127.json` (`representative_fixture`, `model_indices`); `xidb` tables `mob_spawn_points`, `mob_groups`, `mob_pools` (`modelid` bytes 2 and 3, little endian, hold the model id, as `scripts/synthetic_provider.py` `synmob_statements` documents).
- The three Abyssea zones have no spawn rows at all. This is why Chione, Maere and Fulmotondro give "GetMobByID Mob doesn't exist".
- Each model index matches exactly one pool: the avatar pet pool (`Pet_Shiva`, `Pet_Ramuh`, `Pet_Diabolos`). Each of those pools has 0 `mob_groups` rows, so 0 spawn points in any zone. The variant indices 797, 798 and 1145 match no pool.
- `npc_list` has no row named like these avatars or the three NMs.
- Result: no alternative real mob in `mob_spawn_points` shares these model families. No zone or open ground can be named for a `!spawnmob` route.

### Viable route: dynamic entity through `synmob`

Commit 476a9d41 (`kuluu-next-w7r7.17`) adds `synmob` for exactly this case: a zone without spawn rows and a chosen model. Docs: `docs/synthetic-provider.md#dynamic-mob-with-a-chosen-model-synmob-dynamic-mob-kuluu-next-w7r7.17`. Overlay: `scripts/synthetic-provider/fixtures/synmob-dynamic-mob/synmob.lua`. It copies a pool (default 2385) to `990000+Z` with model `M`, adds group `990000+Z` in zone `Z`, restarts the map, then `!synmob` calls `zone:insertDynamicEntity` and spawns an aggressive level 1 mob 4 yalms east of the GM.

| Group | Zone | Command after `local N lock acquire` | Model evidence |
| --- | --- | --- | --- |
| shiva | abyssea_uleguerand, `--zone 253` | `synmob --zone 253 --model 22` | Pool 4586 `Pet_Shiva`, model 22 = inventory index 22 |
| ramuh | abyssea_vunkerl, `--zone 217` | `synmob --zone 217 --model 23` | Pool 4587 `Pet_Ramuh`, model 23 = inventory index 23 |
| diabolos | abyssea_grauberg, `--zone 254` | `synmob --zone 254 --model 25` | Pool 4590 `Pet_Diabolos`, model 25 = inventory index 25 |

- Use the same zone as the earlier hold: the flat standing positions found in sections 8 to 11 apply (14 yalms of room for large mobs, flat ground). Zone changes need no spawn rows, so any open zone also works.
- Run `!zone Z` before `!synmob`. Run `!synmob off` before the lock release, which restores the baseline.
- Second pass per group with `--model 797`, `798` or `1145` if the first shows the other variant; the group counts as paired only for the variants both clients draw.
- Caveats: `synmob` is lock-server only and was "not run live yet" at commit time. The first worker must confirm the mob chases and dies in both clients. The mob is named `Synmob` on the server; the client takes nameplates from its own zone table, so the plate may differ and must be noted. Skill list and behaviour are the Leech base, not Chione, Maere or Fulmotondro, so scripted skills are not scored. Label `synthetic provider (not LSB-produced behaviour)`.
- Alternative not taken: `!spawnmob` with a new `mob_spawn_points` row needs the same `mob_groups` and `mob_pools` inserts that `synmob` already does, plus a map restart, with no gain.

## 13. abyssea_la_theine (survey-67d9-p129, 2026-12-06)

- 7 of 7 groups matched (ram, gnole, green_poroggo, opo_opo, toad, gigas, elasmoth). Evidence: `docs/monster-family-abyssea-la-theine-paired-observations-20261206-survey-67d9-p129.json`.
- No difference found, so no needs-fix Bead is filed. Ram and elasmoth bodies are larger than the crop, so those two compare on the visible part.
- Setup lessons for later zone holds: set `setMobLevel(1)` on the mob, because level 80 mobs kill the characters despite `setUnkillable`. Re-enter the Abyssea zone before each group, because the 5-minute visitant eject still applies with GM level 7. Reset the Kuluu camera yaw before each group.

## 14. Clionid re-run and avatar synmob groups (survey-67d9-p132, 2026-12-06)

- Evidence: `docs/monster-family-clionid-avatars-paired-observations-20261206-survey-67d9-p132.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Clionid (actor 17670155) matched for idle, approach, melee, damage and death. The w48 doubt was a framing fault. The clionid is a tiny blue-grey flyer; the large creature at the top of the Altepa view is zone scenery. Crop wide, mob 6 yalms ahead and 2 to the side. The row scenario is widened.
- `synmob` works. Zone clear with DisallowRespawn also removes the target actor: re-enable it before `!spawnmob`. The server names the mob `DE_Synmob` (client plate `Synmob`). Find its id by scanning the zone id range for that name; the scan floods the map log, so read at least 6000 lines.
- Seed all three zones with `--no-restart`, then one restart. The restart drops both clients: relog after 90 s.
- Run `!zone Z` right before each group. The 5-minute visitant eject otherwise leaves both clients in South Gustaberg and the captures hold no mob.
- Shiva (22), ramuh (23) and diabolos (25) draw the same model in both clients for idle, chase, melee and damage. After death Kuluu keeps the body standing, the reference fades it and removes it. Needs-fix `kuluu-next-fk50.128`; the three rows are different.
- Diabolos hovers above the frame: idle is not in view at 10 or 22 yalms. Variant models 797, 798 and 1145 were not run.

## 16. batallia_downs (survey-67d9-p134, 2026-12-06)

- Evidence: `docs/monster-family-batallia-downs-paired-observations-20261206-survey-67d9-p134.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- All 5 groups ran through idle, chase, damage and death. Matched: fire_elemental (Puretos 17207718), batons (Macro_Test 17207786).
- Different: ice_elemental body (`kuluu-next-w7r7.9`, reproduced), earth_elemental body removal at death (`kuluu-next-w7r7.12`), water_elemental core hue (new `kuluu-next-fk50.129`).
- Voidwalker actors spawn invisible. Send `setStatus(xi.status.UPDATE)` and `setUntargetable(false)` after `!spawnmob`, plus NO_DESPAWN. The w184 "no body" and 3 s despawn results came from this. `kuluu-next-w7r7.14` fixture is solved for Batallia.
- Run chase then engage as separate stagings: the mob is gone after the chase phase.
- The baseline reference hides mob nameplates. Kuluu plates are not a model difference. Kuluu draws a ground ring in the damage phase that the reference frames lack; undecided.

## 17. cirdas_caverns (survey-67d9-p135, 2026-12-06)

- All 5 groups (acuex, dullahan, funguar, marolith, umbril) were already paired by survey-131d-w190 through the synmob route. No live run; the hold is dropped from the remaining list. Evidence: `docs/monster-family-cirdas-caverns-paired-observations-20261206-survey-67d9-p135.json`.
- Known differences stay linked: the lingering Synmob nameplate for four groups (`kuluu-next-w7r7.18`).
- Residue for a later run: chase-in, the marolith nameplate, umbril 2565, 2567 and 2743, and the corpse fade at finer capture spacing (`kuluu-next-w7r7.12`).

## 18. rala_waterways_u (survey-67d9-p136, 2026-12-06)

- All 5 groups (yggdreant, collared_lynx, humes Arciela, Morimar, Ingrid) were paired by survey-131d-w195 (commit 26774637) while this run was in progress. The hold is dropped from the remaining list. Evidence: `docs/monster-family-rala-waterways-u-paired-observations-20261206-survey-67d9-p136.json`.
- The zone is instance-only. `!zone 259` places both characters in Rala Waterways (258), so the real actors 17838146 and 17838298 to 17838311 cannot be spawned. Use synmob with the model index in any open zone.
- Method lesson: after one synmob seed and one restart, `UPDATE mob_pools SET modelid=UNHEX(...) WHERE poolid=990000+Z` changes the model for the next `!synmob` with no restart. Re-zone both clients between groups, or the previous corpse stays in Kuluu.
- This run adds chase-in and damage rows at 10 fps. Yggdreant, lynx, Arciela and Ingrid matched; Morimar shows the Kuluu quad again (`kuluu-next-w7r7.25`). Idle for yggdreant was out of view at 8 yalms.
- The w195 reference nameplate drop at 8 to 10 s was not reproduced in a 16 s death window (`kuluu-next-w7r7.18`). A 30 s window is needed.

## 19. Reconciled remaining list (survey-67d9-w50, 2026-12-06)

Scope: zone rows from bastok_markets_s downward in section 3, except bastok_markets_s and rala_waterways_u. Each species checked against `world-render.json` rows (species, actor id and zone name) and `git log` commits. Unpaired means no matching row or commit. Model indices from the inventory family records were also checked; they added no new pairs. Paired species keep their row status. Unclassified groups have no species name and cannot be matched.

| Zone | Unpaired species | Already-paired species (row refs) |
| --- | --- | --- |
| abyssea_vunkerl | none | monoceros [different, kuluu-next-w7r7]: "Monster family monoceros (Abyssea - Vunkerl Karkadann 17666502): idle, approa..."; monoceros [commit ee3da121]<br>pugil [matched, kuluu-next-w7r7]: "Monster family pugil (Abyssea - Vunkerl Hrosshvalur 17666514): idle, approach..."<br>ramuh [different, kuluu-next-w7r7]: "Monster family ramuh (synmob zone 217 Abyssea - Vunkerl, model 23; inventory ..."; ramuh [commit ee3da121]<br>soulflayer [matched, kuluu-next-w7r7]: "Monster family soulflayer (Abyssea - Vunkerl Pneumaflayer 17666416): idle, ap..."<br>taurus [matched, kuluu-next-w7r7]: "Monster family taurus (Abyssea - Vunkerl Aestutaur 17666234): idle, approach,..."<br>vampyr [matched, kuluu-next-w7r7]: "Monster family vampyr (Abyssea - Vunkerl Lord_Varney 17666513): idle, approac..." |
| batallia_downs | none | batons [matched, kuluu-next-w7r7]: "Monster family batons (Batallia Downs Macro_Test 17207786, model 430): model,..."; batons [matched, kuluu-next-w7r7]: "Monster family batons (Batallia Downs Macro_Test 17207786, models 430, 431, 8..."; batons [commit c35975b2]<br>earth_elemental [different, kuluu-next-w7r7]: "Monster family earth_elemental (Batallia Downs Earth_Elemental 17207390): mod..."; earth_elemental [different, kuluu-next-w7r7.12]: "Monster family earth_elemental (Batallia Downs Eorthe 17207717, models 11 and..."<br>fire_elemental [matched, kuluu-next-w7r7]: "Monster family fire_elemental (Batallia Downs Puretos 17207718, model 436): m..."; fire_elemental [matched, kuluu-next-w7r7]: "Monster family fire_elemental (Batallia Downs Puretos 17207718, models 8 and ..."<br>ice_elemental [different, kuluu-next-w7r7]: "Monster family ice_elemental (Batallia Downs Ice_Elemental 17207475): model a..."; ice_elemental [different, kuluu-next-w7r7.9]: "Monster family ice_elemental (Batallia Downs Pruina 17207719, models 9 and 43..."<br>water_elemental [different, kuluu-next-fk50.129]: "Monster family water_elemental (Batallia Downs Lacus 17207722, models 12 and ..." |
| cirdas_caverns | none | acuex [matched, kuluu-next-w7r7]: "Monster family acuex (Acuex model 2570): model, idle and melee (Cirdas Cavern..."; acuex [different, kuluu-next-w7r7]: "Monster family acuex (Acuex model 2570): death reaction and body removal (set..."<br>dullahan [matched, kuluu-next-w7r7]: "Monster family dullahan (Dullahan model 2605): model, idle and melee (Cirdas ..."; dullahan [different, kuluu-next-w7r7]: "Monster family dullahan (Dullahan model 2605): death reaction and body remova..."<br>funguar [matched, kuluu-next-w7r7]: "Monster family funguar (Funguar model 2775): model, idle and melee (Cirdas Ca..."; funguar [different, kuluu-next-w7r7]: "Monster family funguar (Funguar model 2775): death reaction and body removal ..."<br>marolith [matched, kuluu-next-w7r7]: "Monster family marolith (Marolith model 1939): model, idle and melee (Cirdas ..."; marolith [matched, kuluu-next-w7r7]: "Monster family marolith (Marolith model 1939): death reaction and body remova..."<br>umbril [matched, kuluu-next-w7r7]: "Monster family umbril (Livid_Umbril model 2566): model, idle and melee (Cirda..."; umbril [different, kuluu-next-w7r7]: "Monster family umbril (Livid_Umbril model 2566): death reaction and body remo..." |
| throne_room | galks, moogle, shadow_lord | none |
| arrapago_reef | doomed, draugar, leech, medusa | none |
| caedarva_mire | none | automaton [different, kuluu-next-w7r7]: "Monster family automaton (Mnejing model 998): model, idle and melee (Caedarva..."; automaton [different, kuluu-next-w7r7]: "Monster family automaton (Mnejing model 998): death reaction and body removal..."; automaton [commit b80bc185]<br>experimental [different, kuluu-next-w7r7]: "Monster family lamia (Experimental_Lamia model 1640): model, idle and melee (..."; experimental [different, kuluu-next-w7r7]: "Monster family lamia (Experimental_Lamia model 1640): death reaction and body..."<br>khimaira [matched, kuluu-next-w7r7]: "Monster family khimaira (Tyger model 1806): model, idle and melee (Caedarva M..."; khimaira [matched, kuluu-next-w7r7]: "Monster family khimaira (Tyger model 1806): death reaction and body removal (..."; khimaira [commit b80bc185]<br>meeble [matched, kuluu-next-w7r7]: "Monster family meeble (Dazbog model 1972): model, idle and melee (Caedarva Mi..."; meeble [different, kuluu-next-w7r7]: "Monster family meeble (Dazbog model 1972): death reaction and body removal (s..."; meeble [commit b80bc185] |
| dynamis_beaucedine | carbuncle, goblin_statue, orc_statue, yagudo_statue | none |
| empyreal_paradox | humes, promathia | none |
| kamihr_drifts | cehuetzi, raaz, unclassified (no species name, cannot match) | none |
| marjami_ravine | blue_velkk, inguza, tulfaire, unclassified (no species name, cannot match) | none |
| promyvion_dem | none | gorger [matched, kuluu-next-w7r7]: "Monster family gorger (Gorger model 1129): model, idle and melee (Promyvion-D..."; gorger [matched, kuluu-next-w7r7]: "Monster family gorger (Gorger model 1129): death reaction and body removal (s..."; gorger [commit 20806938]<br>receptacle [matched, kuluu-next-w7r7]: "Monster family receptacle (Memory Receptacle model 1102): model and idle (Pro..."; receptacle [different, kuluu-next-w7r7]: "Monster family receptacle (Memory Receptacle model 1102): death reaction and ..."; receptacle [commit 20806938]<br>seether [different, kuluu-next-w7r7]: "Monster family seether (Seether model 1117): model, idle and melee (Promyvion..."; seether [matched, kuluu-next-w7r7]: "Monster family seether (Seether model 1117): death reaction and body removal ..."; seether [commit 20806938]<br>wanderer [different, kuluu-next-w7r7]: "Monster family wanderer (Wanderer model 1106): model, idle and melee (Promyvi..."; wanderer [different, kuluu-next-w7r7]: "Monster family wanderer (Wanderer model 1106): death reaction and body remova..."; wanderer [commit 20806938] |
| rakaznar_inner_court | dvergr, iron_giant, naraka, unclassified (no species name, cannot match) | none |
| sealions_den | humes, omega, ultima | none |
| stellar_fulcrum | belfrys, elvaan, galks, humes | none |
| al_zahbi | destroyer, unclassified (no species name, cannot match) | none |
| alzadaal_undersea_ruins | alexander, qiqirn, triple_cog | none |
| balgas_dais | humes, mimic | none |
| beaucedine_glacier_s | gigas, manifest, ruszor | none |
| dho_gates | craklaw, eft, unclassified (no species name, cannot match) | none |
| escha_zitah | mosquito, snapweed, yztarg | none |
| feiyin | shadow | none |
| halvung | bomb, general, wamoura | none |
| mamook | blue_sahagin, warrior, yellow_sahagin | none |
| moh_gates | matamata, panopt, unclassified (no species name, cannot match) | none |
| outer_rakaznar | fluturini, sculptures, unclassified (no species name, cannot match) | none |
| reisenjima | lucani, siren, skeleton | none |
| west_ronfaure | none | crab [matched, kuluu-next-w7r7]: "Monster family crab (West Ronfaure River Crab 17187215): model and chase-in l..."; crab [commit 42a65e76]<br>sheep [matched, kuluu-next-w7r7]: "Monster family sheep (West Ronfaure Wild Sheep 17186995): model and chase-in ..."; sheep [commit 42a65e76] |
| batallia_downs_s | orc_s, orcish_turret | none |
| castle_oztroja_s | yagudo_s, yagudo_turret | none |
| dynamis_bastok | quadav_statue | none |
| dynamis_xarcabard | animated_weapons | none |
| eastern_altepa_desert | none | antica [matched, kuluu-next-w7r7]: "Monster family antica (Eastern Altepa Desert Antican_Decurio 17244285): model..."<br>beetle [matched, kuluu-next-w7r7]: "Monster family beetle (Eastern Altepa Desert Sand_Beetle 17244172): model and..." |
| foret_de_hennetiel | rockfin, unclassified (no species name, cannot match) | none |
| morimar_basalt_fields | gabbrath, rocks | none |
| mount_zhayolm | cerberus, plated_troll | none |
| nyzul_isle | alexander, skeleton | none |
| provenance | provenance_watcher, unclassified (no species name, cannot match) | none |
| rakaznar_turris | humes | none |
| ruhotz_silvermines | atomos, cait_sith | none |
| the_celestial_nexus | belfrys, humes | none |
| walk_of_echoes | humes | none |
| abyssea_empyreal_paradox | shinryu | none |
| arrapago_remnants | rampart | none |
| aydeewa_subterrane | marolith | none |
| beadeaux_s | quadav_s | none |
| bhaflau_thickets | odin | none |
| bibiki_bay | pteraketo | none |
| castle_zvahl_baileys | kindred | none |
| castle_zvahl_baileys_s | kindred | none |
| chamber_of_oracles | mithra | none |
| crawlers_nest_s | quadav_s | none |
| dangruf_wadi | harpeia | none |
| davoi | orcish_warmachine | none |
| den_of_rancor | kingberry | none |
| dynamis_buburimu | carbuncle | none |
| dynamis_jeuno | goblin_statue | none |
| dynamis_san_doria | orc_statue | none |
| dynamis_valkurm | hippogryph | none |
| dynamis_windurst | yagudo_statue | none |
| east_sarutabaruta | grimoire | none |
| gwora_throne_room | bahamut | none |
| jade_sepulcher | sage | none |
| la_vaule_s | orcish_warmachine | none |
| maquette_abdhaljs_legion_b | unclassified (no species name, cannot match) | none |
| newton_movalpolos | bugbear | none |
| outer_horutoto_ruins | skeleton | none |
| phanauet_channel | orc | none |
| promyvion_holla | thinker | none |
| promyvion_mea | craver | none |
| psoxja | magic_pot | none |
| qubia_arena | anansi | none |
| reisenjima_sanctorium | cloud_of_darkness | none |
| wajaom_woodlands | hydra | none |
| yorcia_weald | unclassified (no species name, cannot match) | none |

Summary: 74 zones, 146 species. 28 species paired (7 zones fully paired). 107 species unpaired in 67 zones. 11 unclassified groups cannot be matched.

## 15. bastok_markets_s (survey-67d9-p133, 2026-12-06)

- Evidence: `docs/monster-family-bastok-markets-s-paired-observations-20261206-survey-67d9-p133.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Zone 87 has no spawn rows, so all 7 groups used `synmob`. One seed holds one model per zone: seed several zones with `--no-restart`, restart once, then relog.
- Zone 87 is a narrow street. Only the pole (Confederate_Belfry 2320) ran there. The others ran at open zone-in points (253, 217, 254, 218, 107, 100).
- 4 matched: Confederate_Belfry 2320, Confederate_Mantelet 2328, Quadav_Turret 2168, Degenhard 2177.
- 2 differ, needs-fix `kuluu-next-w7r7.23`: Allied_Mantelet 2327 (lamp notch stays lit at death) and Allied_Belfry 2329 (reference topples it and draws a gold streak).
- Fortification_NV88 (model 1580): neither client draws a body. Row stays missing and undecided. Re-trial with model indices 1594 and 2341.
- Place the mob along the reference heading (read from reference state). Tall poles need 14 yalms and a taller crop.

## 20. throne_room and arrapago_reef (survey-67d9-p137, 2026-12-06)

- Evidence: `docs/monster-family-throne-room-arrapago-paired-observations-20261206-survey-67d9-p137.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Throne room was paired first by survey-131d-w196 (commit d0c51775): galks and shadow_lord rows stand. Moogle Riko 2366 stands. This run closed moogle Henchman 2365 (matched at 7 yalms in Abyssea - Grauberg).
- Arrapago Reef (54) has no spawn rows, so all four species used `synmob` at open zones (218, 100, 107, 101). Seven zones were seeded with `--no-restart`, then one restart.
- Matched: doomed 321, draugar 569 (4 yalms; 9 yalms was too far), leech 277 (neither client draws a body; matched for this path).
- Different, needs-fix `kuluu-next-w7r7.12`: medusa 1865, reference removes the body in about 3 s at death, Kuluu keeps it.
- Second observation of galks 146 at zone 253: death body removal differs (w7r7.12). Shadow_lord 789 at zone 217: the reference drew no body, so the model may need Throne Room zone data (noted on `kuluu-next-w7r7.26`).
- Lessons: the reference draws no body for the first seconds of a freshly loaded model (doomed idle). A capture can miss the reference window on its first run: re-run the group. Read the reference heading and keep the mob at dz sign minus for heading near 0.

## 21. Singles from the bottom of section 19 (survey-67d9-p138, 2026-12-06)

- Evidence: `docs/monster-family-singles-bottom-paired-observations-20261206-survey-67d9-p138.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 15 species paired through synmob in Cirdas Caverns 270 and Abyssea Grauberg 254: hydra, cloud_of_darkness, anansi, magic_pot (model 413), craver, thinker, orc, bugbear, orcish_warmachine, grimoire, kingberry, skeleton (576), sage, hippogryph, bahamut. Drop them from the remaining list.
- Matched: anansi, craver, thinker, hydra, cloud_of_darkness (neither client draws a body), bugbear, orcish_warmachine, kingberry, skeleton, hippogryph, bahamut.
- Different: orc 641 (reference draws no body, `kuluu-next-w7r7.30`), grimoire (gradient quad, `kuluu-next-w7r7.29`), magic_pot 413 and sage (white silhouette in one melee frame, `kuluu-next-w7r7.32`).
- Method lesson: set the Kuluu camera through key-drive `{"camera":{"yaw":-6.553,"pitch":0.359}}` (heading 203) before each group. Without it, craver and orc showed a rotated Kuluu view.
- Large mobs (hydra, bahamut) are out of view at 14 yalms in idle and fill the frame on arrival. A 3 s idle at 14 yalms is not scoreable for them.
- Not run: species above arrapago_reef in section 19 (survey-131d), variants 1797, 3601, 2941, 415, and base orc models 612 to 639 (needed for `kuluu-next-w7r7.30`).

## 22. rakaznar_turris, provenance, nyzul_isle, mount_zhayolm, morimar_basalt_fields (survey-67d9-p139, 2026-12-06)

- Evidence: `docs/monster-family-lower-middle-paired-observations-20261206-survey-67d9-p139.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- One synmob seed in Cirdas Caverns (270) served all groups. The model changed per group with `UPDATE mob_pools SET modelid=UNHEX(...) WHERE poolid=990270`, with both clients re-zoned through 230.
- Matched: humes 2672 and 2675, alexander_image 1835, skeleton 571, cerberus 1793, gabbrath 2515.
- Different, needs-fix: plated_troll 1680 (white quad and death pose, `kuluu-next-w7r7.33`), provenance_watcher 2058 (reference draws nothing, `kuluu-next-w7r7.34`), rocks 2782 (dust and pile removal, `kuluu-next-w7r7.12`).
- Lesson: killed synmob corpses with `setUnkillable(true)` stay in the zone. Clear them with `setUnkillable(false)` and `setHP(0)` before each group, or a stale body shows in both views.
- Lesson: after a chase and engage phase the Kuluu camera yaw differs from the reference. `setPos(x,y,z,203)` on both characters gives equal views.
- Not run: Alexander body 1834, the unclassified Provenance group, and the model variants listed in the evidence file.

## 24. mamook, halvung, feiyin, escha_zitah, dho_gates (survey-67d9-p141, 2026-12-06)

- Evidence: `docs/monster-family-middle-paired-observations-20261206-survey-67d9-p141.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 12 species paired through synmob in Cirdas Caverns (270), one seed and one restart: blue_sahagin 1299, yellow_sahagin 1301, warrior 1863, bomb 282, general 1867, wamoura 1808, shadow 42, mosquito 2919, snapweed 2550, yztarg 2195, craklaw 2555, eft 1350. Drop them from the remaining list.
- Matched: blue_sahagin, bomb, general, wamoura, shadow.
- Different, needs-fix `kuluu-next-w7r7.32`: yellow_sahagin, warrior, mosquito, snapweed, yztarg, craklaw, eft. Kuluu draws a flat white or grey silhouette in one or two melee-hit frames; the reference draws the body.
- The silhouette shows in 1 or 2 of about 80 Kuluu frames per group. A matched group may also carry it; this is a sampling limit.
- Not run: model variants listed in the evidence file and the unclassified dho_gates group.
- A group took about 2.5 min once the fixture ran. The zone-hop loop can time out on the first hop after a cold map: rerun it.

## 23. Next-up species from foret_de_hennetiel upward (survey-67d9-p140, 2026-12-06)

- Evidence: `docs/monster-family-next-up-paired-observations-20261206-survey-67d9-p140.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 15 species paired through synmob in Cirdas Caverns 270 and Abyssea Grauberg 254: rockfin 2505, animated_weapons 450 and 452, quadav_statue 1058 and 1059, yagudo_s 2076, yagudo_turret 2165, orc_s 2036, orcish_turret 2162, lucani 2943, siren 2610, skeleton 2100, fluturini 2540, sculptures 2824, matamata 2560, panopt 517. Drop them from the remaining list.
- Matched: rockfin, animated_weapons (neither client draws a body), yagudo_s, yagudo_turret, orc_s, orcish_turret, lucani.
- Different: quadav_statue (black quad `kuluu-next-w7r7.29`, white frame `kuluu-next-w7r7.32`); siren, skeleton 2100, fluturini, matamata, panopt (white silhouette frame at the first melee hit, `kuluu-next-w7r7.32`); sculptures (Kuluu removes the body after about 4 s, reference keeps it 16 s, new `kuluu-next-w7r7.36`).
- Lesson: flying bodies (fluturini) leave Kuluu's frame at 8 yalms. Use 4 yalms.
- Not run: model variants (2506, 2507, 453 to 470, 1384, 1385, 627, 2037 to 2053, 2077 to 2090, 2611, 2103, 2541, 2561, 2562), reisenjima_sanctorium and unclassified groups.
- p141 took mamook, halvung, feiyin, escha_zitah and dho_gates.

## 25. balgas_dais and beaucedine_glacier_s (survey-67d9-p142, 2026-12-06)

- Evidence: `docs/monster-family-bottom-paired-observations-20261206-survey-67d9-p142.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 6 groups paired through synmob in Cirdas Caverns (270): humes 762, mimic 960, mimic 961, gigas 274, manifest 781, ruszor 2206. Drop them from the remaining list.
- Matched: ruszor.
- Different, needs-fix `kuluu-next-w7r7.32` (Kuluu white hit silhouette): humes, gigas, manifest.
- Different, needs-fix `kuluu-next-w7r7.34` (reference draws no body and no nameplate): mimic 960 and 961.
- Fixture stop: the reference client lost its server connection (FFXI-4001) in the alexander 27 chase phase. Alexander is not scored.
- Not run: alexander 27 (Alzadaal), qiqirn 1581, triple_cog 1820, al_zahbi destroyer 1784. Re-run them with a fresh reference client, then continue upward.
- A group took about 2.5 min once the fixture ran.

## 26. Model variants from p140 and p141 lists (survey-67d9-p143, 2026-12-06)

- Evidence: `docs/monster-family-variants-paired-observations-20261206-survey-67d9-p143.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 14 variants paired through synmob in Cirdas Caverns 270 on local slot 0, one seed and one restart: blue_sahagin 3184 and 3571, bomb 283, warrior 3567, wamoura 1809, general 3572, snapweed 2551, 2552 and 2704, mosquito 2922, craklaw 2556 and 2557, shadow 64 and 200. Drop them from the remaining list.
- Matched: blue_sahagin 3184, bomb 283, snapweed 2552, snapweed 2704.
- Different, `kuluu-next-w7r7.29` (black quad beside the body): blue_sahagin 3571, warrior 3567, general 3572.
- Different, `kuluu-next-w7r7.32` (white hit silhouette): wamoura 1809, snapweed 2551, mosquito 2922, craklaw 2556 and 2557, shadow 64 and 200.
- Not run: p140 variants 2506, 2507, 1384, 1385, 2611, 2103, 2541, 2561 and other variants listed in section 23.
- The first Kuluu session dropped to the launcher ("no server packets for 60s") on the first zone hop. Kuluu alone was relaunched after 90 s.

## 27. Alzadaal and Rakaznar Inner Court groups (survey-67d9-p144, 2026-12-06)

- Evidence: `docs/monster-family-upper-paired-observations-20261206-survey-67d9-p144.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 7 groups paired through synmob in Cirdas Caverns 270 on local slot 0, one seed and one restart: alexander 27 and 1834, qiqirn 1581, triple_cog 1820, dvergr 1839, naraka 2065, iron_giant 2138. Drop them from the remaining list.
- Matched: alexander 1834, qiqirn 1581, triple_cog 1820, dvergr 1839, naraka 2065.
- Different, needs-fix `kuluu-next-w7r7.12`: alexander 27 and iron_giant 2138. The reference removes the body by 16 s after death; Kuluu keeps it opaque.
- Skipped: destroyer 1784. It is already paired as the Al Zahbi troll 1784 row.
- Fixture stop: dimensional tether 2823 (rakaznar_inner_court unclassified) was not scored. The reference showed FFXI-4001 in the chase phase, then again after one relaunch (both clients shut down, 90 s wait). Re-run it with a fresh reference session.
- Not run: rakaznar_inner_court iron_giant 2395, naraka variants 2105, 2111, 2946, dvergr 1840, 2070, 2751, qiqirn 1735 to 1737, triple_cog 3630. Sealion's Den and the zones above belong to survey-131d.

## 28. Model variants, second batch (survey-67d9-p145, 2026-12-06)

- Evidence: `docs/monster-family-variants2-paired-observations-20261206-survey-67d9-p145.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 13 variants paired through synmob in Cirdas Caverns (270) on local slot 2, one seed with `--no-restart` and one restart: rockfin 2506 and 2507, animated_weapons 1384, 1385 and 453, siren 2611, skeleton 2103, fluturini 2541, matamata 2561 and 2562, orc_s 2037 and 627, yagudo_s 2077. Drop them from the remaining list.
- Matched: animated_weapons 1384, 1385 and 453 (neither client draws a body), siren 2611, skeleton 2103, fluturini 2541, orc_s 627.
- Different, needs-fix `kuluu-next-w7r7.32`: rockfin 2506 and 2507, matamata 2561 and 2562, orc_s 2037, yagudo_s 2077.
- Finding: the Kuluu white silhouette lasts about 1 to 2 s from the first hit, while the damage number shows. Sample the hit phase at 15 fps and view every third Kuluu frame. Four frames per phase can miss it, so earlier matched rows with a body (p140, p143) may hide it.
- No client dropped and no relaunch was needed. A group took about 2.7 min.
- Not run: variants listed in section 23 beyond these representatives (animated weapons 454 to 470, orc_s 2038 to 2053, yagudo_s 2078 to 2090).

## 29. Rakaznar Inner Court variants and mimic re-check (survey-67d9-p146, 2026-12-06)

- Evidence: `docs/monster-family-variants3-paired-observations-20261206-survey-67d9-p146.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- 10 groups paired through synmob in Cirdas Caverns 270 on local slot 0: tether 2823, iron_giant 2395, naraka 2105, 2111 and 2946, dvergr 1840, 2070 and 2751, qiqirn 1735, triple_cog 3630. Drop them from the remaining list.
- Matched: qiqirn 1735.
- Different, needs-fix `kuluu-next-w7r7.32` (white hit silhouette, Kuluu only): tether 2823, naraka 2105, 2111 and 2946, dvergr 1840, 2070 and 2751, triple_cog 3630. A whitescan of every frame finds 9 to 48 white frames in Kuluu and 0 in the reference.
- Different, needs-fix `kuluu-next-w7r7.12`: iron_giant 2395. The reference removes the body by 16 s after death; Kuluu keeps it.
- Tether 2823 ran clean on a fresh reference session. No FFXI-4001 appeared.
- Mimic 960 and 961 re-checked: `pair_drive.py state --path entities` on the reference lists a Synmob entity beside the player while the reference draws no body. Both rows stay different on `kuluu-next-w7r7.34`. The `--scene` verb fails (no reference effect_draws reader); use `--path entities`. The Kuluu entity query gets no reply.
- Not run: qiqirn 1736 and 1737. Scoring method note: the 4-frame contact sheets miss the 1 to 2 s white flash; scan every frame.

## 30. Dense re-check of matched rows with a body (survey-67d9-p147, 2026-12-06)

- Evidence: `docs/monster-family-dense-recheck-paired-observations-20261206-survey-67d9-p147.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Method: synmob in Cirdas Caverns 270 on local slot 0. Chase, damage and death captured at 15 fps. A whitescan covers every frame, with eye checks of the hit phase. One group took about 2.5 min. No client error.
- Result: 14 of 14 earlier matched rows are different, needs-fix `kuluu-next-w7r7.32`: orc_s 2036, yagudo_s 2076, rockfin 2505, lucani 2943, ruszor 2206, blue_sahagin 1299, bomb 282, snapweed 2552, general 1867, wamoura 1808, shadow 42, alexander 1834, dvergr 1839, naraka 2065. The reference shows 0 white frames in every group.
- Whitescan limits: it misses small bodies (bomb 0 frames, scored by eye), mostly off-crop bodies (general, ruszor) and cannot separate naturally white bodies (wamoura). Use an eye check of every third hit frame for those.
- Not run: blue_sahagin 3184, bomb 283, snapweed 2704, qiqirn 1581, triple_cog 1820, siren 2611, skeleton 2103, fluturini 2541, orc_s 627. Expect the same class; sparse rows with a body stay unreliable until re-paired.
- Side note, not scored: in the last death frames, the general (1867) body is not visible in Kuluu at the crop while the reference shows a corpse, and the shadow (42) stands beside the player in Kuluu. Camera framing differs, so re-check before filing.

## 31. Dense re-pair of the remaining sparse matched rows (survey-67d9-p151, 2026-12-06)

- Evidence: `docs/monster-family-dense-recheck2-paired-observations-20261206-survey-67d9-p151.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Method: the section 30 method, unchanged. Synmob in Cirdas Caverns 270 on local slot 0, 15 fps chase, damage and death, whitescan of every frame, eye checks of hit frames. About 2 min per group. No client error.
- Result: 10 of 10 rows are different, needs-fix `kuluu-next-w7r7.32`: blue_sahagin 3184, bomb 283, snapweed 2704, qiqirn 1581, triple_cog 1820, siren 2611, skeleton 2103, fluturini 2541, orc_s 627, qiqirn 1735. The reference shows 0 white frames, except siren.
- Siren 2611 is naturally pale, so the whitescan counts both sides (241 reference, 257 Kuluu). By eye, Kuluu turns body and wings solid white in the hit phase and the reference keeps its cream and green texture.
- Small bodies (bomb, qiqirn, skeleton) pass the scan with 3 to 8 frames just over the threshold. Eye checks show the full silhouette in each.
- No synmob matched row with a body remains from the w7r7.32 list. Confirmed matched: none.

## 32. Unclassified groups and dense re-pair of four more rows (survey-67d9-p153, 2026-12-06)

- Evidence: `docs/monster-family-leftovers-paired-observations-20261206-survey-67d9-p153.json`. Label `synthetic provider (not LSB-produced behaviour)`.
- Method: the section 30 dense method on local slot 0. Synmob in Cirdas Caverns 270 and Abyssea Grauberg 254 (tall bodies at 10 yalms), 15 fps chase, damage and death, whitescan of every frame, eye checks. About 2 min per group. No client error.
- 12 groups run, all different, needs-fix. Matched: none.
- New rows, white hit silhouette `kuluu-next-w7r7.32`: dho_gates Spinescent_Protuberance 2804 (silhouette by eye; the whitescan misses the small body), foret_de_hennetiel Sere_Stump 2780, moh_gates Erupting_Geyser 2777, yorcia_weald Arboreal_Bastion 2806 (pale wash by eye).
- Sere_Stump 2780 and Erupting_Geyser 2777 also keep the body at the end of the 16 s death window while the reference has removed it (corpse class `kuluu-next-w7r7.12`).
- New Bead `kuluu-next-w7r7.41`: effect-only models draw differently. Amaranth_Barrier 2825 (reference orange orb, Kuluu red cone), Crystal_Fetter 2139 (reference dark sigil, Kuluu bright additive disc), Varanus 2175 (Kuluu about twice as large), Darkness 2941 (reference black sphere, Kuluu grey dome with cyan beam that stays after death).
- Earlier matched rows now different, `kuluu-next-w7r7.32`: hydra 1796, cloud_of_darkness 2942 (also black quad `kuluu-next-w7r7.29`), bahamut 1307, cerberus 1793.
- feiyin shadow rng (64) and blm (200) already have different rows from p143; not re-run.
- Species-level and unclassified groups in the bottom-up half now all have a row. Model variants of paired groups (for example 2833, 2556, 2557, 2551) stay unrun.
- No synmob row with a body reaches matched. The white hit silhouette is universal; every dense re-check so far shows it.
