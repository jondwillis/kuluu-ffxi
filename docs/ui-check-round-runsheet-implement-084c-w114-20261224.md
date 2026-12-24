# UI check round runsheet (batches 4, 5 and 6)

Bead: kuluu-next-zqlo.31.14. It covers kuluu-next-zqlo.31.2, .31.4, .31.5, .31.6, .31.7, .31.8, .31.11 and .31.12.
Only the Kuluu client runs. The reference half is stored.
No step here ran on a client. Commands were checked against `pair_drive.py` without one.

Frame size is 1280x720 and UI scale is 1.0. The measure tool resizes a 2x capture.

## Order

| Launch | Server | Menu profile | Sections, in order | Second character |
| --- | --- | --- | --- | --- |
| 1 | local, `--why db` | baseline | A, B, C, D, E, F, G | none |
| 2 | same local slot | enhanced | H (its baseline pass runs at the end of launch 1) | none |

A local server holds the job changes, items and SQL rows, so nothing needs a restore. Release the slot at the end.
The menu profile is a launch flag, so section H needs its own launch.

## Before the launch

1. Check that the binary holds the commits under test. Skip a section whose commit is absent, and record it.

   | Section | Bead | Commit |
   | --- | --- | --- |
   | A | .31.11, .31.12 | c5972a6bd, cb59426a8 (batch 4) |
   | B | .31.2 | 17506dc11 (batch 4) |
   | C | .31.5 | open: kuluu-next-zqlo.31.5 had no commit on 2026-12-24 |
   | D | .31.6 search | 3d9dfac1c (batch 5) |
   | E | .31.4 | e242905af, d18c9cc29 (batch 4) |
   | F | .31.8 | b2e2ebc6c (batch 6) |
   | G | .31.6 Blue Magic, automaton | 3d9dfac1c (batch 5) |
   | H | .31.7 | ed3189c12 (batch 5) |

2. Acquire the server and credentials. Then launch Kuluu.

```text
export BEADS_ACTOR=<actor>
python3 scripts/synthetic_provider.py local any lock acquire --why db          # prints slot N
python3 scripts/synthetic_provider.py local N creds <SOURCE> /abs/path/login.json
python3 scripts/host_capacity.py reserve --actor $BEADS_ACTOR --kind kuluu
python3 scripts/run-client.py --credentials /abs/path/login.json --character <Name> \
  --menu-profile baseline --chat-keep-visible --server-ports <ports from acquire> --executable <binary>
```

The launch prints `FFXI_AGENT_LISTEN` and `FFXI_KEY_DRIVE`. Export both.

3. Use a level 75 character with magic, the w87 kind (`Surveynat`: RDM 75/BLM 37).
4. Set the shell variables that every block below uses.

```sh
export E=$(python3 scripts/artifact_store.py evidence-dir)
export MAIN=$(dirname $(dirname $E))
export SPEC=docs/ui-size-alignment-spec-implement-084c-w87-20261224.json
pd() { python3 scripts/pair_drive.py "$@"; }
measure() { python3 scripts/ui_box_measure.py ${S:-$SPEC} --frames $E --ref-root $MAIN \
  --overlay build/$BEADS_ACTOR/ov --out build/$BEADS_ACTOR/$1.json $(for w in ${@:2}; do printf -- '--window %s ' $w; done); }
```

`$E` must be `artifacts/<actor>`. `$MAIN` is the checkout that holds the stored reference frames.

## Reading marked boxes

A part of kind `marked` has no Kuluu box in the committed spec. The tool lists it under `unread`.
The old Kuluu boxes came from the w87 build, so they would have reported the old layout.

1. Run `measure` once. Open `build/<actor>/ov/<window>_kuluu.png`, which is the Kuluu frame at 1280x720.
2. Copy the spec to `build/<actor>/spec.json`. Add `"kuluu": [x0, y0, x1, y1]` to each unread marked part, from that frame.
3. Run `S=build/<actor>/spec.json measure ...` again.

A detected part (`panel`, `rows`, `title`, `cursor`) searches the reference position.
When it lands in `not_detected` or clips, widen its Kuluu search box in the copy and say so.

## A. Command menus, lists, status and chat (.31.11, .31.12)

Fixture: the character has a usable item in the first inventory row and a Main weapon choice.
Reference frames: `artifacts/implement-084c-w87/<frame>_ref.png`.

```sh
pd script - <<EOF
{"do":"sleep","s":2}
{"do":"capture","name":"hud","out":"$E"}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Status"}
{"do":"capture","name":"mainmenu","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"menu_stack.top.title==Status","timeout":10}
{"do":"capture","name":"status","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_seek","label":"Magic"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"menu_stack.top.title==Magic","timeout":10}
{"do":"capture","name":"magic","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_seek","label":"Config"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"config1","out":"$E"}
{"do":"menu_goto","label":"Gameplay"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"configpage","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
{"do":"menu_seek","label":"Items"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"items","out":"$E"}
{"do":"key","keys":["add"]}
{"do":"capture","name":"sortmenu","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"itemmenu","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
{"do":"menu_seek","label":"Equipment"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"equipment","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.5}
EOF
measure A main_menu config_root magic_list status_menu item_menu sort_menu items_list item_description help_bar network_bar status_window equipment_window config_page_gameplay chat_log
```

Marked parts to read: `items_list` panel, `item_description` panel, `network_bar` panel, `status_window` upper and lower,
`equipment_window` panels and two grid cells, `config_page_gameplay` on_pill.
`status_window` upper must be read from the new frame: cb59426a8 moves its top from 47 to the help bar.

Check the sort menu and item submenu frames before you measure. The `add` and `enter` presses are derived, not observed.
`item_description` also depends on the chat log position. Do not score it unless Config > Windows matches the reference.

Open: the drop confirmation and the held-Ctrl palette are kuluu-next-zqlo.31.15 work.

## B. Macro windows (.31.2)

Fixture: none. The `artifacts/implement-084c-w91/` frames show unnamed macros; the macro names on the slot are not checked.
The w87 `macros4` and `macros5` frames show named macros. Compare boxes, not labels.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Macros"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"macros1","out":"$E"}
{"do":"menu_goto","label":"Edit Macro"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"macros2","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"macros3","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"macros4","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"macros5","out":"$E"}
{"do":"capture","name":"editor_prev","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"cursor1","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"cursor2","out":"$E"}
{"do":"key","keys":["add"]}
{"do":"capture","name":"lineopt_focus","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape","escape","escape"],"gap":0.5}
EOF
measure B macro_book_list macro_book_options macro_set macro_set_options macro_editor macro_line_options macro_editor_prev macro_editor_name macro_editor_line1 macro_line_options_focus
```

`macros1` has no spec entry. Compare it by eye.
Marked parts to read: `macro_set` two cells, `macro_set_options` panel, `macro_editor` line and field boxes,
`macro_line_options` panel.
The w91 notes list known gaps: title position, first grid pointer x, Options panel size. Record them, do not rediscover them.

## C. Status Profile and Currencies (.31.5)

Fixture: none. Reference frames: `artifacts/implement-084c-w113/{profile,currencies}_ref.png`.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Status"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Profile"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"profile","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Currencies"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"currencies","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.5}
EOF
measure C status_profile currencies
```

Marked part to read: `status_profile` panel.
Open: the w113 worker was still running. Read the kuluu-next-zqlo.31.5 notes for its `Next check:` and more frames
(`job-levels`, `combat`, `craft`, `currencies-scrolled`).

## D. Search criteria (.31.6)

Fixture: none. Reference frames: `artifacts/implement-084c-w103/{name,name_edit,name_ok,level,level_edit}_ref.png`.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Search"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Name"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"name","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"name_edit","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"key","keys":["down"]}
{"do":"capture","name":"name_ok","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Level"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"level","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"level_edit","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.5}
EOF
measure D search_name search_name_ok search_level
```

`name_edit` and `level_edit` have no spec entry. Check that the pointer is gone and compare by eye.
Marked parts to read: field and button boxes. Only one pointer may show.

## E. Blacklist, Friend List, Linkshell Concierge (.31.4)

Fixture: two blacklist names. The Concierge needs the SQL rows of
`docs/linkshell-concierge-listing-paired-observations-20261206-w275.json`, which the local server takes.
Do not use the names of the logged-in character.
Reference frames: `artifacts/implement-084c-w95/{02,03,04}*.png`, `artifacts/communications-568a/friend-list-*.png`,
`artifacts/implement-b978-w39/concierge/reference-*.png`.

```sh
pd script - <<EOF
{"do":"chat","line":"/blist add Surveyref"}
{"do":"sleep","s":2}
{"do":"chat","line":"/blist add Shadenative"}
{"do":"sleep","s":2}
{"do":"chat","line":"/blist"}
{"do":"sleep","s":2}
{"do":"capture","name":"blist","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"blistdown","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"blistopt","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Communication"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Friend List"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"friendlist","out":"$E"}
{"do":"menu_goto","label":"Messages"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"friendmsg","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Online Stat."}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"friendstat","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.5}
EOF
```

Pick two names that exist in the slot database. A refusal for an unknown name is not observed.

Concierge. The character id in `owner_char_id` and linkshell id 5 (`Surveyls`) must exist in the slot database.
Check the column values against `build/lsb-server/sql/linkshell_concierge.sql` first.

```text
python3 scripts/synthetic_provider.py local N sql "INSERT INTO linkshells (linkshellid,name,color) VALUES (101,'AlphaShell',61680),(102,'BetaShell',4095)"
python3 scripts/synthetic_provider.py local N sql "INSERT INTO linkshell_concierge (zone_id,slot_index,linkshellid,owner_char_id,lang,members_goal,active_tier) VALUES (231,0,5,<charid>,2,5,1),(231,1,101,<charid>,2,3,0),(231,4,102,<charid>,1,8,2)"
```

The NPC is id 17723854, target index 462, at 76.26 0 9.7 (event 6100). Stand at 78.5 0 9.7.

```sh
pd script - <<EOF
{"do":"chat","line":"!pos 78.5 0 9.7 231"}
{"do":"sleep","s":15}
{"do":"key","keys":["tab"]}
{"do":"state","path":"target_id","side":"kuluu"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":3}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["down","enter"],"gap":0.8}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"capture","name":"concierge","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"conciergerow","out":"$E"}
{"do":"key","keys":["add"]}
{"do":"capture","name":"conciergefilter","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
measure E blacklist blacklist_options friend_list friend_online_stat concierge_list concierge_row_cursor
```

Marked parts to read: cursor bars, Concierge title box, list box and header.
Open: the Tab press must land on the NPC. Read the state line, and press Tab again when it did not.
Open: `friendmsg`, `blistdown` and `conciergefilter` have no spec entry. The reference has no filter-box cursor frame.

## F. Slot grids: check, synthesis, trade, linkshell list (.31.8)

Fixture: fire crystals, copper ore, one New Linkshell, and an NPC that takes a trade.
Reference frames: `artifacts/implement-084c-w109/*.png` and `artifacts/implement-b978-w40/trade-ref-tr7.png`.
The reference frames were taken in Bastok Mines.

```sh
pd script - <<EOF
{"do":"chat","line":"!additem 4096 12"}
{"do":"sleep","s":2}
{"do":"chat","line":"!additem 640 12"}
{"do":"sleep","s":2}
{"do":"chat","line":"!additem 512"}
{"do":"sleep","s":2}
{"do":"chat","line":"/check <me>"}
{"do":"sleep","s":2}
{"do":"capture","name":"check","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Synthesis"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Crystal Synthesis"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"synth","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"synthfilled","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.8}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Linkshell"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"lsform","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
EOF
```

Trade. Stand beside an NPC, target it, then open Trade.

```sh
pd script - <<EOF
{"do":"key","keys":["tab"]}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Trade"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"trade","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
measure F check_view synthesis trade linkshell_form_list
```

Also close Check and confirm that the pointer hides.
All F parts except `rows` are marked. Read them from the frames.
Open: the NPC to trade with is not recorded. Choose one near the character and record it.
Open: the key presses inside the synthesis, trade and check windows are not observed on Kuluu. Verify each frame.
Open: Delivery Box has no reference frame on this host (`ref-3cb8` is on the unmounted tier). `/mailbox` needs a delivery NPC.
Open: check View Wares and the linkshell naming form have no frame. kuluu-next-zqlo.31.8 lists them as not done.

## G. Blue Magic set and automaton equipment (.31.6)

Fixture: job changes on the local server. No restore is needed. Do this after sections A to F.
Reference frames: `artifacts/xfr0.11-blue-detail-ref/s08_513_ref.png` and `artifacts/cf72-w28/ref/u1.png`.

```sh
pd script - <<EOF
{"do":"chat","line":"!changejob BLU 99"}
{"do":"sleep","s":3}
{"do":"chat","line":"!addallspells"}
{"do":"sleep","s":3}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Magic"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Blue Magic"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["add"]}
{"do":"menu_goto","label":"Set Spells"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["down","down","enter"],"gap":0.5}
{"do":"sleep","s":1}
{"do":"capture","name":"blue","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape","escape"],"gap":0.5}
{"do":"chat","line":"!changejob PUP 99"}
{"do":"sleep","s":3}
{"do":"chat","line":"!addallattachments"}
{"do":"sleep","s":3}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Equipment"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Automaton"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"automatongrid","out":"$E"}
{"do":"key","keys":["down","enter"],"gap":0.5}
{"do":"capture","name":"automaton","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.5}
EOF
measure G blue_magic_set automaton_equipment
```

Marked parts to read: every box. `automatongrid` has no spec entry.
Open: the cursor moves to the spell list and the attachment list are derived. Adjust the presses until the frame
shows the reference state. Then exercise the Element picker and Remove All, and compare by eye.
Known gap: Kuluu draws no `Type` header in the Blue Magic spell list (kuluu-next-zqlo.31.13).

## H. Event dialog panel (.31.7), enhanced menu profile

Run the two blocks below in launch 1 first, and capture `eventbaseline` instead of `eventchoice`.
Only the lower-left window and one hand may show. Then stop the client with `scripts/stop_client.py --key-drive <port>`.
Launch again with `--menu-profile enhanced` and run the blocks as written.
Fixture: Home Point #1 in Bastok Markets (235, event 8700).
Reference frame: `artifacts/survey-568a-title/bard-paid-choice-ref.png`. The reference draws this menu lower left.
The enhanced panel is centred, so compare row labels, order, the hand and the absence of row boxes, not position.

```sh
pd script - <<EOF
{"do":"chat","line":"!zone 235"}
{"do":"sleep","s":20}
{"do":"state","path":"entities[name=Home Point #1].pos","side":"kuluu"}
EOF
```

Then stand beside it with `pd chat '!pos X Y Z 235'` and run:

```sh
pd script - <<EOF
{"do":"key","keys":["tab"]}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["down","down"],"gap":0.5}
{"do":"capture","name":"eventchoice","out":"$E"}
{"do":"key","keys":["escape"]}
EOF
measure H event_choice
```

`event_choice` has reference boxes only. Read Kuluu boxes from the frame when a number helps.
Open: the Home Point position is not recorded. Take it from the state line.

## After the round

1. Stop the client. Run `local N lock release`, `lease.py release --all` and `host_capacity.py release --actor <actor>`.
2. Copy the ratios into each Bead note. Score rows with `scripts/scorecard_store.py`.
3. Commit a corrected spec only for Kuluu boxes that stay valid on later builds. Marked Kuluu boxes do not.
