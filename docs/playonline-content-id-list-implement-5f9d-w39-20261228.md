# PlayOnline content ID list reload (cmd 1 sub 3): wire form and Kuluu path

Serves `kuluu-next-7m8.27.23` and supplies the content link source that
`kuluu-next-7m8.27.21` waits for.
This record states the request and reply form, what the recorded reference run
did and did not show, and how Kuluu sends and parses it.

## Evidence identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (build 2026-11-02).
- Identified PlayOnline Viewer binaries: `polcore.dll` build `73b1864b` (viewer 1.18.15e, the static reading behind `ffxi-pol`) and `f5af5837` (viewer 1.18.00n, cross-check), `app.dll` `7ba99828`.
- Reference port: `runtime/portable/gamecore_presence.c` (`s175_content_begin`, `s176_content_poll`, `msg_poll` kind 175), `runtime/portable/gamecore_config.h` (`GamecoreRequestHost` verbs), `host/host64.c` (`--pol-status stdio`).
- Upstream commits in the reference history: `36886270` (the game's PlayOnline requests go to the launcher), `58517e68` (send the content ID reload to the launcher's session), `74e9c52e` (keep the content table when the launcher does not know the reload).
- Retail `gamecore` slot reading: `specs/gamecore-slots.presence.txt` slots 175/176/177 and `specs/gamecore-slots.session.txt`, game `30261102_0`; record layout also in `docs/pol-stub-handle-research-20261202.md`.
- Recorded reference observation: `artifacts/implement-5f9d-w22/ref-pol.log` and `artifacts/implement-5f9d-w22/pol-reference.jsonl` (build `build/reference-pol-stub`, `--pol-status stdio`, baseline, local slot 0, fixture `build/implement-5f9d-w22/pol-lobby.json`).
- Kuluu: `ffxi-pol/src/{content,profile,transport}.rs`, `kuluu-session/src/pol_inhouse.rs`.

## Request wire form

The request is one profile-service transaction on its own connection, as for
the other profile transactions (`ffxi-pol/src/transport.rs`, read from
`polcore.dll` `73b1864b`):

- Host `pp%03d.pol.com`, port 51220 (`profile::PORT`), one transaction per connection.
- Plaintext 0x28-byte connect handshake; its 0x18-byte reply supplies the 4-byte connection token at offset 0x14.
- Enciphered 0x28-byte request header (`profile::request_header`, polcore `0x1001f5e0`):
  - byte 0: `2` (`REQUEST_MAGIC`)
  - byte 1: category `1`
  - byte 2: opcode `3`
  - byte 3: `0`
  - bytes 4..8: declared body length `0` (no body)
  - bytes 8..0x18: zero
  - bytes 0x18..0x28: `MD5(member_id[8] || secret[..15] || token[4])`
- No request body is sent; a declared length of 0 sends nothing after the header.

The category/opcode pair (`cmd 1 sub 3`) and the empty request body come from
the reference port and upstream record: `host/host64.c` names slots 175/176 as
"cmd 1 sub 3: loaded again in the game", `gamecore_config.h` names the verb
`contentlist` with no data, and `docs/playonline-request-comparison-implement-0e8f-w3-20261224.md`
lists `cmd 1 sub 3, no data`. The framing fields are the shared profile
transaction framing already read from `polcore.dll` `73b1864b`.

## Reply wire form

Superseded: a later reading of `73b1864b` refutes the trailer, the record layout and the position rule in this section.
Use `playonline-content-list-build-check-implement-ae58-w8-20270102.md`.

- 0x18-byte reply header (polcore `0x1001f690`): status byte at 0x01 (0 is
  success), body length at 0x04, redirect address at 0x08, token at 0x14.
- A non-zero status is a refusal; Kuluu maps it to `Error::Status` with
  `transaction = "the content ID list"` and keeps the old links.
- On success the body is a counted reply (polcore `0x1001fab0` and the chunk
  loop of `0x1001f800`): an 8-byte preamble with the record count at byte 0,
  then `count` records of `0x68` bytes. The records are read in chunks of at
  most `0x7F8` bytes; the final chunk carries the 4-byte checksum over all the
  records (`profile::seal_body` / `open_body`). The table holds at most 64
  records.
- Each record is the 0x68-byte slot 177 record:
  - +0x00 u8: bit 0 valid
  - +0x02 u16: content type (1 = FFXI character)
  - +0x04 u32: packed character id `(charId & 0xffff) | world << 16 | ((charId >> 16) & 0xff) << 24`
  - +0x08 u32: content ID
  - +0x0c u32: must be 0 for a character match
  - +0x10 u64: bit 15 registered to a handle; bits 16..21 handle index 0..63
  - rest: unknown, ignored

### Confidence and limits

- The slot 175/176/177 semantics, record layout and empty request are from the
  identified gamecore reading and the reference port.
- The counted-reply framing is the profile service's counted reply read from
  `polcore.dll` `73b1864b` (`0x1001fab0`); the content list's own reply routine
  was not re-read from a polcore binary in this pass (no `polcore.dll` is on
  this host). If the live service uses a declared body instead, the reply
  shape in `RetainedSession::content_list` is the one line to change.
- The recorded reference run (`artifacts/implement-5f9d-w22/`) did not reach
  the slot 175 path: its stub log has requests 1 (lobby status), 2 (msglist),
  3 (character-select status), 4 (world-leave status), and no `contentlist`
  request. The game's mode 19 (`0x100ee0b0`) is the only caller of slot 175 in
  FFXiMain and was not entered in that lobby-to-zone flow. So the trigger that
  makes the game call slot 175 after the lobby is recorded from the port and
  upstream source, not from a live reference observation in this pass.

## Kuluu before and after

Before: `ffxi-pol` had no cmd 1 sub 3 transaction, `RetainedSession` had only
the status requests, and `PolSession` had no content link source, so
`character_selected` never sent the character-select status in a live sign-in.

After:

- `ffxi-pol/src/content.rs` parses the 0x68-byte record and a counted list of
  up to 64 records, naming the lookup and link fields.
- `profile::CONTENT_LIST` is category 1 opcode 3.
- `RetainedSession::content_list` sends it with an empty body and
  `ReplyShape::Counted { record_len: 0x68 }`; a refusal returns `Error::Status`.
- `PolSession` sends the reload once per sign-in after the lobby status reply
  succeeds, turns valid FFXI character records registered to a handle into
  `ContentLink { content_id, handle, position = record index }`, and replaces
  the links only on a successful, well-formed reply. On refusal or a malformed
  reply it keeps the links it already had and the lobby continues.

Tests:

- `ffxi-pol --lib content`: record fields, link rules, 64-record list, truncated and oversized lists refused.
- `ffxi-pol --lib transport`: `content_list_sends_cmd_1_sub_3_with_no_body_and_parses_64_records` and `a_refused_content_list_returns_the_status_and_names_the_step`.
- `kuluu-session --lib pol_inhouse`: the lobby status now sends cmd 1 sub 3 after cmd 4 sub 5; `content_list_fills_the_character_select_link` shows the select status carrying handle 2, position 5 from the reply; `a_refused_content_list_keeps_the_old_links` shows a 0x70 refusal keeping handle 1, position 3.

## Reload after creation, and why the sign-in request stays

Added for `kuluu-next-7m8.27.23`. Kuluu now also sends the request after the server accepts a new character,
before the character list request, which is the order in the w19 record. This change is not run against a client.

The sign-in request stays, because the character-select status needs a handle and a position for the content ID.

- The game reads both from the PlayOnline core's content table (slot 177). It does not build them from the lobby.
- In the reference run, the table was filled before the game started: the launcher gave it to the port.
  So the game's character-select status was correct with no `contentlist` request.
- The pinned port has a fallback with no table. It builds records from the lobby list and registers each to handle 0.
  That handle is a port assumption, and the lobby list carries no handle. Kuluu does not copy it.
- Static reading of `polcore.dll` `f5af5837` (1.18.00): the content list routine `0x100217a0` has two direct callers.
  Both are small wrappers whose addresses appear in data tables (`0x1006dea8`, `0x1006ec24`). No login routine calls it directly.
  A call through those tables is not excluded. The Viewer's `app.dll` was not read.

So Kuluu has no other source, and it has no Viewer to fill the table. One difference remains:
Kuluu sends the request during its lobby sign-in, and the reference game sends none there.
Whether the Viewer sends it at its own sign-in is not known.

From code only (w19 record): the game also reloads after lobby operations 5 and 6, likely rename and race change.
Kuluu does not reload after a rename.

## Next check

Later result: `playonline-message-rows-implement-ae58-w19-20270102.md` shows the request after character creation, not at sign-in.

Drive the reference through the mode 19 path (the PlayOnline operation that
queues mode 19, or the lobby flow with its nonzero flag) under
`--pol-status stdio` and confirm `[pol-req] begin <id> contentlist ` appears
after the lobby status. Then, only with the user's explicit approval and their
own account, observe the live profile reply to confirm the counted framing.
