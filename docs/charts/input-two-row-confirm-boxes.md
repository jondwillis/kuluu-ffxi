# Two-button confirm box charts

Read from game 30261102_0 (`reference_function.py`, image base 0x10000000; menu layouts in `ROM/119/50.DAT` and `51.DAT`).

## Confirm box direction keys

Scenario: `Two-row confirm boxes outside the shop: Left and Right leave the cursor on its row`.

### Question

In each two-button confirm box, what do Up, Down, Left and Right do to the cursor, and which layout does each box use?

### Rule

- The cursor follows the four link ids of the button it is on. The box has no direction code of its own.
- A link to the button itself leaves the cursor there. It plays no cursor sound, closes nothing, and turns no page.
- A stacked box (two rows) moves with Up and Down only. Left and Right do nothing.
- Up on row 1 goes to row 2, and Down on row 2 goes to row 1. Both keys toggle the row, so both ends wrap.
- A side-by-side box is the reverse. Left and Right both toggle the button and wrap. Up and Down do nothing.
- A move plays the cursor sound when the window has it on, which is the default.
- A move to a button in the disabled state is refused. The cursor stays.

The auction bid, auction fee and delivery confirms are not two-row boxes. They use the side-by-side layout `comyn`:

| Box | Layout | Keys that move |
| --- | --- | --- |
| Auction fee, `You have to pay a transaction fee of %s gil.` | `comyn` | Left, Right |
| Auction, second question after the fee is accepted | `comyn` | Left, Right |
| Auction bid, `Make a bid of ...` (entry `0x1E`) | `comyn` | Left, Right |
| Auction, `Remove merchandise from auction?` | `comyn` | Left, Right |
| Delivery, `Return this item to sender?` and `Dispose of this item?` | `comyn` | Left, Right |
| Wide Scan, `Stop tracking current target and proceed with wide area scan?` | `comyn` | Left, Right |
| Level Sync, both questions | `comyn` | Left, Right |
| Item Drop and sort, first question | `sortyn` | Up, Down |
| Item Drop, `Really dispose of the %s?` | `comyn` | Left, Right |
| Auction sale, after the asking price is entered | `shopsell` | Up, Down |
| Shop and guild shop, buy | `shopbuy` | Up, Down |
| Shop and guild shop, sell | `shopsell` | Up, Down |
| Merit confirm | `merityn` | Left, Right |

About 45 more prompts use `comyn`. Examples: Dismount, Return to Home Point, Cancel trade transaction, Exit your Mog House, Cancel logout.

All of these except `sortyn` share one class. It opens with the cursor on button 2, unless the caller asks for button 1. Button 1 accepts; button 2 declines.

### Link values

Link bytes in a button record: up `+0x17`, down `+0x18`, right `+0x19`, left `+0x1A`. Lists below use that order, button 1 then button 2.

- Stacked, `[2,2,1,1] [1,1,2,2]`: Up and Down toggle, Left and Right stay.
  - Opened by name in the code: `shopbuy`, `shopsell`, `shopmain`, `guildsho`, `auc4`, `bankmenu`, `bazaar`, `commenu`, `mcrmenu`, `confyn`, `sortyn`,
    `mgcsortw`, `resynus`, `prtyjoin`, `prty4`, `prty8`, `lootope`, `link1`, `link4`, `link9`, `iuse`, `jobchang`, `mogpost`, `mapscan`,
    `merit2`, `merit3`, `pupequip`, `cmbmenu`, `cmbhwin`, `mp_dead`, `mp_mnnm`, `mp_abisc`, `chmkhair`, `chfwin`.
  - No full name found in the code: `yesno`, `aucyn`, `muse`, `ause`, `mapv1`, `mes3send`, `merit1`, `chf360`.
- Side by side, `[1,1,2,2] [2,2,1,1]`: Left and Right toggle, Up and Down stay. `comyn`, `merityn`, `ptc6yesn`, `ptc7vup`, `ptc8lice`, `ptc9dele`.
- Side by side without wrap, `[1,1,2,1] [2,2,2,1]`: Right goes to button 2, Left goes to button 1. `hnyesno`; `centerwi` has the same links but is no confirm.
- Stacked without wrap, `[1,2,1,1] [1,2,2,2]`: `evitem01`, `ptw2`. No full name found in the code.
- `rmlo3`, `[1,1,2,2] [1,1,2,2]`: every Up or Down goes to button 1 and every Left or Right to button 2. No full name found in the code.

Many stacked layouts are two-command menus, not Yes/No boxes. They are listed because the link rule is the same.

### Inputs

- The direction code from the menu reader: Down 1, Up 2, Left 3, Right 4.
- The current button id and its four link bytes. The state of the current and the target button.
- The caller's choice of layout object and default button.

### Where it was read

- Menu reader `f_101acdf0` sends the code to the active window through `f_1015f2d0`.
- Window key handler `f_101196f0`: codes 1 to 4 share the case at `0x1011977d` (jump table `0x10119970`, byte table `0x1011998c`).
  Self link: `0x101197c2`. Sound gate: `0x101197dc`. Disabled target (state 0x10): `0x101197b8`.
- Link lookup `f_1011c6b0`, jump table `0x1011c718`. Cursor set `f_1011a320` returns without a change for the same id.
- The direction of each byte was checked against the 4 by 2 slot grid of layout `trade`.
- Shared confirm class: constructor `f_102123b0`, open `f_10212440`, vtable `0x1033cd78`, key handler `f_102126d0`, answer `f_10212980`.
  Its key handler never moves the cursor for codes 1 to 4. It restarts the hold-to-confirm step for the current button (`f_102128c0`).
- Objects: `0x106656d8` is `comyn` and `0x106656dc` is the `resyn` pair (`f_101d2790`); `0x106656c8` is `shopbuy` and `0x106656cc` is `shopsell` (`f_10211920`).
  `merityn` is made in `f_10147740`.
- Auction: fee `f_101d8970`, bid `f_101daad0` (answer `f_101dab80`), removal `f_101da6d0`, asking price `f_101daff0` (answer `f_101db090`).
- Delivery: `f_1014f150`. Shop `f_102113c0`, `f_10211870`; guild shop `f_101ee240`, `f_101ee960`.
- A question that follows another opens through `f_10212520`: auction `f_101d8a60`, linkshell `f_101e7420`, item `f_101f4650`, Mog House `f_101d5290`.
- Wide Scan `f_101f9270`. Level Sync `f_10206100`; its answers `f_10206060` and `f_102060b0` close the `levelsyn` window.
- Which items bring up the second Item Drop question: [chat lines chart](chat-client-side-lines.md#second-drop-question).
- `sortyn` class: open `f_10223d80`, key handler `f_10223ec0` (it acts on confirm and cancel only). Item Drop `f_101f4970`, then `f_101f4690`.
- Prompt text: `ROM/165/72.DAT` entries `0x34`, `0x35`, `0x3A`; `ROM/165/73.DAT` entries `0x1C`, `0x1D` (fee) and `0x1E` (bid).

### Unknowns

- No confirm for the delivery Send action was found among the callers of the shared class. Whether Send asks at all was not followed.
- The label on each button. It is drawn from a sprite, and only the answer of the button was read.
- Whether the handlers of the two-command menus and of `confyn`, which have their own classes, add an action for Left or Right.
- The text of the Level Sync questions. Their ids are past the end of `ROM/165/73.DAT`.
- Whether a layout with no name found in the code is opened by a name built at run time.
