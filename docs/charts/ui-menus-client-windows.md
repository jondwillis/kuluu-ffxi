# Windows the client opens from its own code

Read from game 30261102_0 (`reference_function.py`, image base 0x10000000). No client ran for this chart.

Scenario: `Menu windows the client opens by resource name`.

## Question

Which menu windows does the client open by resource name, from which code, and which of them have no Kuluu window?

## Rule

- A window is a menu resource with an eight-letter name. The client keeps one table of 373 names and their handlers.
- The client opens a window by name through one function, and closes it by name through a second one.
- 293 functions call the open function. 244 functions call the close function.
- The image holds 443 menu names. The client opens 311 of them by a constant name.
- 88 more names are used otherwise: frames, fonts, language variants, and windows opened through a variable.
- The other 44 names have no direct code reference. They include item boxes and the party list, which the client opens through the table.

## Kuluu status

Each of the 311 names belongs to a client surface that Kuluu has, except the PlayOnline message windows and four names in the notes.
"Paired" means that an earlier paired trial found the window in both clients (`docs/static-alias-*.json`).
164 names have such a result. The result says that the window exists in both clients, not that each detail matches.
The other names were placed by reading: the surface has a Kuluu module, but this chart did not compare the rows of each window.

| Surface (names) | Paired in both clients | Placed by reading | Kuluu module in `kuluu-render-windows/src/hud/` |
| --- | --- | --- | --- |
| Main menu, Commands list, target window, confirm and count boxes (22) | targetwi alarm subwindo keypadus gift handover dead netbar netwait emote inspect moneyctr money | menuwind playermo ok query iuse mount level statcom2 sortyn | `menu.rs`, `world_commands.rs`, `command_menu.rs`, `target_panel.rs`, `yes_no_prompt.rs`, `digit_spinner.rs`, `network_status.rs`, `death_prompt.rs`, `emote_list.rs`, `check_view.rs`, `trade.rs` |
| Items, equipment and sorting (20) | itemctrl itemyinf itmstora wepsort armsort trade loot lnowin storage storage2 bankmenu | inventor itmsort2 itmsortw equip evitem evitem01 mnstorag bank mogcont | `item_screen.rs`, `item_detail.rs`, `equipment_screen.rs`, `trade.rs`, `treasure_window.rs`, `treasure_pool.rs`, `key_item_window.rs` |
| Magic, abilities, blue magic and automaton (21) | magselec abiselec abisortw casttime bluinven blusortw automato pupequip pupsibor statpup jobchang joblevel | magic mgcmenu mgcsortw ability abimenu bluehelp bluepoin bluequip bluesibo | `catalogue_menu.rs`, `blue_spell_editor.rs`, `automaton_equipment.rs`, `casting_time.rs`, `cast_bar.rs`, `status_panel.rs`, `trust_ascension_panel.rs` |
| Merit points, job points, Unity (10) | merit2 merit3 meritcat meritinf levmerit levmeri2 jbpcat masterle ut_menu | ut_point | `progression_panel.rs`, `unity_info.rs`, `status_panel.rs` |
| Macros and macro equipment sets (14) | macro mcr1edit mcr1pall mcr2edit mcr2pall mcrbedit mcres20 mcresed mcresmn mcrledit | mcrmenu mcrmogc mcrselec mcrselop | `macro_menu.rs`, `macro_editor.rs`, `macro_bar.rs`, `equip_set.rs` |
| Party, alliance and Level Sync (12) | partywin prty4 prty7 prty8 prtyjoin raid1 raid2 levelsyn ptw0 | prty1 prty2 prty3 | `party_frame.rs`, `party_menu.rs`, `party_member_list.rs` |
| Linkshell, search, profile, friends list, mute lists (41) | link1 link2 link7 link8 link10 link11 link12 link13 lscswin comgenre sccomite sccomls sccompar scmlev scoption scsibori searchle searchna searchra arealist persona profile olstat flistmai blkmain commenu | link3 link4 link6 link9 charlnk comment scchar scname scresult searchjo searchma friend blklist social socialme | `link_menu.rs`, `linkshell.rs`, `player_search.rs`, `search_criteria.rs`, `search_comment.rs`, `friend_list.rs`, `blacklist.rs`, `status_panel.rs`, `currencies.rs` |
| Log, chat line and held speaker lines (9) | fulllog chatctrl gmtell feppalle | inline cfilter spoolmsg splmsg2 fep | `chat_panel.rs`, `log_view.rs`, `chat_input.rs`, `chat_log_settings.rs`, `speaker_panel.rs`, `gm_tell.rs`, `phrase_picker.rs` |
| Event message, countdown and hold windows (6) | - | rem4line rem4li2 passinpu eventtim cnttime holdtime | `dialog.rs`, `event_query.rs`, `event_input_bar.rs`, `event_timer.rs`, `combat_readout.rs` |
| Map, wide scan, region maps, conquest (22) | mapscan mapv2 conquer1 conq3pts conq6sta nation1 nation2 nation3 beseige1 imperial allied campresu colopoin colorank coloresu | map0 mapframe maplist mapv3 scanlist region cnqframe | `map_screen.rs`, `compass.rs`, `widescan_tracking.rs`, `region_maps.rs`, `region_map_markers.rs`, `conquest_map.rs` |
| Missions, quests, Help Desk, primers (11) | faqmain | miss00 missionm quest00 quest01 guide00 guide01 faqsub fp_cat fp_cat2 fp_info | `quest_journal.rs`, `help_desk.rs`, `help_desk_list.rs`, `help_desk_page.rs`, `vanabout_list.rs`, `vanabout_detail.rs` |
| Shops, bazaar, auction, delivery (22) | shopmain auc3 auc4 aucammo aucarmor aucfood auchisto aucitem auclist aucmagic aucmater aucmeals aucweapo delivery post2 | shop bazaar auc2 post1 fe_equip fe_inven fe_main | `shop.rs`, `bazaar_view.rs`, `own_bazaar.rs`, `auction.rs`, `delivery.rs`, `exchange_panes.rs` |
| Synthesis, fishing ranking, racing, Maze Monger (9) | tskill2 | cmbmenu cmbhwin cmbhlst tskill1 ranking racecard prvdungp prvdunsi | `synthesis.rs`, `fish_ranking.rs`, `chocobet.rs`, `maze_monger.rs` |
| Mog House (9) | mogdoor roomlist plnt6 | myroom mogext mogpost rmlo1 rmlo2 rmlo4 | `mog_house_menu.rs`, `mog_layout_list.rs`, `event_item_card.rs` |
| Config and the software keyboard (31) | conf11s textcol2 textcol3 keylayou keyselec keypad2 keypad3 acoption | config configwi conf1 conf11l conf11m conf12wi conf13wi conf2win conf3win conf4 conf5m conf5w1 conf5w2 conf5win conf6win conf7 conftxtc confyn textcol1 fxfilter k1assign k2assign keypad | `config_page`, `config_submenu`, `software_keyboard` |
| Monstrosity (11) | mp_abisc mp_cstm mp_invnt mp_kncst mp_mnabi mp_mncst mp_mnnm mp_mntp2 mp_pmode | mp_dead mp_stat | `monster_list.rs`, `monster_grid.rs`, `monster_sidebar.rs`, `monster_filter.rs`, `world_commands.rs` |
| Title, lobby and character creation (32) | loby1win lobyhelp titlehan chswin chmkserv chmktown race1 race2 race3 race4 race5 race6 race7 race8 ptc9dele ptcbgwin | loby2win lobycwin worldsel dbnamese chfwin chmkface chmkhair chmkjobs chmkname chmkpass chmkrace chmksize ptc6yesn ptc7vup ptc8lice hnbackwi | launcher views (kuluu/src/view_native) |
| PlayOnline messages (5) | mes2frnd msglist | flmes mes1rcv msgline | None. Out of scope (kuluu-next-7m8.27) |
| No Kuluu window needed (4) | - | album trddummy stringdl chdummy | None. See the notes |

Notes on the four names without a Kuluu window:

- `album`: only the handler of the window `oplev` opens it, and no code names `oplev`. `docs/census/packet-handlers.json` also calls it unreachable.
- `trddummy`: no code and no table refers to the function that opens it.
- `stringdl`: the client opens it together with `money` and `delivery`. The delivery box rows on the scorecard are matched without it.
- `chdummy`: an empty window of the game modes and of character creation. It holds the focus while no other window does.

The scorecard has `missing` rows for two window features only. Both are PlayOnline work under kuluu-next-7m8.27.

## Where it was read

- 0x1015f920 opens by name. 0x1015fee0 closes by name.
- 0x10373320 is the table: 373 entries of 44 bytes, with the name, the handler global at +0x20, and flags at +0x24.
- 351 handlers are distinct. Only `hnbackwi` has none.
- 0x101ec260 opens `album`. Its only reference is the function table of `oplev`.
- 0x101e1f10 opens `trddummy`. 0x101303f0 opens `money`, `delivery` and `stringdl`.

## Names not opened by a constant name

Used otherwise: actionm1 auc1 beseige2 btlskill camparea campsan chocobor compass compassd compassf comwin comwinde comwinfr comyn contents dmgnum frames framesde framesfr framesus guildsho hn1blank hn1exist hn2blank hn2exist hn3blank hn3exist hncansel hnhead hnnaming hnwarnin hnyesno hpcol installp installu iteminfo itemxinf jobcsel jobcselu key1top key1topu key2top keytops3 link5 lobbyps2 lobbywin logwin2 logwindo lootope magico2w magiconw mcr1edlo mcr1long mcr2edlo mcr2long mcralpha merityn mgcskill ncol netmeter numctrl plnt1 plnt2 plnt3 plnt4 plnt5 pname prty5 prty5de prty5fr prty5us ptc10che ptc1prog ptc2warn ptc3bar1 ptc4bar2 resyn resynde resynfr resynus roommenu sc_item sc_item_ scroll shopbuy shopsell trdskill windowps.

No direct reference: actiom10 actionm2 actionm3 actionm4 actionm5 actionm6 actionm7 actionm8 actionm9 buff conf1win gaugewin helpwind item10in item11in item12in item4inf item5inf item6inf item7inf item8inf item9inf itemx10i itemx11i itemx12i itemx4in itemx5in itemx6in itemx7in itemx8in itemx9in merit1 merit2ca netstat oplev ptw1 ptw2 ptw3 ptw4 ptw5 ptw6 rmpost statcom titlewin.

## Unknowns

- Which windows the client opens through a variable name, and from where.
- Whether each window placed by reading has the same rows as its Kuluu module.
- What `stringdl` draws.
