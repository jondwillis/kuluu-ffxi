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
| `0x053` lock off at a job change | `0x101D4890`, `0x101D68A0` keep the request due; the open Moogle menu sends it. See [Style lock off at a job change](#style-lock-off-at-a-job-change) | Same |
| `0x05D` | `0x1007FCC0`: command error. From the Emote List (`0x102271A0`) the error shows without the echo | Same |
| `0x05E` | `0x1008ABE0`: nothing. The request stays due and is tried at each update. See [Zone line request](#zone-line-request) | No interval; see the same section |
| `0x0A0` | `0x10079420`: nothing | Same |
| `0x0A1` | `0x100798E0`: command error | Same |
| `0x0C4` naming window | `0x101E6A60`: error sound, and the window closes | Same |
| `0x0C4` worn or taken off | `0x101E72A0`, `0x101E7330`: nothing | Same |
| `0x0E7` | Nothing | Same, except that `on` for `/shutdown` has no interval |
| `0x0E8` | Nothing | Same |
| `0x0F4` | `0x101FCDE0`: the list window opens with no line or sound. The client emptied its list before the test | The window opens on the last list |
| `0x0F5` | `0x101FD140`: error sound. The action menu closes and the list stays | Same. `MapScreenState::last_track` keeps the time of the last Track; the session refuses the request. Track closes the map (`0x101FCF60`), so a second one inside 1 s is hard to reach |
| `0x0F6` | `0x101F9350`: nothing | Same |
| `0x100` | `0x101D5FF0`, `0x101D6940`, `0x1024E4F0`: the result is not read | No interval |
| `0x119` | Nothing | Same |

- A typed line or a macro prints `>> <line>` and then the error (`0x10080DC0`). Other sources print the error alone.
- `/shutdown on` has no interval in Kuluu, because `/exit` and a closed window send it and then disconnect. A refusal would leave the character in the world.
- `0x100` has no interval in Kuluu. The reference loses a second, different job choice inside 1000 ms, but plays its effect.
  Kuluu sends it. See [Job change request](#job-change-request).
- Every `0x053` change, but not a status query, first passes a 9000 ms wait (`0x101A92D0`) with its own line. So the queue mostly refuses a query, or a change just after one.
  See [Style lock wait](#style-lock-wait).
- A step while resting uses the interval, as `/heal` does. `0x10098140`, the sender without the interval, has no caller and no pointer to it.
  The recorded trial agrees (`docs/play-clip-sequences-reference-implement-084c-w345-20261225.json`, `heal_within_1_s_of_a_movement_stand`).

### Style lock wait

A lock change is refused while the last one is 9000 ms old or less (`0x101A92D0`). All senders below share one clock.
A paired trial saw the reference refuse at up to 9.84 s and admit from 9.80 s on
(`docs/slash-command-november-retrial-observations.json`, `style_lock_wait`). Why this is longer than 9000 ms is unknown. Kuluu keeps the observed 9.75 s.

| Source | Inside the wait | The wait starts |
| --- | --- | --- |
| `/lockstyle` | Sends: a query is no change | Never |
| `/lockstyle on`, `off` (`0x101A9600`) | "You must wait longer before repeating that action." | Before the send, so a request that the interval refuses starts it too |
| `/lockstyleset` with no number, or `echo` (`0x101A95A0`) | The same line | Only when the request leaves |
| `/lockstyleset <n>`, and Style Lock in the set menu (`0x101A93C0`) | The same line. The menu closes as after a success | Before the send |
| Config > Misc. 3 (`0x1019CE90`, `0x1019CED0`) | The row is disabled | With its change |

- The set menu prints "Appearance locked to equipment set" only after a request that left. An interval refusal prints nothing.
- In Kuluu the notice shows also when the interval refuses the set menu. That needs a `/lockstyle` query less than 1 s before the menu row.

### Style lock off at a job change

The player confirms a job in an own Mog House (`0x101D4890`) or at a Nomad Moogle (`0x101D68A0`).

1. The client sends `0x053` with count 0, mode 0 and menu flag 0 at the confirm. It sends it with the lock on or off.
2. The request does not ask the 9 s wait and does not start it. The 1000 ms interval still applies.
3. The client's own lock state goes off only when the request leaves.
4. When the interval refuses it, a flag stays set. Two windows try again at each update: the Mog House menu (`0x10146640`) and the menu of a Nomad Moogle (`0x10146A80`).
   Each stays open under the chooser and the job grid, so the request leaves within about 1 s.
   An earlier version of this chart took `0x10146640` for the chooser. Its rows 5 to 7 are Layout, Open Mog and Remodel.
   That the menu stays open is inferred: the menu of a Nomad Moogle closes the chooser from its own update.
5. A later job change that sends at once does not clear an older flag.

- LSB answers mode 0 with the "Style lock mode disabled" message when the lock was on, and with nothing when it was off. This is a fixture fact, not a reference rule.
- Kuluu sent no such request. LSB took the lock off at `0x100`, but Kuluu kept its own state on and locked again at the next zone entry.
- The reference keeps the flag through a zone change. In Kuluu it ends with the map session.

### Job change request

Read by `implement-2d89-w317` on the same build. No client ran for this section. Built, not compiled.

**The job grid** (`0x10146C50`, `0x10146E90`)

1. A job that is not unlocked is a dim cell. A confirm there plays sound 4 and does nothing.
2. Every unlocked job is a normal cell, also the present main and support job. Only the colour of their level differs.
3. A confirm on a normal cell plays sound 2. Then the grid tests the job.
4. The present main job and the present support job are refused in both lists. The client plays sound 4, sends nothing, and the grid stays open.
   So the two jobs cannot be exchanged in one step.
5. Any other job closes the grid and returns to the chooser. The choice is the pair (job, 0) for the main list and (0, job) for the support list.

**The choice** (`0x101D4890` in an own Mog House, `0x101D68A0` at a Nomad Moogle)

1. A pair equal to the last pair of this stay in the zone plays sound 4 and does nothing else. The server's answer does not matter.
   A choice that still waits for its send has the same answer, but that wait is one update.
2. Otherwise the client starts the job change effect, sends `0x053` (the section above) and marks `0x100` as due.
3. The next update sends `0x100`. It does not wait for the effect.

**Why `0x100` does not wait**

- The updates (`0x101D5FF0`, `0x101D6940`) do ask whether the effect still runs, through `0x10062ED0`. That test compares the caster and the target.
- The start names the player as the caster and the Moogle as the target. The test names them the other way round, so it never finds the effect.
  The other callers of the pair of functions (`0x1009F4C0`, `0x101437A0`, `0x101D6BA0`) use one actor for both, where the order has no effect.
- A recorded packet trace agrees. The effect started at 427.03 s, and `0x053` and `0x100` left in one datagram at 427.22 s. The effect ended about 6 s later
  (`docs/mog-house-job-change-effect-observations-20261214.json`). In the paired runs of 2026-12-26 the answer came 0.35 s, 0.52 s and 1.64 s after Enter
  (`docs/job-change-fade-in-trigger-paired-implement-084c-w697-20261226.json`).
- An earlier version of this chart said that `0x100` leaves after the effect. That was wrong.

**A lost request**

- The send does not read the result of the 1000 ms interval. A second, different job inside 1 s of the first send is lost.
  The player sees the effect, and the job does not change. The same job is then refused as the last pair until another job is chosen.
- The steps from one grid to the next take about that long, so a fast player can reach it. Kuluu does not copy this.

**The effect**

- It is routine `main` of file `0x13AE` (5038, ROM/16/100.DAT, directory `jobc`). It takes about 313 ticks, or 252 when the look changes.
- It plays for a main and for a support job, in an own Mog House and at a Nomad Moogle. It needs a Moogle:
  the NPC that the player last talked to, else the first one, with model `0x52`, `0x3D5`, `0x58A` or `0x939` (`0x100A0080`, `0x100A0010`).
- No packet starts it, so other players do not see it. They see only the new look that the server sends.
- Nothing in the job menu stops it. The routine ends by itself or with the old model. A closed menu changes neither the effect nor the request.
- A zone change removes the due request with the zone (`0x10093B70`). As the wait is one update, that is not reachable in practice.
- Kuluu already played the effect, but only for a main job in an own Mog House. It now plays it for each choice that is sent.
  Kuluu takes the nearest Moogle, not the last one that the player talked to.

**After a choice**

The client refuses the Moogle menu, the house commands and the storage windows for a time. See [Hold after a job choice](#hold-after-a-job-choice).

**Third sender**

- `0x1024E4F0` answers a yes or no question of a party window with job levels (`joblevel`, `partywin`). It sends `0x100` with both jobs.
- Its owner loop is `0x1024E110`, which has no caller and no pointer to it. So only the two Moogle menus can send `0x100` in this build.

### Hold after a job choice

Read by `implement-2d89-w317` on the same build. No client ran. Built, not compiled.

**Start and end**

- The job grid starts the hold after it hands a choice on (`0x10146E90`). A choice that is refused as equal to the last one starts it too.
  The refusal of a present job does not.
- The client stores its server clock in whole seconds plus 3 (`0x10103B30`). A test refuses while the stored value is not below the clock.
  So the hold ends when the fourth full second starts: after more than 3 s and at most 4 s.
- A later choice starts it again. Nothing else ends it: not the server's answer, not the end of the effect, and not a closed menu.

**What it refuses**

| Place | Reference | Refusal | Kuluu |
| --- | --- | --- | --- |
| Every row of the Mog House menu | `0x10146860` | Sound 2 of the row, then sound 4. The menu stays open | Built. A dim row keeps its own answer |
| Every row of the menu of a Nomad Moogle | `0x10146B60` | Same | Built |
| `/mailbox`, `/deliverybox` | `0x1007E490` | Command error | Built |
| `/garden` | `0x1007E8D0` | Command error | Built |
| `/layout`, `/remodel` | `0x1007E630`, `0x1007E7A0` | Command error | Built |
| `/sendpost` | `0x1007E560` | Command error | Kuluu has no such command |
| `/bank`, `/bank2`, `/storage`, `/locker` | `0x101DC3E0` | Command error | Built |
| `/satchel`, `/sack`, `/case`, `/wardrobe` to `/wardrobe8` | `0x101DC540` | Command error, also in the field | Built |
| The container list of the main menu | `0x10150210` | Sound 2 of the row. No window, no error sound, no line | Built |
| The Storage list of a Moogle | `0x10147270` | Sound 4 for Mog Safe, Mog Safe 2, Storage and Mog Locker, nothing for the others | Not reachable: the row that opens the list is held |

- That `0x10150210` is the list of the main menu is inferred from its rows. No client showed it.
- Not held: `/recycle` and the Recycling Bin (container `0x11`), the Change Jobs chooser, the job grid, and Escape in any window.

**Order of the tests**

- A house command first tests the place, then another player's house, then an open window. Each has its own answer. The hold comes next.
- `/layout` tests the hold before a changed layout, the second floor and the furniture data. `/remodel` tests it before the unlocked second floor.
- `/bank2` without a Mog Safe 2 prints its line before the hold. `/satchel` tests its access after the hold, and both give the command error.
- `/bank`, `/bank2`, `/storage` and `/locker` test another player's house after the hold.

Kuluu keeps the hold in the session (`moogle_hold.rs`). The viewer reads `SceneSnapshot::moogle_menu_held` and has no clock of its own.

### Zone line request

`0x1008ABE0` is the only sender of `0x05E`. A crossed zone line (`0x1008B100`) and the Mog House door (`0x1008AEC0`) start it.

- The screen fades out for 60 units first, about 1 s. Then the request leaves.
- When the interval refuses it, the state does not change and the next update tries again. The reference never loses the request.
- s2c `0x05B`, s2c `0x065` mode 5 (`0x1009EE60`) or a zone-in (`0x10093720`) ends the wait for the answer.
- A second request needs a fade in and a fade out, about 2 s. So the interval does not refuse it in normal play.
- The sender writes the line id at 4, the exit bit at `0x16` and the exit mode at `0x17`. It writes nothing from 8 to `0x15`.
  The exit bit (`0x10097BC0`) and the exit mode are 0 at an ordinary zone line.
- Kuluu wrote the position at 8 to 19 and the character's index at 20. It now writes 0 there.
- Kuluu waits 1.2 s after the crossing and has no interval on this request, so nothing can refuse it.

## Table

"Interval" names the queue form. Offsets are from the start of the packet, so 4 is the first body byte.
Codec is `kuluu-session/src/session/codec.rs`.

| Id | Reference sender | Trigger | Layout | Kuluu builder | Verdict | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x028` | `0x100EB800`, interval | Drop from the item menu, and the linkshell menu with quantity 1 | 12 bytes: quantity u32 at 4, container 8, index 9 | codec `build_subpacket_item_dump` | Same bytes | Static; `communication.json`, the shared discard row |
| `0x04E` kinds `0x01`, `0x0F` | `0x100DF8E0`, no interval | Kind `0x01` has no caller found. The caller of kind `0x0F` was not read | 60 bytes: command at 4 | None | Kuluu sends neither kind | Static |
| `0x053` | `0x100E55D0`, `0x100E5660`, interval | Lock style on, off and zone entry | `0x88` bytes: count 4, mode 5, menu flag 6, entries of 8 from 8 | codec `build_subpacket_style_lock` | Same | `equipment.json`, a 136-byte capture |
| `0x05D` | `0x1007FCC0`, interval | An emote command | 16 bytes: id 4, index 8, number 10, mode 11, Param u16 12 | codec `build_emote` | Different; fixed | [Emotes](#emotes) |
| `0x05E` | `0x1008ABE0`, interval | A zone line or a Mog House exit | 24 bytes: id 4, exit bit `0x16`, exit mode `0x17` | codec, the two zone-line builders | Same for the Mog House exit; different at a zone line, fixed | [Zone line request](#zone-line-request); `mog-house.json`, bytes recorded |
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
| `0x100` | `0x100F1070`, interval | The update after a job is chosen at a Moogle | 6 bytes, sent as 8: main 4, support 5 | codec `build_subpacket_myroom_job` | Same bytes and moment; refusals different, fixed | [Job change request](#job-change-request); a recorded packet trace |
| `0x102` | `0x100FD200`, interval | Blue magic, automaton and Monstrosity changes | 164 bytes: kind 4, zero 5, 156 bytes from 8 | codec | Same | `jobs.json`, packet rows of the set changes |
| `0x119` | `0x100FD6D0`, interval | The emote list opens | 4 bytes: header only | codec `build_subpacket_emote_list_req` | Same | Static |
| `0x0B5` kind `0x18` | `0x100E3400`, interval | A linkshell line in a Ballista zone | Kind 4, zero 5, text from 6, a zero | codec `build_subpacket_chat` | Same bytes; the limit differs | [Chat text](#chat-text) |
| `0x0B7` kind `0x27` | `0x100E3650`, interval | Yes in the Mute List Delete question | Kind 4, zero 5, name 6, one space at `0x15` | `ffxi-proto/src/assist_channel.rs` | Same | Static; the bytes are pinned by a unit test |

## Emotes

- The Param depends on the emote number: 43 (`/hurray`) sends 1, 65 to 68 (`/dance1` to `/dance4`) send 2 to 5, and 96 (`/aim`) sends `0x35`.
- The bell sends the note and the job emote sends the job. Every other emote sends 0.
- An emote at the player's own character sends id 0 and index 0, as with no target.
- A pick in the Emote List runs its line without an echo (`0x102271A0`, `0x10080DC0`), so a refusal prints the command error alone.
  The pick of the ability lists is another function (`0x10226500`).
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
  The test uses the final name, typed or remembered.
- Every `/vote` gets the same answer until the client has the blacklist (`0x1A698` of the network block). The last page of s2c `0x041`
  (stat bit 1) and any s2c `0x042` end the wait. The network block is made anew in each zone. Built, not compiled (`BlacklistedNames::admits_vote`).
- A refusal during the wait also asks for the list with c2s `0x03C`, at most once in 60 s (`0x100E0AA0`). Kuluu does not ask.
  LSB sends the list with each zone-in, so the request matters only when that packet is lost.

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
