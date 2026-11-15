# Config page observations

Observable specification for the original Config pages that Kuluu draws through
`kuluu_render::hud::config_page`. Trial paths and history are in Beads
(kuluu-next-vxne, kuluu-next-ctw2.1).

## Evidence identity

| Trial | Reference | Game | Profile | Scenario |
| --- | --- | --- | --- | --- |
| Control vocabulary | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyfivr, Southern San d'Oria, 2026-11-15 |
| Gameplay help and cursor | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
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

## Not observed

- Mouse drag and click on pills and sliders.
- The key repeat delay in milliseconds.
- The volume level-to-gain curve, and whether the volume is kept per
  character.
- Whether changing Auto-target on the page sends the server flag that
  `/autotarget` sends.
- The Gamepad row, which opened nothing in the trial.
