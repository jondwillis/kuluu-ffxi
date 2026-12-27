# Census surface: settings and bindable actions

Bead: kuluu-next-f6s0.68. Parent: kuluu-next-f6s0.
Built from the existing registers and scorecard. No new trials were run.
This page lists each setting and bindable action the registers record.
It maps each item to scorecard rows by scenario name, and lists the unmapped items.
A mapping names a row that covers the item. It does not mean the row is matched.

## Sources

- `docs/feature-census-config.json` (f6s0.1): 23 categories, 47 field records.
- `docs/feature-census-october-config-controls.json`, `-config-chat.json`, `-config-effects.json`, `-font-choices.json`, `-log-choices.json` (f6s0.3): selected-build field lists.
- `docs/feature-census-bindings.json` (f6s0.1): 45 reference observations. It lists 22 menu, 13 macro, 5 button-option, and 5 fishing rows.
- `docs/key-assignment-observations-20261124.json` (vxne.8.1): the Key Assignment windows.
- `docs/world-keyboard-*.md|json`, `docs/virtual-gamepad-software-keyboard-vibration-observations-20261202.json`.
- `docs/parity-scorecard/{config,input,keyboard,root-menu,targeting,chat,hud,lobby,movement}.json`.

## Part 1: Config settings

"Row" means a scorecard row in `config.json` unless a file is named.
Every page also has an "opens with reference fields" row. Those rows are matched for the 12 original pages.
They cover labels, order and choices. They do not cover what a setting does.

### Gameplay (8 fields)

| Field | Effect row |
| --- | --- |
| Auto-target during battle | Auto-target during battle ON/OFF (matched) |
| Sound Effects Volume, Music Volume | Sliders, audible level, retain-on-reopen (matched); pointer grab (different) |
| Gamma R, G, B | none |
| Inventory Sort, Type | Sort and Type reorder (matched); pointer applies Type (different) |

### Misc. (7), Misc. 2 (8), Misc. 3 (7), Misc. 4 (2)

| Field | Effect row |
| --- | --- |
| On-screen damage display | Log/Both/Screen rows (mixed; many different, needs-fix) |
| Character Information | Show/Hide and page-exit line (matched) |
| Shadows | High/Normal/Off ground shadow (different) |
| Weather Effects | ON/OFF particles (different) |
| Character Models Displayed | Clipping Plane and Models slider row (different) |
| Icon Type | Icon Type 1/2 rows (mixed) |
| PC Armor Display | Normal/Static on a remote gear change (matched) |
| Clipping Plane | slider row (different); Min versus 25 (matched) |
| Footstep Effects | puffs on snow (different) |
| Animation Frame Rate | Max (matched); Level 2/1/Min and four positions (different) |
| Keyboard Size | Keyboard Size and Key Assignment row (different); compact previews (matched) |
| Background Aspect Ratio | intentionally omitted (different, kuluu-next-vxne.91) |
| Key Assignment | see Part 2 |
| Macro Palette Size, Position | fields row (matched); macro rows in `macros.json` |
| Weapon Effect | ON and OFF rows (mixed; needs-fix vxne.6.9) |
| Style Lock | Static/Normal rows (mostly matched; initial value and 0x11B readback different) |
| Area Display, Target Expressions | fields row (matched); no separate effect row for either |
| Party Icon Display | missing and different rows |
| Timer Display | ON and OFF rows (matched) |
| Furniture Camera Collision | /furcc and Mog House rows (mixed) |
| Software Keyboard | Compact greyed, Full and pad R1 (different) |
| Term Filter | On/Display Name Only/Off rows (mixed) |

### Effects (18 fields)

| Field | Effect row |
| --- | --- |
| All effects during battle; the 16 source-to-target relation rows | You->you, You->monster, Monster->you, Party->monster rows (mixed). The other 12 relation pairs have no row. |
| Screen shaking | controller-vibration row only (input.json, different). Camera shake has no row. |

### Mouse/Cam. (7) and Global (2)

| Field | Effect row |
| --- | --- |
| Mouse Control Type 1/2 | Type 2 drag starts (different) |
| Screen Edge Panning | behavior (matched); pitch, focus loss, diagonals, inverted axes, Compact 1/Type 2/Chase Cam (different) |
| Camera View Normal/Chase Cam | choice row (different) |
| Third- and first-person X/Y axis | keyboard, mouse, stick sign rows (matched); drag distance and diagonal rate (different) |
| Chat Language Filter | ON/OFF rows (mixed; 3 missing) |
| Auto-disconnect idle time | 10-minute warning, input-reset and pause rows (mixed). Only 10 and OFF are exercised. Choices 20-60 have no row. |

### Windows (14 fields)

| Field | Effect row |
| --- | --- |
| Shared: Multi-window, Timestamp | split and timestamp rows (matched) |
| Shared: Window Type, Window Effect | Window Type patterns and opening presentation (different) |
| Window 1: Reactive sizing, Max/Min lines, Width, Resize Time | rows (matched) |
| Window 2: same five fields | none (rows name Window 1 only) |

### Chat Filters (55 rows)

- Channel rows (Say to Yell, 11 rows) have choice-set and visibility rows (matched).
- Battle rows 12-41 have bit-transmission rows (matched, rows 12, 13, 16, 17, 26, 38-40 tested).
- Observer-side hiding rows are mostly different, needs-fix. This includes foes 32-37, others 38-41, party and special rows.
- System Lv. 1-3 have three different rows.
- Untested row groups: allies 24-29, NPCs 42-45, synthesis and fishing results, Lot results and Campaign-Related Data.
- Spam rows have matched rows. Hold lifetime is different.

### Font Colors (26 rows) and Log routing

- Font Colors has 26 rows over four categories, plus a Default row and a colour editor.
  Rows exist for HP/MP others lose, Beneficial effects, 'No effect on' defaults, Assist J/E and Unity.
  The other rows have no effect row. This includes the colour editor, the Default reset, Chat Say/Tell/Party/Linkshell/Message/NPC, Detrimental, and Evade rows.
- Log routing has 4 categories per window, 8 instances. Each has sub-rows.
  Window default routing rows are matched. Custom routing rows are mixed.
  Resist and system lines are missing. For Others and For Self move rows are different.

### Port-only and out-of-reference

- Config > Advanced (9 port subcategories, 22 port fields) is a port addition. It is outside the baseline profile.
- Config > Gamepad replaces `FFXiPadConfig.exe`. The scorecard row is `excluded`.
- Title Config (music, volume, logout destination, aspect ratio, gamepad, display) is a lobby row. It is missing, needs-fix (lobby.json).
- Settings Management (File Slot, Save, Load, reset chord) has matched rows. The portable file-set round trip is different.
- Option slash commands (/statusparty, /furcc, /timestamp and others) persist per character. Their rows are matched.

## Part 2: Bindable actions

### Key Assignment lists (reference, vxne.8.1)

- Movement list: 30 rows under Compact 2, 28 under Full and Compact 1. The windows show 14 rows at a time.
- Commands list: 29 rows under all three sizes.
- A key belongs to one row in a list. Pressing the held key clears the row. Escape closes the window.
- Default has a Yes/No prompt. Default does not change Keyboard Size.
- Observed but not mapped to rows: letters, digits, period and comma are assignable.
- Not observed: Space, Tab, Backspace, function keys, numpad keys, modifiers, fixed menu keys, per-character or per-install storage.

Scorecard rows: four rows in `config.json` (Key Assignment fields, rebound key moves the character, active key map effects, compact previews).
Three are needs-fix. The compact-preview window row is matched.

### Per-action map

| Reference action | Row |
| --- | --- |
| Move Up/Down/Left/Right (W/S/A/D, Numpad) | movement.json Numpad rows (matched); input.json Compact layout rows (mixed) |
| Turn Left/Right (Q/E, Compact 2) | input.json Compact 1/2 row (matched) |
| Camera up/down/left/right | movement.json camera pitch (matched); input.json held with stick (different) |
| Zoom In/Out | input.json Numpad 9/3 (different); wheel rows (matched). Period/comma are inside the Compact row. |
| Menu cursor and Target cursor up/down/left/right | menu rows (matched). Target cursor has no row. |
| Confirm, Cancel | menu and gamepad rows (matched); Enter/Escape world rows (matched) |
| Change View (V) | root-menu.json Ctrl+V row (missing); first-person rows elsewhere |
| Autorun (R) | no key row. Only the /autorun typed command row (movement.json). |
| Heal (H) | input.json H lock/heal row (different); Ctrl+H row (missing) |
| Select Window (F) | none |
| Open Main Menu (minus) | menu.02 observation; no named scorecard row |
| Toggle Walk/Run (Z) | none |
| Hide/Show Window (Scroll Lock) | input.json Hide Windows (matched); pointer-hidden row (missing) |
| Take Screenshot | hud.json four screenshot rows (different) |
| Commands: Items, Magic, Abilities, Equipment | root-menu.json Ctrl+E/I/M and Ctrl+B/J/W (missing) |
| Commands: Chat /Say, /Party, /Tell, /Linkshell, /Unity, /Linkshell2, /AssistE/J | root-menu.json Ctrl+L,P,Q,R,S,T,U,X (missing) |
| Commands: Reply to tell | chat.json Ctrl+R rows (missing) |
| Commands: Attack, Weapon Skills, Pet Commands, Ranged Attack, Call For Help, Check | none |
| Alt+letter alternates | root-menu.json Alt+letter (missing) |

### Fixed shortcuts outside Key Assignment

| Input | Row |
| --- | --- |
| F1-F6 | targeting.json F1 and F2-F6 (matched) |
| F7, F8, F10 | targeting.json (missing); F8 observed in fishing |
| F9, F11, F12 alliance | targeting.json (missing, different) |
| Tab, Shift+Tab | Shift+Tab (different); plain Tab has no named row here |
| Ctrl+Y | keyboard.json (missing) |
| Ctrl+D, Ctrl+G | keyboard.json (matched) |
| Ctrl+A, C, K, O, Z | keyboard.json (matched, no action observed) |
| Ctrl+N | keyboard.json (different) |
| Ctrl+arrows and Alt+arrows, ground target | targeting.json (three missing rows) |
| Ctrl/Alt macro bars, Ctrl+arrows, set change | macros.json (15 matched, 5 different) |
| Macro button Options (numpad +), Copy | bindings.json options observations; macros.json rows |
| Numpad + in the log | chat.json (different) |
| Enter, Numpad Enter, Escape in the world | input.json and keyboard witness docs (matched) |
| Tab in the chat line (auto-translate) | chat.json (missing) |
| Shift+Alt+Ctrl+D reset chord | lobby.json (matched) |
| Fishing keys (Enter, Left/Right, Numpad 4/6, Escape) | bindings.json fish observations; fishing rows in the scorecard (not rechecked here) |
| Mouse buttons and wheel | input.json mouse rows (mixed) |

### Gamepad

- The reference has 13 pad functions in the Kuluu enum (Autorun, Ctrl and Alt macro bars, View, Heal lock, Cancel, Main Menu, Confirm, Active Window, Hide Windows, Logout, Screenshot, Open Chat).
  These names are Kuluu-side. The reference button assignments are unreconciled.
- Reference observed: R1 is pad function 12 and opens the Software Keyboard under Full.
- Scorecard: one mapping row (different), stick and D-pad rows (matched), dead-zone rows (different), vibration rows (different or missing).
- Axes, hotplug and remapping have no row.

## Part 3: Unmapped items

Config fields with no effect row:

1. Gamma R, G and B.
2. Area Display and Target Expressions effects.
3. Effects: 12 relation pairs and the Screen shaking camera effect.
4. Auto-disconnect values 20 to 60.
5. Windows > Window 2 numeric fields.
6. Font Colors: the colour editor, Default reset, and most of the 26 rows.
7. Chat Filters rows for allies, NPCs, synthesis, Lot results and Campaign data.
8. Macro Palette Size and Position effects beyond the fields row.

Bindable actions with no row:

1. Autorun key, Select Window, Toggle Walk/Run, Open Main Menu key.
2. Commands list: Attack, Weapon Skills, Pet Commands, Ranged Attack, Call For Help, Check.
3. Target cursor keys.
4. Reference pad button assignments, axes, hotplug and remapping.
5. Assignability of unobserved keys, and storage scope (character or install).
6. Hardcoded shortcuts outside the observed set. A static enumeration is not done.

Not enumerated at all:

- Launcher-level reference settings (resolution, padmode flags, FPS divisor).
- Title-screen Config contents beyond one missing lobby row.

## Dispositions and next checks

- Both registers (`feature-census-config.json`, `feature-census-bindings.json`) are now mapped to scorecard rows in this document.
- The "unreconciled" list in `feature-census-bindings.json` still holds: original keyboard assignments for all three sizes with modifiers, full pad assignments, and hardcoded shortcuts.
- Next check 1: an exhaustive enumeration of the reference action table, by observation, to close the hardcoded shortcut gap.
- Next check 2: paired survey rows for each unmapped field and action above.
- Reason classes are those of the cited rows. None are assigned here.

## Filed gaps and audit (2026-12-04)

Ten open census gaps now own the unmapped items. Items that an existing gap already covers were not filed again.

| Census gap | Owner |
| --- | --- |
| config: Config > Gameplay: Gamma R, G and B sliders change the screen colour balance | kuluu-next-f6s0.68 |
| config: Config > Windows > Window 2: Reactive sizing, Max/Min lines and Width change Window 2 | kuluu-next-0v2r |
| config: Config > Font Colors: colour editor and the Default reset | kuluu-next-vxne.14 |
| config: Config > Chat Filters: allies rows 24-29, NPC rows 42-45 and Campaign-Related Data suppress their lines | kuluu-next-1yjl.20 |
| input: Key Assignment: Autorun, Toggle Walk/Run, Select Window and Open Main Menu keys and their outcomes | kuluu-next-f6s0.68 |
| input: Key Assignment Commands list: Attack, Weapon Skills, Pet Commands, Ranged Attack, Call For Help and Check keys | kuluu-next-f6s0.68 |
| targeting: Key Assignment: Target cursor up, down, left and right keys move the sub-target cursor | kuluu-next-f6s0.68 |
| input: Gamepad: default button assignment of the 13 pad functions in play | kuluu-next-f6s0.68 |
| input: Key Assignment: assignable keys beyond letters, digits, period and comma, and the storage scope of an assignment | kuluu-next-f6s0.68 |
| input: Fixed keyboard shortcuts outside Key Assignment: complete enumeration of chords and outcomes | kuluu-next-f6s0.68 |

Covered by existing gaps, not filed: Area Display and Target Expressions effects; Effects: 12 relation pairs and Screen shaking; Auto-disconnect values 20 to 60; Macro Palette Size and Position effects; Chat Filters lot results and synthesis/fishing results.
Pad remapping (FFXiPadConfig.exe) and pad hotplug (platform behaviour) are scope exclusions.

## Status (2026-12-13, kuluu-next-f6s0.68)

All ten gaps above are now scored by paired trials. The Part 3 lists describe the state at the first pass.
The Gamma, Window 2 and Reactive OFF gaps are scored too (see the Bead notes).

The [discovery audit](../feature-census-discovery-audit.json) surface `settings-and-bindings` has 112 candidates.
Dispositions: 97 observed, 7 alias, 3 shared mechanism, 5 excluded, 0 gap.
Each candidate links scorecard rows or census gaps. The audit totals script reports the same counts.

Differences found stay with their own Beads as `needs-fix` children of kuluu-next-f6s0.68:
Key Assignment digit, slash and backtick keys (.6, .1, .12), the Commands list second page (.7), Tab cycling (.8),
sub-target cursor (.2), Attack key (.3), pad defaults (.4) and per-character key storage (.10, undecided).
Camera Home return, Ctrl+Up/Down, Alt+Up and PageUp, and Ctrl+D step belong to implement.

Not covered here: launcher-level settings (excluded) and title-screen Config beyond the lobby row.
