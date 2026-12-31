# Pointer in the menu windows

Static reading of `FFXiMain.dll`, game 30261102_0 (`reference/baseline.json`). No client ran.

Related charts: [resting pointer](input-resting-pointer-focus.md), [mouse drags](input-mouse-camera-drags.md),
[window key](ui-menus-window-key-panes.md), [system sounds](audio-system-sound-triggers.md).

## Every window

Question: what do the buttons, the wheel and a drag do in a window, and which system sound does each play?

Rule: one shared handler turns the pointer into messages for the window that has the keys. No window reads a button first,
unless a section below says so. The pointer over another window does nothing, except in [windows with panes](#windows-with-panes).

| Input | What it does | Sound |
| --- | --- | --- |
| Pointer moves onto another control | The control takes the focus | 1 |
| Left press | The control under the pointer takes the focus. Nothing is confirmed | 1 when the focus moves |
| Left press held for more than 30 units on the control with the focus | A repeat message each frame. Only the [count windows](#count-windows) use it | None |
| Left release on the control with the focus | Confirm, as Enter. The place of the press plays no part | 2, or 4 when the control is dim |
| Left release on no control | Nothing | 4 |
| Left release that ends a press on a scroll bar | Nothing, wherever the pointer is | None |
| Right press | Nothing | None |
| Right release | Cancel, as Escape. A right drag that turned the camera cancels nothing | 3 |
| Middle press inside a window with a scrolled list | Starts the [middle scroll](#scrolled-lists) | None |
| Middle release | The menu key, with keyboard sizes 0 and 1 | That of the key |
| Wheel | One scroll message for each notch, wherever the pointer is. Only the lists below use it | 1 for each step |
| Drag on a window or its frame | Nothing. No window can be moved | None |

- The unit is the client's frame time, 1/60 s.
- The full log, an event message page and the map marker screen turn off the sound 4 of a release on no control.
- A release on a control that does not have the focus does nothing and is silent. The focus normally follows the pointer first.

### Kuluu

| Difference | State |
| --- | --- |
| Rows of most windows confirmed at the press. Only the Items list waited for the release | Fixed: the release confirms, wherever the press was. The Items list, the Linkshell window and the Config choices still need press and release on one row |
| Right release cancelled only menu levels, not Trade, Shop, Auction, Bazaar, Check, Delivery, GM tell and event windows | Fixed |
| A release on no control is silent | Open. A window whose rows take no pointer yet would sound 4 on each of its rows |
| Chat tabs, party rows and the minimap button act at the press | Kept. They are no menu windows |

## Scrolled lists

Question: what do the wheel, the scroll bar and the middle button do in a list that is longer than its page?

Rule: each one moves the rows, and the cursor keeps its drawn row. So the selected entry changes, and sound 1 plays for each step.

| Input | Step |
| --- | --- |
| Wheel up or down | One row for each notch |
| Press on the first or last 4 px of the bar | One row |
| Press between the grip and an end | One page |
| Drag of the grip | The row at the grip |
| Middle press, then the pointer more than 1/20 of the screen height away | One row in each 15 units |
| The same, more than 1/10 away | One row in each 9 units |
| The same, more than 1/4 away | One page in each 24 units |

- At the end of the list a row step does nothing and is silent.
- A page step at the end puts the cursor on the first or last drawn row, with sound 1. When it is there already, the step is silent.
- A held press on an end or beside the grip repeats on the clock of a held key ([held direction](input-menu-repeat.md#held-direction-repeat)).
  It acts on what is under the pointer at each repeat, so it stops when the grip gets there.
- The grip is taken only by the press itself. A pointer that slides onto it later does not take it.
- The middle scroll goes on after the release. It ends at the next press of a button or another key, or when another window takes the keys.
- A list that fits its page has no bar, and none of these inputs acts.

The full log scrolls by one message row for each wheel notch and each step. Its rate in Kuluu is a recorded decision
(`input: Chat log mouse wheel: rows per notch in the open full log; compact log ignores the wheel`).

### Kuluu

- Added for each list that already followed its grip: the wheel, the press on the bar with its repeat, and the middle scroll.
  These are the item, key item, equipment, trade, bazaar, auction, emote, map, magic, ability, Help Desk, region information and progression lists.
- The shop list now follows its grip and uses the same rule. Before, eight notches moved its cursor by one row, and only with the pointer on the list.
- The thumb comes before the 4 px end where both are at one place, because Kuluu's bar has no caps.
- Open: these lists draw a bar that does not take the pointer yet: currencies, storage panes, delivery, synthesis, event query,
  Config pages, search results, equipment sets, party members, monster lists, the quest journal and Trust Ascension.

## Event windows

Question: what does the pointer do in the message page and in the choice list of an event?

Rule:

- Message page: a left release anywhere turns the page, as Enter.
- Choice list: the wheel moves the cursor by one choice for each notch, as Up and Down. The rows move only when the cursor leaves them.
- Choice list: a page step on the bar moves the cursor by three choices.
- Right release: sound 3 when the event takes the cancel, and 4 when the choice list refuses it.

Kuluu: the page and the wheel are fixed. The bar of the choice list does not take the pointer.
Kuluu turns the page only when the press was on the page too, so that the click that starts an event does not also turn its first page.

## Windows with panes

Question: how does the pointer move the keys to another pane?

Rule: while a pane has the keys, it tests each frame whether the pointer is inside the other pane's window. If so, it acts as on the window key.
No press is needed, and any place in the window counts. The sound is that of the window key, 13 (4 where the window key plays 4).
An event that locks the player turns this off.

The windows are those of [the window key](ui-menus-window-key-panes.md#every-window). The test is in 24 pane updates.

Kuluu: open. A pointer on an Options row of the Items window moves the keys there with no sound 13, and an empty place in the box does nothing.
Most other panes do not take the pointer.

## Count windows

Question: what do the buttons of a count or gil window do?

Rule: the window has five controls: the number, more, fewer, all and one.

- A release on the number accepts the count.
- A release on another control changes the count as its key does. A press held for more than 30 units on more or fewer repeats each frame.
- The step of a held button grows to 10 as that of a held key does.
- When no key or button is held, the cursor goes back to the number.

Kuluu: open. Its count windows take no pointer.

## Where it was read

- 0x10160fd0 is the frame update of the windows. It reads the left, right and middle buttons as actions 0x8b, 0x8c and 0x96.
- 0x1015f360 is the held left button, 0x1015f420 its release, 0x1015f4c0 the right release and 0x1015f4f0 the middle release.
- 0x101267f0 is the pointer update: hover, wheel, grip drag and middle scroll. 0x1011a140 is the hit test and 0x1011a240 the focus change.
- 0x101196f0 is the generic window rule. Its messages are 1 to 4 for the directions, 5 confirm, 6 cancel, 8 window key, 9 pointer focus,
  0x16 and 0x17 a row, 0x18 and 0x19 a page, 0x1b the grip and 0x1d the held button.
- 0x10235e00 finds the part of a scroll bar, 0x10235f40 is its press and 0x10236030 its drag.
- 0x101f8280 is the generic scrolled list, 0x1014f9e0 the event choice list and 0x10139630 the full log.
- 0x101380d0 is the message page update. 0x10137e70, 0x10137eb0, 0x101fa130 and 0x101fa1a0 set and clear the flag that silences sound 4.
- 0x10127770 is the test of the pane windows, for example in 0x10225c50 (magic and ability lists).
- 0x1013b9b0 and 0x1013bac0 are the count window, and 0x10141f90 and 0x10141fc0 the gil window.
- 0x100016c0 and 0x10001d90 read the wheel, 120 units for a notch.

## Unknowns

- Whether a held press that slides over rows plays 1 twice in one frame: two paths send the focus message.
- Which of the more, fewer, all and one controls has which drawn picture.
- The handlers of the Config sliders, the macro windows and the largest custom window (0x1021b850) were not read for the pointer.
- Whether the middle release closes a window, as the menu key does. The generic rule does nothing with it.
- That a held mouse button repeats on the clock of a held key follows from the shared state table. It was not timed.
