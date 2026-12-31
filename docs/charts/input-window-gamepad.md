# Gamepad in the menu windows

Static reading of `FFXiMain.dll`, game 30261102_0 (`reference/baseline.json`). No client ran.
Kuluu states describe branch implement-2d89-w338, which is uncompiled.

Related charts: [pointer](input-window-pointer.md), [window key](ui-menus-window-key-panes.md),
[Options box](input-gamepad-options-box.md), [trigger palettes](macros-gamepad-trigger-palette.md),
[hold to confirm](quests-roe-hold-to-confirm.md).

Buttons carry their default names: A confirm, B cancel, X main menu, Y active window, LB and RB shoulders, LT and RT triggers,
L3 and R3 stick presses.

## Every window

Question: how do pad buttons and sticks become the inputs of a window?

Rule: one reader turns key and pad actions into messages for the window that has the keys (`0x101acdf0`, `0x1015f2d0`).
Most messages have a key and a button, so a window cannot tell them apart.

| Input | What the window gets | Keyboard twin |
| --- | --- | --- |
| D-pad | Direction, on the press and on the repeat clock | Arrows |
| Either stick | Nothing. No stick moves a cursor, so there is no threshold and no repeat | None |
| A | Confirm on the press; also a held and a release message for [hold to confirm](quests-roe-hold-to-confirm.md) | Enter |
| B | Cancel on the press | Escape |
| X | The main menu message: the root menu turns its page | Main menu key |
| Y | The window key message | Numpad + |
| LB, RB, Start, Back, LT, RT | A pad-only message that the shared window rule ignores | None |
| Back | Hides or shows the windows, in every window | Same key as in the world |
| L3 | Lock or heal, when no window takes the key | Same key |
| R3 | First-person view | Same key |

- No single button pages a list or goes to its first or last row. The row and page messages come from the pointer.
- A shoulder button does nothing in a window, except in [text fields](#text-fields).
- The sounds and the wrap at a list end do not differ between pad and keyboard, because the message is the same.
- Mog House Layout and the Adventuring Primer page have their own action sets. Rows for the Primer sticks are matched.

Kuluu state: the d-pad, A, B, Back and R3 agree. Y now sends the window key to every window with a use for it, outside typed text.
L3 now keeps its world meaning over the lists that leave the key to the world.

Unknown: whether an open window stops the LB autorun. Kuluu stops it, except over the engaged Commands list.

## Page modifier

Question: what do the triggers do in a list?

Rule: the page modifier is LT or RT held, or Ctrl or Alt held on the keyboard (`0x101249b0`). It does nothing alone.
Most scrolled lists page with bare Left and Right. The lists below give those two keys another use, and page only with the modifier (`0x101f8280`).
A page keeps the drawn row of the cursor. At an end of the list the cursor goes to the first or last row. The sound is 1.

| Window | Bare Left and Right | Kuluu state |
| --- | --- | --- |
| Quest lists, 11 tabs (`0x102346c0`) | Previous or next tab | Pages with the modifier |
| Mission list, 15 titles (`0x1022fd70`) | Previous or next title that is available | Pages with the modifier. The place of the headings in a page is inferred |
| Storage, two panes (`0x101dcc60`) | The other pane, on the same drawn row, sound 13 | Follows both rules |
| Trust Ascension own list (`0x101170f0`) | Nothing in the slot window | Gap: not checked |
| Adventuring Primer entries of a topic, menu `guide01` (`0x10235980`) | Previous or next topic that has entries, with a wrap, sound 1 | Pages with the modifier |
| Alter Ego Points categories and points, menus `fp_cat` and `fp_cat2` (`0x1014cc40`, `0x1014d030`) | No page | Goes to the first or last row, because Kuluu draws every row |
| Job point categories, menu `jbpcat` (`0x1014bd30`, `0x1014bf50`) | No page | Pages with the modifier |
| Records of Eminence tree (`0x102330d0`, `0x10234190`) | A sibling category, in one state of the tree only | Pages with the modifier |

The merit lists `levmerit` (`0x1014a3b0`) and `levmeri2` (`0x1014b5e0`) page with bare Left and Right. Kuluu now pages them both ways.

## Both triggers

Rule: with LT and RT held together, or with Alt held, Left and Right step the whole window.

- Storage: the focused pane shows the previous or next container (`0x101dcfb0`, `0x101dd0f0`, `0x101dd170`). The order is container
  0, 1, 9, 2, 4 to 8, then 10 to 16, and it wraps. It skips containers that cannot open and the container of the other pane.
  A window on container 17 does not step.
- Trust Ascension editor: the previous or next of six types, with a wrap (`0x10117750`, `0x10117980`). Ctrl alone, or one trigger, pages.

Kuluu state: both follow the rule for the left pane. The inventory pane takes the keys and does not change. Its container is fixed: the
transfer, the sort, the saved order, the pointer selection and the captions all assume container 0. The step needs a container for each pane.

An earlier trial tried Ctrl alone and Ctrl with Alt, and found that Ctrl with Alt steps. It did not try Alt alone.

## Item card

Rule: X turns the page of the item description card in every window that shows it, unless the windows are hidden (`0x1013dfa0`).
On a Records of Eminence detail X turns the text (`0x10233cc0`). The main menu key does the same.

Kuluu state: X and the main menu key do it in Items, the Equipment windows, the event item row, the Records detail, the Auction House, the
Delivery Box outside a typed name, and Check. Gap: the shop, trade, own bazaar, synthesis, equipment set, storage and layout cards.
The compact cards of Kuluu page after 8 rows; the reference card pages after 11.

## Equipment comparison

Rule: a press of LT or Ctrl in the equipment item list opens a second card with the worn item
([equipment comparison](ui-menus-equipment-comparison.md)). Kuluu state: follows it.

## Macro windows

Rule: in the button edit window LT is Prev and RT is Next, on the press (`0x101a6fd0`, handler `0x101a6c60`). An open text edit is
cancelled first. The button is saved, and the previous or next of the twenty buttons opens. The first and last refuse. The cursor stays.
The page modifier held for more than 30 frames changes the Options rows to the whole-set rows until the release (`0x101a7510`).

An earlier version of this chart named the two picks the Ctrl and Alt rows. They are items 1 and 2 of the window, Prev and Next.

Kuluu state: both agree. Kuluu drops the text of an open edit. Whether the reference keeps it is unknown.

## Text fields

Rule (`0x101b3de0` and the handler of each field):

| Button | What it does |
| --- | --- |
| D-pad Left, Right | Moves the text cursor |
| A | Commits the text, or opens the software keyboard when Misc. 4 allows it |
| Y and Start | Tab: the auto-translate or completion list |
| RB in the Linkshell name, map marker name, party password, search name and macro set names | Accepts the text and leaves the field |
| RB in the search comment (`0x101df430`) | The next of the three lines; on the third line, nothing |
| RB in the message line (`0x102009f0`) | Ends the message |

Kuluu state: A opens the software keyboard in a typed field when Misc. 4 allows it, and Start and Y send Tab. RB accepts in every
typed field but the chat line and a macro line, where function 12 keeps its observed rule. Outside chat and the macro line the
keyboard types as key presses, and it takes the chat line's place on screen. The window of the message line is not identified in
Kuluu, and no party password field was found beyond the server's text question. Uncompiled and without a trial.
Check: `g601_field_pad.py`, for the search comment and the chat line. A, the name fields and the software keyboard are not driven.

## Windows without a rule of their own

These use the shared messages only, and no pad-specific rule was found in their handlers: event choices and pages, number and gil
entry, count windows, the trade grid, Config lists, the Magic and Abilities lists and emotes.
Kuluu gives them the same d-pad, A and B messages, so no difference is known.

## Launcher

Kuluu's launcher lets the left stick move the focus and lets the shoulder buttons page. The reference has neither.
It hides nothing of the reference. Proposed reason class: `intentional`, intent `port-addition`.

## Unknowns

- Auction (`0x101d9240` to `0x101dc800`) and map (`0x101f9200` to `0x101fe400`): no function there polls a pad action. The map polls the release of the
  left mouse button only (`0x101fbf10`). The auction confirm window takes confirm and cancel (`0x101dae20`); the other auction handlers and the
  message handler of the map were not opened. The marker name takes RB (`0x101fd680`).
- The synthesis windows were not located.
- Two key and stick combinations of the lobby (`0x1023e8f0`, `0x10242e30`) are not decoded.
- The windows behind `0x10142bc0` and `0x101ff8a0`, which take the main menu message, are not identified.
- No paired trial covers any row of this chart.
