# Cursor at the first and last row of a menu

Read from game 30261102_0 (image base 0x10000000). Static read, with live runs of both clients on 2027-01-02; each observation names its source.

## Question

The cursor of a menu is on its first or last row. Does Up or Down wrap or stop? Does the cursor rest on a dim row?
Which field decides it, and does the same rule move Left and Right in grids and side-by-side questions?

## Rule

- No flag of the definition table decides it. Each entry of a menu resource holds four entry ids: up, down, right and left.
- A direction key moves the cursor to the entry that the lit entry names. Wrap and stop are only different ids:
  the first row names the last row, or it names itself.
- All four directions use this one routine. So a grid, a stacked box and a side-by-side box differ only in their ids.
- An id of the entry itself leaves the cursor there, without a sound.
- A dim entry (state 5) takes the cursor like any other. Confirm on it is refused.
- A hidden entry (state 0x10) does not take the cursor, and the key does not look for the next one.
  So a menu that wraps stops at an end when the row at its other end is hidden.
- After the move, the handler of the window gets the same key. A list handler then scrolls, or moves the cursor again.

### Lists longer than their window

The resource of a list window stops at both ends. Its handler adds one of two rules:

- Scroll list: the top line stops at the first and the last page. It never wraps, for a tap or a held key.
- Catalogue list: a new press on the first line goes to the last line, and the reverse. A held key stops at the end.
  The list has a style bit that removes the wrap. No writer of that bit was found.

### Held key

- A held direction sends the same code again. An ordinary menu cannot tell it from a tap, so it wraps while held.
- A catalogue list keeps the last direction until the key is up. It wraps only when no direction is kept.

## Groups of the resources

- Wrap with Up and Down, Left and Right inert: the command menus, the option boxes, the stacked questions and the category lists.
  The ids follow the order on screen, also where the ids are not in that order (`statcom2`, `configwi`, `missionm`, `charlnk`, `searchma`).
- Stop with Up and Down, Left and Right inert: each list window of 5, 8, 10, 11, 12 or 15 lines.
- Left and Right wrap, Up and Down inert: `comyn`, `merityn`, `post2`, `olstat` and the macro bars.
- Grids whose ids stop at each edge: `equip`, `mcresed`. Their cursor still wraps, see [the live runs](#live-runs).
- `trade`, `handover` and `delivery` add buttons beside and above the grid.
- Grids that wrap: `automato` within its column and line; `inspect` within its line.
- Check window (`inspect`): Up from the top line and Down from the bottom line go to View Wares.
  Up from the button goes to the bottom of the first column, and Down to its top.

## Audit

Basis: M is a matched parity row, L is a live run, O is a stored observation, S is this static read alone.

| Definition | Kuluu window | Reference rule | Kuluu before | Basis |
| --- | --- | --- | --- | --- |
| `menuwind`, `socialme` | Commands | wrap, inside the page | the same | M: Gamepad: holding a D-pad direction |
| `statcom2`, `missionm`, `configwi`, `commenu`, `mcrmenu` | Status, Missions, Config, Communication, Macros | wrap | the same | O: two Downs on two rows, and S |
| `merit1` | Merit Points | wrap | stop | L |
| `merit2`, `merit3` | Mode Switch, the spend choice | wrap | stop | S |
| `meritcat`, `merit2ca`, `jbpcat` | Merit and job point categories | scroll list, stops | the same | S |
| `region` | Region Info | wrap | stop | L |
| `ut_menu` | Unity | wrap | stop | S |
| `mp_pmode` | Monstrosity | wrap | stop | S |
| `charlnk` | Link menu of the log | wrap | stop | S |
| `cmbhwin` | Synthesis History, Options box | wrap | stop | S |
| `mcrbedit` | Edit Macros, Options box of the grid | wrap | stop | L |
| `mcrledit` | Edit Macros, Options box of the book list | wrap | stop | S |
| `gmtell` | Question of a game master | stops | wrap | S |
| `scanlist` | Wide Scan list | scroll list, stops | wrap | L |
| `shop` | Shop list | scroll list, stops | the same | S |
| `shop` | Bazaar of another player | scroll list, stops | wrap | S |
| `blklist`, `friend`, `msglist` | Blacklist, friend and message lists | scroll list, stops | wrap | S |
| `equip` | Equipment grid | wraps at each edge, against its ids | the same | L |
| `mcresed` | Equipment set grid | wraps at each edge, against its ids | the same | L |
| `inspect` | Check | see Groups | line and column wrap; View Wares led back to the slot left | S |
| `inventor`, `loot`, `bank` | Items, treasure, storage | scroll list, stops | the same | M: the same gamepad row, for Items |
| `maplist`, `mapv3` | Change Map, Markers | stops; wrap | the same | M: Map: Change Map page step |
| `magic` | Magic list | catalogue list, wraps for a tap | wraps, also while held | M for the tap: Up at top wraps to last row |
| `ability`, `emote`, `mount` | The same lists for abilities, emotes and mounts | catalogue list | wraps, also while held | S |
| `evitem` | Key Items | catalogue list | wraps, also while held | S |
| `quest01`, `miss00` | Quest and mission lists | catalogue list | wraps, also while held | M for the tap: Missions |
| `quest00` | Quests | wrap; the dim row is skipped | the same | M: cursor stops and vertical wrap |
| `textcol1` | Font Colors > Chat | stops, against its ids | the same | M: scroll step, scroll bar and cursor stop at both ends |
| `conf11s` | Log window lists | its handler stops it | the same | S |
| `cfilter`, `fxfilter` | Chat and Effect Filters | stops; its end rows name ids that do not exist | the same | M: Filter: clamp at both ends |
| `comyn`, `shopbuy`, `shopsell`, `sortyn` | Questions | see [the two-button chart](input-two-row-confirm-boxes.md) | the same | M: Delivery box Return question; Auction Sell question |
| `trade`, `delivery` | Trade, Delivery Box | see Groups | the delivery grid is the same; trade was not read line by line | S |

The windows whose Kuluu column differs now follow the reference, except for the held key of the catalogue lists.
`MenuVerticalPolicy` of the page holds the rule of a provider page. `stops_at_ends` in `text_input/menu.rs` holds it for the others.

Where an observation and this read disagree, the observation holds:

- `equip` and `mcresed`: the ids stop at the edges, yet the cursor wraps.
- Quests: the links of `quest00` wrap over all five entries, yet the dim Vana'Bout row never keeps the cursor.

## Live runs

Evidence: `artifacts/implement-2d89/s89/cursorends/` (`result.txt`, `sheet.png`, `grids.txt`, `grids.png`) and `artifacts/implement-2d89/s89/meritends/`.

- `equip` and `mcresed`: from Main, Left goes to Ammo and Up to Back. From Back, Down goes to Main. From Feet, Right goes to Back.
- A held arrow in both grids wraps too: Down held for 0.9, 1.3, 1.7 and 2.1 s ends on lines 4, 1, 3 and 1.
- `inspect`: opens on View Wares. Left from Main goes to Ammo, and Up from Main goes to View Wares.
- `region`, `merit1` and `mcrbedit`: the first and the last row lead to each other.
- `scanlist`: Up on the first line and Down on the last line move nothing.

## Inputs

- The key code: Down 1, Up 2, Left 3, Right 4.
- The four ids of the lit entry, and the state of the entry that it names.
- For a list: the line, the top line, the number of entries, and the kept direction.

## Where it was read

- Key routine of a menu `0x101196f0`, its direction case at `0x1011977d`. Id lookup `0x1011c6b0`. Select without sound `0x1011a320`.
- Resource: the first record is after the header at +0x20, whose first word is its length. Each record starts with its own length.
  In a record, the entry id is at +0x12 and the four ids are at +0x17 (up), +0x18, +0x19 (right) and +0x1a. 0xFF means no link.
- Resources: `ROM/119/51.DAT`, 407 menus. `ROM/119/50.DAT` holds the menus before the login.
- Scroll list handler `0x101f8280`. It is slot +0x18 of 24 handler tables, such as `scanlist` `0x1033ba60` and the shop list `0x1033cce8`.
- Catalogue list handler `0x10223760`. Style word at +0x5c, kept direction at +0x60, cleared at `0x10223749` when the key is up.
- Handlers with an empty key slot (`0x1012f860`, `0x10132e50`, `0x10134770`): `trade`, `delivery`, `equip`, `inspect`.
- Handlers that act on other keys only: `merit1` `0x1014acd0`, `region` `0x10141b80`, `charlnk` `0x10139f50`, `cmbhwin` `0x101e4870`, `mcrbedit` `0x101a7750`.
- `gmtell` `0x1014fb20`: own line at +0x30 and top at +0x32, both limited.
- `conf11s` `0x1019ba40`: own top line at +0x40, limited at both ends.
- Held direction: [input-menu-repeat.md](input-menu-repeat.md#held-direction-repeat).

## Unknowns

- Rows marked S have no trial.
- What makes `equip` and `mcresed` wrap. Neither their ids nor their window handlers, as far as read, hold it.
- Whether View Wares is hidden or dim on a target without a bazaar. Kuluu takes it as hidden, so the column then stops.
- The bazaar window of a seller opens the `shop` window. That the buyer's list is the same window was read from its opener, not seen.
- `faqmain` (Help Desk), `buff` (status icons), `fe_equip`, `bluesibo` and the sort pickers: their Kuluu windows were not compared.
  In `fe_equip` the first entry names itself for Up, and the last entry names the first for Down.
- The Unity ranking menu of two lists has no definition that was found. Kuluu stops at its ends.
- `merit2` and `merit3` have the same links. Which of them is the Mode Switch was not read.
- The handlers of `textcol1`, `cfilter` and `fxfilter` were not read. Their rule is the matched row alone.
- The scroll list tables of `blklist` and `friend` were assigned by their constructors. Their resources stop at both ends.
- `automato` and the Automaton window were not compared line by line.
- Which handler code keeps the cursor off the dim row of `quest00`.
