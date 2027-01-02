# PlayOnline in-game messages (cmd 3): wire form, message file and reference flow

Serves `kuluu-next-7m8.27.24` (list, sub 3), `kuluu-next-7m8.27.25` (read, sub 0) and `kuluu-next-7m8.27.26` (delete, sub 2).
This record is a static reading. It does not match any scorecard row.

## Evidence identity

- PlayOnline core: `polcore.dll`, file version `1.18.00`, SHA-256 `f5af5837ffefaf205ae92eea9ed3187f030b76c7240ff90a7bd367b5e6067f15`, retail install on the laptop.
  Its `.text` was decompressed without execution (reference `tools/unpack.py`). Addresses below are in this build.
- Kuluu's `ffxi-pol` cites the newer build `73b1864b` (Viewer 1.18.15e). `playonline-content-list-build-check-implement-ae58-w8-20270102.md` confirms the same cmd 3 wire form there.
- Game: the installed `FFXiMain.dll`, SHA-256 `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
- Reference port: `reference/xi-on-anything` pin `4cb22de1`, `runtime/portable/gamecore_presence.c` (slots 275 to 291).
- Live: `artifacts/implement-5f9d-w22/pol-reference.jsonl` shows one `msglist` request with cap 16, 0.2 s after the lobby status.
- No binary was run. No traffic went to a PlayOnline or retail host.

Source tags: **code** is read from `polcore.dll`; **game** is read from `FFXiMain.dll`; **unknown** is not settled.

## Common framing (code)

- Host `pp%03d.pol.com`, port 51220, one connection for each request. Handshake, request header, cipher and reply header are those in `ffxi-pol/src/profile.rs` and `transport.rs`.
- The request header has category 3, opcode 3 (list), 0 (read) or 2 (delete).
- The declared body length includes the 4-byte checksum, which is the last 4 bytes of the body.
- List uses the host index of the member's own ID. Read and delete use the host index of the header's receiver ID. For a received message these are the same host.
- An ID's host index is bits 41 to 47 of the plain 64-bit member ID.

### Request bodies

| Offset | List (sub 3) | Read (sub 0) | Delete (sub 2) |
| --- | --- | --- | --- |
| 0x00 u8 | 0 | header +0x3d (receiver handle) | header +0x3c (sender handle) |
| 0x01 u8 | 0 | header +0x3c (sender handle) | header +0x3d (receiver handle) |
| 0x02..0x08 | not set | 0 | not set |
| 0x08 u64 LE | own member ID, plain | receiver ID, plain; own ID for type 17 | same as read |
| 0x10 char[0x180] | `O/m/` and NUL | `O/m/`, the 96-character header name, NUL | same as read |
| 0x190 | u16 header cap, then u16 0 | u32 0 | not set |
| 0x194 u32 LE | 0 | size of the body to read (header +0x38) | checksum |
| 0x198 u32 | not set | 0 | absent |
| 0x19c u32 LE | checksum | checksum | absent |
| Declared length | 0x1a0 | 0x1a0 | 0x198 |

- The two handle bytes are in opposite order in read and delete. Both call sites were read twice.
- "Not set" bytes keep old buffer content in this build. Send 0. A server cannot depend on them.
- The plain ID is the value that `profile::id_decode` gives. The Viewer also masks IDs in memory with a key for each process; that key never reaches the wire.
- The meaning of read +0x190 is **unknown**. An offset into the body is possible. The client always sends 0.

## Message header, 0x48 bytes

| Offset | Size | Field | Source |
| --- | --- | --- | --- |
| 0x00 | u64 LE | sender ID | code |
| 0x08 | u64 LE | receiver ID; for type 17 a value that is not masked (group ID is likely) | code; group meaning unknown |
| 0x10 | char[16] | sender name, at most 15 bytes and NUL | code |
| 0x20 | char[16] | title, at most 15 bytes and NUL, cut at a whole double-byte character | code |
| 0x30 | u32 LE | sender's message sequence number | code |
| 0x34 | u32 LE | send time, server-corrected clock in seconds; the epoch is assumed to be Unix | code; epoch unknown |
| 0x38 | u32 LE | body size in bytes | code |
| 0x3c | u8 | sender's handle index | code (a reply swaps it with 0x3d) |
| 0x3d | u8 | receiver's handle index | code |
| 0x3e | u16 LE | bits 0..6: a caller value, meaning unknown; bits 7..11: type; bit 14: set by another operation, unknown; bit 15: valid | code |
| 0x40 | u16 LE | contents class is likely (1 is FFXI) | caller value, not confirmed |
| 0x42 | u16 LE | bit 0: cleared on send; bits 1..7: a sender setting, unknown; bit 9: refuse to send (-5457); bit 12: title was cut | code |
| 0x44 | u32 | not used by the code read | unknown |

Two forms exist:

- Wire form: each ID is the plain ID XOR `0x1C273E4567891133`. The receiver ID is not changed when the type is 17.
- Game form: the in-memory form, with the process key also applied. Kuluu does not need it.

Known types, from the slot 1071 text table of the reference specs: 1 friend request, 9 accepted, 10 declined, 11 deletion done, 12 deletion requested, 14 group invitation, 15 and 16 its answers, 18 removed from group, 19 group disbanded.
The reader treats type 14 specially. The game counts type 30 separately. The names of 17 and 30 are unknown.

### Header name

The name is the 0x48-byte wire-form header in base64 without padding: exactly 96 characters, 3 bytes to 4 characters, most significant bits first.
The alphabet is `TSG8IncW3HFKokOg79qzeCmZs2yBYEQVAUxR5rbwi4P@jMDLtpvad0f_J1hlN6uX`.
A name shorter than 96 characters is refused with -5120. Characters after 96 are ignored.
The alphabet has no character that a path cannot hold, but it is case-sensitive. Two names can differ only in case.

Test vector (synthetic): sender 900101, receiver 900102, names `Kuluutwo` and `Hello`, sequence 1, time 1798761600, size 29, handles 0, type 1, valid.
Its wire header is the `msglist` payload in `scripts/pol-stub/one-message.json`. Its name is
`kPfI2deuHpt0@s9w9zJwWIM0BWC0EWELTTTTTTTTTTS32mpjBtTTTTTTTTTTTTTTT7TTT38jkbjETTTTTTGTATTTTTTTTTTT`.

## Replies

The 0x18-byte reply header comes first. Status byte 0x01 is 0 on success.

### List (code)

1. A preamble of 8 bytes: u32 LE count at 0. Bytes 4..8 are ignored.
2. `n` records of 0x108 bytes, where `n` is the smaller of the count and the requested cap.
   Record +0x08 holds the 96-character header name. Bytes 0x00..0x08 and 0x68..0x108 are ignored and unknown.
3. A 4-byte checksum. It covers the preamble and all records as one running sum.

- The client reads records in groups of 7 (0x738 bytes) while more than 0x800 bytes remain. This is a read size, not a wire boundary.
- There is no paging field. The client reads one page of at most `cap` records. A server that sends more than `cap` breaks the checksum.
- The game always asks for 16. It deletes each message after it saves it, so the next list returns later messages.
- A cap of 0 succeeds at once with no request. A count of 0 still carries the checksum.
- The client clears the valid bit of each unused output header.

### Read (code)

- The declared reply length must be 4 or more, else -5120. The payload is the declared length less 4.
- The client reads the smaller of the requested size and the payload, then the 4-byte checksum over those bytes.
- The body is: up to 127 bytes of first text, byte 0x07, up to 4095 bytes of message text, NUL, then an optional binary attachment to the end.
- For type 14 the client also records the group invitation from a 0x20-byte attachment. Its layout is out of scope here.

### Delete (code)

- There is no reply body. Status 0 is success.
- Status 0x7e is also success, unless a Viewer-wide flag is set. Its likely meaning is "no such message".

### Errors (code)

| Result | Cause |
| --- | --- |
| `-5200 - status` | a non-zero status, unless listed here |
| -262 | status 121 |
| -261 | status 228 |
| -260 | status 180 or 244, or no answer in 100 s |
| -512 | status 230 to 233; the Viewer also marks the session as lost |
| -515 | the Viewer is not connected |
| -256 | all 4 request contexts are in use |
| -5120 | header not 8-byte aligned, no read buffer, or a short declared length |
| -5135 | checksum mismatch |
| -5136 | the polled context is not in use |

After a cancel, every poll reports busy for 10 s. A failed list can leave some headers filled.

## The saved file and the order of work (game)

Slot 836 starts the client once. The job then runs these steps:

1. List with cap 16. A start that fails is retried for 60 frames, then the job ends with its error.
2. For each valid header that is not already in work, start one receive job. At most 30 jobs run.
3. Read the body. Failure ends the job. Status 0x7e ends it without an error code.
4. Check `pub\homeNN\msg\r\b\<name>`. The message counts as new only when that file is absent.
5. Write the file. Its content is the body bytes only, of header +0x38 length. The header is only in the file name.
6. Delete on the server. This step runs only after the write succeeds. A failed open or write ends the job.
7. Add the message to the new-message counters.
8. Scan `r\b`. When it holds more than 200 messages, remove up to 4 for each pass. The oldest first is likely, from the compare order, and is not confirmed.

The folders are `r\b` (received, new), `r\a` (received, read), `s\b` and `s\a` (sent). `r\a` and `s\a` also have a limit of 200.
Choosing a message probably moves it from `r\b` to `r\a`: the job table has steps that build both paths. The exact order is **unknown**.

## Message window in the reference (game)

This section is from code only, and mostly from call sites and strings. No frame was captured. Treat each line as a lead until a trial shows it.

- The Friend List menu owns the window. It opens the resource menu `menu    msglist ` with the title menu `menu    titlehan`.
- The list is likely filled from the saved files, because its jobs scan the folders. A page of 16 entries is likely.
- Opening the window sets the new-message counter to 0.
- A text drawer maps each type to one of 12 kinds for the row. The text and icon of each kind are not recorded.
- Choosing a row loads its file. The text then goes to the chat log as `From: %s`, `Title: %s` and `Message: %s`, in that order.
- The action menu is `menu    mes1rcv ` for a received message and `menu    mes2frnd` from the friend path. `menu    msgline ` shows the friend-request text.
- The order of rows, the action labels and the sort direction are **unknown**. A stub trial or the menu resources must give them.

## Stub observation for a later worker

`scripts/pol-stub/one-message.json` serves one synthetic type 1 message. `pol_stub.py validate` passes. No trial was run with it.

- `msglist`: `payload_hex` is the 0x48-byte headers in wire form, one after the other. It is not the 0x108-byte record. The host applies the ID key.
- `msgread`: `payload_hex` is the body of exactly header +0x38 bytes. The stub returns one body for each request, so use one message or equal sizes.
- `msgdelete`: no payload. Use `result` -5326 to test status 0x7e and -260 for no answer.
- The reference port stubs slots 271 and 272, so the `Title:` and `Message:` text can be empty there. Check this before you score text.

```
python3 scripts/pol_stub.py run --fixture scripts/pol-stub/one-message.json \
  --log artifacts/<actor>/messages.jsonl -- \
  python3 scripts/run-reference.py --reference-root build/reference-pol-stub --pol-status stdio
```

Set the fixture's roster values first. Expect `msglist`, `msgread`, `msgdelete` in that order.
Then open the Friend List, open Messages, and capture the list, the chosen message and the action menu.

## Implementation outline

Types in a new `ffxi-pol/src/message.rs`:

- `MESSAGE_READ` (3, 0), `MESSAGE_DELETE` (3, 2), `MESSAGE_LIST` (3, 3) as `profile::Transaction`.
- `MessageHeader` with plain IDs, `MessageKind`, `to_wire`, `from_wire`, `file_name` and `from_file_name`. Keep unknown bits unchanged so the name round-trips.
- `MessageBody` (first text, text, attachment).
- `RetainedSession::{list_messages(cap), read_message(&header), delete_message(&header)}`. Delete returns `Deleted` or `AlreadyGone`.

`ReplyShape::Counted` does not fit as it is. It reads a u8 count and leaves the preamble out of the checksum. Cmd 3 needs a u32 count, a limit, and the preamble in the sum.

Mock-connector tests:

- list: request bytes at 0x08, 0x10, 0x190; 0, 1, 8 and 16 records; a wrong checksum; a sum that omits the preamble fails; status 121.
- read: handle bytes 0x3d then 0x3c; size at 0x194; short declared length; name round trip with the fixture header.
- delete: handle bytes 0x3c then 0x3d; declared 0x198; status 0x7e gives `AlreadyGone`.
- order: delete follows a successful save and never a failed write.

Owners: `ffxi-pol` for the wire, `kuluu-session` `PolSession` for the list, save and delete job, a config-directory store for files, and a selectable `PlayOnlineMessagesPlugin` for the window.
The plugin stays idle without a PlayOnline session.

## Side finding: cmd 1 sub 3

The same build's content list reply (`0x100217a0`) disagrees with the record in `docs/playonline-content-id-list-implement-5f9d-w39-20261228.md`:

- Correction: the client sums the preamble and the records, but it never reads or compares a trailer. See `playonline-content-list-build-check-implement-ae58-w8-20270102.md`.
- Its 0x68-byte wire record is not the slot 177 table record. Wire +0x00 is the table index, +0x04 bit 0 the registered flag, +0x05 the handle index, +0x08 the u16 type, +0x0c the packed character ID, +0x10 the content ID, +0x14 the word that slot 177 has at +0x0c, and +0x18 a 15-character name.

`kuluu-next-7m8.27.23` carries this finding.
