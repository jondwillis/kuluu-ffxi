# PlayOnline message rows and the content list trigger: stub observation

Serves `kuluu-next-7m8.27.24`, `.25`, `.26` and `.23`. No Kuluu client was run, so no scorecard row moves.
It answers the open points of `playonline-message-window-implement-ae58-w8-20270102.md`.

## Evidence identity

- Reference: a private copy of `build/reference-pol-stub` (pin `4cb22de1`), game 30261102_0, baseline, 1280x720, 15 FPS. Times below are order evidence only.
- The app was changed in three places, without a compiler, by `artifacts/implement-ae58-w19/patch_reference_app.py`.
  App SHA-256 before `844572773c727e58a6530660fe38bb5dca7713e51fe9c9b5103a4b88afdae8a3`, after `62a961789f8199e9276b337e1d1c4fe5766732e78ba8d37eee1ad2006e54d363`.
- `scripts/pol-stub/host64-pol-message-files.patch` is the same change as source. It applies to the tree, but it was not built or run.
- Local server slot 0, character Surveythrr. `pol_stub.py` was the only PlayOnline endpoint. The game folder and the Viewer folder were private copies.
- Fixtures and logs: `artifacts/implement-ae58-w19/` (`three`, `create`, `many`; `.jsonl` is the request log). `make_messages.py` made the messages.

## Why the list was empty

The stub data was correct. The reference port has two defects in the file slots, and each one alone empties the list.

| Slot | Original PlayOnline core | Port |
| --- | --- | --- |
| 931, list a folder | Entry n starts at buffer + n * 0x208. Its name is at +8. | Writes each entry 8 bytes too far |
| 291, file name to header | First argument: header out. Second: name. | Reads the two arguments in the opposite order |

- The original was read in `polcore.dll` `73b1864b` (`0x1002f1b0`, `0x1001b640`). The game's call sites agree with it, not with the port.
- So no stub data can make rows appear in the unchanged port.
- Slot 271 was a stub that always fails. The original splits the body at byte 0x07. With the split, the title and the text appear.
- Slots 272 and 1483 are still stubs. A composed reply and the `Title:` text of system-made types are therefore not evidence.

## List (observed)

- The first row is a header row: From, To, Type, Date. It is part of the list: the cursor starts on it, and it scrolls away.
- One row for each message, the oldest send time first. The order does not depend on the service order or the type.
- From is the sender name. To is the receiver's handle name.
- Date is `YY/M/D H:MM:SS` in the computer's local time. Month, day and hour have no leading zero. The header time is Unix time.
- The window shows 15 rows, the header row included. More rows give a scroll bar at the right edge. Right moves to the last page. Up on the first row does not wrap.
- There is no help text on a row. Enter on the header row does nothing. Escape closes the window.
- The header's own title is not shown in the list.
- The list reads the unread folder (`msg/r/b`) each time it opens. Messages in the read folder were not listed.
- From code, the list has room for the new-message count plus 7 messages. This agrees with one run: files that were added by hand beyond that count were left out.

| Type | Text | Opens |
| --- | --- | --- |
| 0 | `[NRM]` | Received menu |
| 1 | `[FWT]` | Friend request menu |
| 9 | `[FOK]` | Received menu |
| 10 | `[FNO]` | Not opened |
| 14, 15, 16, 18, 19 | `[GRP]` | 14: received menu, three rows grey. The others were not opened |
| 30 | `[SYS]` | Received menu, two rows grey |
| 5, 11, 12 | `[OTR]` | 12: refused. 5 and 11 were not opened |

From code only: type 3 gives `[KNK]`, and each type that is not in this table gives `[OTR]`.

## Open a message (observed)

Enter on a row prints to the chat log, then opens a menu in the place of the Friend List menu. The list stays visible.

- Chat lines, in this order: `From: <sender>`, `Title: <text before byte 0x07>`, `Message: <text after it>`.
- For types 1, 9 and 14 only From and Title were printed. There the original makes the title text from the type (slot 1483).
- An `[OTR]` row prints `You cannot display this type of message.` in the error colour. No menu opens.
- Opening alone moves no file and sends no request.

Received menu. The cursor starts on the row that was used last:

| Row | Help | Type 14 | Type 30 |
| --- | --- | --- | --- |
| Reply | `Reply to sender.` | grey | grey |
| Ignore Sender | `Add sender to Ignore List.` | grey | grey |
| Leave Unread | `Leave PlayOnline message as unread.` | | |
| Exit | `End PlayOnline message viewer and return.` | grey | |

- For type 14, Reply and Ignore Sender have the help text `Cannot select while playing FINAL FANTASY XI.` For type 30 the grey rows keep their own help text.

Friend request menu (type 1):

| Row | Help |
| --- | --- |
| Accept | `Allow your handle to be added to this person's Friend List, and add this person's handle to your Friend List.` |
| Decline | `Decline having your handle added to this person's Friend List.` |
| Ignore Sender | as above |
| Leave Unread | as above |

## What each action does (observed)

| Action | File | List | Chat |
| --- | --- | --- | --- |
| Exit | moves from `msg/r/b` to `msg/r/a` | the row goes away | `Marked message as read.` |
| Decline | moves to `msg/r/a` | the row goes away | `Declined friend registration.` |
| Leave Unread | stays | the row stays | none |
| Escape | stays | the row stays | none |
| Ignore Sender | not confirmed | asks `Add sender to Ignore List?` with Yes and No. The cursor is on No | none |

- There is no delete row. The service copy is already deleted in the lobby, after the file is saved.
- None of these actions sent a request to the stub. In the original, Decline can send a reply; the port does not show that.
- After Exit and Decline the cursor goes to the header row. After Leave Unread and Escape it stays on the message.
- Not run: Accept, Reply, and Yes in the Ignore dialog.

## Lobby requests (observed)

- One `msglist` with cap 16. Then `msgread` and `msgdelete` for each message, one message at a time, the last listed message first.
- With 16 messages the game did not ask for a second list.

## Content ID list trigger (observed)

| Stub time | Request | Data |
| --- | --- | --- |
| 8.702 s | status, lobby | `feffffffffffffff00000000feffffffffffffff01000000` |
| 9.1 to 17.1 s | messages | |
| 174.966 s | contentlist | empty |

- The request follows the lobby status, but the sign-in does not cause it. It came after Yes on `Register "<name>" and begin play?` in character creation. `Player data registered.` then appeared.
- Three other lobby sessions and name reservation sent no `contentlist`.
- From code: the game runs mode 19 after it registers a new character (lobby operation 3) and after lobby operations 5 and 6. The character list request follows it. Operations 5 and 6 are likely rename and race change; they were not run.
- OK then gave `POL-0001`. The fixture's table had no record for the new character. That is the likely cause, and it agrees with the scored row for a character with no content record.
- The request bytes are those of the port's stub verb. The service request has no body (category 1, opcode 3). No service traffic was seen.
- Difference: Kuluu sends the reload once at sign-in, after the lobby status, and does not send it after character creation.
  The port's comment says that the retail core also sends one by itself after the lobby status. That is not observed here.

## Can Kuluu's PlayOnline sign-in run against a local service?

Yes, by code reading. It was not run. `KULUU_POL_HOST_OVERRIDE=127.0.0.1` sends each chat and profile connection to this host and keeps the ports.
Use the address without a port, so the two services stay on different ports.

The override does not cover the lobby. The lobby host comes from the server profile, and its default is the real lobby.
The trial profile must name the local server, or traffic leaves the host. A launch tool must refuse a PlayOnline profile with any other host.

The service must implement:

1. Chat, TCP 51240: a clear greeting with a clock and the client's address; read USER and take the RSA modulus; numeric 300 with the encrypted 8-byte key; then the stream cipher; read NICK; an optional routing numeric 300; numeric 422.
2. Profile, TCP 51220, one transaction for each connection: the 0x28-byte handshake, the 0x18-byte reply with a token, then the enciphered request and reply.
   - (4,7) member login: a status only.
   - (4,6) world select: a 0x80-byte reply.
   - (4,5) status, for the lobby, character select and leaving: a 0x20-byte reply.
   - (1,3) content list: an 8-byte preamble and 0x68-byte wire records.
   - (3,3), (3,0), (3,2) messages, when Kuluu has a client for them.
3. Lobby bridge. Kuluu uses the first 16 bytes of the (4,5) reply as the lobby session value. The service must sign in to the local server's auth port and return that session hash.
   Kuluu also sends account ID 0 in the data packet 0xA1, and the local server refuses a different ID. A proxy such as `scripts/lobby_provider.py` must write the real ID there.

- The in-process mock in `ffxi-pol/src/transport.rs` (tests) already speaks parts 1 and 2. It is the natural start for the service.
- Only the launcher form can start this sign-in. `play` with a user name and password refuses the PlayOnline flavour, and `run-client.py` uses `play`. So the trial needs a launcher launch and typed, synthetic credentials.
- Such a run can score the order and the content of requests, and the windows. It cannot prove that the real service accepts them.
