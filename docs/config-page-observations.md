# Config page observations

Observable specification for the original Config pages that Kuluu draws through
`kuluu_render::hud::config_page`. Trial paths and history are in Beads
(kuluu-next-vxne, kuluu-next-ctw2.1).

## Evidence identity

| Trial | Reference | Game | Profile | Scenario |
| --- | --- | --- | --- | --- |
| Control vocabulary | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyfivr, Southern San d'Oria, 2026-11-15 |
| Gameplay help and cursor | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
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
