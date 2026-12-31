# Charted gaps and the check that scores each one (implement-2d89-w340)

Scope: 226 gaps whose state starts with `charted` or `open` on implement-2d89-s87 and that stage 82 had not settled
(36 were settled there). Scripts are in `build/implement-2d89/checks/`; lists are in `build/implement-2d89-w231/`.
Counts: no script possible 10, peer 2, open 19, covered 190, new 5. `open` means a script could decide it and none is written.

`covered` is a match of script header to scenario. No script was run for this table.
A list of `none` means that no pending list (r31 to r40) runs the script. Run it with its own launch.

New scripts, in `r37_new.txt`, first stage 87: g594 (snd launch), g595 (inject slot, --timing), g596 (snd launch).

| Family | Scenario | Owner Bead | Script | List | Result |
|---|---|---|---|---|---|
| movement | Terrain correction failure when a held run enters a wedge the contact solver cannot resolve: whether the player stops, rolls back or passes through | 0cy.30 | - | - | no script possible: no wedge spot is known |
| movement | Held run under a low and uneven frame rate on open ground and along one wall: distance per second, per-update step length and end point against the same run at the normal rate | 0cy.30.2 | g194_lowrate.py | none (own launch or old list) | covered |
| world-render | Actor motion for models whose motion files take the file-specific translation rewrite: pose per frame against an unaffected control | 16kj | 16kj.sh | none (own launch or old list) | covered: Water Spirit dome missing (fk50.230) |
| communication | /lsmes date line hour while the current date is in daylight time | 1yjl.83 | - | - | no script possible: reference host has one UTC offset |
| session | A server sub-packet numbered at or below the last accepted datagram | 23ikd | - | - | no script possible: server never repeats a sub-packet number |
| chat | Japanese IME composed text in the chat line: sent bytes and logs | 7m8.45 | - | - | no script possible: reference host stubs the IME calls |
| delivery | Delivery recipient lookup with two quick entries and with a missing reply: request order, text shown and timeout | 8k3 | b87_delivery.py slow | r38_leftover | covered: steps by hand; never ran. g270 pairs only refused names |
| session | Map login against a server with no pending session yet: 0x00A send count, interval and the screen shown | b6ax | g388_maplogin.sh | none (own launch or old list) | covered |
| effects | Routine colour stage 0xA1 (file 61548 clor): the target's first black dip and the jump to the final colour when the fade is cut | dwfc.15.2 | b87_clor.py | none (own launch or old list) | covered: needs an Elvaan male reference character |
| npc | Event opcode 0xB4 cases 2 and 3 show a name and a gauge in the target window | dwfc.3.27 | g392_targetgauge.py | r34_live | covered |
| npc | Event opcode 0x9D case 0x0C registers an operand table with a bound | dwfc.3.27 | g393_boundtable.py | r34_live | covered |
| npc | Event opcodes 0xAB cases 0x19 to 0x1C and 0xAE cases 7 and 8 hold or name the light area of an actor | dwfc.3.27 | g394_lightarea.py | r34_live | covered |
| npc | Event opcode 0xAB case 0x12 runs the fishing sequence of the own player in an event | dwfc.3.27 | g599_eventfish.py | r37_new | new: zone 48 event 5 |
| npc | Event opcode 0xB7 case 2 gives a script the server ids of party members | dwfc.3.27 | - | - | open: the only witness is overlay file 1003 (events 10, 11) |
| npc | Event opcodes 0x61 and 0xAB cases 7 and 8 control the footstep effects of an event actor | dwfc.3.30 | g339_eventsteps.py | r31_step | covered |
| npc | Event opcode 0xB6 single look words change one equipment slot of an event actor | dwfc.3.32 | g330_lookword.py, g593_lookevent.py | r31_live | covered |
| npc | Event opcode 0xCC case 0x20 opens a window during an event | dwfc.3.34 | g353_modelstages.py | r33_live, r36_regress | covered |
| npc | Event opcode 0x7A cases 2 and 3: a helper actor takes over the player and walks the player | dwfc.3.37 | g337_borrow.py | r31_live | covered |
| npc | event opcode 0xB6 case 0x11 gives a furnishing prop another model | dwfc.3.40 | g340_furnishing.py | r31_live | covered |
| combat | The result word before a battle result ("Resist!", "Immunobreak!", "Cover!") prints from the action result bits | dwfc.3.43 | g347_textwords.py | r32_live | covered |
| chat | Log lines of mode 15 (event narration of an act) and modes 13, 14, 124, 151 and 214 draw in their row colour | dwfc.3.44 | g344_logrows.py | r32_live | covered |
| combat | A battle line about a monster with a plural name takes the plural verb | dwfc.3.45 | g347_textwords.py | r32_live | covered |
| trust | The line for a learned Trust names the Trust | dwfc.3.46 | g347_textwords.py | r32_live | covered |
| npc | A line that names a party member by number (synergy furnace in use) prints the name | dwfc.3.47 | g347_textwords.py | r32_live | covered |
| chat | Accented letters of installed dialogue (e acute, n tilde, c cedilla) draw as letters | dwfc.3.48 | g347_textwords.py | r32_live | covered |
| npc | The mentor help lines show the three mentor marker flags | dwfc.3.49 | g352_textcodes.py | r32_live | covered |
| content | Pankration lines print the monster name, family and feral skill | dwfc.3.50 | g352_textcodes.py | r32_live | covered |
| items | An event or obtain line with a count of one prints the article, not the digit 1 | dwfc.3.51 | g347_textwords.py | r32_live | covered |
| combat | Basic messages with a key item, special reward or bonus condition tag print the installed text | dwfc.3.52 | g352_textcodes.py | r32_live | covered |
| content | The registration number of zone 267 prints with four digits | dwfc.3.53 | g352_textcodes.py | r32_live | covered |
| events | An event line whose code has a zero operand still waits for the confirm key | dwfc.3.54 | g352_textcodes.py | r32_live | covered |
| mog-house | The Moogle plays its motion with a Mog House line | dwfc.3.55 | g352_textcodes.py | r32_live | covered |
| chat | The catalyst name in the zone 246 synthesis lines has the item colour | dwfc.3.56 | g352_textcodes.py | r32_live | covered |
| mog-house | The Moogle speaks the Delivery Box and remaining Mog House lines | dwfc.3.57 | g381_mooglelines.py | r34_live, r36_regress | covered |
| mog-house | Gardening: a safe without a placed flowerpot prints the Moogle line and returns to the Mog Menu | dwfc.3.57 | g381_mooglelines.py | r34_live, r36_regress | covered |
| items | The page key of the item card is every Open Main Menu key: Ctrl or Alt with -, bare - at the Compact sizes, a reassigned key | dwfc.3.58 | g379_pagekey.py | r34_live | covered |
| npc | Event opcode 0x4E on an actor that takes no part in the event: it hides and shows nothing | dwfc.3.58 | g377_hidetarget.py | r34_live | covered |
| npc | Event actor or door far from the player: the draw range counts from the view camera, and only opcode 0x94 lifts it | dwfc.3.58 | g378_farpart.py | r34_live | covered |
| npc | Actors fade in again when an event ends with opcode 0xAB case 0x11 (the models are rebuilt) | dwfc.3.58 | g379_release.py | r34_live | covered |
| npc | Event opcode 0xB6 cases 0x14 and 0x15: the Mog Garden Flotsam can be selected only while its marker effect plays | dwfc.3.58 | g598_flotsam.py | r37_new | new: g377 covers opcode 0x4E only |
| npc | Event opcode 0xB6 case 0x0C gives an actor a model with an init routine | dwfc.3.58 | g379_release.py | r34_live | covered |
| world-render | Footstep Effects: footmarks and ground dust of walking NPCs and monsters | dwfc.3.58 | g379_npcmarks.py | r34_live | covered |
| mog-house | Layout: the Moogle refuses an eleventh flowerpot and a ninth mannequin | dwfc.3.59 | g391_layoutlimit.py | r34_live, r36_regress | covered |
| audio | Zone-in music override to track 70 and the zone 724 track selector | dwfc.33.3 | g575_monstrosity_music.py | r36_snd | covered |
| audio | Orchestrion and Spinet playback of a track the install lacks: what plays and what is logged | dwfc.33.3 | g576_missing_track.py | r36_snd | covered |
| effects | Routine colour stage clor on a monster caster under strong scene ambient (outdoor day): body colour during the 0.8 s stage | dwfc.33.3 | g577_clor_outdoor.py | r36_live | covered |
| world-render | one caster casts the same effect on two targets while the first still runs (0x1E/0x2D stage selection) | dwfc.33.3 | g597_twotargets.py | r37_new | new: mob skill animation 1486, generator ln00, ends 1.93 s after it starts |
| config | Config > Log and Font Colors > Chat: NPC conversations, Messages and trust speech lines follow their row's window and colour | dwfc.35 | g344_logrows.py | r32_live | covered |
| config | /layoutctrl type1 and type2: reply line and the arrows of a carried furnishing | dwfc.36 | g345_layoutctrl.py | r32_live | covered |
| config | PC Armor Display Static draws another player in the fixed armour set at the next look | dwfc.37 | g343_armorstatic.py | r32_live | covered |
| config | /emotetrust effect | dwfc.38 | - | - | open: needs an injected s2c 0x05A with trust ids |
| combat | Light Shot with the same race in both clients: time the gun shrinks out and the empty-hands gap | dwfc.4.40 | g241_lightshot.py | none (own launch or old list) | covered: same body in both windows, but the shooter is engaged |
| effects | Weapon trace: a weapon skill or dance draws a coloured streak behind the blade (routine stage 0x2C) | dwfc.4.54 | g342_bladetrace.py | r32_live | covered |
| effects | Particle spin and texture scroll whose rate follows a life track (creation 0x74 to 0x78, updates 0x54 to 0x58) | dwfc.4.55 | g346_lifetracks.py | r32_live | covered |
| effects | Effect mesh highlight that rolls over the surface with a life track (creation 0x59 to 0x5F, updates 0x35 to 0x3B) | dwfc.4.56 | g346_lifetracks.py | r32_live | covered |
| effects | Spawn ring that grows, moves or circles during the generator life (generator section 1, commands 0x05 to 0x10) | dwfc.4.57 | g346_lifetracks.py | r32_live | covered |
| world-render | Lamp and fire glow dims when scenery or a body covers its centre (particle update 0x53) | dwfc.4.58 | g349_occlusion.py | r32_live | covered |
| effects | Dust, foot marks and splash parts take the light of the area where their actor stands (creation 0x8F) | dwfc.4.59 | g349_occlusion.py | r32_live | covered |
| world-render | Birds and rolling parts turn with their movement (creation 0x87, update 0x64) | dwfc.4.60 | g349_occlusion.py | r32_live | covered |
| audio | Zone and event sounds with a rail position, a changed height rule or no far cut-off (creation 0x6B, 0x92, 0x9E, 0x8A) | dwfc.4.61 | g348_routinesounds.py | r32_snd | covered |
| effects | Beam or chain between two actors starts and ends at offset points (creation 0x7B) | dwfc.4.62 | g349_occlusion.py | r32_live | covered |
| world-render | Comet and cloud parts turn with the Vana'diel time of day (creation 0x8B to 0x8D and 0x83) | dwfc.4.63 | g355_attachframes.py | r33_live | covered |
| effects | Screen distortion whose strength follows a life track (creation 0x39, update 0x24) | dwfc.4.64 | g355_attachframes.py | r33_live | covered |
| audio | Cutscene routine ends a camera route by name (routine stage 0xB0) | dwfc.4.65 | g348_routinesounds.py | r32_snd | covered |
| audio | Cutscene routine starts and stops a sound held in a slot (routine stages 0x8A and 0x8B) | dwfc.4.66 | g348_routinesounds.py | r32_snd | covered |
| effects | Monster body effects stay off when a routine turns auto-run off (routine stage 0x9A) | dwfc.4.67 | g353_modelstages.py | r33_live, r36_regress | covered |
| targeting | Marker height, camera point and size of large monsters set by their init routine (stages 0x9E, 0xAD, 0xB4, 0x99) | dwfc.4.68 | g353_modelstages.py | r33_live, r36_regress | covered |
| npc | Trust with a body mode set by its own init routine (routine stages 0xB7 and 0xB8) | dwfc.4.69 | g353_modelstages.py | r33_live, r36_regress | covered |
| effects | Body pitch, mount hit push and other rare actor stages of a routine (stages 0x48, 0x49, 0x6E, 0x7F, 0xBC, 0xB6, 0xAC) | dwfc.4.70 | g353_modelstages.py | r33_live, r36_regress | covered |
| effects | Particle draw order by actor size, velocity tracks and shared point lists (creation 0x72 factor, 0x50, 0x51, 0x94, 0x89) | dwfc.4.71 | g370_childtracks.py | r33_live | covered |
| effects | Attach frames of modes 11, 12, 16, 19, 21 and 26 (joint bearing, tail line, damage digits, ship sky, look target) | dwfc.4.73 | g355_attachframes.py | r33_live | covered |
| effects | Body that bends the picture behind it (routine stages 0x48 and 0x49) | dwfc.4.74 | g375_popglass.py | r33_live | covered |
| transport | Departure push of a mount other than a chocobo, and of cdam (routine stage 0x6E) | dwfc.4.75 | g373_mountleave.py | r33_live | covered |
| camera | Camera height point of a body that its init routine sets (routine stage 0xAD) | dwfc.4.76 | g374_lockheight.py | r33_live | covered |
| camera | Free camera look height of the own body in a costume that sets its own point (routine stage 0xBD) | dwfc.4.76 | g374_lockheight.py | r33_live | covered |
| camera | Lock-on aim height at a sliding or large monster: 0.8 of its head point | dwfc.4.76 | g374_lockheight.py | r33_live | covered |
| camera | Lock-on aim height of a Tarutaru player: 0.8 of the height that other races aim at | dwfc.4.76 | g374_lockheight.py | r33_live | covered |
| combat | Hand weapons shown at rest after an event motion (routine stage 0xB6) | dwfc.4.77 | - | - | open: needs a witness event for stage 0xB6 |
| effects | Elements with their own frame follow a moving actor (generator header bit 0x200) | dwfc.4.78 | g371_followtilt.py | r33_live | covered |
| effects | Tilt of an airship along a climbing or falling path (stage 0x27 flag 2) | dwfc.4.79 | g371_followtilt.py | r33_live | covered |
| combat | Time from the knock-down to the stand-up clip by knockback level (stage 0x5E timer) | dwfc.4.80 | g380_standup.py | r34_live | covered |
| combat | Knock-back shove, actor turn and rotation-drive durations at a low frame rate | dwfc.5.42 | g383_lowfps_turnknock.py | r35_live | covered |
| effects | Particle element ages and afterimage length at a low frame rate | dwfc.5.42 | g384_lowfps_effects.py | r35_live | covered |
| world-render | Mount departure and cutscene program durations at a low frame rate | dwfc.5.42 | g384_lowfps_effects.py | r35_live | covered |
| world-render | Dangruf Wadi eruption kan1, kan2, kan3 started on the blank geyser NPCs by the actor form of s2c 0x039 | dwfc.5.6.2 | g205_geyser.py | none (own launch or old list) | covered |
| world-render | Routine length while the frame rate is not a whole step (bee death at 25 FPS) | dwfc.5.65 | - | - | open: needs a 25 FPS launch of both clients |
| quests-roe | Unity Ranking Info and Records of Eminence: data requests when the window opens (c2s 0x116, 0x117) | dwfc.6.10 | g428_unity_requests.py | r35b_req | covered |
| menus-level-2 | Weapon Skills list with no entry: command data request (c2s 0x01C) | dwfc.6.11 | g426_ability_list.py, g427_actor_resend.py | r35b_req | covered |
| equipment | Equipment set editor: server check of a chosen item (c2s 0x052, s2c 0x116) | dwfc.6.12 | g451_equipset_check.py | r35b_bytes | covered |
| communication | Search > Edit Comment: genres other than Exp. Party and Seek Party (c2s 0x0E0) | dwfc.6.13 | g430_comment_types.py | r35b_req | covered |
| chat | Command refusals that name the open screen: chat log view, player trade, delivery box, moogle away | dwfc.6.15 | g432_macro_over_screens.py to g436_delivery_logout.py | r35b_mac | covered |
| ui-menus | Client-side refusals of the auction, shop, automaton and equipment menus and of spells and abilities | dwfc.6.16 | g437_spell_rows.py, g438, g444 to g449 | r35b_live | covered |
| ui-menus | Client-side notices and confirm boxes: macro set paste and delete, GMTELL, Help Desk search | dwfc.6.17 | g471_macro_set_options.py | r35b_live | covered: macro sets only; GMTELL and Help Desk search are not driven |
| audio | Menu confirm that keeps the level plays sound 2, and a confirm on a dim row plays sound 4 | dwfc.6.18 | g422_confirmcloses.py, g423_rowcues.py | r34_snd, r35b_snd, r36_regress_other | covered |
| audio | Active-window key plays sound 13 when the focus goes to another pane | dwfc.6.19 | g424_panecues.py | r35b_snd, r36_regress_other | covered |
| audio | Refused chat command plays 2, refused point row plays 4, cancel in an event with no message window plays 3, and the Layout view plays 1, 2 and 3 | dwfc.6.20 | g425_refusecues.py, g418, g419 | r35b_snd, r36_regress_other | covered |
| items | Drop of a Rare, Ex, augmented or linkshell item: second question | dwfc.6.22 | g470_drop_twice.py | r35b_bytes | covered |
| bazaar | Purchase window tax note and the pending invitation question | dwfc.6.23 | g472_bazaar_tax.py, g473, g474 | r35b_live | covered |
| map | Wide Scan opened again before the server ended the last list: c2s 0x0F6 in place of 0x0F4; Cancel on the list sends nothing | dwfc.6.24 | g482_widescan_repeat.py | r35b_bytes, r36_regress_other | covered |
| party | /vote for a poll whose proposer is on the blacklist: no vote, the command error | dwfc.6.24 | g481_repeat_typed.py | r35b_bytes | covered |
| session | Client requests of one id within 1 s: which the client refuses | dwfc.6.24 | g480_repeat_wave.py, g481_repeat_typed.py | r35b_bytes | covered |
| equipment | Equipment set editor: the piece-first order and the refusal sound | dwfc.6.25 | g483_equipset_order.py, g484 | r35b_bytes, r36_regress_other | covered |
| equipment | Set menu Style Lock inside 9 s of the last lock change: the reference holds it, Kuluu sends it | dwfc.6.29 | g495_set_menu_wait.py | r35b_bytes | covered |
| equipment | Style lock taken off by a job change (c2s 0x053), and sent again when the Mog House menu opens | dwfc.6.29 | g496_job_lock_off.py | r35b_bytes, r36_regress_other | covered |
| slash-commands | Emote List pick refused inside 1 s: the command error without the echo of the line | dwfc.6.29 | g497_emote_list_repeat.py | r35b_bytes, r36_regress_other | covered |
| slash-commands | /seacomup with a genre and a number: comment type of c2s 0x0E0 and the refused words | dwfc.6.29 | g498_seacomup_words.py | r35b_bytes | covered |
| zone | c2s 0x05E at an ordinary zone line: body bytes after the line id | dwfc.6.29 | g499_zone_line_bytes.py | r35b_bytes | covered |
| audio | Second sound of a refused Equipment grid confirm, and sounds of the grids that report no row | dwfc.6.30 | g456_dim_items_row.py to g459_own_price.py | r35b_snd, r36_regress_other | covered |
| mog-house | Change Jobs: a choice of the present main or support job plays the error sound and sends nothing | dwfc.6.31 | g500_job_request.py, g501 | r36_bytes | covered |
| mog-house | Change Jobs: c2s 0x100 leaves with the choice, in the datagram of the style lock release, and not after the effect | dwfc.6.31 | g500_job_request.py, g501 | r36_bytes | covered |
| mog-house | Change Jobs: the job change effect plays for a support job and at a Nomad Moogle | dwfc.6.31 | g500_job_request.py, g501 | r36_bytes | covered |
| communication | Emote List and its deeper lists open on the row where each last stood | dwfc.6.32 | g506_emote_list_row.py | r36_live | covered |
| equipment | Equipment set editor: the piece-first list keeps the row and page where it last stood | dwfc.6.32 | g507_equipset_list_row.py | r36_bytes | covered |
| map | Wide Scan Track refused inside 1 s: error sound, the action menu closes and the map stays open | dwfc.6.32 | g505_mount_synth_mog.py | r36_live | covered |
| slash-commands | Typed /mount during a synthesis and inside a Mog House: errors 78 and 68 before the name is read | dwfc.6.32 | g505_mount_synth_mog.py | r36_live | covered |
| audio | Error sound of /layout and /remodel while the Mog House is open, and of the second Commands page storage row | dwfc.6.33 | g510_open_house_words.py, g511 | r36_snd | covered |
| mog-house | Mannequin Equip grid and item list: dim cells, Unequip All with nothing worn, dim items, and the sound of each confirm | dwfc.6.33 | g510_open_house_words.py, g511 | r36_snd | covered |
| slash-commands | /layout, /remodel and /garden in a Mog House: order of the refusals, their lines, and the style list that /remodel opens | dwfc.6.33 | g510_open_house_words.py, g511 | r36_snd | covered |
| mog-house | Moogle menu rows, house commands and storage windows are refused for 3 s after a job choice | dwfc.6.35 | g502_job_hold.py | r36_bytes | covered |
| content | Monstrosity species list: the species worn now refuses with sound 4 and the list stays | dwfc.6.36 | g527_worn_species.py | r36_snd | covered |
| equipment | Equipment set editor: row of the cursor when a slot list opens a second time | dwfc.6.36 | g517_slot_list_line.py | r36_live | covered |
| equipment | Equipment set editor: a slot list opens on the container of the piece in the slot | dwfc.6.36 | g517_slot_list_line.py | r36_live | covered |
| equipment | Equipment window: the window key goes between the grid and the item list, and a held item walks its own slots | dwfc.6.36 | g515_equip_window_key.py | r36_snd | covered |
| equipment | Equipment lists: an item above the player's superior level is dim and refuses with sound 4 | dwfc.6.36 | g525_superior_level.py | r36_snd | covered |
| equipment | Equipment window: a list that Enter on a slot opens starts at the top of its page and keeps the cursor line | dwfc.6.36 | g517_slot_list_line.py | r36_live | covered |
| jobs | Blue Magic Set Spells: Remove All with nothing set asks its question and sends the change | dwfc.6.36 | g526_blue_remove_all.py | r36_bytes | covered |
| macros | Edit Macros: a cancelled Options box plays 3 and 13 | dwfc.6.36 | g516_pane_and_options_13.py | r36_snd | covered |
| mog-house | Storage windows: Left and Right to the other pane play sound 13 | dwfc.6.36 | g516_pane_and_options_13.py | r36_snd | covered |
| audio | Synthesis window: sounds of the grid, the material list, the count control and a refused OK | dwfc.6.37 | g523_synthesis_cues.py | r36_snd | covered |
| audio | Filter box of an event list: move, confirm and cancel sounds | dwfc.6.37 | - | - | open: event filter box sounds: no script |
| jobs | Blue Magic Set Spells: the window key goes between the slot list and the spell list | dwfc.6.37 | g524_blue_window_key.py | r36_snd | covered |
| mog-house | Mannequin Equip: the item taken from the list first and then its slot | dwfc.6.37 | g520_mannequin_two_orders.py | r36_snd | covered |
| mog-house | Remodel style list: sound of No changes | dwfc.6.37 | g521_remodel_no_changes.py | r36_snd | covered |
| slash-commands | /layout over the Emote List or the Mount list, and /layout, /remodel and /garden with an argument | dwfc.6.37 | g522_house_words.py | r36_live | covered |
| audio | Synthesis OK while a request still waits prints Errors 100 and plays 2 and 4 | dwfc.6.38 | - | - | open: no script reaches Errors 100 (dwfc.6.38 notes) |
| ui-menus | Automaton equipment: the window key goes between the slots and the list, and a part is picked before its slot | dwfc.6.38 | g550_automaton_window_key.py | r36_snd | covered |
| ui-menus | Faculties: the window key goes between the instinct grid and the list, and an instinct is picked before its slot | dwfc.6.38 | g551_instinct_window_key.py | r36_snd | covered |
| ui-menus | Mount list: the window key goes to the Manual box and back, and Manual reorders the mounts | dwfc.6.38 | g552_mount_window_key.py | r36_snd | covered |
| ui-menus | Synthesis History: the window key goes to the Options box, Favorite marks a recipe, and the list holds ten | dwfc.6.38 | g538_history_options.py | r36_snd | covered: the ten-row limit is not reached |
| ui-menus | Player trade: the cursor goes between the own offer and the partner's offer | dwfc.6.38 | g539_player_trade_panes.py | r36_snd | covered |
| ui-menus | Treasure Pool: the window key goes to the Option box, and Done passes on every undecided item | dwfc.6.38 | g540_pool_done.py | r36_snd | covered |
| ui-menus | Search area list: the window key swaps the region rows for the zones of every region | dwfc.6.39 | g542_search_area_window_key.py | r36_snd | covered |
| ui-menus | Character selection: the window key goes to the Load and Save box and back, and an empty place plays 4 | dwfc.6.39 | g543_charselect.sh | r36_regress_other | covered |
| ui-menus | Synthesis History: the recipes and marks are saved for the character | dwfc.6.40 | g541_history_saved.sh | r36_regress_other | covered |
| ui-menus | Zone list of an event: the window key swaps regions and zones, and the Belligerency list has no region rows | dwfc.6.41 | g544_event_zone_list_window_key.py | r36_snd | covered |
| ui-menus | Search area list: Current Region is listed only when the region has more than one zone | dwfc.6.41 | g545_current_region_row.py | r36_snd | covered |
| ui-menus | Character selection: a pointer press on Load or Save, and the menu sounds of the File Slot window | dwfc.6.41 | g546_charselect.sh | r36_regress_other | covered |
| auction | Auction House closed while a bid line is held: the line prints at once | dwfc.6.42 | g548_bid_close.py | r36_regress_other | covered |
| slash-commands | /layout, /remodel and /garden before the own house record arrives | dwfc.6.42 | g547_house_record.py | r36_snd | covered: refusal itself only in unit tests |
| ui-menus | Player trade: arrows in the own offer after OK | dwfc.6.42 | g549_trade_locked_arrows.py | r36_snd | covered |
| ui-menus | Search, Monstrosity: the list draws the zones under the scope rows, and Current Region only for a region of more than one zone | dwfc.6.44 | g561_monstrosity_zone_list.py | r36_snd | covered |
| ui-menus | Zone list of an event: move, confirm and cancel sounds | dwfc.6.44 | g560_event_zone_list_sounds.py | r36_snd | covered |
| auction | Keys in the Auction House windows while a bid waits for its line | dwfc.6.45 | g562_bid_keys.py | r36_regress_other | covered |
| auction | The bid question after error 110 refuses a second bid | dwfc.6.45 | g562_bid_keys.py | r36_regress_other | covered |
| slash-commands | /mailbox, /deliverybox and /sendpost before the own house record arrives | dwfc.6.45 | g596_storage_words_record.py | r37_new | new: accepted side only; refusal in unit tests |
| slash-commands | /bank, /bank2, /storage and /locker before the own house record arrives | dwfc.6.45 | g596_storage_words_record.py | r37_new | new: accepted side only; refusal in unit tests |
| slash-commands | The Mog House exit list before the own house record arrives | dwfc.6.45 | - | - | open: Mog House exit list: no script |
| ui-menus | Player trade: the pointer over the own offer after OK | dwfc.6.45 | g563_trade_locked_pointer.py | r36_snd | covered |
| input | Menu rows confirm at the left release and not at the press | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered |
| input | Right release cancels Trade, Shop, Auction, Bazaar, Check, Delivery, GM tell and event windows | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered: shop only; g594 adds the event window |
| input | Scrolled lists: the wheel moves the rows by one for each notch and the cursor keeps its drawn row | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered |
| input | Scrolled lists: press on the bar beside the grip pages the list, and a held press repeats | dwfc.6.46 | - | - | open: page press on the bar: not driven |
| input | Scrolled lists: a middle press scrolls the list at a speed set by the pointer distance | dwfc.6.46 | - | - | open: middle press: reference events carry the left button only |
| input | Event message page turns on a left release anywhere, and the wheel steps an event choice list | dwfc.6.46 | g594_event_pointer.py | r37_new | new |
| input | Shop window: sounds of a pointer move and of a click on a row | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered |
| input | Left release on no control while a window has the keys plays sound 4 | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered |
| input | Pointer inside another pane of a window moves the keys there with sound 13 | dwfc.6.46 | - | - | open: pointer pane move: not driven |
| input | Count and gil windows: pointer on the number, more, fewer, all and one, with repeat while held | dwfc.6.46 | g564_window_pointer.py | r36_snd | covered: opens the count box only; its controls are not driven |
| input | Lists whose scroll bar does not take the pointer: currencies, storage, delivery, synthesis, event query, Config pages, search results, equipment sets, party members, monster lists, quest journal, Trust Ascension | dwfc.6.46 | - | - | open: lists without a pointer scroll bar: not driven |
| input | Lists whose scroll bar still does not take the pointer: quest journal, Config pages, party members, monster lists, event query, Trust Ascension, automaton equipment, blue magic spells | dwfc.6.46 | - | - | open: lists without a pointer scroll bar: not driven |
| input | Auction counter: sounds of a pointer move and of a click on a row | dwfc.6.46 | - | - | open: auction counter pointer sounds: not driven |
| chat | Chat log frame: 0.33 s fade out after the last row leaves and 0.33 s fade in with the next line | dwfc.6.47 | g568_hud_timing.py | r36_live | covered |
| content | Battlefield time-limit box: shape of the warning pulse inside one second | dwfc.6.47 | g568_hud_timing.py | r36_live | covered |
| content | Maze Monger board: pulse of the rune in hand | dwfc.6.47 | - | - | open: needs a running Maze Monger board |
| content | Maze Monger board: growing copy over a rune on its own element | dwfc.6.47 | - | - | open: needs a running Maze Monger board |
| hud | Empty help bar: 3.0 s hold, 0.33 s fade out, and a 0.33 s fade in when a help line returns | dwfc.6.47 | g595_help_bar.py | r37_new | new |
| hud | Compass hide and show: 0.4 s scale, opacity and half-turn transition | dwfc.6.47 | g569_compass_presence.py | r36_live | covered |
| hud | Objective line in the help bar: returns 4.5 s after another line has left the bar | dwfc.6.47 | g595_help_bar.py | r37_new | new |
| input | Menu row under a resting pointer: input code 0x1D after 0.5 s | dwfc.6.47 | - | - | no script possible: what each window does with code 0x1D was not read |
| npc | Event opcode 0xB4 case 1 after s2c 0x059: the work string is the last staged event string, not the World Pass text | dwfc.6.6 | - | - | no script possible: no event is known to print the case 1 string |
| equipment | Status queries (c2s 0x061) when Equipment or Status opens, after a change and after /equip | dwfc.6.7 | g452_status_queries.py | r35b_bytes | covered |
| party | Distribution > Quartermaster and /pcmd looter: request, menu and party lines | dwfc.6.7 | g397_looter.py | r34_req | covered |
| party | Distribution > Lottery in a party with a quartermaster: request and setting line | dwfc.6.7 | g398_lottery.py | r34_req | covered |
| party | /partyrequestcmd remove <name>: request and lines | dwfc.6.7 | g401_prcmdremove.py | r34_req | covered |
| slash-commands | /lsmes level, clear and plain text: requests, lines and stored result | dwfc.6.7 | g400_lsmes.py | r34_req | covered |
| slash-commands | /random and /makelinkshell with a number: c2s 0x0A2 and 0x0C3 bytes | dwfc.6.7 | g402_random.py, g403_makels.py | r34_req | covered |
| slash-commands | /propose and /nominate with a channel word or a default chat mode, and /vote with a proposer name | dwfc.6.7 | g454_poll_audience.py | r35b_bytes | covered |
| slash-commands | Emotes with a fixed Param (/hurray, /dance1 to /dance4, /aim) and an emote at oneself: c2s 0x05D bytes | dwfc.6.7 | g453_emote_params.py | r35b_bytes | covered |
| slash-commands | /logout and /shutdown with another word, and typed while seated or engaged | dwfc.6.7 | g455_logout_words.py | r35b_bytes | covered |
| party | Distribution setting line, repeated and ended requests to join, linkshell message level answers | dwfc.6.8 | g460_request_to_join.py, g461, g462 | r35b_live | covered |
| help-desk | Help Desk support tree: requests to the server (open, GM call, GM answer, rescue) | dwfc.6.9 | g429_support_open.py, g431_gmcall.py | r35b_req | covered |
| combat | F1, Escape and party keys on the main target while engaged, unlocked and locked on | dwfc.7 | q_engaged_target_keys.py | none (own launch or old list) | covered |
| camera | Default chase frame substituted at a camera route end or invalid route: eye at locator 2 height, target at pivot height | dwfc.7.19 | - | - | no script possible: no camera route with the end state was found |
| movement | Lift: a player in the lift box but far from the deck stands on the deck | dwfc.8 | g555_liftbox.py | r36_live | covered |
| world-render | Zone pieces whose texture stores alpha above 0x80: overlay strength and cutout edge | dwfc.8 | g556_zonealpha.py | r36_live | covered |
| world-render | Sky dome start and end while weather record byte 94 blends across 2 (zone 155 mist, Vana 09:00 and 17:00) | dwfc.8.12 | g365_skydome.py | r31_sky | covered |
| audio | Volume of a running one-shot zone sound while the listener moves (zone 100 bird calls, Vana 12:00) | dwfc.8.13 | g210_dwfc.8.13.py | r40_sndtime | covered |
| events | Event map open while the event hides the HUD (0x67): map sheet stays, marker list and help line hide | dwfc.9 | - | - | no script possible: no shipped event hides the HUD over a map |
| ui-menus | Equipment set editor: page save time, name length limit, Escape in rename and after Edit, /equipset error and help header | f6s0.103 | g316_equipset.py | r36_regress | covered |
| input | Full software keyboard: cursor moves at row ends wrap inside the row | f6s0.144 | f6s0.144.py | r40_vpad | covered |
| content | Mog Garden node model when no harvests remain, and on zone entry with depleted words set | f6s0.24.15.3 | gardenpair.py | none (own launch or old list) | covered |
| mog-house | Mature flowerpot glow generator count per zone-in at two Vana hours, over repeated zone-ins | f6s0.24.31 | potreturn.py | none (own launch or old list) | covered |
| instances | Ballista: /quarry in a match sends c2s 0x01A action 0x15 | f6s0.27.2.40 | - | - | peer: chart by survey-2c21; Bead unassigned |
| content | A.M.A.N. Trove: retail size-specific chest-open cue selection | f6s0.27.22.10.2 | g534_chestcue.py | r40_snd | covered |
| status | Alter Ego Points: Enter on a category before any s2c 0x08E has arrived | f6s0.27.70.8 | - | - | open: needs a server image that omits the 0x08E push; g321 covers the monipulator gap |
| activities | Chocobo race desk keep-polling entry wait: poll interval and total wait time (synPoll 3) | f6s0.27.8.5 | - | - | open: needs a quiet-host synPoll 3 timer |
| lobby | Rename-required name entry submit: invalid name, taken name (313) refusal, accepted name and the roster and login that follow | f6s0.32.6 | g387_rename.sh | none (own launch or old list) | covered |
| lobby | Lobby server failure during the rename step (code 305): refusal box, any FFXI-3115 follow-up box and the screen after OK | f6s0.32.6 | g387_rename.sh | none (own launch or old list) | covered |
| targeting | Party and alliance sub-target cursors <stpt> and <stal> from a macro line: candidate set, Tab order, help text and confirm | f6s0.37.18 | b87_stptmacro.py | r35b_mac | covered |
| npc | Event actor run clip frames per yalm on Ceizak event 36 with the client frame rate at 60, and under injected frame stalls, against the reference's 3.75 | f6s0.67.85 | g235_ceizak36.py | r36_regress | covered: clip order and times only; 60 FPS and stalls are not run |
| world-render | Bee (model 272) idle wing flap rate at frame resolution | fk50.13 | fk50.13.py | none (own launch or old list) | covered |
| world-render | Bee (model 272) death clip to corpse clip length at frame resolution | fk50.13 | fk50.13.py | none (own launch or old list) | covered |
| world-render | Monster attack motion after its target dies during the fight | fk50.13 | fk50.13.py | none (own launch or old list) | covered |
| world-render | Two monsters overlapping on one spot while both attack | fk50.13 | fk50.13.py | none (own launch or old list) | covered |
| world-render | Zone visibility list when the camera eye and the player stand over different collision objects | fk50.157 | - | - | no script possible: no spot puts eye and player over two objects |
| world-render | Thunder bolt (thd1) screen size, peak brightness and fade-out distance at matched element distance | fk50.78 | fk50.78.py | none (own launch or old list) | covered |
| movement | Gamepad auto-run steering in first person and while locked on, and the backward stick share that ends the run | kva4.25 | - | - | open: needs a virtual-pad driver |
| macros | Gamepad: a second trigger pull while the macro palette of that trigger is open | kva4.26 | - | - | peer: deck-pad holds kva4.26 |
| movement | /follow on a marker-class NPC (Home Point, Auction Counter, house door model) is refused, and a running follow ends when the target turns hidden | rvly.66 | status7.py | r40_plain | covered |
| npc | A status 7 NPC whose model is not marker-class (battlefield and event NPCs) is not drawn, targetable or on the Compass outside an event that shows it | rvly.66 | status7.py | r40_plain | covered |
| npc | An NPC with server status 4 or 5 is not drawn outside an event, and a status 5 NPC has no Compass dot | rvly.66 | status7.py | r40_plain | covered |
| hud | Help caption under a busy animation: hint hidden and its wait held; a focus change to the same hint restarts the wait | sfv4.3 | g315_caption.py | - | ran without result: Kuluu shows no busy bar; needs a search reply held back by fault_proxy.py |
| movement | Patrolling NPC motion: completed walk loops per yalm over a steady 10 yalm walk on an unloaded host | wws.16.3.1.1.1 | npcgait.py | r40_plain | covered |
| movement | Patrolling NPC motion: hand-back of an event actor at event end, blend or cut into idle or walk | wws.16.3.1.1.1.5 | - | - | no script possible: reference event-end branch not read: chart first |
| jobs | Blue Magic Set Spells with no server reply to c2s 0x102: re-send cadence, give-up time and editor state | xfr0.9 | g530_blue-up.sh, b87_blue_noreply.py | r36_regress_other, r40_live, r40_proxy | covered |
| audio | Event music opcodes 0xB0/0xB1 (zone 232 event 832) and the music level after an event ends | zm81.27.2 | snd_zm81.27.2.py | none (own launch or old list) | covered: zone 182 events, not event 832 |


## The 16 scripts that no pending list ran (implement-2d89-w341, 2026-12-31)

Scripts that must run are in `build/implement-2d89-w231/r38_leftover.txt`. Dates are the result file dates.

| Script | State | Verdict or cause |
|---|---|---|
| g270_refusedname.py | decided | matched by picture, 2026-12-30, stage 73, `artifacts/implement-2d89/s73/refused-name/` (refused names only) |
| g321_aepmon.py | decided | `matched`, 2026-12-30 18:49, `artifacts/implement-2d89/s81/aepmon/` (monipulator gap) |
| q_engaged_target_keys.py | decided | `matched`, 2026-12-29 02:13, `artifacts/implement-2d89/s60/q-engaged-target-keys/` |
| fk50.13.py | partly decided | Q2 and Q4 `matched`, 2026-12-29, `artifacts/implement-2d89/s60/fk50.13/`. Q3 matched on a layer 0 re-read of the stored traces. Q1 open: the Kuluu trace was too slow. Script corrected |
| fk50.78.py | ran, no result | 2026-12-29: no thunder weather (server not acquired with `--why weather`) |
| g315_caption.py | ran, no result | 2026-12-30: its `matched` line is not valid; script now says INVALID for that case |
| g241_lightshot.py | ran, not for this gap | 2026-12-29: shooter engaged, about 4 frames a second; no verdict |
| g194_lowrate.py, 16kj.sh, b87_clor.py, g205_geyser.py, gardenpair.py, potreturn.py, g388_maplogin.sh, g387_rename.sh, snd_zm81.27.2.py | never ran | no result directory |
