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
Other commands use the same test, among them `/mailbox`, `/deliverybox` and `/sendpost`. Before the record, each of
the three gives the command error alone, ahead of the test for another character's house (`0x1007E490`, `0x1007E560`).
The storage words read the test too (`0x101DC3E0`).

A cell with only an Errors entry prints that line alone. It has no command error and no sound.
The handlers do not read an argument, so a word with one acts as the word alone.
The echo of a command error shows the line as it was typed.

The zone test compares the player's zone with a list of the zones that have a Mog House.
It fails only while the zone data has not arrived, so Errors 72 has no case in play.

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
- Kuluu takes the open byte from the record. After its own Open Mog or Close Mog request it changes the state at once.
  So a Close Mog lets the two commands through a little before the reference does.
- Kuluu counts an unknown owner as the player.
- Built, not compiled: the Emote List and Mount list test of `/layout`, for a macro line over the list (`emote_or_mount_list_open` in `text_input/mod.rs`).
  In Kuluu the chat line does not open over these lists, so only a macro reaches the test.
- Built, not compiled: the record that has not arrived (`SceneSnapshot::self_house_record_pending`).
- Built, not compiled: sound 3 of No changes, in `row_confirm_cue` of `dialog.rs`.
- Built, not compiled: a word with an argument acts as the word alone.

## Unknowns

- Whether 2 of the typed line or 4 of the refusal is heard first.
