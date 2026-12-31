# Sounds the client plays from its own code

Read from game 30261102_0 (`reference_function.py`, image base 0x10000000). No client ran for this chart.
Earlier trials that heard a sound are named in the table.

Scenario: `Interface sounds the client plays by number`.

## Question

Which system sounds does the client play from its own code, which event plays each one, and what does Kuluu do?

## Rule

The client loads each system sound by a four-digit name. `0002` is the file `se000002.spw`.

| Sound | What plays it | Kuluu |
| --- | --- | --- |
| 1 | The cursor moved to another row | Same |
| 2 | A confirm on a normal row. Also Enter on a chat line with text, whatever its command does, and the Heal key with nothing to lock on | Same. A row in a grid or an item list, which has no shared row model, is silent when the confirm keeps the level |
| 3 | A cancel. Also Escape in the chat line, both to empty and to close it | Same |
| 4 | A confirm on a dim row, and a row that a window refuses. A refused typed command is silent | Plays it for five windows, for a failed screenshot, for a refused furnishing place, and for a cancel that a choice list refuses. A dim row of a shared menu list or of a provided page also plays it. A dim row of a grid or an item list is silent. |
| 5, 6 | Nothing. The two functions have no caller | None needed |
| 9 | The first target, and a confirm on a target | Same (`docs/world-target-sounds-paired-implement-084c-w18-20261223.json`) |
| 10 | The target changed to another one | Same |
| 11 | The Commands window opened from the field | Same |
| 13 | The focus went to another pane, or the active-window key stepped the log focus | Same for the item lists, storage, macro editor, Emote List, magic and ability lists, Trust Ascension and the log. Other windows with a second pane do not take the key in Kuluu |
| 14 | The main menu opened. Also the key that switches between first person and the chase camera | Same |
| 15 | A confirm turned an event message page that waits for a key. Also a rune rotation in the Maze Tabula | Same. The rune rotation was heard in `docs/instance-content-residual-observations-survey-a0a0-w49-20261204.json` |
| 16 | The screenshot key, in the game with the windows hidden | Same |
| 39 | A count in the PlayOnline status rose while an option is on | Not played. Out of scope (kuluu-next-7m8.27) |
| 40, and 17 plus the call number | An incoming tell, and a chat call | Same |
| 22, 27, 29, 31, 33, 34, 38 | A party invitation, by the Alarm choice. The Alarm list plays each one as a preview | Same |
| 8058 | A furnishing moved one step in the Layout | Same |
| 8059 | A furnishing turned in the Layout | Not played. Kuluu has no key that turns it: kuluu-next-f6s0.107 |
| 8060 | The Layout placed a furnishing | Same |

"Same" means the same number for the same trigger in the source. It is not a trial result.

### Generic window rule

Each window has three switches, for the cursor sound, the confirm sound and the cancel sound.

- Cursor on: a move to another row plays 1.
- Confirm on: a confirm plays 4 when the row is dim and 2 when it is not.
- Cancel on: a cancel plays 3.
- The main menu and the second Commands page have the confirm sound off. A dim row there is silent, and each open row plays 2 from its own code.

### Event windows

- A choice list plays 3 for a cancel that the event allows, and 4 for a cancel that it refuses.
- A message page plays 3 for a cancel that the event allows, and nothing for one that it refuses.
- An event that runs with no message window plays 3 for a cancel that it allows.

### The screenshot key

Sound 16 plays when the key is accepted, before the file is written. A save that fails plays 4.

## Where it was read

- One function for each sound: 0x10037b30 (1), 0x10037b90 (2), 0x10037bf0 (3), 0x10037c50 (4), 0x10037d10 (5), 0x10037cb0 (6), 0x10037d70 (9), 0x10037dd0 (10), 0x10037e30 (11), 0x10037e90 (13), 0x10037ef0 (14), 0x10037f50 (15), 0x10037fb0 (16), 0x10038010 (39).
- Callers: 59 functions for 1, 102 for 2, 41 for 3, about 79 for 4, and about 41 for 13.
- 0x10038070 plays the Alarm choice by index. 0x100380f0 plays a call or a tell.
- 0x101d6c70 plays 8058, 8059 and 8060 for 0x101cf930, the Layout placement.
- 0x101196f0 is the generic window rule. 0x1014f9e0 is the choice list and 0x10138030 is the message page.
- 0x101b1680 is the chat line. 0x10159570 is the Heal and lock key. 0x101593f0 is the active-window key.
- 0x10159bc0 and 0x1015a380 open the Commands window. 0x101d2240 is the screenshot key.

## Refusals

These rules were read from the client. No trial covers them.

- A typed line: 0x101b72e0 handles Enter. A line with text runs its command and returns 1, and 0x101b1680 then plays 2.
  The command's own result is dropped, so an unknown or a refused command also plays 2 and never 4.
- An empty line returns a negative value. The chat line plays nothing for it in normal entry.
- The chat line plays 4 only while the phrase list is up, or when the line takes no more text.
- A printed refusal: 0x1012b2c0, 0x1012b270 and 0x1012b220 print an error line and play nothing.
  The caller plays 4. Of 128 functions that print such a line, 16 also have a call for 4.
- Error line 178, "outside your Mog House", is printed by five windows, and each plays 4. Kuluu plays 4 with that line.
- Error line 188, "another character's Mog House", plays 4 from a menu row and nothing at the six other places that print it.
- Two typed commands, 0x1007e630 and 0x1007e7a0, play 4 in one branch that prints no line. The first opens the Layout, so it is probably `/layout`.
  Kuluu does not play it.
- An event with no message window: 0x10096640 plays 3 when the event takes the cancel key. It is silent while the event refuses it.
- The Layout view with no menu: 0x101d6360 plays 1 for each arrow, 2 for a confirm and 3 for a cancel.

## Unknowns

- Whether a key can turn a page that also turns by itself. Kuluu keeps such a page silent.
- What condition makes the typed commands 0x1007e630 and 0x1007e7a0 play 4. Both test one player state that no trial names.
- The option and the count behind sound 39. The PlayOnline meaning is inferred from the two readers.
- A sub-target line that opens the sub-target cursor now plays 2 before 9 and 10 in Kuluu. An earlier trial listed 2 for a sent chat command, and 9 and 10 for the cursor, but not all three in one key.
