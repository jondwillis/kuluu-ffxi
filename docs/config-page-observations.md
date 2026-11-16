# Config page observations

Observable specification for the original Config pages that Kuluu draws through
`kuluu_render::hud::config_page`. Trial paths and history are in Beads
(kuluu-next-vxne, kuluu-next-ctw2.1).

## Evidence identity

| Trial | Reference | Game | Profile | Scenario |
| --- | --- | --- | --- | --- |
| Control vocabulary | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyfivr, Southern San d'Oria, 2026-11-15 |
| Gameplay help and cursor | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
| Gameplay consumers | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-15 |
| Misc. to Misc. 4 | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-15 |
| Mouse/Cam., Global | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
| Field enumeration | feca21f0 | 30261006_0 | baseline | `docs/feature-census-october-config-controls.json` |

Help text comes from the install's menu help table, `ffxi_dat::menu_text`
`MENU_HELP_FILE_ID` (`ROM/165/75.DAT` on the retail-2026-11 install). Each
index below was matched to the text the reference showed.

## Navigation

- World Commands page 2 > Config opens the category list at the right.
- Enter on a category opens its page in a window at the left. The category
  list stays drawn at the right.
- Up and Down move between fields and wrap at both ends.
- Between two choice rows the cursor keeps its option column, clamped to the
  last option of a shorter row. From a slider row it lands on a choice row's
  first option, even where the second option is applied.
- Enter on the Gamepad row opens nothing. The reference port's Gamepad page
  replaces FFXiPadConfig.exe and is not original in-game UI.
- Escape on a field row closes the page and returns to the same category row.
- Each page remembers its cursor, also after other pages were opened.
- The first open of a page in a session puts the cursor on the first field's
  first option.

## Help bar

- The title cell shows the category name, for example "Gameplay".
- The help line follows the field under the cursor. On a choice row it follows
  the option under the cursor, not the applied option.

## Controls

### Choice rows

- Options are pills in one row.
- Left and Right move the cursor between options and wrap at both ends. They
  do not apply.
- Enter applies the option under the cursor.
- A red underline marks the applied option. It can differ from the cursor
  option.

### Sliders

- A slider is a track between knobs, with "Min" and "Max" marks on volume
  sliders and a coloured R, G or B letter on gamma sliders.
- Enter grabs the slider and hides the pointer. Left and Right then step one
  level. Left and Right on a slider that is not grabbed do nothing.
- Volume and gamma sliders have about 100 levels. Gamma opens at half fill and
  50 Left presses empty the red slider.
- Steps clamp at both ends.
- A held key repeats about 14 steps a second after a short delay.
- The value applies during the edit. Escape releases the grab and keeps the
  value. A second Escape closes the page.

## Gameplay

Window title "Game Settings". Fields in cursor order:

| Section | Label | Placement | Control | Initial | Help (75.DAT) |
| --- | --- | --- | --- | --- | --- |
| Controls | Auto-target during battle | after heading | ON / OFF | ON | 155 / 156 |
| Sound | Sound Effects Volume | beside heading | slider, Min/Max | full | 159 |
| Sound | Music Volume | own line | slider, Min/Max | full | 160 |
| Gamma Adjustment | R | at control | slider | half | 162 |
| Gamma Adjustment | G | at control | slider | half | 163 |
| Gamma Adjustment | B | at control | slider | half | 164 |
| Inventory | Sort | own line | ON / OFF | OFF | 671 / 672 |
| Inventory | Type | own line | Type 1 / Type 2 | Type 1 | 988 / 989 |

The initial values are the values the trial characters showed on their first
visit. They are not proven defaults of a new character.

### Gameplay consumers

Trial: pin 4cb22de, game 30261102_0, launcher baseline, 1280x720, Shadecheck
(charid 7), Bibiki Bay, 2026-11-15. Frames and the packet log are listed in
kuluu-next-vxne.5.

- No Gameplay field change sends a packet. Opening and closing Config sends
  none either.
- Values persist per character in `USER/<charid hex>/cnf.dat`, written at
  shutdown. Gamma R, G and B are u32 LE at 0xB0, 0xB4 and 0xB8 (0 to 100,
  default 50). Inventory Sort is a u32 at 0x228 (1 = ON). The Type offset is
  not isolated.
- The Items list shows a client display order. Server slots never change.
  The order persists per character in `USER/<charid hex>/is.dat`.
- Sort ON: each item arrival sends ITEM_STACK (c2s 0x03A, container byte 0,
  three zero bytes) about 0.4 s after the server's 0x020/0x01D. Sort OFF
  sends nothing on arrival; the new item is appended to the display order.
- Items > Options > Auto > Yes sends the same 0x03A, with Sort ON or OFF.
  Manual moves send nothing.
- Type 1 re-sorts the display order on arrival and on Auto. Category order:
  general items (crystals first), weapons, armor, then materials. Inside a
  category the order is ascending item id.
- Type 2 sends the same 0x03A but did not change the display order, on
  arrival or on Auto. New items were appended. Its name sort and stacking
  were not observable against this LSB server.
- Selecting Sort ON or a Type does not re-sort until the next arrival or Auto.
- Gamma changes the 3D scene only. UI windows, text and slider fills keep
  their pixels. Lowering R lowers the red channel of the scene; all three at
  maximum lighten it. The change is live while the slider is grabbed.

## Other field pages

The window title is the category name, except Mouse/Cam., titled
"Mouse/Camera". Navigation, wrap and the column clamp are as on Gameplay.
Placement "heading" means the section heading is the label and the options
stand on the next line. Choice values are option positions, except ON/OFF
rows, where ON is 1.

### Misc.

| Section | Label | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- | --- |
| Damage Display | On-screen damage display | own line | Log / Both / Screen | Both | 165 / 166 / 174 |
| Misc. | Character Information | own line | Show / Hide | Show | 167 / 168 |
| Shadows | | heading | High / Normal / Off | Normal | 176 / 177 / 178 |
| Weather Effects | | heading | ON / OFF | ON | 179 / 180 |
| Character Models Displayed | | heading | slider, Min/Max | full | 181 |
| Icon Type | | heading | 1 / 2, round buttons | 2 | 696 / 697 |
| PC Armor Display | | heading | Normal / Static | Normal | 712 / 713 |

### Misc. 2

| Section | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- |
| Clipping Plane | heading | slider, Min/Max | full | 206 |
| Footstep Effects | heading | ON / OFF | ON | 207 / 208 |
| Animation Frame Rate | heading | slider, Min/Max | full | 209 |
| Keyboard Size | heading | Full / Compact 1 / Compact 2 | Compact 2 | 145 / 146 / 686 |
| Background Aspect Ratio | heading | slider, Min/Max, value text "(16:9)" | about 60% | 212 |
| Key Assignment | heading | Movement / Commands / Default buttons | none | 151 / 152 / 153 |
| Macro Palette Size | heading | Full / Compact | Full | 687 / 687 |
| Macro Palette Position | heading | Dynamic / Static | Dynamic | 688 / 689 |

- Key Assignment holds no value and draws no underline. Movement and
  Commands open a "Keyboard" window with a key list. Escape returns to the
  same button.
- While the cursor is on Compact 1, a key layout preview overlays the lower
  left of the window.
- Entries 146 and 154 hold the same text, as do 152 and 278.

### Misc. 3

| Section | Label | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- | --- |
| Weapon Effect | | heading | ON / OFF | ON | 917 / 918 |
| Style Lock | | heading | Normal / Static | Normal | 920 / 919 |
| Area Display | | heading | ON / OFF | ON | 929 / 930 |
| Target Expressions | | heading | ON / OFF | ON | 942 / 943 |
| Status Icons | Party Icon Display | own line | ON / OFF | ON | 944 / 945 |
| Status Icons | Timer Display | own line | ON / OFF | ON | 946 / 947 |
| Furniture Camera Collision | | heading | ON / OFF | ON | 948 / 949 |

### Misc. 4

| Section | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- |
| Software Keyboard | heading | Off / Full / Compact | Off | 986 / 147 / 148 |
| Term Filter | heading | On / Display Name Only / Off | Off | 1088 / 1090 / 1089 |

- Compact is drawn grey. The cursor still rests on it and shows its help.
- The window keeps its height; the space below the two rows is blank.

### Mouse/Cam.

| Section | Label | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- | --- |
| Mouse Control | | heading | Type 1 / Type 2 | Type 1 | 213 / 214 |
| Screen Edge Panning | | heading | ON / OFF | OFF | 215 / 216 |
| Camera View | | heading | Normal / Chase Cam | Normal | 217 / 218 |
| Third-Person Camera | Y Axis | at control | Normal / Inverted | Inverted | 219 / 220 |
| Third-Person Camera | X Axis | at control | Normal / Inverted | Inverted | 219 / 221 |
| First-Person Camera | Y Axis | at control | Normal / Inverted | Normal | 222 / 223 |
| First-Person Camera | X Axis | at control | Normal / Inverted | Normal | 222 / 224 |

### Global

| Section | Label | Placement | Options | Initial | Help |
| --- | --- | --- | --- | --- | --- |
| Language Filter | Chat Language Filter | own line | ON / OFF | ON | 182 / 182 |
| Auto-Disconnect | Idle time (min.) until auto-disconnect | own line | 10 / 20 / 30 / 40 / 50 / 60 / OFF, narrow pills | OFF | 183 for each |

## Submenu categories

Windows, Log and Font Colors replace the category list at the right with a
submenu under the same "Config" title. Up and Down wrap. The first open puts
the cursor on the first row. Escape from a page or list returns to the
submenu row that opened it; a second Escape returns to the category row.
Evidence: pin 4cb22de, game 30261102_0, launcher baseline, 1280x720,
Surveyref, West Ronfaure, 2026-11-15.

| Submenu | Help title | Rows (help 75.DAT) |
| --- | --- | --- |
| Windows | Windows | Shared 894, Window 1 895, Window 2 895 |
| Log | Log Settings | Window 1 905, Window 2 905, Default 906 |
| Log > Window 1 or 2 | Log Settings | Chat 901, For Self 902, For Others 903, System 904 |
| Font Colors | Font Colors | Chat 234, For Self 235, For Others 236, System 237, Default 238 |

For Self and System help: the table spells "Desginate"; the screen spelling
was not legible.

### Windows pages

"Window Settings (Shared)": Log Window: Multi-window Vertical / Horizontal /
OFF (914, 915, 897; OFF applied) and Timestamp 00:00 / 00:00:00 / OFF (924,
925, 899; OFF applied), each label on its own line. Window Type: eight small
round pills 1 to 8 (198 to 205; 1 applied); the heading is the label. Window
Effect: ON / OFF (710, 711; ON applied). Down from Timestamp 00:00:00 landed
on Window Type 4.

"Window Settings (Window 1)" and "(Window 2)": Log Window: Reactive window
sizing ON / OFF (184, 185; ON), then sliders with Min and Max marks:
Maximum lines displayed (683; value text "10", about half fill), Minimum
lines displayed (684; "0", empty), Window Width (685; full, no value text),
Resize Time (197; about 6 % fill, no value text).

### Log Chat list

Title strip "Log Settings (Window 2)" with a red arrow at each end. Left and
Right switch between Window 1 and Window 2 and keep the row. Thirteen rows,
each with an ON or OFF chip: Immediate vicinity ("Say"), Tell target only
("Tell"), All party members ("Party"), Linkshell group ("Linkshell"),
Linkshell group 2 ("Linkshell 2"), Assistance in Japanese ("Assist J"),
Assistance in English ("Assist E"), Unity group ("Unity"), Emotes, Messages
("Message"), NPC conversations, Wide area ("Shout"), Extremely wide area
("Yell"). Help 907 on every row. Down at the last row stays. The trial
character showed every Window 1 row OFF and every Window 2 row ON.

### Font Colors Chat list

The same thirteen rows, ten visible, with a scroll bar; Down clamps. A frame
above the list shows a sample line in the row's colour, for example
`Player: Color of "say" text` (white) and `Player: Color of "yell" text`
(salmon). Help 488. Enter opens the RGB editor in that frame: the sample cut
to "Player: Color of ...", R, G and B bars with red, green and blue fills,
an OK button and a Cancel button. Help 489 on the bars, 490 on OK, 491 on
Cancel. Down cycles R, G, B and back to R. Right from a bar goes to OK, Right
again to Cancel, Left back to OK. Up on OK stays. Enter on Cancel closes the
editor with no change. Escape from the list returns to the submenu.

## Not observed

- Mouse drag and click on pills and sliders.
- The key repeat delay in milliseconds.
- The volume level-to-gain curve, and whether the volume is kept per
  character.
- Whether changing Auto-target on the page sends the server flag that
  `/autotarget` sends.
- Whether a Config field and the slash command for the same switch, such as
  Timer Display and `/statustimers`, share one state.
- The Background Aspect Ratio value text at other levels.
- Enter on the greyed Software Keyboard Compact option.
- Submenu categories: For Self, For Others and System pages; both Default
  rows; Enter on a Log list row; the RGB slider grab, its range and step;
  Left from OK; Escape inside the editor; the Window Width and Resize Time
  scales; the Maximum lines range.
