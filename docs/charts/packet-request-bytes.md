# Requests that both clients send: bytes and triggers

Read from the reference executable (game build 30261102_0) on 2026-12-30 by `implement-2d89-w308`, for `kuluu-next-dwfc.6.7`.
No client ran. A verdict here is a static comparison, not a paired trial.
[packet-requests-not-sent.md](packet-requests-not-sent.md) lists the requests that Kuluu did not send.

## Send interval

The reference queues a request by id. Most senders use the interval form of the queue.
That form refuses an id that it accepted 1000 ms ago or less. The caller then acts as if the request failed.
The second form has no interval. It replaces a request of the same id that still waits.
The queue does not clear its buffer, so a byte that the sender does not write holds old data. Kuluu writes 0 there.

The accept time is stamped before the packet is built. The second form does not stamp it.
Kuluu applies the interval to every id in the refusal table below and to `0x061`, `0x0EA`, `0x102` and `0x11D`, except where its row says no.
The session owns the test (`kuluu-session/src/session/rest_send_gate.rs`). It reports a refusal that the player sees as `ViewerEvent::RequestRefused`.

### What a refusal shows

Read by `implement-2d89-w312` on the same build. No client ran.

| Id | Reference caller on a refusal | Kuluu |
| --- | --- | --- |
| `0x028` | `0x101E7470`, `0x101E7720`, `0x101F45C0`: nothing. The drop is lost | Same |
| `0x052` | `0x10137300` returns false: error sound | Same; the editor keeps this interval itself |
| `0x053` typed | `0x1007F820`, `0x1007F8B0`: command error, and the lock state stays | Same |
| `0x053` from a window | Config `0x1019CF90`: nothing, and the option keeps its new value. Set menu `0x101A9760`: nothing | Same |
| `0x053` at zone entry | `0x101A96A0`: nothing | Sent without the test, and it starts no interval |
| `0x053` lock off at a job change | `0x101D4890`, `0x101D68A0` set a flag. `0x10146640`, `0x10146A80` send it when the Mog House menu next opens | Kuluu does not send this request |
| `0x05D` | `0x1007FCC0`: command error. From the Emote List (`0x10226500`) only the second line shows | Command error; the Emote List shows both lines |
| `0x05E` | Not read | No interval |
| `0x0A0` | `0x10079420`: nothing | Same |
| `0x0A1` | `0x100798E0`: command error | Same |
| `0x0C4` naming window | `0x101E6A60`: error sound, and the window closes | Same |
| `0x0C4` worn or taken off | `0x101E72A0`, `0x101E7330`: nothing | Same |
| `0x0E7` | Nothing | Same, except that `on` for `/shutdown` has no interval |
| `0x0E8` | Nothing | Same |
| `0x0F4` | `0x101FCDE0`: the list window opens with no line or sound. The client emptied its list before the test | The window opens on the last list |
| `0x0F5` | `0x101FD140`: error sound. The action menu closes and the list stays | Error sound; the map closes, as for a request that left. Track closes the map, so a second one inside 1 s is hard to reach |
| `0x0F6` | `0x101F9350`: nothing | Same |
| `0x100` | `0x101D5FF0`, `0x101D6940`, `0x1024E4F0`: the result is not read | No interval |
| `0x119` | Nothing | Same |

- A typed line or a macro prints `>> <line>` and then the error (`0x10080DC0`). Other sources print the error alone.
- `/shutdown on` has no interval in Kuluu, because `/exit` and a closed window send it and then disconnect. A refusal would leave the character in the world.
- `0x100` has no interval in Kuluu. The reference sends it after the job change animation, and a second choice before that gets the error sound (`0x101D4890`).
  So the reference cannot reach the refusal. Kuluu sends at the confirm, where the test could lose a real change.
- Every `0x053` change, but not a status query, first passes a 9000 ms wait (`0x101A92D0`) with its own line. So the queue mostly refuses a query, or a change just after one.
  The wait holds the set menu's Style Lock too (`0x101A93C0`). Kuluu does not hold that row.
- A step while resting uses the interval, as `/heal` does. `0x10098140`, the sender without the interval, has no caller and no pointer to it.
  The recorded trial agrees (`docs/play-clip-sequences-reference-implement-084c-w345-20261225.json`, `heal_within_1_s_of_a_movement_stand`).

## Table

"Interval" names the queue form. Offsets are from the start of the packet, so 4 is the first body byte.
Codec is `kuluu-session/src/session/codec.rs`.

| Id | Reference sender | Trigger | Layout | Kuluu builder | Verdict | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x028` | `0x100EB800`, interval | Drop from the item menu, and the linkshell menu with quantity 1 | 12 bytes: quantity u32 at 4, container 8, index 9 | codec `build_subpacket_item_dump` | Same bytes | Static; `communication.json`, the shared discard row |
| `0x04E` kinds `0x01`, `0x0F` | `0x100DF8E0`, no interval | Kind `0x01` has no caller found. The caller of kind `0x0F` was not read | 60 bytes: command at 4 | None | Kuluu sends neither kind | Static |
| `0x053` | `0x100E55D0`, `0x100E5660`, interval | Lock style on, off and zone entry | `0x88` bytes: count 4, mode 5, menu flag 6, entries of 8 from 8 | codec `build_subpacket_style_lock` | Same | `equipment.json`, a 136-byte capture |
| `0x05D` | `0x1007FCC0`, interval | An emote command | 16 bytes: id 4, index 8, number 10, mode 11, Param u16 12 | codec `build_emote` | Different; fixed | [Emotes](#emotes) |
| `0x05E` | `0x1008ABE0`, interval | A zone line or a Mog House exit | 24 bytes: id 4, mode `0x16`, second byte `0x17` | codec, the two zone-line builders | Same for the Mog House exit | `mog-house.json`, bytes recorded |
| `0x061` | `0x10097FD0`, interval | Zone entry, Equipment, Status, a change in Equipment | 8 bytes: reason at 4 | codec `build_subpacket_clistatus_for` | Different; fixed | [Status query](#status-query) |
| `0x078` kind 5 | `0x100E9940`, no interval | Party > Level Sync opens its member list | 4 bytes: header only. The kind stays in the client | codec `build_subpacket_group_checkid` | Same | Static |
| `0x0A0` | `0x100F8E00`, interval | `/propose`, `/nominate` | Audience 4, text from 5, a zero | codec `build_subpacket_poll_propose` | Different; fixed | [Polls](#polls) |
| `0x0A1` | `0x100F8E70`, interval | `/vote` | Choice 4, proposer from 5, a zero | codec `build_subpacket_poll_vote` | Different; fixed | [Polls](#polls) |
| `0x0C4` | `0x100E9720`, interval | A linkshell item is worn or taken off, or a linkshell is made | 28 bytes: colour 4, index 6, container 7, flag 8, name 12 to 26, slot 27 | codec `build_subpacket_linkshell_item` | Same | Static, and the recorded bytes of `kuluu-next-mwmc.3` |
| `0x0E7` | `0x1007CD60`, interval | `/logout`, `/shutdown` | 8 bytes: mode u16 4, kind u16 6 | codec `build_subpacket_reqlogout` | Same bytes; triggers different, fixed | [Logout](#logout) |
| `0x0E8` | `0x1007C220`, interval | `/heal`, and a step while resting | 8 bytes: mode u32 4 | codec `build_subpacket_camp` | Same | Static |
| `0x0EA` | `0x1007C2F0`, interval | `/sit` | 8 bytes: mode u32 4 | codec `build_subpacket_sit` | Same | Static |
| `0x0F2` | `0x100FC7D0`, no interval | The sub-area changes (1), or an event reports one (2) | 8 bytes: state u16 4, sub-area u16 6 | codec `build_subpacket_submapchange` | Same bytes; triggers unknown | Static; [world-render-sub-area-interior.md](world-render-sub-area-interior.md) |
| `0x0F4` | `0x100F94A0`, interval | Wide Scan opens its list | 8 bytes: u32 1 at 4 | codec `build_subpacket_tracking_list` | Same, except [one case](#wide-scan) | Static |
| `0x0F5` | `0x100F9500`, interval | Track is chosen on a list row | 8 bytes: index u32 4 | codec `build_subpacket_tracking_start` | Same | Static |
| `0x0F6` | `0x100F9570`, interval | Yes in the stop question | 8 bytes: u32 0 at 4 | codec `build_subpacket_tracking_end` | Same | Static |
| `0x100` | `0x100F1070`, interval | The job change animation ends, or the change needs none | 6 bytes, sent as 8: main 4, support 5 | codec `build_subpacket_myroom_job` | Same bytes; the moment is unknown | Static |
| `0x102` | `0x100FD200`, interval | Blue magic, automaton and Monstrosity changes | 164 bytes: kind 4, zero 5, 156 bytes from 8 | codec | Same | `jobs.json`, packet rows of the set changes |
| `0x119` | `0x100FD6D0`, interval | The emote list opens | 4 bytes: header only | codec `build_subpacket_emote_list_req` | Same | Static |
| `0x0B5` kind `0x18` | `0x100E3400`, interval | A linkshell line in a Ballista zone | Kind 4, zero 5, text from 6, a zero | codec `build_subpacket_chat` | Same bytes; the limit differs | [Chat text](#chat-text) |
| `0x0B7` kind `0x27` | `0x100E3650`, interval | Yes in the Mute List Delete question | Kind 4, zero 5, name 6, one space at `0x15` | `ffxi-proto/src/assist_channel.rs` | Same | Static; the bytes are pinned by a unit test |

## Emotes

- The Param depends on the emote number: 43 (`/hurray`) sends 1, 65 to 68 (`/dance1` to `/dance4`) send 2 to 5, and 96 (`/aim`) sends `0x35`.
- The bell sends the note and the job emote sends the job. Every other emote sends 0.
- An emote at the player's own character sends id 0 and index 0, as with no target.
- Kuluu sent Param 0 for the six fixed numbers, and its own id and index for itself.

## Status query

The first body byte is a reason. Only the Equipment window writes 1; every other sender writes 0.

1. Zone entry sends one with 0.
2. Equipment sends one with 1 as it opens. Its status pane then asks with 0.
3. The interval refuses the pane. It tries again after 21 updates at 30 a second, at most 12 times in all. The second request leaves about 1.4 s after the first.
4. Status has the same pane and no request of its own. It sends one with 0 as it opens.
5. A change made in the Equipment window starts the pane again.
6. `/equip` and an equipment set send none.

`docs/equipment-status.md` recorded two requests per Equipment entry, 36 to 48 frames apart.
Kuluu sent one with 0 for Equipment, none for Status, and one after each `/equip` and set.
The session owns the interval and the second try (`kuluu-session/src/session/status_query.rs`).

Other senders with 0 are in the Mog House job window and three dialogs that show job or master levels. They were not compared.

## Polls

`/propose` and `/nominate` read a channel word first. The word is exact and in lower case.

| Word | Default chat mode without a word | Audience byte |
| --- | --- | --- |
| `party`, `p` | Party | 1 |
| `linkshell`, `l` | Linkshell 1 | 2 |
| `linkshell2`, `l2` | Linkshell 2 | 3 |
| `say`, `s` | Every other mode | 5 |
| `shout`, `sh` | Shout | 6 |
| `tell`, `t` | Tell | Refused |
| `unity`, `assistj`, `aj`, `assiste`, `ae`, `emote`, `em` | - | Refused |

- A refusal prints system message 105, "You cannot use that command in the specified chat mode.", and sends nothing.
- The text is the rest of the line, at most 150 bytes. With a word and no text the request has the audience and an empty text.
- Kuluu sent 5 and the whole line for every form.

`/vote` takes a number, a name, or a name and a number.

- A name has at most 15 characters and starts with a letter. It replaces the proposer of the last poll. It is sent in name case.
- With a name and no number the choice is 0. A number outside 1 to 8 is the command error.
- A proposer on the blacklist gets no vote. The line answers with the command error, and the interval has started (`0x100E0A50`).
  The test uses the final name, typed or remembered. The reference also refuses before it has the blacklist; Kuluu then sends.

## Logout

- `on` is mode 1 (3 for `/shutdown`), `off` is mode 2. Any other word, or none, is mode 0. The words are exact and in lower case.
- The kind is 1 for `/logout` and 3 for `/shutdown`.
- The request leaves only from the player states 0, 7 and `0x21` (resting). In any other state the command does nothing and prints nothing.
- Kuluu printed a usage line for another word, and sent the request from every state except an engaged `/logout`.
- The refusals for a mount, fishing and a costume come before that. Their message numbers were not compared here.

## Wide Scan

The list sender has a second branch. When a client field holds 1, it sends `0x0F6` in place of `0x0F4` and does not empty its list.
s2c `0x0F6` writes that field (handler `0x100F9720`, set by `0x100F9430`) with its state: 1 starts a list and 2 ends one.
So the branch is taken when Wide Scan opens again before the server has ended the last list.

The senders of `0x0F6` are that branch and Yes in the stop question. Cancel on the list sends nothing. Kuluu sent `0x0F6` there.

## Chat text

The reference copies at most 150 bytes of a chat line. Kuluu copies 127 (`CHAT_TEXT_MAX_BYTES`).
The typed line is shorter than both limits. Only auto-translate text can reach them.
Kuluu keeps 127. The LSB chat packet has 128 text bytes, and that server drops a packet above 136 bytes ("Bad packet size" in `packet_system.cpp`).
A line of 150 bytes would be lost there. What the retail service accepts is not known.

## Check scripts

`g452_status_queries.py`, `g453_emote_params.py`, `g454_poll_audience.py` and `g455_logout_words.py` compare the fixed requests in both clients.
They need `KULUU_TRACE_OUT_IDS=0x050,0x052,0x05D,0x061,0x0A0,0x0A1,0x0E7`.

`g480_repeat_wave.py` counts `0x05D` for two `/wave` lines inside 1 s and 2 s apart. `g481_repeat_typed.py` does the same for the other typed requests.
`g482_widescan_repeat.py` reads the Wide Scan requests. Their launch lines are in their docstrings.
