# Requests that both clients send: bytes and triggers

Read from the reference executable (game build 30261102_0) on 2026-12-30 by `implement-2d89-w308`, for `kuluu-next-dwfc.6.7`.
No client ran. A verdict here is a static comparison, not a paired trial.
[packet-requests-not-sent.md](packet-requests-not-sent.md) lists the requests that Kuluu did not send.

## Send interval

The reference queues a request by id. Most senders use the interval form of the queue.
That form refuses an id that it accepted 1000 ms ago or less. The caller then acts as if the request failed.
The second form has no interval. It replaces a request of the same id that still waits.
The queue does not clear its buffer, so a byte that the sender does not write holds old data. Kuluu writes 0 there.

Kuluu applies the interval to `0x061`, `0x0E8`, `0x0EA`, `0x102` and `0x11D`. For the other ids in the table it sends each request.
`kuluu-next-dwfc.6.24` owns that difference.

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
| `0x0E8` | `0x1007C220` with the interval, `0x10098140` without | `/heal`, and a step while resting | 8 bytes: mode u32 4 | codec `build_subpacket_camp` | Same for `/heal`; the step waits for the interval in Kuluu only | Static |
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
- A proposer on the blacklist gets no vote. Kuluu does not test that (`kuluu-next-dwfc.6.24`).

## Logout

- `on` is mode 1 (3 for `/shutdown`), `off` is mode 2. Any other word, or none, is mode 0. The words are exact and in lower case.
- The kind is 1 for `/logout` and 3 for `/shutdown`.
- The request leaves only from the player states 0, 7 and `0x21` (resting). In any other state the command does nothing and prints nothing.
- Kuluu printed a usage line for another word, and sent the request from every state except an engaged `/logout`.
- The refusals for a mount, fishing and a costume come before that. Their message numbers were not compared here.

## Wide Scan

The list sender has a second branch. When a client field holds 1, it sends `0x0F6` in place of `0x0F4`.
What sets that field was not read. Kuluu always sends `0x0F4`.

## Chat text

The reference copies at most 150 bytes of a chat line. Kuluu copies 127 (`CHAT_TEXT_MAX_BYTES`).
The typed line is shorter than both limits. Only auto-translate text can reach them. `kuluu-next-dwfc.6.24` owns the check.

## Check scripts

`g452_status_queries.py`, `g453_emote_params.py`, `g454_poll_audience.py` and `g455_logout_words.py` compare the fixed requests in both clients.
They need `KULUU_TRACE_OUT_IDS=0x050,0x052,0x05D,0x061,0x0A0,0x0A1,0x0E7`.
