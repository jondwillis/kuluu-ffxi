# Row a menu opens on

Read from game 30261102_0 (image base 0x10000000). Static read; each observation names its source.

## Question

A menu is closed on one row and opened again. Which row is lit, and which menus follow another rule?

## Rule

- The close stores the selected row and the scroll word of the menu in its loaded definition.
- The open reads both back. A stored row below 1 gives row 1, and a row above the definition's row count gives its last row.
- The open starts on row 1, and ignores the store, when the definition's flag word has bit 0x10000.
- The close does not store when the lit entry is in state 0x10 (hidden) or has base state 0xF. Both are entry states, not row ids.
  A dim entry has state 5. It is stored and lit again like any other.
- The open handler of the window runs after the stored row is set. A handler that sets a row itself wins over the store.
- One definition has one store. Two windows of one definition share it. Two definitions never share it, also when one handler serves both.
- The store belongs to the definition, so the character, the zone and the caller do not change it.
  The definitions are destroyed with the menu manager. That happens at the client teardown, so a new login starts on row 1.

### When the store runs

- Each close through the common close routine stores, whichever side asked: Escape, an opener that replaces the menu, or a handler that closes other menus.
- The close reads the row at that moment. A menu that stays under its child is not closed, so it stores later with the row it then has.
- The teardown destroys menus without the close routine. It stores nothing.

### Scroll

- Only the constructor of a menu writes the scroll word, with 0. No list routine was found that writes it.
- A list window keeps its top line and its line number in its own handler. The stored row of a list is a row of the window, not a line of the list.
- The handler of a list sets the lit row from its own line number after the open, so the store has no effect on it.
- A list that got shorter is a matter of that handler. The store only limits the row to the rows of the definition.

## Which menus do not use the store

The flag bit 0x10000 is in the static definition table. No code was found that changes it. 127 of the 373 entries have it. Those that Kuluu draws:

- Questions: `comyn`, `confyn`, `merityn`, `resyn*`, `dead`. `sortyn` has no flag, but its opener `0x10223d80` sets row 2 (No) unless the caller asks for the other row.
- Option boxes: `mcrselop`, `mcresmn`, `iuse`, `lootope`, `scoption`, `acoption`, `link1` to `link4`, `link7` to `link10`, `link13`.
- Lists: `inventor`, `loot`, `bank`, `shop`, `friend`, `blklist`, `msglist`, `link5`, `link11`, `link12`, `scresult`, `auclist`, `auchisto`, `meritcat`, `jbpcat`,
  `quest00`, `quest01`, `miss00`, `evitem`, `guide00`, `maplist`, `scanlist`, `roomlist`, `mogdoor`, `arealist`, `textcol1`, `conf11s`, `conf11l`.
- Grids and transfer windows: `trade`, `delivery`, `handover`, `post1`, `post2`.
- Text windows: `query` and `gmtell`. Their handler also sets row 1.

Menus with no flag whose open handler sets a row:

- `mcr1edit`, `mcr1edlo`, `mcr2edit`, `mcr2edlo`: the slot of the handler's own memory.
- `cfilter`, `fxfilter`, `k1assign`, `k2assign`: row 1.
- `lscswin`: row 1. `chatctrl`: a row kept in the handler.
- `menuwind` from `socialme`: page 2 of Commands gives its row to page 1, and the routine stores that row at once.

Every other menu of the table below has an empty handler, or one that only dims entries.

## Audit

Row at the second open, after the menu was left on row N. "N" means the row is kept.

Basis: M is a matched parity row, O is a stored observation, S is this static read alone.

| Definition | Kuluu window | Reference | Kuluu before | Basis |
| --- | --- | --- | --- | --- |
| `menuwind`, `socialme` | Commands | N, page 1 | N, page 1 | M: Main menu closed on page 1, page 2 |
| `playermo` (flag) | Engaged Commands | own row by command | the same | O: frames win0, win1-menu |
| `magselec`, `mgcmenu` | Magic categories | N | N | M: Magic: the category page reopens |
| `abiselec`, `abimenu` | Abilities categories | N | N | M: Abilities: the category page reopens |
| `magic`, `ability`, `emote`, `mount` | Catalogue and emote lists | own line | own line | M: List cursor memory on reopen |
| `mgcsortw` | Spell list Options box | N | row 1 after a zone change | S |
| `blusortw` | Blue Magic Options box | N, apart from `mgcsortw` | row 1 after a zone change, shared with `mgcsortw` | O: see "Trial of the Blue Magic menus" |
| `bluequip` | Set Spells editor, slot list | N | N | M: Set Spells editor: slot and list row on a new visit |
| `bluinven` | Set Spells editor, spell list | own line | the same | M: the same row |
| `abisortw` | Ability Options box | one row | one row | S |
| `configwi` | Config categories | N | N | M: Config list reopens on the last used page |
| `conf5m`, `conf11m`, `conftxtc` | Windows, Log, Font Colors | N | N | M: Config > Log cursor memory |
| `conf11s`, `conf11l` (flag) | Log window lists | row 1 | row 1 | M: the same row |
| `cfilter`, `fxfilter` | Chat and Effect Filters | row 1 | row 1 | M: page opens on Say |
| `conf2win` and the other pages | Config pages | N | N | M: Gameplay Config retains the cursor |
| `inventor` (flag) | Items | own line, at the top | the same | M: Items window: cursor row after a reopen |
| `itmsortw`, `itmsort2`, `itmstora` | Item and storage Options | N | N | M: Storage window Options: the chosen row |
| `equip` | Equipment grid | N | N | O: docs/equipment-ordering.md |
| `pupequip` | Master / Automaton choice | N | row 1 | S |
| `mcrmenu` | Macros | N | row 1 | O: the menu kept its row |
| `mcrselec`, `mcres20` | Macro books, equipment sets | N | N | O: frames 23 and 37 |
| `mcrselop`, `mcresmn` (flag) | Their Options boxes | row 1 | row 1 | M: Options box of a reopened editor starts on Copy |
| `macro` | Edit Macros window | N | N | M: reopens with the cursor on its last field |
| `mcresed` | Equipment set slot grid | N | row 1 | S; not changed, see Unknowns |
| `statcom2` | Status | N | row 1 | S |
| `merit1` | Merit Points menu | N | row 1 | S |
| `commenu` | Communication | N | row 1 | S |
| `flistmai` | Friend List rows | N | row 1 | S |
| `prty1` to `prty8`, `alarm` | Party, Alarm Type, Languages | N | N | O: docs/party-menu-observations.json |
| `prty*` | Alliance, Treasure method | N | row 1 | S |
| `searchma` and its lists | Search | N | N | M: Search: after results |
| `missionm` | Missions | N | row 1 | S |
| `quest00` (flag) | Quests root and lists | row 1 | row 1 | M: Quests > Current list |
| `region` | Region Info | N | row 1 | S |
| `cmbmenu`, `cmbhwin` | Synthesis side menu, History Options | N | N | O: frames r51, r35, r36 |
| `cmbhlst` (flag) | Crystals | row 1 or an own line | N | O: frame r36 wins over the flag |
| `map0`, `mapv2`, `mapv3` | Map side menu, marker boxes | N | N | M: Map: side menu keeps its row |
| `auc1`, `auc2`, `auc*`, `wepsort`, `armsort` | Auction menus | N | N | M: Auction root menu, category menu |
| `shopmain` | Buy / Sell | N | N until a zone change | M for a reopen; S for the zone change |
| `myroom` | Mog Menu | N | N, but Gardening and Layout after a typed command | O: `/garden` refusal on Delivery Box |
| `mogext`, `mogpost`, `jobchang`, `jobcsel` | Layout, Delivery Box, Change Jobs | N | N, one store for each row count | S |
| `plnt1` to `plnt6` | Pot menus | N for each stage | N for each stage | M: Gardening: pot menu, remembered row |
| `rmlo1` | Remodel list | row 1 | row 1 | M; the matched row wins over S |
| `charlnk` | Link menu | N | N | O: docs/trial-goldens/link-menu-*.json |

The windows whose Kuluu column differs now follow the store, except `mcresed` and the zone change of `shopmain`.
Kuluu keeps the rows of one login in `text_input/menu_row_memory.rs`. A dialog frame keeps its row in `DialogCursors`.
Windows that also keep a scroll, a page or a slot have their own memory.

Where a matched row and this read disagree, the matched row holds and Kuluu did not change:

- Remodel list: `rmlo1` has no flag, yet both clients open on No changes.
- Delivery `post1` and the rows of `cmbhlst` have the flag. Their windows keep an own slot or line.

### Trial of the Blue Magic menus

Both clients, private local server, 2027-01-01. A job change and a zone change lay between the visits.

- Options box of the reference: after Manual it opened on Manual, and after Set Spells it opened on Set Spells. Kuluu opened it on Auto each time.
- Set Spells editor: in both clients the slot list and the spell list opened on the rows they were left on.
- So neither a job change nor a zone change clears the stored row.

## Inputs

- The flag word of the definition table entry.
- The row lit at the close, and the state of that entry.
- The open handler of the window.

## Where it was read

- Close `0x1015fcb0`, store `0x10119cc0` and `0x1011c7f0`. The close request of a handler is `0x1015fd60`, and by name `0x1015fee0`.
- Open `0x1015f920`, load `0x10119d00` and `0x1011c7c0`, select without sound `0x1011a320`. Select with sound is `0x1011a240`.
- Definition table `0x10373320`: 373 entries of 0x2c bytes. Name at +0x08, handler at +0x20, flags at +0x24. `0x1015ff20` copies them to the menu.
- Entry states: `0x1011ae00`. The base state is +0x18 and the current state is +0x10. `0x10119ff0` sets the state of one entry.
- Hidden last entry, flag 0x200000: `0x1011a580`.
- Teardown `0x1015efb0`, called from `0x100108b0`, `0x10016320`, `0x10017690` and `0x10167de0`.
- List handlers `0x101f7ec0` (line at +0x20, top at +0x1e) and `0x10223500`.
- Open handlers: slot +4 of the vtable of each handler. All callers of the two select routines were read.

## Unknowns

- Rows marked S have no trial.
- Whether a zone change closes an open menu through the close routine or through the teardown. The Commands menu stored nothing in a trial.
- The scroll word was searched by its offset. A write through another base register would be missed.
- `mcresed`, `inspect`, `bazaar`, `faqmain`, `faqsub`, `automato`, `ut_menu`, `fe_main` and the `mp_*` menus have no flag and no own row.
  Their Kuluu windows were not read line by line, or other work has them open. They were not changed.
- Which `prty*` name belongs to the Alliance rows and which to the treasure method. All of them follow the store.
