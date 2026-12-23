# Config page observations

Observable specification for the original Config pages that Kuluu draws through
`kuluu_render::hud::config_page`. Trial paths and history are in Beads
(kuluu-next-vxne, kuluu-next-ctw2.1).

## Evidence identity

| Trial | Reference | Game | Profile | Scenario |
| --- | --- | --- | --- | --- |
| Control vocabulary | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyfivr, Southern San d'Oria, 2026-11-15 |
| Gameplay slider re-trial | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Southern San d'Oria, 2026-11-20 |
| Gameplay help and cursor | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
| Gameplay consumers | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-15 |
| Misc. to Misc. 4 | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-15 |
| Mouse/Cam., Global | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Surveyref, West Ronfaure, 2026-11-15 |
| Background Aspect Ratio levels | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-16 |
| Font Colors groups, colour editor, Default rows, Log lists, Windows slider scales | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-16 |
| Chat log consumers | pin 4cb22de | 30261102_0 | launcher baseline, 1280x720 | Shadecheck, Bibiki Bay, 2026-11-15 and 2026-11-16 |
| Field enumeration | feca21f0 | 30261006_0 | baseline | `docs/feature-census-october-config-controls.json` |
| Keyboard control vocabulary re-trial | pin 4cb22de | 30261102_0 | launcher baseline (frame pacing divisor 4, 15 FPS), 1280x720 | Lobbyrone, Selbina, 2026-12-21 |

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
- The value applies during the edit. Enter and Escape each release the grab
  and keep the value on Gameplay. Escape from an ungrabbed row closes the page.
- Up and Down leave the Gameplay slider grabbed and keep the cursor on its row.

### Gameplay sound slider re-trial

Open Commands page 2, Config, and Gameplay. Move down to Sound Effects Volume.
A Left tap leaves its full value unchanged. Press Enter and tap Left eight
times. Both clients hide the cursor and reduce the fill to about 92%.
Escape releases the slider at that value. In a second pass, Down while grabbed
leaves the same row active. Enter also releases it and keeps its value.
Escape returns to the Gameplay category. Reopen Gameplay to see the cursor
on Sound Effects Volume and the reduced fill. Restore the slider to full
with eight Right taps while grabbed.

The paired trial frames are listed in kuluu-next-ctw2.1. The reference ran
runtime 0.2.40 at 30 FPS with the launcher's baseline settings, normal game
fonts and textures, empty DAT overrides, the built-in control addon only,
and dummy audio. Kuluu ran executable SHA-256
`dc37993b080d3921340915da397ce2d9ef5bbc97ad957dd31cd4906b207b0677`, with
baseline menus, isolated Minimum graphics at 30 FPS and the same game
install. The Kuluu fixture was Shadenative in West Ronfaure, with a
1280×720 logical window and 2560×1440 backing capture. Both clients were
muted. The comparison covers menu behavior and visible state in one session.

The unpacked November `FFXiMain.dll` confirms these controls come from the
original client. The original Config category dispatcher at `0x10197d40`
opens the Gameplay window `conf2win`. Its handler at `0x10198a40` handles
confirmation, cancellation, and 0–100 volume and gamma steps. The reference
host's `modern.c` wraps category dispatch for Advanced and Gamepad.
Square Enix documents the original keyboard route and changes to retail
Config defaults. The paired trial establishes values for its fixtures.
[Key Assignment update](https://www.playonline.com/comnewsus/200310210583.html)
[July 2026 default changes](https://forum.square-enix.com/ffxi/threads/threads/threads/threads/threads/64429-July-9-2026-%28JST%29-Version-Update?mode=linear&p=676223&s=11f5f0e33d5e893160c44379cf3d64b9)

### Keyboard control vocabulary re-trial (2026-12-21)

Reference-only run on the baseline profile. Kuluu did not run in this trial.
The launch used frame pacing divisor 4 (15 FPS), not the baseline 30 FPS.
Visible states, help text, step counts, wrap and clamp do not depend on frame pacing.
The repeat timing below is a lower bound until a 30 FPS launch confirms it.
Full table with frame locators: `artifacts/ctw2-config-controls-20261221/result.json`.

| Control kind | Keys | Steps | Focus and applied mark | Help |
| --- | --- | --- | --- | --- |
| Category list (14 rows) | Up, Down, Enter, Escape | One row per press; wraps 0 to 13 and 13 to 0 | Orange pill and pointer arrow | One string per category; "Config" in the title cell on the list |
| On/off toggle | Left, Right move focus with wrap; Enter applies | 2 options | Focus pill and arrow; red underline on the applied option | Follows the focused option; some pairs share one string |
| Choice row (pills) | Left, Right move focus with wrap; Enter applies; Left and Right never apply | 2, 3 or 7 options; wraps both ends | Focus pill and arrow; red underline on applied | Follows focused option; long strings clip at the title cell or screen edge |
| Volume slider | Enter grabs; Left, Right step; Enter or Escape releases and keeps value; Up, Down keep the grab | 100 levels; track x=104..295 (191 px), 1.91 px per level; clamps both ends | Pointer hides while grabbed; Min and Max marks | Constant for the field |
| Gamma slider | Same as volume slider | 100 levels; same track; opens at half (fill edge x=199); clamps both ends | Coloured R, G or B letter, no Min/Max text | Constant: "Red gamma adjustment." and so on |
| Background Aspect Ratio slider | Enter grabs; Left, Right step; Enter or Escape releases and keeps value | 6 levels at 0, 20, 40, 60, 80 and 100% of track | Value text under the Max label updates live | Clipped both ends; visible text starts "ge the background screen proportions..." |
| Key Assignment button row | Left, Right move focus; Enter opens the dialog | One button per press | Focus pill and arrow; no red underline | "Assign keys for movement, cursor, and camera controls. (Compact keyboard only)" |
| Effects rows (reference port page) | Up, Down move; Left, Right and Enter toggle a pill | One row per press | Pill focus | Every row shows "Remove onscreen battle effects to improve frame rate." |

- Left and Right on an ungrabbed slider do nothing.
- Held-key repeat on volume: first repeat between 150 and 250 ms after key down, then about 14 to 15 steps a second.
  From full after one tap, holds of 150, 250, 350, 450, 550, 650, 800, 1000, 1300 and 1600 ms gave fill edges x=291, 289, 283, 276, 264, 251, 234, 211, 178 and 138 px.
  A 2000 ms hold reached empty (0). Each hold was a separate key down.
- Background Aspect Ratio labels in step order: (4:3) empty, (15:9) 20%, (15:10) 40%, (16:9) 60% initial, (16:10) 80%, (5:4) full.
- Auto-Disconnect has seven narrow pills: 10, 20, 30, 40, 50, 60 and OFF. All share "Automatically disconnect from server after specified time." Right on OFF wraps to 10.
- Software Keyboard Compact is drawn grey but can take focus and shows its help. Enter on it was not observed.
- Icon Type uses two round buttons, 1 and 2. Type 2 is marked "(Default)".
- Chat Language Filter ON and OFF share "Filter out words that could be interpreted as offensive."
- Effects and Advanced appear to be reference-port pages, not original in-game UI. The Effects help-bar title cell shows "Filter".
- Escape from an ungrabbed field row closes the page and returns to the category row.
  Escape from the list returns to Commands page 2 row 6 (Config).
  A reopened page puts the cursor on its last field.
- Focus-only moves were made on all other fields. Eight settings were changed and restored in the same session: Auto-target, Sound Effects Volume, Gamma R, Sort, Type, On-screen damage display, Background Aspect Ratio and Auto-Disconnect.
  The fixture dump verification shows the character row and login-added effect row restored.

### Gameplay pointer trial

Shadecheck opened Gameplay in La Theine Plateau on November 23, 2026.
The reference used November pin `4cb22de1`, baseline launch `baseline-8on89p66`, and the bounded pointer host from `kuluu-next-lg9.16`.
The game and menu rendered at 1280×720 and 30 FPS with original textures and empty overrides.

Inventory Type began at Type 1. Keyboard focus moved to Type 2 while the red underline stayed under Type 1.
Enter moved the underline to Type 2. A completed left click at (130,312) applied Type 1.
A click at (240,312) applied Type 2 again.

A left drag from (280,123) to (180,123) grabbed Sound Effects Volume and left the track full.
Eight Left taps then reduced the fill to about 92% without an intervening Enter.
Eight Right taps restored full volume. A final page reopen showed full volume and Type 1.
The coordinates describe this foreground host and capture geometry.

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
- Type 1 re-sorts the display order on arrival and on Auto. The order is
  ascending item DAT sort value, then item id
  (docs/items-auto-sort-observations.md).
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
| Background Aspect Ratio | heading | slider, Min/Max, six levels with value text (4:3), (15:9), (15:10), (16:9), (16:10), (5:4) | (16:9) | 212 |
| Key Assignment | heading | Movement / Commands / Default buttons | none | 151 / 152 / 153 |
| Macro Palette Size | heading | Full / Compact | Full | 687 / 687 |
| Macro Palette Position | heading | Dynamic / Static | Dynamic | 688 / 689 |

- Key Assignment holds no value and draws no underline. Movement and
  Commands open a "Keyboard" window with a key list. Escape returns to the
  same button.
- In a key list, pressing a key assigns it to the cursor row at once; Enter
  does nothing. The row's own key clears it. A key moves from the row that
  held it. The two lists are independent. The list opens on its first row
  and clamps at both ends. Full shows the same Movement rows as Compact 1.
- Default asks "Reset keyboard assignment to default?" with the cursor on
  No. Yes resets both lists and keeps Keyboard Size. Keyboard Size changes
  keep custom assignments. Details and frames:
  `docs/key-assignment-observations-20261124.json`.
- While the cursor is on Compact 1, a key layout preview overlays the lower
  left of the window. It shows "Move" keys W / A S D, "Move Camera/Cursor"
  keys I / J K L, and R Autorun, Y Confirm, F Select Window, H Heal,
  V Change View, N Cancel, , . Zoom, Z Toggle Walk/Run, space Open Input
  Window, - Open Menu, [ Screenshot, ] Hide Windows.
- Compact 2 was the trial character's saved choice, so the reference
  default is unobserved. Kuluu shows Full when no key preset is saved.

#### Compact keyboard key table (kuluu-next-vxne.8.4)

Observed on the pinned reference (baseline profile, runtime build of
2026-11-17, trial character Shadecheck, Southern San d'Oria) with the
control port: key chords injected through `keys`, state read from `state`,
`xi.game.autofollow` (`IsAutoRunning`, `IsFirstPersonCamera`) and internal
`capture` frames. Keyboard Size was set to Compact 1, then Compact 2, in
Config > Misc. 2 and restored to Compact 2 (the saved choice) afterwards.

Key Assignment lists, read from the scrolled windows at each size:

- Movement list, both sizes: W Move Up, S Move Down, A Move Left, D Move
  Right, I/K/J/L Menu Cursor and Camera Up/Down/Left/Right, four unbound
  Move Camera rows, . Zoom In, , Zoom Out, four unbound Menu/Target Cursor
  rows, Y Confirm, N Cancel, V Change View, R Autorun, H Heal, F Select
  Window, - Open Main Menu, Z Toggle Walk/Run, ] Hide/Show Window,
  [ Take Screenshot. Compact 2 adds E Turn Right and Q Turn Left as the last
  two rows; Compact 1 ends at Take Screenshot.
- Commands list, identical at both sizes: A Attack, I Items, M Magic,
  J Abilities, W Weapon Skills, B Pet Commands, Y Confirm, N Cancel, - Open
  Main Menu, F Select Window, ] Hide/Show Window, [ Take Screenshot, Z Toggle
  Walk/Run, . Zoom In, , Zoom Out, unbound Ranged Attack and Call For Help,
  E Equipment, V Change View, H Heal, C Check, S /Say, P /Party, T /Tell,
  L /Linkshell, R /Reply to tell, U /Unity, X /Linkshell2, Q /AssistE or
  /AssistJ.
- The Movement help line reads "(Only when using compact keyboard.)" in the
  list and "(Compact keyboard only)" on the Misc. 2 button.

Live key behaviour (no menu open, character in the world; "same" means the
Compact 1 and Compact 2 results matched):

| Input | Observed result |
| --- | --- |
| W | Runs forward. A, S, D run toward the camera's left, back and right; the heading jumps to that direction, so they are camera-relative moves, not tank turns. |
| H | Toggles heal (player status 33), same at both sizes. |
| V | Toggles first-person view (`IsFirstPersonCamera`), same. |
| F | Opens the log window (menu `logwindo`), same. |
| Y | With a target set, opens the target's action menu (`playermo`), same. |
| N | No world effect without a menu, same. |
| - | Opens the main menu (`menuwind`), same. |
| I, K, J, L | No position change. Frames before and after J and I show the camera yaw and pitch change, same. In the main menu K moves the cursor down, I up, J and L change page; Y confirms and N cancels, same. |
| Arrow keys | Turn the camera (frame difference), no movement, same. |
| , and . | Change the camera zoom (frame difference), same. |
| Q, E | Compact 2: heading changes in place, no position change. Compact 1: no effect. |
| Numpad 8/4/2/6 and Numpad 5 | Move the player and toggle first person at both compact sizes. |
| Z, C, M, B, S, P, T, L, R, U, X, O, G, A, I | No world effect as a bare key. |
| Ctrl or Alt with I, M, J, W, B, E | Opens Items (`inventor`), Magic (`magic`), Abilities (`ability`, also for W and B) and Equipment (`equip`), same at both sizes. |
| Ctrl or Alt with S, P, T, L, R, U, X, Q | Opens the chat line with `/say `, `/party `, `/tell `, `/linkshell `, `/tell ` (R), `/unity `, `/linkshell2 `, `/assiste `, same. |
| Ctrl or Alt with H, V, F | Same effect as the bare key. |
| Space, / | No chat line opened by injected keys. Unverified; text entry may need real character events. |
| [ and ] | Not exercised in the world. Listed as Take Screenshot and Hide/Show Window only. |
| R, Numpad 7 | No autorun was produced (`IsAutoRunning` stayed 0, no movement) in several tries. Unresolved: R is listed as Autorun. |
| Z | Toggle Walk/Run has no readable state here; unverified. |

Kuluu chord mapping (kuluu-next-n2df.7, kuluu-next-6vlq): every preset binds the
observed chords as Ctrl (primary) and Alt (alternate) plus the letter, in the
world only. I, M and E open Items, Magic and Equipment; J, W and B each open
Abilities, because the reference opened the same window for all three. S, P,
T, L, R, U, X and Q open the chat line with the observed prefix. H, V, F and Y add
heal, first person, the log window and the nearest NPC target. R prefills the
sender of the newest incoming Tell. Compact A and D run camera-relative without turning
the camera. Numpad 8/4/2/6 move and Numpad 5 toggles first person at both compact sizes.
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

Slider scales, one level for each press:

- Maximum lines: 4 to 20. The fill is the value over 20.
- Minimum lines: 0 to 20.
- Raising Minimum above Maximum raises Maximum with it. Lowering Maximum
  below Minimum lowers Minimum with it. The pushed slider does not return
  when the other moves back.
- Window Width: 11 levels, full at first.
- Resize Time: 28 levels, at level 2 at first.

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

### Log For Self, For Others and System lists

The same list shape. Enter flips the row's chip between OFF and ON at once;
the two windows are independent. For Self and For Others list the six rows
of the Font Colors groups below. System lists Battle Messages, Calls for
help and Basic system messages. Window 1 starts with these three groups ON
and Window 2 with them OFF.

### Default rows

Enter on Font Colors > Default or Log > Default opens a Yes/No box under the
submenu. The cursor starts on No each time. The help line is 239 for both.
The help title is "Default" for Font Colors; for Log the title cell shows
"Default Log S..." (cut). No and Escape return to the Default row with no
change. Yes returns there too and prints nothing. Font Colors Yes restores
every colour. Log Yes restores the list switches of both windows and leaves
Multi-window as it is.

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

### Font Colors For Self, For Others and System lists

The same page shape with no scroll bar. Each list opens with the cursor on
its first row, also after a visit to another page. Up and Down clamp.

| Group | Row | Sample |
| --- | --- | --- |
| For Self | HP/MP you recover | Player recovers 10 HP. |
| For Self | HP/MP you lose | Enemy hits Player for 1 point of damage. |
| For Self | Beneficial effects you are granted | Player gains beneficial effect. |
| For Self | Detrimental effects you receive | Player receives detrimental effect. |
| For Self | Effects you resist | No effect on Player. |
| For Self | Actions you evade | Enemy misses Player. |
| For Others | HP/MP others recover | Ally recovers 10 HP. |
| For Others | HP/MP others lose | Enemy hits Ally for 10 points of damage. |
| For Others | Beneficial effects others are granted | Ally gains beneficial effect. |
| For Others | Detrimental effects others receive | Ally receives detrimental effect. |
| For Others | Effects others resist | No effect on Enemy. |
| For Others | Actions others evade | Enemy misses Ally. |
| System | Standard battle messages | Player starts casting Spell. |
| System | Calls for help | Player calls for help! |
| System | Basic system messages | Player's craft skill rises 0.1 points! |

Initial colours were read from the editor's bar lengths only: white for most
rows, pale cyan for recovery, pink for loss, pale yellow for resists and the
System rows, pink-violet for Calls for help.

### Colour editor

- A bar has 64 levels: 63 presses take it from empty to full. It clamps.
- The sample brightens about 8 of 255 for each level and is at full
  brightness from about half the bar.
- Left and Right walk the ring bars, OK, Cancel and wrap both ways. They
  enter the bars on G from OK and from Cancel.
- Up and Down cycle R, G and B with wrap. On OK and Cancel they do nothing.
- Enter grabs a bar: the pointer hides and Left and Right step the level.
  A held key repeats about 15 times a second after about 0.3 s.
- Escape on a grabbed bar releases it and keeps the level. Escape with no
  grab closes the editor and discards the edit.
- OK stores the colour; the list sample shows it.
- The next editor opens with the cursor where it was last, for any row of
  any group.
- The header sample is cut by drawn width with "...", for example
  "Player starts cas...".

### Chat log consumers

Trial: pin 4cb22de, game 30261102_0, launcher baseline, 1280x720, Shadecheck
(charid 7), Bibiki Bay, 2026-11-15 and 2026-11-16. Frames and measurements
are listed in kuluu-next-vxne.3.

Multi-window:

- The field applies at once, also while Config is open.
- OFF: one log window with every line. Its frame label is the chat mode,
  for example "Say".
- Vertical: two frames at their own widths on the same bottom-left anchor.
  The upper frame is labelled "Window2", the lower "Window1:Say".
- Horizontal: Window 1 at the left at its width. Window 2 starts at
  Window 1's right edge; at full widths it runs off the screen.
- Back to OFF shows every line merged again. Wrapping done at arrival stays.
- Selecting Vertical redraws both windows at their maximum lines; each then
  grows and shrinks on its own lines and timer.
- No Config change sends a packet. Opening and closing Config sends none.

Log routing:

- With two windows, a window shows a chat line when the Log > Chat row of
  its channel is ON for that window. A line can show in both windows.
- Defaults: Window 1 shows For Self, For Others and System and no chat;
  Window 2 shows chat only. /echo, /random, /check, area and login lines
  went to Window 1.
- Routing is a view filter: a line leaves a window's history when its row
  goes OFF.

Window 1 and Window 2 pages, Reactive window sizing ON:

- Each new line adds one row, up to Maximum lines: rows = min(Maximum,
  current rows + new lines). The window shows the newest lines.
- An idle window removes its oldest row at a fixed interval, with the bottom
  edge fixed, down to Minimum lines. At zero rows the window is not drawn.
  The interval restarts at each new line. Text does not fade.
- Seconds for each row: 3.07, 5.13, 13.3 and 30.8 at Resize Time levels 0,
  2, 10 and 27, that is about 3.07 + 1.027 x level.
- Idle and busy rows: Min 0 Max 10, 0 and 10; Min 3 Max 10, 3 and 10;
  Min 0 Max 4, 0 and 4; Min 3 Max 4, 3 and 4; Min 10 Max 20, 10 and 20.

Reactive window sizing OFF:

- The window is fixed at Maximum rows, idle or busy, with Config open or
  closed. Minimum has no effect.
- Switching Reactive ON starts the shrink timer.

Value changes and width:

- Any value change on a Window N page redraws Window N at once at
  max(Maximum, Minimum) rows; it then shrinks on the normal timer. Opening
  the page without a change draws nothing.
- Log > Default Yes redraws both windows at their maximum lines.
- Window Width moves the right edge about 76.5 px a level at 1280 px, from
  x 367 at level 0 to x 1132 at level 10. The left edge stays at x 16.
  Existing lines are clipped; new lines wrap at the new width.

Kuluu applies these rules through `hud::chat_log_settings::ChatLogSettings`.
Differences and limits:

- Window 1 is the Battle panel and Window 2 the Social panel. The Unified
  and Tabbed layouts take Window 1's settings. Multi-window OFF writes
  Unified; Kuluu's Tabbed layout reads as OFF until the player edits the
  field.
- Kuluu has no message class for battle, system and game lines yet. A
  window shows every line without a Log > Chat row when any For Self, For
  Others or System row is ON for it.
- A routing change also redraws the window. Only the Log > Default reset
  was observed to do that.
- Every Multi-window switch redraws the windows. The reference frames show
  them drawn at once after Vertical, Horizontal and OFF; the row count was
  measured for Vertical only.
- At full Window Width the window keeps the stack width the HUD grid gives
  it. Lower levels take the observed share of the screen width.
- Window Type and Window Effect are stored only.
- Not observed: the effect of an open chat input line on the log size.
  Kuluu keeps its own behaviour there.

## Message classes

Which log lines take each Font Colors row's colour. Evidence: pin 4cb22de,
game 30261102_0, launcher baseline, 1280x720, Shadecheck, Bibiki Bay,
2026-11-16. One row at a time was set to a pure colour; each line was matched
to its reference chat-log mode.

| Row | Log modes of the build's table | Caused messages observed (mode) |
| --- | --- | --- |
| For Self: HP/MP you recover | 30, 31 | Own Cure 7, HP recovery 24 and MP recovery 25 on you (31) |
| For Self: HP/MP you lose | 28 | Hit 1, critical 67, spell damage 2, weapon-skill damage 185 on you (28) |
| For Self: Beneficial effects you are granted | 56, 81, 101 | Gains effect 230, 266 (56); ability 100 and effect 280 (101) |
| For Self: Detrimental effects you receive | 57, 82, 102 | Ability on target 119, effects 236, 237 (57); 127, 242, 277 (102) |
| For Self: Effects you resist | 59 | Resist 85, no effect 189 and 283 on you (59) |
| For Self: Actions you evade | 29, 70, 84, 104 | Miss 15 on you (29); weapon-skill miss 188 (104) |
| For Others: HP/MP others recover | 22, 23, 24, 27, 34, 35, 42, 43, 162, 165, 187, 188 | Cure 7, recovery 24 and 25 on another (43); your own as actor (23) |
| For Others: HP/MP others lose | 20, 25, 32, 40, 163, 185 | Your hit (20); hit, critical, damage on another (40) |
| For Others: Beneficial effects others are granted | 60, 64, 86, 91, 106, 111, 175, 178, 183 | Gains effect 230, 266 on another (64); 100, 280 (111) |
| For Others: Detrimental effects others receive | 61, 65, 87, 92, 107, 112, 174, 176, 182 | 119, 236, 237 on another (65); 127, 242, 277 (112) |
| For Others: Effects others resist | 63, 67, 68, 69, 170, 189 | Your resisted effect (67); resist and no effect on another (69) |
| For Others: Actions others evade | 21, 26, 33, 41, 71, 72, 89, 94, 109, 114, 164, 173, 181, 184, 186 | Your miss (21); miss on another (41); weapon-skill miss (114) |
| System: Standard battle messages | 50, 51, 52, 55, 58, 62, 66, 80, 83, 85, 88, 90, 93, 100, 103, 105, 108, 110, 113, 122, 168, 169, 171, 172, 177, 179, 180 | Start casting 327 (50, 52); readies 43 (100, 110); potion use (90); cannot see (122) |
| System: Calls for help | 8, 16 | `calls for help!` (16) |
| System: Basic system messages | 121, 127-140 | Skill rise lines (129, 133) |

- The player's own hit and miss on a monster are For Others lines.
- Lines of modes 0, 1, 38, 123, 142, 191 and 200 kept their own colour.
- The row mode sets come from the build's fixed mode-to-colour table, checked live on 24 modes
  (docs/font-colors-mode-to-row-map-implement-1462-w15-20261222.json). It covers colour only;
  Window 1 and 2 routing is inferred to fit it.
- The caused messages were injected 0x028 actions in four actor/target relations
  (docs/font-colors-reference-mode-table-implement-1462-w12-20261222.json). They are synthetic
  provider evidence.
- The battle message table carries no log mode. The reference derives the mode from who acts on whom.

## Not observed

- Mouse drag and click on pills and sliders.
- The exact key repeat delay in milliseconds; the 15 FPS trial bounds the first repeat between 150 and 250 ms.
- The volume level-to-gain curve, and whether the volume is kept per
  character.
- Whether changing Auto-target on the page sends the server flag that
  `/autotarget` sends.
- Whether a Config field and the slash command for the same switch, such as
  Timer Display and `/statustimers`, share one state.
- Enter on the greyed Software Keyboard Compact option.
- Submenu categories: Enter on a grabbed colour bar; the stored colour
  levels behind the bar lengths; the Log list cursor on reopen; the full
  wording of the Log reset title.
