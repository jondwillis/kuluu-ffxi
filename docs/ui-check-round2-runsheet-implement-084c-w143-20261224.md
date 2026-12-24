# UI check round 2 runsheet (batches 6 and 7)

Bead: kuluu-next-zqlo.31.18. Only the Kuluu client runs. The reference half is stored.
No step here ran on a client. Each step block passed `pair_drive.py script --check`.
It replaces `docs/ui-check-round-runsheet-implement-084c-w114-20261224.md`.
Frame size is 1280x720 and UI scale is 1.0. The measure tool resizes a 2x capture.

## Launches

| Launch | Server | Profile and binary | Sections, in order | Beads (kuluu-next-) |
| --- | --- | --- | --- | --- |
| 1 | local, `--why db` | baseline menu, batch binary | A to K | zqlo.31.16, .31.11, .31.13, .31.15, .31.2, .31.5, .31.4, .31.6, .31.8, .31.17, .31.9, zqlo.32, f6s0.27.23.2, .23.3, .23.15, .23.16 |
| 2 (optional) | same local slot | baseline menu, `--features enhanced-item-bag-tabs` binary | L | zqlo.31.17 |

One local server holds every job change, item, SQL row and Monstrosity row. No restore is needed. Release the slot at the end.
No listed check needs `--menu-profile enhanced`. The tab strip needs a build feature, not a menu profile.
Section K is last because Feretory sets the job to MON.
Keep section A first: kuluu-next-zqlo.31.16 is P1. Stop and report if the titles are still covered.

## Before the launch

1. Check the binary. Run `git merge-base --is-ancestor <commit> <binary commit>`. Skip and record a section whose commit is absent.
   A rebased or amended branch changes the hash. Then search `git log` for the `Bead:` trailer.

   | Section | Bead | Branch commit |
   | --- | --- | --- |
   | A | .31.16, .31.11 | 029b80be2 |
   | A, C, E | .31.13 | 1c1e655bc |
   | B, E | .31.2, .31.4 | d7bf1999a |
   | C | .31.5 | a1fb89e30 |
   | D, I | .31.6 | 1eb70a66a |
   | F | .31.8, .31.17 | b2e2ebc6c, 6b70f381f |
   | G | zqlo.32 | f90067281 |
   | H | .31.9 | 385011980 |
   | K | f6s0.27.23.15 | 593ad6eb0 |
   | K | f6s0.27.23.2, .3, .16 | 03a1184f4 |

2. Get the server, the credentials and a client slot. Use the character `Surveynat` (RDM 75/BLM 37, `survey-nat-login.json`).

```text
export BEADS_ACTOR=<actor>
python3 scripts/synthetic_provider.py local any lock acquire --why db     # prints slot N
python3 scripts/synthetic_provider.py local N creds survey-nat-login.json /abs/path/login.json
python3 scripts/host_capacity.py reserve --actor $BEADS_ACTOR --kind kuluu
python3 scripts/run-client.py --credentials /abs/path/login.json --character Surveynat \
  --menu-profile baseline --chat-keep-visible --server-ports <auth,data,view,search> --executable <binary>
```

`run-client.py` needs four ports. The lock acquire line prints three after `--server-ports` and four after `Kuluu:`.
Copy the four after `Kuluu:`.
The launch prints `FFXI_AGENT_LISTEN` and `FFXI_KEY_DRIVE`. Export both.
Send `!zone 100` once, then wait for the zone.

3. Set the shell variables.

```sh
export E=$(python3 scripts/artifact_store.py evidence-dir)
export MAIN=$(dirname $(dirname $E))
export SPEC=docs/ui-check-round2-spec-implement-084c-w143-20261224.json
pd() { python3 scripts/pair_drive.py "$@"; }
measure() { python3 scripts/ui_box_measure.py ${S:-$SPEC} --frames $E --ref-root $MAIN \
  --overlay build/$BEADS_ACTOR/ov --out build/$BEADS_ACTOR/$1.json $(for w in ${@:2}; do printf -- '--window %s ' $w; done); }
```

`$E` must be `artifacts/<actor>`. Do not copy any `*_ref.png` into `$E`: a copy there overrides the spec's `ref_file`.
A missing `ref_file` is archived. Run `python3 scripts/artifact_store.py fetch <directory name>` in `$MAIN`.
This applies to `implement-b978-w39`, `implement-b978-w40`, `implement-c399-w58` and `xfr0.11-blue-detail-ref` on a new host.

## Reading boxes and holds

- A part of kind `marked` has no Kuluu box. The tool lists it under `unread`. Open `build/<actor>/ov/<window>_kuluu.png`.
  Copy the spec to `build/<actor>/spec.json`, add `"kuluu": [x0, y0, x1, y1]` to each marked part, and run with `S=`.
- A detected part (`panel`, `rows`, `title`, `cursor`) searches the reference box. The pill rows start at x 1170 on both sides.
  When a part is `not_detected` or clips, widen its `kuluu` box in the copy and say so.
- The [reference numbers](#reference-numbers) list the values to compare. The tolerance is 0.9 to 1.1.
- Only the Concierge block repeats steps seen to work on Kuluu. Treat every other block as derived.
  Read each frame before you trust it, and correct the presses.
- `{"do":"hold","mods":["ctrl"]}` holds a modifier until `{"do":"release"}`. All steps between use one key-drive connection.
  Kuluu holds it through an `f12` chord. The script releases at its end. `walk` is refused during a hold.
  The reference side holds through the control `key` command (`lctrl`, `lalt`), so a paired session can use the same steps.
  The step was tested against fake listeners only. Confirm that the palette appears.

## A. Titles, menus, lists, status, chat, config (.31.16, .31.11, .31.13, .31.15)

The six title windows come first: Commands, Status, Item, Config, Magic Spells, Abilities.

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
{"do":"menu_seek","label":"Items"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"items","out":"$E"}
{"do":"capture","name":"itemdesc","out":"$E"}
{"do":"key","keys":["add"]}
{"do":"capture","name":"sortmenu","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"itemmenu","out":"$E"}
{"do":"key","keys":["down","enter"],"gap":0.5}
{"do":"sleep","s":1}
{"do":"capture","name":"dropconfirm","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.5}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Config"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"config1","out":"$E"}
{"do":"menu_goto","label":"Gameplay"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"configpage","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
{"do":"menu_seek","label":"Magic"}
{"do":"key","keys":["enter"]}
{"do":"wait","expr":"menu_stack.top.title==Magic","timeout":10}
{"do":"capture","name":"magic","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_seek","label":"Abilities"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"abilities","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_seek","label":"Equipment"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"equipment","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.5}
EOF
measure A1 main_menu status_menu item_menu config_root magic_list abilities_menu sort_menu items_list item_description help_bar network_bar status_window equipment_window config_page_gameplay chat_log items_scroll item_description_static drop_confirm
```

Never press Enter on the drop confirmation. The cursor starts on No.
Read: title cap 6 to 7, title y centre 50, rule centre 49 to 50, first pill top 53 to 54.
Read by eye on 5x crops: no title is covered; the rule above a title has a gap of 4 to 6 px.
Status: panel 112 wide at x 1152; `Trust Ascension` inside its pill; no help text or rule through the Status panel; hint x near 275.
List and description cap 11 to 12. The equipment storage list uses the larger size.
Also look at the target, party, Network, Help and chat mode titles. They are 9 pt.

A long chat draft. It has no reference frame (see the live reference list).

```sh
pd script - <<EOF
{"do":"key","keys":["/"]}
{"do":"text","text":"say one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty"}
{"do":"sleep","s":1}
{"do":"capture","name":"composer","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
EOF
```

Config pages, then chat log, compass and solo party. Keep this order: the last block changes the chat windows.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Config"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Windows"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"config_windows","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"windows_shared","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Window 1"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"windows_w1","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Window 2"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"windows_w2","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
{"do":"menu_goto","label":"Chat Filters"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_chatfilters","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Misc."}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_misc","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Misc. 2"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_misc2","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Misc. 3"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_misc3","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Misc. 4"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_misc4","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Effects"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_effects","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Mouse/Cam."}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_mousecam","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Global"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_global","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Gamepad"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"config_gamepad","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Font Colors"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"config_fontcolors","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"fontcolors_chat","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"fontcolors_editor","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.5}
{"do":"menu_goto","label":"Log"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"config_log","out":"$E"}
{"do":"key","keys":["enter","enter"],"gap":0.5}
{"do":"sleep","s":1}
{"do":"capture","name":"log_w1_chat","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape","escape"],"gap":0.5}
EOF
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Config"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Windows"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Shared"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["right","right"],"gap":0.5}
{"do":"key","keys":["enter","escape"],"gap":0.5}
{"do":"menu_goto","label":"Window 1"}
{"do":"key","keys":["enter","right","enter"],"gap":0.5}
{"do":"key","keys":["escape","escape","escape","escape","escape","escape"],"gap":0.5}
{"do":"sleep","s":2}
{"do":"capture","name":"chatlog","out":"$E"}
EOF
measure A2 config_windows_list windows_shared windows_window1 windows_window2 config_chat_filters config_misc config_misc2 config_misc3 config_misc4 config_effects config_mousecam config_global config_gamepad config_font_colors_list fontcolors_chat fontcolors_editor config_log_list config_log_window1 chat_log_static party_solo compass_static
```

Cancel the font color editor. Do not save it.

Equip sets, then the held Ctrl and Alt palettes. Change nothing.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Macros"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Edit Equip. Set"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"equipset","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"equipset_options","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"equipset_edit","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"equipset_edit_list","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape","escape","escape"],"gap":0.5}
{"do":"sleep","s":2}
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"sleep","s":1}
{"do":"capture","name":"palette_ctrl","out":"$E"}
{"do":"release"}
{"do":"sleep","s":1}
{"do":"hold","mods":["alt"],"side":"kuluu"}
{"do":"sleep","s":1}
{"do":"capture","name":"palette_alt","out":"$E"}
{"do":"release"}
EOF
measure A3 equipset_list equipset_options equipset_edit macro_palette_ctrl macro_palette_alt
```

A blank macro set draws no palette. Name one macro in set 1 first (section B editor), then repeat the two holds.
`equipset_edit_list` has no spec entry. Check the grid focus, then the piece list focus, by eye.

## B. Macro windows (.31.2)

Fixture: for the label cuts, set 1 has the labels `NameSW`, `InviteSW`, `LeftAns`.
Compare those with `artifacts/implement-084c-w117/crop_macroset.png`. Macros are client files. Record what you change.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Macros"}
{"do":"key","keys":["enter"]}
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
measure B macro_set macro_set_options macro_editor macro_line_options macro_book_list macro_book_options macro_editor_prev macro_editor_name macro_editor_line1 macro_line_options_focus
```

Read: button and line Options 112 wide, heights 74 and 80; the `+ :` line in the menu face; Prev and Next arrows about 18x10.

## C. Status pages and Currencies (.31.5, .31.13)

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
{"do":"menu_goto","label":"Job Levels"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"job-levels","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Combat Skl."}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"combat","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Craft Skl."}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"craft","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"menu_goto","label":"Currencies"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"currencies","out":"$E"}
{"do":"key","keys":["down","down","down","down","down","down","down","down","down"],"gap":0.3}
{"do":"capture","name":"currencies-scrolled","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.5}
EOF
measure C status_profile job_levels combat_skills craft_skills currencies currencies_scrolled
```

Read: `Hand-to-Hand` and `Marksmanship` do not overlap their values. The Currencies cursor row is pink text with no orange bar.
The reference hides the left Status window while Currencies is open. Kuluu may keep it. Record it.

## D. Search criteria (.31.6)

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
measure D search_name search_name_ok search_level search_name_edit search_level_edit
```

Read against the w130 faults (`docs/ui-check-set-search-event-style-implement-084c-w130-20261224.json`):
a 47 px Name panel (reference 72), no field box when not typing, and small OK and Cancel.
The w130 marked boxes are in `artifacts/implement-084c-w130/search-boxes.json`. Only one pointer may show. None shows while you type.

## E. Friend List, Blacklist, Concierge (.31.4, .31.13)

Fixture: two blacklist names, and SQL rows for the Concierge. The character id of `Surveynat` is `<charid>`.
Linkshell 5 (`Surveyls`) must exist. Check the columns against `build/lsb-server/sql/linkshell_concierge.sql`.

```text
python3 scripts/synthetic_provider.py local N sql "INSERT INTO linkshells (linkshellid,name,color) VALUES (101,'AlphaShell',61680),(102,'BetaShell',4095)"
python3 scripts/synthetic_provider.py local N sql "INSERT INTO linkshell_concierge (zone_id,slot_index,linkshellid,owner_char_id,lang,members_goal,active_tier) VALUES (231,0,5,<charid>,2,5,1),(231,1,101,<charid>,2,3,0),(231,4,102,<charid>,1,8,2)"
```

```sh
pd script - <<EOF
{"do":"chat","line":"/blist add Surveyref"}
{"do":"sleep","s":2}
{"do":"chat","line":"/blist add Surveythrr"}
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

Concierge. These steps replace the first runsheet's steps. They follow the sequence that worker implement-084c-w118 ran.
Stand at `73.5 0 9.7` in zone 231. The NPC is id 17723854. Press Tab again when `target_id` differs.

```sh
pd script - <<EOF
{"do":"chat","line":"!pos 73.5 0 9.7 231"}
{"do":"sleep","s":15}
{"do":"key","keys":["tab"]}
{"do":"state","path":"target_id","side":"kuluu"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":3}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter","enter"],"gap":0.8}
{"do":"sleep","s":2}
{"do":"capture","name":"concierge","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"conciergerow","out":"$E"}
{"do":"key","keys":["add"]}
{"do":"capture","name":"conciergefilter","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
measure E blacklist blacklist_options friend_list friend_online_stat friend_messages concierge_list concierge_row_cursor
```

Read: panes 366x250 at x 16, y 44; Friend List menu 112 wide; chooser 366x64 at x 784 to 1150; icons 32.
The FFXI ID sits in the help-bar name box under `Handle`. Check that the two lines fit. Check the pane pointer at x 0 to 16.
Concierge: item picture in the title box, pale header bar, filter box at x 1152 to 1264. Remove the two blacklist names after.
`blistdown` and `conciergefilter` have no spec entry. Compare by eye.

## F. Slot grids and the linkshell form (.31.8, .31.17)

Fixture: fire crystals, copper ore, one New Linkshell, and an NPC that takes a trade.

```sh
pd script - <<EOF
{"do":"chat","line":"!zone 100"}
{"do":"sleep","s":15}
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
{"do":"capture","name":"checkclosed","out":"$E"}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Synthesis"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Crystal Synthesis"}
{"do":"key","keys":["enter","enter"],"gap":0.5}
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
{"do":"key","keys":["down","down","down","enter"],"gap":0.5}
{"do":"sleep","s":1}
{"do":"capture","name":"lsname_focus","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"lsname_ok","out":"$E"}
{"do":"key","keys":["right"]}
{"do":"capture","name":"lsname_cancel","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
```

The `New Linkshell` row and the focus presses are derived. Read the frames and correct them. Never press Enter on OK.
The B slider focus has no spec frame. Move to it and compare by eye with `artifacts/linkshell-568a/r-focus-form.png`.

Trade. Stand beside an NPC, then run this block. Record the NPC.

```sh
pd script - <<EOF
{"do":"key","keys":["tab"]}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Trade"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"key","keys":["enter","enter"],"gap":0.5}
{"do":"capture","name":"trade","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
measure F check_view synthesis trade linkshell_form_list linkshell_naming_focus linkshell_naming_ok linkshell_naming_cancel
```

Confirm that the pointer hides after Check closes (`checkclosed`). Check View Wares: the reference draws a pill with a side pointer.
Delivery Box needs a delivery NPC and `/mailbox`, and a live reference. Capture it by eye only.

## G. Treasure pool popup (zqlo.32)

Fill the inventory first. Do this after F. One non-stackable sword takes one slot.

```sh
for i in $(seq 1 30); do pd chat '!additem 16534'; sleep 2; done
pd chat '!addtreasure 16534'; sleep 3
pd script - <<EOF
{"do":"key","keys":["f1"]}
{"do":"key","keys":["enter"]}
{"do":"menu_seek","label":"Treasure"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"treasure_castlot","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"treasure_pass","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
EOF
measure G treasure_popup_castlot treasure_popup_pass
```

Never press Enter on Pass. The server is local, so leave the swords.

## H. Software keyboard (.31.9)

Fixture: Config > Misc. 4 > Software Keyboard set to Full. Compact is greyed and has no reference frame.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Config"}
{"do":"key","keys":["enter"]}
{"do":"menu_goto","label":"Misc. 4"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"misc4_row","out":"$E"}
EOF
```

Move to Software Keyboard, press `right` until it reads Full, press Enter, then Escape to the world. Then:

```sh
pd pad right_trigger
pd script - <<EOF
{"do":"sleep","s":1}
{"do":"capture","name":"softkeyboard","out":"$E"}
EOF
measure H software_keyboard
```

The `pad` verb connects a pad, presses, releases and disconnects. Unverified: the keyboard may close on disconnect.
If it does, send the pad lines and the screenshot line on one key-drive connection by hand.
Read: frame x 16 to 350, height 88, first key centre x 49 and 13 px under the top, pitch 16, title right end x 318,
orange cursor key, dim lower two rows. Kuluu keeps the side pointer: that is recorded.
Also open it in the macro line editor and confirm one pointer. Set Software Keyboard back to Off.

## I. Blue Magic set and automaton equipment (.31.6)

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
measure I blue_magic_set automaton_equipment
```

The list presses are derived. Also open the Element picker, the Type window and Remove All. Check their wrap at the new widths.
Read against the w130 marked boxes in `artifacts/implement-084c-w130/blue-boxes.json` and `automaton-boxes.json`.
`automatongrid` has no spec entry. Compare the cell grid position by eye (reference first cell x 154).

## J. Party of two (.31.15, optional)

This needs a second client or a headless partner. Reserve with `host_capacity.py reserve --pair`.
Send `/pcmd add <name>` from one, `/join` from the other, both in zone 100. Then:

```sh
pd script - <<EOF
{"do":"sleep","s":2}
{"do":"capture","name":"party2","out":"$E"}
EOF
measure J party_two
```

## K. Monstrosity menus (f6s0.27.23.2, .3, .15, .16)

Fixture: Feretory. The zone script sets job MON and species Rabbit Lv99. Run this section last.
Reference frames are in `artifacts/implement-084c-w77/` and `artifacts/implement-084c-w119/`.

```sh
pd script - <<EOF
{"do":"chat","line":"!addallmonstrosity"}
{"do":"sleep","s":3}
{"do":"chat","line":"!pos -358 -3.15 -470 285"}
{"do":"sleep","s":20}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Customization"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"species","out":"$E"}
{"do":"key","keys":["up"]}
{"do":"capture","name":"species_type","out":"$E"}
{"do":"key","keys":["down","down","down","down","enter"],"gap":0.5}
{"do":"sleep","s":2}
{"do":"capture","name":"species_lapinion","out":"$E"}
{"do":"key","keys":["escape","escape","escape"],"gap":0.8}
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Status"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"mstatus","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.8}
EOF
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Customization"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["down","enter"],"gap":0.5}
{"do":"capture","name":"faculties_grid","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"faculties_list","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"faculties_equipped","out":"$E"}
{"do":"key","keys":["up","enter"],"gap":0.5}
{"do":"capture","name":"removeall","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["up","up","enter"],"gap":0.5}
{"do":"capture","name":"typefilter","out":"$E"}
{"do":"key","keys":["escape"]}
{"do":"key","keys":["down","enter"],"gap":0.5}
{"do":"capture","name":"costfilter","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.8}
EOF
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Customization"}
{"do":"key","keys":["enter"]}
{"do":"key","keys":["down","down","enter"],"gap":0.5}
{"do":"sleep","s":1}
{"do":"capture","name":"naming_open","out":"$E"}
{"do":"key","keys":["enter"]}
{"do":"capture","name":"naming_focus","out":"$E"}
{"do":"key","keys":["down"]}
{"do":"capture","name":"naming_row2","out":"$E"}
{"do":"key","keys":["right"]}
{"do":"capture","name":"naming_page2","out":"$E"}
{"do":"key","keys":["escape","escape","escape","escape"],"gap":0.8}
EOF
measure K monstrosity_species monstrosity_faculties monstrosity_removeall monstrosity_naming monstrosity_naming_focus monstrosity_naming_row2 monstrosity_status monstrosity_type_filter monstrosity_cost_filter
```

The presses come from the w119 check and the w77 reference. The fixes change the Faculties focus and the Species close.
So verify each frame. The Remove All prompt opens on No. Enter there sends no 0x102.
After Remove All, also apply one Type family and one cost range, and compare with the w77 frames.
Read: title box, position, 11 rows, icons, `Type >` row, current species in green, status panel level with the help bar.
Mouse hover and click on instinct and word rows cannot be driven today. Record them as not checked.

## L. Item bag tabs (.31.17, launch 2)

Stop launch 1. Build or take a binary with `--features enhanced-item-bag-tabs`. Launch it with the same command.

```sh
pd script - <<EOF
{"do":"key","keys":["subtract"],"hold":0.08}
{"do":"menu_seek","label":"Items"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":1}
{"do":"capture","name":"items_tabs","out":"$E"}
{"do":"key","keys":["escape","escape"],"gap":0.5}
EOF
```

No reference frame exists: the reference has no tab strip. Section A's `items` frame must show none.
Check that the strip draws shared cells and no clipped label.

## Windows that need a live reference

| Window | Why |
| --- | --- |
| Delivery Box (items, count, Send and Cancel) | No stored frame on this host. |
| Long chat draft | No reference frame of a scrolled composer. It decides whether `Say>` may scroll out of view. |
| Check View Wares button | No frame of the focused button. |
| Set Spells help line | No reference frame; w130 saw Kuluu clip its start. |
| Automaton grid cell pointer | The reference pointer on a grid cell is not observed. |

## After the round

1. Stop the client. Run `local N lock release`, `lease.py release --all` and `host_capacity.py release --actor <actor>`.
2. Copy the ratios into each Bead note. Score rows with `scripts/scorecard_store.py`.

## Reference numbers

Measured by `ui_box_measure.py` on the stored frames. Boxes are `[x0, y0, x1, y1]`. `cap` and `pitch` are in px.
The `abilities_menu` frame is from 2026-11-06, an older capture than the others.

| Window | Frame | Reference values |
| --- | --- | --- |
| main_menu | mainmenu | panel [1152, 44, 1264, 250]; rows x 1170, top 55, cap 9, pitch 16; title x 1179, top 46, cap 7; cursor [1137, 54, 1167, 70] |
| config_root | config1 | panel [1152, 44, 1264, 282]; rows x 1170, top 54, cap 9, pitch 16; title x 1173, top 46, cap 7; cursor [1130, 54, 1167, 70] |
| magic_list | magic | panel [1152, 44, 1264, 186]; rows x 1170, top 54, cap 9, pitch 16; title x 1173, top 46, cap 7; cursor [1137, 54, 1164, 70] |
| status_menu | status | panel [1152, 44, 1264, 266]; rows x 1170, top 55, cap 9, pitch 16; title x 1172, top 47, cap 6; cursor [1137, 54, 1167, 70] |
| item_menu | itemmenu | panel [1152, 44, 1264, 90]; rows x 1170, top 72, cap 9; title x 1196, top 47, cap 6; cursor [1137, 54, 1164, 70] |
| sort_menu | sortmenu | panel [1152, 44, 1264, 125]; rows x 1170, top 57, cap 9, pitch 16; title x 1187, top 47, cap 6; cursor [1137, 70, 1164, 85] |
| items_list | items | panel [16, 48, 200, 237]; rows x 37, top 57, cap 12, pitch 18; cursor [0, 54, 16, 70] |
| item_description | items | panel [16, 642, 382, 697]; rows x 68, top 648, cap 12, pitch 16 |
| help_bar | items | name_box [16, 17, 131, 46]; name_text x 22, top 27, cap 11; help_box [130, 17, 1149, 46]; help_text x 137, top 26, cap 12; title x 1070, top 14, cap 7 |
| network_bar | mainmenu | panel [1152, 16, 1263, 43]; title x 1187, top 14, cap 7 |
| status_window | status | upper [16, 17, 128, 205]; lower [16, 208, 128, 295]; rows x 20, top 24, cap 9, pitch 13; title x 54, top 15, cap 6 |
| equipment_window | equipment | status_panel [16, 46, 128, 238]; grid_panel [131, 46, 310, 238]; list_panel [314, 46, 497, 238]; rows x 336, top 75, cap 11, pitch 18; grid_cell [153, 59, 186, 91]; grid_cell_next [187, 59, 220, 91] |
| macro_set | macros4 | panel [16, 45, 496, 132]; cell [19, 51, 59, 83]; cell_next [67, 51, 107, 83]; label x 22, top 56, cap 9 |
| macro_set_options | macros4 | panel [1152, 131, 1263, 209]; rows x 1170, top 143, cap 9, pitch 16 |
| macro_editor | macros5 | panel [16, 45, 382, 296]; line1 [36, 117, 380, 141]; line2 [36, 146, 380, 170]; line_text x 46, top 124, cap 11; name_field [127, 79, 249, 105]; button_field [35, 79, 110, 105] |
| macro_line_options | macros5 | panel [1152, 48, 1262, 123]; rows x 1170, top 57, cap 9, pitch 15; title x 1187, top 47, cap 6 |
| config_page_gameplay | configpage | panel [16, 45, 382, 344]; header_text x 25, top 55, cap 9; row_text x 49, top 74, cap 9; on_pill [94, 87, 180, 99] |
| macro_book_list | macros2 | panel [1152, 44, 1264, 378]; rows x 1170, top 56, cap 10, pitch 16; cursor [1131, 54, 1164, 70] |
| macro_book_options | macros3 | panel [1057, 44, 1166, 145]; rows x 1074, top 54, cap 9, pitch 16 |
| macro_editor_prev | editor_prev | cursor [0, 60, 26, 76] |
| macro_editor_name | cursor1 | cursor [97, 84, 124, 100] |
| macro_editor_line1 | cursor2 | cursor [5, 120, 32, 136] |
| macro_line_options_focus | lineopt_focus | cursor [1138, 70, 1162, 85] |
| friend_list | friendlist | panel [16, 45, 382, 296]; rows x 54, top 78, cap 11; side_panel [1152, 44, 1264, 106] |
| friend_online_stat | friendstat | panel [784, 45, 1154, 112] |
| blacklist | blist | panel [16, 45, 382, 296]; rows x 38, top 53, cap 9, pitch 16; cursor_bar [16, 49, 375, 64] |
| blacklist_options | blistopt | panel [1152, 45, 1264, 76]; title x 1176, top 47, cap 6; cursor [1137, 54, 1164, 70] |
| concierge_list | concierge | title_box [16, 48, 382, 104]; list_box [16, 106, 382, 296]; header [18, 110, 375, 125]; rows x 40, top 131, cap 12, pitch 18; filter_panel [1152, 44, 1264, 136] |
| concierge_row_cursor | conciergerow | cursor_bar [18, 126, 375, 142] |
| search_name | name | panel [1152, 44, 1264, 116]; field [1165, 70, 1261, 86]; buttons [1153, 93, 1260, 109]; cursor [1134, 71, 1161, 87] |
| search_name_ok | name_ok | cursor [1121, 94, 1153, 110] |
| search_level | level | panel [1152, 44, 1264, 132]; min_field [1163, 85, 1190, 101]; max_field [1224, 85, 1251, 101]; buttons [1153, 108, 1262, 124]; cursor [1135, 87, 1161, 101] |
| blue_magic_set | blue | status_box [16, 46, 128, 233]; points_box [16, 241, 128, 294]; slot_list [132, 51, 311, 234]; spell_list [314, 51, 494, 234]; detail_box [132, 242, 495, 343]; rows x 333, top 72, cap 12, pitch 18; cursor [288, 88, 316, 107] |
| automaton_equipment | automaton | status_box [16, 46, 128, 234]; grid_panel [132, 50, 312, 237]; list_panel [315, 50, 494, 234]; detail_box [132, 241, 494, 295]; grid_cell [154, 91, 186, 123]; grid_cell_next [188, 91, 220, 123]; rows x 336, top 56, cap 12, pitch 18 |
| check_view | check | panel [16, 45, 198, 238]; cell [40, 59, 71, 90]; cell_next [74, 59, 105, 90] |
| linkshell_form_list | lsform | title_box [17, 50, 381, 100]; list_box [17, 105, 381, 295]; rows x 38, top 114, cap 12, pitch 18 |
| synthesis | synth | panel [17, 51, 195, 140]; cell [22, 69, 55, 103]; cell_next [56, 69, 90, 103]; list_panel [200, 50, 383, 236]; card [17, 242, 381, 294] |
| trade | trade | panel [17, 50, 193, 137]; cell [22, 68, 55, 101]; cell_next [56, 68, 89, 101]; list_panel [201, 47, 383, 234] |
| status_profile | profile | panel [129, 49, 382, 226]; rows x 138, top 52, cap 9, pitch 17 |
| currencies | currencies | panel [16, 45, 382, 296]; rows x 59, top 63, cap 12, pitch 29; cursor [26, 61, 52, 77] |
| chat_log | hud | panel [16, 553, 1150, 704]; rows x 21, top 638, cap 12 |
| items_scroll | itemdesc | panel [16, 48, 200, 237]; rows x 37, top 57, cap 11, pitch 18.5; cursor [0, 54, 16, 70]; scroll_track [193, 50, 199, 235]; scroll_thumb [193, 51, 199, 113] |
| item_description_static | itemdesc | panel [16, 464, 382, 536]; rows x 68, top 468, cap 12.5, pitch 17; icon [24, 476, 56, 508] |
| chat_log_static | chatlog | panel [16, 539, 1150, 704]; rows x 21, top 543, cap 12, pitch 16 |
| party_solo | chatlog | panel [1152, 670, 1264, 704]; title x 1196, top 669, cap 6; name x 1171, top 679, cap 10; hp_bar [1180, 683, 1252, 690]; mp_bar [1203, 693, 1257, 699] |
| party_two | party2 | panel [1152, 650, 1264, 704]; title x 1193, top 648, cap 7; member1_hp [1180, 663, 1252, 671]; member1_mp [1203, 673, 1257, 678]; member2_hp [1181, 684, 1253, 692]; member2_mp [1204, 694, 1258, 699] |
| compass_static | chatlog | compass [50, 477, 129, 517]; clock x 39, top 523, cap 9; moon [26, 522, 36, 534] |
| drop_confirm | dropconfirm | item_panel [1152, 46, 1264, 90]; confirm_panel [1152, 124, 1264, 166]; rows x 1170, top 131, cap 9.5, pitch 16; cursor [1136, 146, 1168, 162] |
| equipset_list | equipset | panel [1152, 44, 1264, 378]; rows x 1174, top 54, cap 10, pitch 16; title x 1179, top 47, cap 6; cursor [1137, 54, 1164, 70] |
| equipset_options | equipset_options | panel [1057, 55, 1160, 193]; rows x 1076, top 61, cap 9, pitch 16; title x 1091, top 54, cap 6; cursor [1042, 61, 1074, 77] |
| equipset_edit | equipset_edit | grid_panel [16, 49, 197, 238]; list_panel [200, 49, 383, 237]; lower_panel [16, 240, 383, 296]; grid_cell [39, 57, 73, 91]; grid_cell_next [73, 57, 107, 91]; rows x 222, top 75, cap 11, pitch 18; scroll_track [376, 50, 383, 236]; scroll_thumb [376, 50, 383, 139] |
| macro_palette_ctrl | palette_ctrl | panel [16, 48, 877, 90]; cell [19, 51, 99, 83]; cell_next [106, 51, 186, 83] |
| macro_palette_alt | palette_alt | panel [16, 48, 877, 90]; cell [19, 51, 99, 83]; cell_next [106, 51, 186, 83] |
| config_chat_filters | config_chatfilters | panel [16, 48, 382, 296]; header x 25, top 55, cap 9; rows x 83, top 70, cap 11, pitch 16; cursor [20, 69, 48, 85]; scroll_track [375, 50, 382, 295]; scroll_thumb [375, 51, 382, 113] |
| config_effects | config_effects | panel [16, 48, 382, 296]; header x 25, top 55, cap 9; rows x 83, top 70, cap 11, pitch 16; cursor [20, 69, 48, 85]; scroll_track [375, 50, 382, 295]; scroll_thumb [375, 51, 382, 238] |
| config_misc | config_misc | panel [16, 45, 382, 344]; header x 24, top 56, cap 9; rows x 36, top 83, cap 9, pitch 16 |
| config_misc2 | config_misc2 | panel [16, 45, 382, 360]; header x 24, top 56, cap 9; rows x 36, top 83, cap 9, pitch 16 |
| config_misc3 | config_misc3 | panel [16, 45, 382, 332]; header x 24, top 56, cap 9; rows x 36, top 82, cap 9, pitch 16 |
| config_misc4 | config_misc4 | panel [16, 45, 382, 296]; header x 24, top 56, cap 9; rows x 36, top 81, cap 9, pitch 15 |
| config_mousecam | config_mousecam | panel [16, 45, 382, 296]; header x 24, top 54, cap 9; rows x 36, top 83, cap 9, pitch 19 |
| config_global | config_global | panel [16, 45, 382, 296]; header x 25, top 56, cap 9; rows x 36, top 83, cap 9, pitch 16 |
| config_gamepad | config_gamepad | panel [16, 45, 440, 526]; rows x 30, top 81, cap 9, pitch 22 |
| windows_shared | windows_shared | panel [16, 45, 382, 296]; rows x 36, top 83, cap 9, pitch 15 |
| windows_window1 | windows_w1 | panel [16, 45, 382, 296]; rows x 36, top 83, cap 9, pitch 16 |
| windows_window2 | windows_w2 | panel [16, 45, 382, 296]; rows x 36, top 83, cap 10, pitch 16 |
| config_log_window1 | log_w1_chat | panel [16, 48, 382, 296]; rows x 81, top 69, cap 13, pitch 16; cursor [19, 69, 50, 85] |
| fontcolors_chat | fontcolors_chat | preview_panel [16, 49, 382, 103]; list_panel [16, 106, 382, 311]; rows x 47, top 111, cap 13, pitch 18; cursor [8, 111, 37, 127]; scroll_track [375, 107, 382, 309]; scroll_thumb [375, 109, 382, 277] |
| fontcolors_editor | fontcolors_editor | editor_panel [16, 48, 382, 105]; slider_r [236, 61, 306, 68]; slider_g [236, 72, 306, 80]; slider_b [236, 82, 306, 90]; ok [308, 59, 341, 92]; cancel [344, 59, 377, 92] |
| config_font_colors_list | config_fontcolors | panel [1152, 44, 1264, 138]; rows x 1170, top 54, cap 9, pitch 16 |
| config_windows_list | config_windows | panel [1152, 44, 1264, 106]; rows x 1170, top 54, cap 10, pitch 16.5 |
| config_log_list | config_log | panel [1152, 44, 1264, 106]; rows x 1170, top 54, cap 10, pitch 17 |
| abilities_menu | abilities | panel [1152, 44, 1264, 154]; rows x 1170, top 55, cap 9, pitch 16; title x 1183, top 46, cap 7; cursor [1136, 54, 1164, 70] |
| job_levels | job-levels | panel [131, 48, 382, 168]; heading_band [131, 48, 382, 63]; rows x 141, top 68, cap 9, pitch 14 |
| combat_skills | combat | panel [131, 48, 382, 182]; heading_band [131, 48, 382, 63]; rows x 141, top 68, cap 9, pitch 14 |
| craft_skills | craft | panel [131, 48, 382, 210]; heading_band [131, 48, 382, 63]; rows x 141, top 68, cap 10, pitch 14 |
| currencies_scrolled | currencies-scrolled | panel [16, 48, 382, 296]; rows x 59, top 62, cap 12, pitch 29; cursor [25, 269, 34, 276] |
| treasure_popup_castlot | treasure_castlot | pool_panel [16, 48, 198, 238]; popup [148, 54, 261, 93]; rows x 171, top 60, cap 9, pitch 17; cursor [139, 59, 166, 75] |
| treasure_popup_pass | treasure_pass | pool_panel [16, 48, 198, 238]; popup [148, 54, 261, 93]; rows x 171, top 61, cap 9, pitch 15; cursor [140, 75, 166, 91] |
| software_keyboard | softkeyboard | panel [16, 581, 350, 669]; first_key [41, 592, 55, 606]; rows x 43, top 593, cap 9.5, pitch 17; title x 269, top 580, cap 7 |
| linkshell_naming_focus | lsname_focus | form_panel [16, 48, 382, 104]; list_panel [16, 107, 382, 296]; name_field [57, 61, 223, 89]; icon [23, 61, 57, 92]; slider_r [228, 62, 305, 70]; slider_g [228, 72, 305, 80]; slider_b [228, 82, 305, 90]; ok [309, 60, 340, 92]; cancel [344, 60, 378, 92] |
| linkshell_naming_ok | lsname_ok | form_panel [16, 48, 382, 104]; list_panel [16, 107, 382, 296]; name_field [57, 61, 223, 89]; icon [23, 61, 57, 92]; slider_r [228, 62, 305, 70]; slider_g [228, 72, 305, 80]; slider_b [228, 82, 305, 90]; ok [309, 60, 340, 92]; cancel [344, 60, 378, 92] |
| linkshell_naming_cancel | lsname_cancel | form_panel [16, 48, 382, 104]; list_panel [16, 107, 382, 296]; name_field [57, 61, 223, 89]; icon [23, 61, 57, 92]; slider_r [228, 62, 305, 70]; slider_g [228, 72, 305, 80]; slider_b [228, 82, 305, 90]; ok [309, 60, 340, 92]; cancel [344, 60, 378, 92] |
| monstrosity_species | species | list_panel [314, 48, 495, 256]; rows x 333, top 56, cap 11, pitch 18; title x 137, top 27, cap 11; cursor [287, 52, 314, 70]; grid_panel [130, 50, 312, 256]; icon [154, 59, 186, 91]; grid_cell [154, 97, 186, 129]; grid_cell_next [188, 97, 220, 129] |
| monstrosity_faculties | faculties_list | list_panel [314, 50, 495, 258]; rows x 333, top 56, cap 11, pitch 18; cursor [286, 108, 316, 124]; detail_panel [130, 262, 496, 316]; cost_panel [16, 262, 128, 350]; grid_panel [130, 50, 312, 256]; icon [154, 59, 186, 91]; grid_cell [154, 97, 186, 129]; grid_cell_next [188, 97, 220, 129] |
| monstrosity_removeall | removeall | prompt_panel [130, 610, 382, 698]; yes_button [188, 676, 252, 692]; no_button [285, 676, 372, 692]; rows x 135, top 616, cap 12 |
| monstrosity_naming | naming_open | word_panel [314, 48, 495, 258]; rows x 320, top 74, cap 11, pitch 18; submenu_panel [1152, 48, 1264, 90]; grid_panel [130, 50, 312, 256]; icon [154, 59, 186, 91]; grid_cell [154, 97, 186, 129]; grid_cell_next [188, 97, 220, 129] |
| monstrosity_naming_focus | naming_focus | word_panel [314, 48, 495, 258]; rows x 320, top 74, cap 11, pitch 18; submenu_panel [1152, 48, 1264, 90]; grid_panel [130, 50, 312, 256]; icon [154, 59, 186, 91]; grid_cell [154, 97, 186, 129]; grid_cell_next [188, 97, 220, 129] |
| monstrosity_naming_row2 | naming_row2 | word_panel [314, 48, 495, 258]; rows x 320, top 73, cap 11, pitch 18; submenu_panel [1152, 48, 1264, 90]; grid_panel [130, 50, 312, 256]; icon [154, 59, 186, 91]; grid_cell [154, 97, 186, 129]; grid_cell_next [188, 97, 220, 129] |
| monstrosity_status | mstatus | panel [16, 18, 128, 316]; menu [1152, 48, 1264, 270] |
| monstrosity_type_filter | typefilter | filter_menu [1152, 50, 1264, 372] |
| monstrosity_cost_filter | costfilter | filter_panel [1152, 48, 1264, 162] |
| friend_messages | friendmsg | panel [16, 48, 382, 296]; menu_panel [1152, 54, 1264, 106] |
| search_name_edit | name_edit | panel [1152, 48, 1264, 116] |
| search_level_edit | level_edit | panel [1152, 48, 1264, 132] |
