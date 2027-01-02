# Party and alliance sub-target cursor charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## stpt and stal from a command line

Scenario: `Party and alliance sub-target cursors <stpt> and <stal> from a macro line: candidate set, Tab order, help text and confirm`.

### Question

For `<stpt>` and `<stal>` in a typed or macro line, which actors can the cursor select?
Which one is selected first, and in what order does it move? Which help text shows?
What do Enter and Escape do to the pending command?

### Rule

When the cursor opens:

- The line must start with `/`, and the token must not be the first text of the line. Otherwise the token stays as typed.
- A token inside double quotes is not expanded.
- The command's table entry must have flag `0x100` or `0x8`. Otherwise the token goes to ordinary token substitution.
- Three client states refuse the command instead. Each one writes a system message and empties the line.
- While the cursor is open, the whole command is held. Nothing is sent.

Candidates:

- The cursor moves on the party window rows, not on actors in the world.
- `<stpt>` covers the 6 rows of the player's own party. `<stal>` covers all 18 rows of the three party windows.
- Every filled row is a candidate. The player is one.
- No zone, distance, life or trust test applies, at movement or at confirm.
  A member in another zone or out of range is selectable. A trust with a party row is selectable.
- The player's adventuring fellow is one more candidate, outside the rows. A pet is not a candidate.
  Trial: with an own Carbuncle out, the cursor walked rows 0, 1 and 2 only (`docs/stage45-checks-implement-d433-w299-20261227.json`).

First selection:

- If the current target is a member with a filled row inside the limit, the cursor starts on that row.
- Otherwise, if the current target is the player's fellow, the cursor starts on the fellow.
- Otherwise, and with no target, the cursor starts on row 0.

Order:

- The sequence is: fellow (when there is one), rows 0 to 5, and for `<stal>` rows 6 to 17.
- Empty rows are skipped. The "next" input goes down the sequence and wraps from the last row to the fellow, or to row 0.
- The "previous" input goes up the sequence and wraps from the fellow, or row 0, to the last filled row.
- The pointer sends the numbered row input. It selects that row directly, if it is filled. It cannot select the fellow.
- The party window key handler acts on next, previous, confirm, cancel and the numbered row. It ignores its other direction codes.
- By default Down sends next and Up sends previous. Left and Right send the ignored codes.
- Tab sends no menu code, so it does not move the cursor. The trial agrees.
- When the selected row empties, the cursor moves up to a filled row.

Row order:

- The player is always row 0. The other rows follow the client's party list, not the target index.
- The list keeps arrival order. A member who leaves closes the gap. A member who joins or comes back goes last.
  Members that arrive in one party table keep the order of the table.
- A member who changes zone stays in the table, so the row does not change.
- The first other party in the list takes rows 6 to 11, and the next one rows 12 to 17.
- A new map session clears the list.

Marker:

- While the cursor is open, the row marker takes a blue-violet gain: red and green 0.5, blue 1.625.
  The member picks of the Party menu (Chg. Leader, Rmv. Member, Rearrange, Focus and Quartermaster) open the same cursor, so they take it too.
- It turns red for a member that stands beyond the range of the held command, and yellow in a narrow band before that range.
  A spell takes its range from the spell record (`docs/sub-target-range-colour-research-implement-d433-w345-20261228.md`). A member with no actor in the zone keeps the blue-violet marker.
- Without the cursor, the marker is on the current target's row and has no gain.

Confirm:

- The client issues the command again with the chosen member's server id as a number in place of the token.
- A command with flag `0x8` gets the member's name in double quotes instead.
- Only the text before the token is kept. Text after the token is dropped.
- A macro waits while the cursor is open. After confirm, the macro goes on with its next line.
- A macro that starts while the cursor is open also waits.

Cancel:

- The command is dropped. Nothing is sent.
- A cursor that a macro line opened also stops the rest of that macro.
- A cursor that a typed line opened does not stop a macro.

### Inputs

- The line, its command table entry flags, and whether it came from the chat line or a macro.
- The party window rows: member id, target index, and whether the row is filled.
- The current target, and the player's fellow.
- The state of the three refusal tests.

### Where it was read

- Token table and expansion `f_10076ab0`: `<stpt>` `0x10358f70` sets mode 6, `<stal>` `0x10358f68` sets mode 7.
  The command entry comes from `f_10077b40`, flags at `+0x16`.
- Refusals: `f_10160290(0x20000)`, `f_101cd640(0)`, `f_10087070(0)`, messages `f_1012b220(3)`, `(2)`, `(1)`.
- Cursor open `f_10204340` and `f_10204390`, type 2 (limit 6) or 3 (limit 18). Object `0x10665560`; with no object the command is dropped without a message.
- Row table at `0x10664c90`, 18 rows of `0x7C` bytes: id `+0x18`, target index `+0x1C`, filled flag `+0x7A`. Row filling `f_10205290`, `f_10204190`.
- Member lookup `f_10204b50`.
- Party list: records at session `+0x57d8`, 20 of `0x70` bytes, record 0 is the player. Order list at `+0x9534` (record numbers) and `+0x9548` (ids).
  s2c 0x0C8 `f_100ea020` fills, adds (`f_100ea280`, first free record) and clears records. s2c 0x0E2 `f_100ea6b0` can add one.
  s2c 0x0DD `f_100ea4d0` and 0x0DF `f_100e9e00` only fill a known record. `f_100e9bb0` then rebuilds the order list.
  Clear at session start: `f_100e8a70`. Walk: `f_100e8cc0`, `f_100e8db0`.
- Fellow `f_101cdb20` and `f_101cdb30`: actor field `+0x2a0`, written from s2c 0x037 (packet `+0x48`) and the type-2 record of s2c 0x067 (packet `+0x0C`).
  The pet is a different getter, `f_101cdae0`, on actor field `+0x1fa`. The party window draws a gauge for each: `f_10203f70` (pet) and `f_10204050` (fellow).
- Key handler `f_10204d00` (vtable slot `+0x18`, vtable `0x1033c1c0`): code 1 next (`f_10204b80`), code 2 previous (`f_10204c40`), code 5 confirm (`f_102045f0`), code 6 cancel (`f_10204510`), code 9 numbered row (`f_10205c10`).
- Menu reader `f_101acdf0`: action `0x2c` sends code 1, `0x2b` code 2, `0x2d` code 3, `0x2e` code 4, `0x93` code 5, `0x94` code 6.
  Binding table `0x1036e6e8`: `0x2b` Up (`0xc8`), `0x2c` Down (`0xd0`), `0x2d` Right (`0xcd`), `0x2e` Left (`0xcb`).
  Tab (`0x0f`) is bound to action `0x84`, which the menu reader does not read. Pointer: `f_1015f360` sends code 9.
- Marker: `f_10203720`, colour `0x10386374` (`0xa04040d0` with the cursor, `0x80808080` without) set in `f_10204390`.
  Range colour `f_10151b70` and `f_10151be0`: red `0xe0d04040`, yellow `0xe0d0d040`. Range record: `f_10158d50`; for a spell `f_1007b710` and `f_1022ce60`.
- The range and trust test `f_10204800` runs only for cursor type 1, which these tokens do not use.
- Result callback `f_10077a20`; formats `%s%d` at `0x10358fc4` and `%s"%s"` at `0x10358fdc`. Command entry `f_10080dc0`.
- Macro runner `f_101a3290` waits on player field `+0x59`, which `f_10204390` sets. Macro stop `f_101a3280`.

### Unknowns

- The help text. The party code sets none itself. Moving the cursor sets the menu row, so the help bar takes the hint of the `menu    prty1` resource.
  The resource loader and the hint strings were not read.
- The yellow and red marker: read from code, not seen in a trial.
- Which client states the three refusal tests check.
- Which commands carry flags `0x100` and `0x8`, and whether the token compare ignores case.
- What the second pass does with the id of a member in another zone or out of range.
- Whether the world shows a mark on the highlighted member.
