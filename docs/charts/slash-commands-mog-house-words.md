# /layout, /remodel and /garden: tests, lines and sounds

Read from the reference executable (game build 30261102_0). No client ran for this chart.

## Rule

### How a refusal prints

The command table (`0x10080DC0`) runs the handler. A handler that reports a failure gets the command error after its own line, if it printed one.
The command error is the echo of the typed line and then "...A command error occurred.". A line from a macro or a menu row has no echo.

### Order of the tests

The first test that fails gives the answer. A dash means that the word does not have the test.

| Test | `/layout` | `/remodel` | `/garden` |
| --- | --- | --- | --- |
| Not in a Mog House | Command error | Command error | Command error |
| The own house record has not arrived, in a starting city (zones 230 to 241) | Command error | Command error | Command error |
| Another character's house | Errors 188, then command error | Same | Same |
| During synthesis | Errors 78 | Errors 78 | Errors 78 |
| Under a costume | Errors 177 | Errors 177 | Errors 177 |
| The hold after a job choice ([packet-request-bytes.md](packet-request-bytes.md)) | Command error | Command error | Command error |
| An event or another menu has the input | Command error | Command error | Command error |
| The Emote List or the Mount list is open | Command error | - | - |
| A city outside the home nation | Errors 71 | Errors 71 | - |
| The second floor is locked | - | Command error | - |
| The house is open to visitors | Sound 4, then command error | Sound 4, then command error | - |
| The zone has no Mog House of its own | Errors 72 | - | Errors 72 |

The record test reads a mark that the handler of the own s2c `0x067` type 2 record sets. The mark is cleared at each
zone connection. The test names zones 230 to 241 but passes zones 233 (Chateau d'Oraguille) and 237 (Metalworks), so
these are the zones that wait for the record: 230, 231, 232, 234, 235, 236, 238, 239, 240 and 241.
Other words and menu rows use the same test. [The record test elsewhere](#the-record-test-elsewhere) lists them.

A cell with only an Errors entry prints that line alone. It has no command error and no sound.
The handlers do not read an argument, so a word with one acts as the word alone.
The echo of a command error shows the line as it was typed.

The zone test compares the player's zone with a list of the zones that have a Mog House.
It fails only while the zone data has not arrived, so Errors 72 has no case in play.

### The record test elsewhere

The test is read only inside a Mog House. These are all the places that read it, directly or through the own-house test
(`0x101CD670`: the record test passes, and the house is not another character's).

| Where | Before the record | In another character's house |
| --- | --- | --- |
| `/mailbox`, `/deliverybox` (`0x1007E490`) | Command error | Errors 188, then command error |
| `/sendpost` (`0x1007E560`) | Command error | Errors 188, then command error |
| `/layout`, `/remodel`, `/garden` | Command error | Errors 188, then command error |
| `/bank`, `/storage` (`0x101DC3E0`) | Command error | Errors 188 |
| `/locker` with a lease | Command error | Errors 188 |
| `/locker` without a lease | Its lease line. The test is not reached | Same |
| `/bank2` with the second floor | Command error | Errors 188 |
| `/bank2` without the second floor | Errors line 35. The test is not reached | Same |
| Mog Safe, Mog Safe 2, Storage and Mog Locker rows of the main menu's container list (`0x10150210`) | No window, no sound, no line | Errors 188 |
| The same rows of the Moogle's Storage list (`0x10147270`) | Sound 4, no window | Errors 188 |
| The storage row of the second Commands page (`0x1014FD80`) | Sounds 4 and 2, no line, no list | Errors 188, then sounds 4 and 2 |
| The `Map` row of the main menu, which is the Mog House row in a house (`0x10141670`) | Dim, with menu help 42 | Same |
| The Mog Menu itself (`0x10146580`) | It closes | Same |
| The exit list of the Mog House (`0x101D7610`, `0x101D77F0`, `0x101D7880`) | It takes the house as not the player's own ([The exit list](#the-exit-list)) | Same |
| `/satchel` and the later container words and rows (`0x101DC540`) | No refusal: the test only selects the window's mode | No refusal |

The main menu's container list is opened by the storage row of the second page, which refuses first. So its own
refusal has no case in play. The Mog Garden passes the test of the `Map` row (`0x10097D50`).

### The exit list

The door opens the question "Heading outside, kupo?" or the list of destinations. Only the exit bit of the login packet,
the floor and the own-house test decide which one.

| Floor | Own house, record present | Before the record, or another character's house |
| --- | --- | --- |
| First, exit bit 0 | The question, also with the second floor unlocked | The question |
| First, exit bit not 0 | The list | The list |
| Second | The list, with the districts of the home nation | The question |

- The list always has four rows. Row 2 is "Area you entered from." in the own house and "Leave Mog House." otherwise.
- "Change floors." is bright only in the own house, in a city of the home nation, with the second floor unlocked. Else it is dim.
- Enter on the dim row plays 2 from the generic window rule and then 4 from its handler. The list stays.
- The door does nothing while an exit already runs.
- Upstairs the districts are those of the home nation (`0x10097D20`), whatever the exit bit is. A pick still sends
  the exit bit of the login packet with the row number (`0x1008ACED`), so with exit bit 0 it sends 0 and the row number.
  LSB refuses that pair and the player stays.

### The open house

- The byte at body offset `0x20` of the own s2c `0x067` type 2 record tells whether the player's house is open.
- The word at `0x1C` is the id of the house owner. It is zero in the player's own house. The client tests all four bytes.
- Bit 0 of the byte at `0x23` tells whether the second floor is unlocked.
- Open Mog sets a wait mark in the Mog Menu until the menu is built again. The two commands refuse during that wait as if the house were open.
  Close Mog sets no mark, so the house stays open for them until the server's record arrives.
- LSB sends the record to the owner when the house opens or closes (`CCharSyncPacket`).

### What an allowed word does

- `/layout` prints the Moogle's line and opens Layout. The Mog Menu is open beneath it.
- `/garden` opens the Gardening chooser.
- `/remodel` opens the style list by itself. No Mog Menu is beneath it.
  No changes and cancel close the list with sound 3, and the player is in the field again. No changes plays no 2 before it.
  The list is the same one from the Mog Menu, so its sounds are the same there.
  A style asks its question with sound 2. No returns to the list. Yes sends c2s `0x0CB`, plays 2 and closes the list.
  The Mog Patio row without its plan plays 4 and the list stays.

## Where it was read

- Handlers `0x1007E630` (`/layout`), `0x1007E7A0` (`/remodel`), `0x1007E8D0` (`/garden`).
- The record test: `0x100F97C0` (table `0x100F9810`), its mark set by `0x100F9760`, cleared by `0x100F9A80`.
- The exit list: opening `0x101D7610` (exit bit `0x10097BC0`, home nation's exit bit `0x10097D20`), row states `0x101D77F0`,
  drawing `0x101D7880`, keys `0x101D7B10`.
- State tests: `0x101CD6A0` (state mask), `0x101D75B0` (home nation), `0x100F9820` (open house), `0x100F98E0` (second floor), `0x10097B40` with `0x10097B50` (zones, list at `0x1035C680`).
- The two windows of the `/layout` test are the objects at `0x1066831C` (menu name `emote`) and `0x10668328` (menu name `mount`).
  An earlier version of this chart named them a storage window. That was wrong.
- Record handler `0x1009CEE0`. Mog Menu `0x10146860`. Style list `0x101D7E60`, `0x101D80E0`, `0x101D80A0`, its rows `0x101D80F0`.
- The style list takes the opening rule of the scrolled lists (`0x101F7EC0`), which turns off the generic confirm sound (`0x101196F0`).
  So the 2, 3 and 4 of its rows come only from its own handler.
- The texts are entries of the Errors table of that build.

## Kuluu

- Built, not compiled: the place, the other house, the synthesis, the costume, the job choice hold, the home nation, the second floor, the open house and the list of `/remodel`.
- Built, not compiled: `/mailbox` and `/deliverybox` before the record (`mailbox_answer`), and `/sendpost` before the
  record, which gives the command error. Kuluu has no other `/sendpost`.
- Built, not compiled: `/bank`, `/bank2`, `/storage`, `/locker` and the same rows of the container lists
  (`awaits_house_record` in `view_house.rs`), the storage row of the second page and the dim Mog House row.
  The Moogle's list plays no sound 4, and the Mog Menu does not close by itself. Neither has a case in play.
- Built, not compiled: the exit list before the record (`MogHouseOccupancy::Unrecorded` in `local_menu/exits.rs`), the question for
  exit bit 0 with the second floor unlocked and for a visitor, the dim "Change floors." of the own house, and its 2 and 4.
  The recorded visitor without exit quests also got the question
  ([record](../mog-house-host-role-swap-paired-observations-20261202.json)). The other cells were read only.
- Built, not compiled: the districts of the home nation upstairs (`listed_bit`), and the sent exit bit 0. The first floor's
  question does not lead upstairs with exit bit 0. A character whose Mog House flag has `0x40` enters on the second floor.
- Kuluu takes the open byte from the record. After its own Open Mog or Close Mog request it changes the state at once.
  So a Close Mog lets the two commands through a little before the reference does.
- Kuluu counts an unknown owner as the player.
- Built, not compiled: the Emote List and Mount list test of `/layout`, for a macro line over the list (`emote_or_mount_list_open` in `text_input/mod.rs`).
  In Kuluu the chat line does not open over these lists, so only a macro reaches the test.
- Built, not compiled: the record that has not arrived (`SceneSnapshot::self_house_record_pending`).
- Built, not compiled: sound 3 of No changes, in `row_confirm_cue` of `dialog.rs`.
- Built, not compiled: a word with an argument acts as the word alone.

## Unknowns

- Whether the question upstairs before the record has the same words. It is another text entry than the one of the first floor.
- Whether 2 of the typed line or 4 of the refusal is heard first.
