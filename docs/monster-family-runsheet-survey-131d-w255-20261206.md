# Monster families: ready-to-run runsheet, remaining groups (kuluu-next-w7r7)

Author: survey-131d-w255, 2026-12-06. File-only. No client, server or lease was used.
Label for every run from this sheet: `synthetic provider (not LSB-produced behaviour)`.
Machine list: [runsheet JSON](monster-family-runsheet-survey-131d-w255-20261206.json) (467 groups, fields group_index, tier, skeleton, model, route, animations).
Builds on [the 67d9-w46 runsheet](monster-family-remaining-runsheet-survey-67d9-w46-20261206.md) (sections 0 to 32). Gaps: "Monster-family animation coverage beyond the sampled actors" and its bomb variant; bundle `kuluu-next-obdg.2`.

## 1. Method of this recount

Source: the 770 inventory groups, minus every group whose model index or fixture actor id appears in a `Monster family` row of `docs/parity-scorecard/world-render.json` (597 rows, 469 model ids, 278 actor ids).
Result: 303 groups have a row. 467 groups have none: 39 with a fixture actor and 428 without (the 428 has 270 unknown, 71 player-race, 34 object, 24 npc, 23 monster, 6 pet).
This count is a lower bound on pairing. It misses rows that name only a species or a truncated model list. A worker who finds a row for a listed group drops it and notes the row.
The old fixture-actor list (282 groups, 86 zones) is now fully covered by rows, except the 39 here. Zone-by-zone holds are no longer the cheapest route: `synmob` needs no zone travel.
Row status is not the aim. Sections 30 to 32 of the old sheet show that every sparse matched row with a body turned `different` on a dense 15 fps re-pair (white hit silhouette, `kuluu-next-w7r7.32`). Use the dense method for every run below.

## 2. Setup and per-group method (all tiers)

In every route below, `<Z>` is the open zone of the batch. Give each model in one restart batch a different zone from 270, 253, 217, 254, 218, 107, 100 (one seed holds one model per zone). Zone 270 is not for all models.

| Item | Value |
| --- | --- |
| Gate | `python3 scripts/host_capacity.py reserve --actor <actor> --pair`, then `python3 scripts/hub_push.py --sync` |
| Lease | `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-w7r7`. Stop on `held by` |
| Seed | `python3 scripts/synthetic_provider.py local N synmob --zone Z --model M --no-restart` once per model, each in its own open zone (one seed holds one model per zone). Use one of 270, 253, 217, 254, 218, 107, 100. Restart once, then relog both characters |
| Hold | `!zone Z`, kill old corpses, `!synmob`, NO_MOVE, `setUnkillable(true)`, `setPos` 10 yalms ahead (14 for tall bodies, zone 254), both windows at 15 fps |
| Per group | model+idle, approach, melee, damage, death and 16 s body removal. About 2 min per group. Whitescan every frame, eye check of every third hit frame, because small bodies pass the scan |
| Not scored | Signature skills. The `synmob` mob copies the Leech pool, so a scripted skill does not run. Use the natural spawn only where tier 1 lists one and the mob is attackable |
| Record | `docs/monster-family-<name>-paired-observations-<date>-<actor>.json` with the p153 identity block. `matched` only from a paired comparison |
| Release | `!synmob off`, stop clients by own PID, release the slot lock and the capacity reservation |

Known classes to tag instead of re-diagnosing: white hit silhouette `kuluu-next-w7r7.32`, body removal timing `kuluu-next-w7r7.12`, black quad `kuluu-next-w7r7.29`, effect-only models `kuluu-next-w7r7.41`, missing body (mimic class) `kuluu-next-w7r7.34`.
A body that neither client draws is scored `matched` for model, with the reason noted.

## 3. Tier 1: monster groups with a fixture actor and no row (12 groups, about 25 min plus seeding)

None has a spawn row a worker can use cheaply: the DAT actor is `scripted`. Use `synmob` first. The natural zone in the Fixture column is the fallback for a model check.
Animations: all five phases. Tier 1 order is cheapest first: seed all 12 in one restart (12 zones are not needed: pair the models that fit open zones first, 7 per restart).

| Group | Skeleton | Model (+variants) | Motion variants | Fixture actor | Route |
| --- | --- | --- | --- | --- | --- |
| 28 | toum | 50 (+29) | 2 | apollyon Pummelers 16933459 | `synmob --zone <Z> --model 50 (natural: apollyon Pummelers)` |
| 128 | bit | 314 (+6) | 3 | abyssea_altepa Surveyor 17670496 | `synmob --zone <Z> --model 314 (natural: abyssea_altepa Surveyor)` |
| 201 | demo | 698 (+20) | 10 | castle_zvahl_baileys Demon_Pawn 17436675 | `synmob --zone <Z> --model 698 (natural: castle_zvahl_baileys Demon_Pawn)` |
| 212 | demo | 745 (+6) | 3 | castle_zvahl_baileys Demon_General 17436845 | `synmob --zone <Z> --model 745 (natural: castle_zvahl_baileys Demon_General)` |
| 479 | h_qu | 2067 (+2) | 1 | dangruf_wadi Celaeno 17559871 | `synmob --zone <Z> --model 2067 (natural: dangruf_wadi Celaeno)` |
| 483 | bell | 2091 (+2) | 2 | aydeewa_subterrane Morta 17056187 | `synmob --zone <Z> --model 2091 (natural: aydeewa_subterrane Morta)` |
| 484 | whal | 2092 (+1) | 1 | bibiki_bay Bismarck 16793932 | `synmob --zone <Z> --model 2092 (natural: bibiki_bay Bismarck)` |
| 487 | kame | 2121 (+0) | 1 | crawlers_nest_s Brass_Quadav_past 17477679 | `synmob --zone <Z> --model 2121 (natural: crawlers_nest_s Brass_Quadav_past)` |
| 512 | cats | 2197 (+2) | 3 | ruhotz_silvermines Cait_Sith_Ceithir 17158294 | `synmob --zone <Z> --model 2197 (natural: ruhotz_silvermines Cait_Sith_Ceithir)` |
| 517 | demo | 2221 (+0) | 1 | castle_zvahl_baileys_s Woebringer_Demon 17342632 | `synmob --zone <Z> --model 2221 (natural: castle_zvahl_baileys_s Woebringer_Demon)` |
| 554 | atmo | 2325 (+0) | 1 | ruhotz_silvermines Atomos 17158295 | `synmob --zone <Z> --model 2325 (natural: ruhotz_silvermines Atomos)` |
| 581 | sinr | 2367 (+0) | 1 | abyssea_empyreal_paradox Shinryu 17821697 | `synmob --zone <Z> --model 2367 (natural: abyssea_empyreal_paradox Shinryu)` |

Notes: the three `demo` groups (698, 745, 2221) share one skeleton symbol; pair 698 first and the other two only add motion variants (10 and 3 and 1). The two `ruhotz_silvermines` groups (cait_sith 2197, atomos 2325) and shinryu 2367 are NMs. A `kuluu-next-w7r7.41` effect-only class is likely for atomos and shinryu.

## 4. Tier 2: classified monster groups without a fixture actor (23 groups, about 50 min)

Source: [classification](monster-family-nofixture-classification-survey-67d9-w47-20261206.json). All use `synmob` (no actor exists). One group per skeleton symbol first: gob_ 85, hell 365, mand 417, skel 573, naga 990, selh 995, tick 2283, slim 2431, maou 1427, trol 1705, odin 26, nagm 985, orth 2811. The rest are variants (second pass).

| Group | Skeleton | Model (+variants) | Motion variants | Fixture actor | Route |
| --- | --- | --- | --- | --- | --- |
| 18 | odin | 26 (+1) | 2 |  | `synmob --zone <Z> --model 26` |
| 54 | gob_ | 85 (+0) | 1 |  | `synmob --zone <Z> --model 85` |
| 147 | hell | 365 (+0) | 1 |  | `synmob --zone <Z> --model 365` |
| 166 | mand | 417 (+0) | 1 |  | `synmob --zone <Z> --model 417` |
| 191 | skel | 573 (+0) | 1 |  | `synmob --zone <Z> --model 573` |
| 192 | skel | 574 (+0) | 1 |  | `synmob --zone <Z> --model 574` |
| 193 | skel | 575 (+0) | 1 |  | `synmob --zone <Z> --model 575` |
| 261 | nagm | 985 (+1) | 2 |  | `synmob --zone <Z> --model 985` |
| 266 | naga | 990 (+0) | 1 |  | `synmob --zone <Z> --model 990` |
| 270 | selh | 995 (+1) | 2 |  | `synmob --zone <Z> --model 995` |
| 308 | selh | 1206 (+1) | 1 |  | `synmob --zone <Z> --model 1206` |
| 319 | gob_ | 1249 (+0) | 1 |  | `synmob --zone <Z> --model 1249` |
| 362 | maou | 1427 (+0) | 1 |  | `synmob --zone <Z> --model 1427` |
| 369 | selh | 1447 (+0) | 1 |  | `synmob --zone <Z> --model 1447` |
| 417 | trol | 1705 (+3) | 4 |  | `synmob --zone <Z> --model 1705` |
| 448 | odin | 1831 (+0) | 1 |  | `synmob --zone <Z> --model 1831` |
| 500 | maou | 2171 (+1) | 2 |  | `synmob --zone <Z> --model 2171` |
| 534 | tick | 2283 (+0) | 1 |  | `synmob --zone <Z> --model 2283` |
| 596 | slim | 2431 (+0) | 1 |  | `synmob --zone <Z> --model 2431` |
| 599 | slim | 2438 (+4) | 3 |  | `synmob --zone <Z> --model 2438` |
| 699 | tick | 2800 (+0) | 1 |  | `synmob --zone <Z> --model 2800` |
| 709 | orth | 2811 (+0) | 1 |  | `synmob --zone <Z> --model 2811` |
| 764 | selh | 3094 (+0) | 1 |  | `synmob --zone <Z> --model 3094` |

## 5. Tier 3: fixture groups that have a species row but no cited model (27 groups, zero run time first)

Static step first: open the row for the species in `world-render.json`, check the model it cites, and drop the group if it is the same skeleton. Only groups with no dense row go to a hold.
Likely already covered by species: west_ronfaure funguar 376, beetle 408, sheep 1357 and 2920; humes (Ealdnarche 776, Lilisette 2178, Lady_Lilith 2189, Lilith_Ascendant 2190); mithra 249; doomed 320; euvhi 526; orcish_warmachine 428; goblin_statue 1063; odin 1829; antica 1254; phuabo 1154.
Needs dense re-pair if its row is sparse: carbuncle 16 and 18 (avatar group rows are `different` and `matched` mixed), gigas 642, exoplates 777, orc_statue 1057, yagudo_statue 1061, hpemde 1151 (death differs, `kuluu-next-fk50.120`), rampart 1818, quadav_s 2116, elvaan 2181, marolith 2437.

| Group | Skeleton | Model (+variants) | Motion variants | Fixture actor | Route |
| --- | --- | --- | --- | --- | --- |
| 8 | car | 16 (+2) | 3 | abyssea_la_theine Akash 17318466 | `reconcile row; synmob dense re-pair if sparse` |
| 10 | ef | 18 (+1) | 1 | dynamis_buburimu Vanguards_Avatar 16941096 | `reconcile row; synmob dense re-pair if sparse` |
| 95 | mit | 249 (+3) | 4 | chamber_of_oracles Cha_Lebagta 17465415 | `reconcile row; synmob dense re-pair if sparse` |
| 131 | ogre | 320 (+0) | 1 | abyssea_attohwa Decayed_Flesh 17657883 | `reconcile row; synmob dense re-pair if sparse` |
| 151 | mico | 376 (+2) | 1 | west_ronfaure Forest_Funguar 17186901 | `reconcile row; synmob dense re-pair if sparse` |
| 161 | beet | 408 (+3) | 1 | west_ronfaure Scarab_Beetle 17186885 | `reconcile row; synmob dense re-pair if sparse` |
| 170 | owm | 428 (+0) | 1 | davoi Orcish_Firebelcher_D 17387582 | `reconcile row; synmob dense re-pair if sparse` |
| 185 | flow | 526 (+0) | 1 | altaieu Aweuvhi 16912811 | `reconcile row; synmob dense re-pair if sparse` |
| 199 | giga | 642 (+0) | 1 | abyssea_la_theine Hadal_Gigas 17318071 | `reconcile row; synmob dense re-pair if sparse` |
| 227 | eld2 | 776 (+0) | 1 | the_celestial_nexus Ealdnarche 17518596 | `reconcile row; synmob dense re-pair if sparse` |
| 228 | plat | 777 (+0) | 1 | the_celestial_nexus Exoplates 17518597 | `reconcile row; synmob dense re-pair if sparse` |
| 275 | orks | 1057 (+0) | 1 | dynamis_san_doria Overlords_Tombstone 17534977 | `reconcile row; synmob dense re-pair if sparse` |
| 279 | yags | 1061 (+0) | 1 | dynamis_windurst Tzee_Xicu_Idol 17543169 | `reconcile row; synmob dense re-pair if sparse` |
| 281 | gbst | 1063 (+0) | 1 | dynamis_jeuno Goblin_Golem 17547265 | `reconcile row; synmob dense re-pair if sparse` |
| 300 | hebi | 1151 (+0) | 1 | altaieu Ulhpemde 16912397 | `reconcile row; synmob dense re-pair if sparse` |
| 302 | ei | 1154 (+0) | 1 | altaieu Ulphuabo 16912401 | `reconcile row; synmob dense re-pair if sparse` |
| 320 | antm | 1254 (+26) | 4 | eastern_altepa_desert Antican_Auxiliarius 17244177 | `reconcile row; synmob dense re-pair if sparse` |
| 347 | buta | 1357 (+1) | 1 | west_ronfaure Bull_[Herd1] 17187333 | `reconcile row; synmob dense re-pair if sparse` |
| 443 | gate | 1818 (+0) | 1 | arrapago_remnants Archaic_Rampart 17080321 | `reconcile row; synmob dense re-pair if sparse` |
| 447 | odin | 1829 (+1) | 2 | bhaflau_thickets Dark_Rider 16990423 | `reconcile row; synmob dense re-pair if sparse` |
| 486 | kame | 2116 (+14) | 3 | beadeaux_s Ancient_Quadav_past 17154049 | `reconcile row; synmob dense re-pair if sparse` |
| 504 | h_to | 2178 (+5) | 3 | ruhotz_silvermines Lilisette 17158293 | `reconcile row; synmob dense re-pair if sparse` |
| 505 | e_bo | 2181 (+1) | 2 | batallia_downs_s Excenmille_S 17122048 | `reconcile row; synmob dense re-pair if sparse` |
| 508 | l_li | 2189 (+0) | 1 | walk_of_echoes Lady_Lilith 17523185 | `reconcile row; synmob dense re-pair if sparse` |
| 509 | lili | 2190 (+0) | 1 | walk_of_echoes Lilith_Ascendant 17523186 | `reconcile row; synmob dense re-pair if sparse` |
| 598 | ston | 2437 (+1) | 2 | aydeewa_subterrane Missabikong 17056364 | `reconcile row; synmob dense re-pair if sparse` |
| 744 | bigp | 2920 (+0) | 1 | west_ronfaure Calf_[Herd1] 17187337 | `reconcile row; synmob dense re-pair if sparse` |

## 6. Tier 4: 270 unknown groups in 176 skeleton symbols (about 9 h at one group per symbol, 2 min each)

The 67d9-w47 pass could not classify these from names. A synmob observation of the first model index decides the class: record whether the body is a monster, NPC, object or player-race, then pair it as a monster only if it is one.
Order: symbols with the most groups first, because one observation classifies all siblings by skeleton: toum 26, saku 10, komo 9, kaka 5, empt 5, gglo 5, atmo 4, h_ho 4, then every symbol with 2 or 3 groups, then singles. The full ordered list with the first model index and the `synmob` line for each group is in the JSON (tier 4).
Per symbol, run the first group only. If it draws a monster body, run each other group with a different motion variant count. Tag effect-only models `kuluu-next-w7r7.41`.
Zones: use 270 and 254 (tall bodies). One restart seeds up to 7 models.

## 7. Tier 5: pet, object, NPC and player-race groups (135 groups)

Classes: player-race 71, object 34, npc 24, pet 6.
These are not monster families. Pair one spot check per class (model+idle) to confirm the static class, then propose moving them to their own gaps (see census proposals). Do not run all 135.

## 8. Tier 6: model variants of groups that have a row (123 groups, 829 unrun model indices)

Groups where some but not all model indices have a row. The largest are gob_ 181 (44 of 46 unrun), tonb 306 (39 of 40), ork 197 (38), yagu 195 (37), skel 188 (32), kame 200 (32), elv_ 26 (31), ork 0 (30), mame 23 (26), saha 332 (25).
Most of these are NPC and player variants on a shared skeleton, so they are not all monsters. A group with one motion variant needs one run; the 46 groups with 2 motion variants need two. Per group: pair one unrun index per motion variant, then record the others as alias samples only after a paired trial of this feature's own content (the old section 1 rule).
Start with groups that are monster skeletons and have 1 to 2 motion variants: tren 155, moru 153, uzak 292, vaz 294, utur 296, kani 145 (crab family), joke 476.

## 9. Known partial rows with a stated reason (not new work)

- zdei 17960961 and black_waktza 17961415 (escha_ruaun): no attackable state. Both stay partial. A worker may retry with `synmob --model` on the zdei and Palila models; this gives a body to attack, but not the scripted behaviour.
- mimic 960 and 961: reference `entities` lists a Synmob beside the player but draws no body. Different on `kuluu-next-w7r7.34`.
- qiqirn 1736 and 1737, model variants 2833, 2556, 2557, 2551: unrun (section 32 of the old sheet).
- clionid 17670155: re-run was done in section 14 of the old sheet.

## 10. Order by setup cost

1. Tier 3 static check (no host, about 1 h).
2. Tier 1 and tier 2 together: 35 groups, one lease. Seed 7 models per restart, so 5 restarts. About 75 min of capture plus 5 restarts.
3. Tier 4 symbols with 2 or more groups first, then singles.
4. Tier 6 monster variants.
5. Tier 5 spot checks.

## 11. Close-out for the gaps

Both gaps stay `partial`. No `alias` state is allowed until a paired trial of a sibling shows a shared motion set. Rewrite the `state` text with the counts from section 1 after each hold, and keep every unrun group in the list.
