# PlayOnline requests: the game's own against Kuluu's

This record compares the PlayOnline requests that the game sends with the requests that Kuluu sends.
It is a source reading. No client ran, no packet was captured, and no live service was contacted.
It covers `kuluu-next-g7j8.7`.

## Evidence identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (build 2026-11-02).
- `FFXiMain.dll` `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`, `FFXi.dll` `4174a494067c058d9190b73a0212deb934625838f625ac360b5784c43bd8ffd7`.
- Request order: upstream commits `3688627`, `58517e6`, `74e9c52` (all ancestors of the pin).
- Port code: `runtime/portable/gamecore_presence.c`, `gamecore_slots.c`, `gamecore_config.h`, `host/host64.c`.
- Retail `gamecore` reading: `specs/gamecore-slots.session.txt` (slots 195/196, section C) and `gamecore-slots.presence.txt`.
- Kuluu: main `f1cb49eec`; `ffxi-pol/src/{transport,profile,authcode}.rs`, `kuluu-session/src/{pol_inhouse,auth_client}.rs`, `kuluu/src/view_native/launcher_ui/async_work.rs`.

The port does not build wire packets for these requests.
It forwards a verb and arguments to a launcher that holds the PlayOnline session.
That launcher is not in the checkout.
Wire layouts below come from the `specs/` reading of the retail `gamecore`, where it has one.

## Requests

| Request | Reference trigger and timing | Reference fields | Kuluu | Status |
| --- | --- | --- | --- | --- |
| Status, lobby | Lobby bring-up step 11, after the lobby TCP connect and before the 0x26 login | Slot 195 `(handle -2, chr -1, mode 0, openstat -2, friendauth -1, class 1)` | One cmd 4 sub 5 at sign-in, before the lobby connect | different |
| Status, character select | Enter-world mode 3, state 14, when the content record is linked to a handle | `(handle, record index, 0, -2, -1, 1)`; live `(0, 2, 0, -2)` | Not sent | missing |
| Status, leaving the world | Status wrapper `0x100f1880` | `(handle -2, chr -1, mode -2, openstat -2)`; other two not recorded | Not sent | missing |
| Content ID list reload | Slot 175, polled by 176. Upstream: in the game, after the lobby status | cmd 1 sub 3, no data. Reply: 64 records of 0x68 bytes, which slot 177 reads | Not sent | missing |
| Message list | Slot 836 starts the message client once; slot 278, polled by 279 | cmd 3 sub 3 on `O/m/`; argument u16 header count. Reply: 0x48-byte headers | Not sent | missing |
| Message read | Slot 275, polled by 276, for each new message | cmd 3 sub 0; 0x48-byte header. Reply: body of header `+0x38` bytes | Not sent | missing |
| Message delete | Slot 280, polled by 281, after the message file is saved | cmd 3 sub 2; 0x48-byte header | Not sent | missing |
| No answer | Any request above | The poll fails with -260 after 100 s | 30 s socket read timeout, 20 s write timeout, no -260 code | different |

Kuluu also sends cmd 4 sub 7 (member login) and cmd 4 sub 6 (world select) at sign-in.
These are Viewer sign-in requests, not game requests, so this record does not score them.
`ffxi-pol` names the friend list (cmd 2 sub 3) but never sends it.

## The cmd 4 sub 5 request

The transport agrees on both sides: host `pp%03d.pol.com`, port 51220, one connection for each request.
Both send a plaintext hello, then a 0x28-byte header and an enciphered body of declared length 0x28.
Both use the chat session key, and both take the 16-byte session value from reply bytes 0..16.

| Body offset | Retail `gamecore` reading | Kuluu `CommunityRequest::payload` | Lobby value, retail / Kuluu |
| --- | --- | --- | --- |
| 0x10 | handle (0 when negative) | `content_index` | kept handle / from the world-select reply |
| 0x11 | character found in the handle | `service_available` | 0 / from the reply |
| 0x12 | character index 0..7 | `service_index` | 0 / from the reply |
| 0x13 | 1 when mode is 0 | `context_unset` | 1 / from the reply |
| 0x14..0x16 | contents class (1 is FFXI) | `region` (default 1000) | 1 / from the reply |
| 0x16 | openstat + 1 (0 without a handle) | `world_index_plus1` | kept / from the reply |
| 0x17 | friendauth is not 0 | `service_flag` | kept / from the reply |
| 0x18 | a field changed (0 on the first call) | `cached` | 0 / from the reply |
| 0x19 | 1 | 1 | match |

The offsets agree, but the two readings give them different meanings.
Both readings are static. This record does not decide which names are correct.
`kuluu-next-7m8.27.20` must settle offset 0x14 before Kuluu changes the values it sends.

Retail `gamecore` also skips the network when no field changed (state 0 of slot 196).
The port forwards every call to the launcher.

## Kuluu lifecycle gaps behind the missing requests

- `ffxi_pol::transport::login` drops the chat channel and the chat cipher when sign-in ends.
  `AuthSession` keeps only the session value and the authCode. No later request can be sent.
- The return to character select runs the whole sign-in again (`reopen_and_select`).
  It passes no one-time password.
- The game keeps messages as files under the Viewer's `pub\homeNN\msg\{s,r}\{b,a}` folders.
  A file name is the 96-character base64 form of the message header. Kuluu has no such files and no message UI.

## Follow-up Beads

| Request | Bead |
| --- | --- |
| Status, lobby | `kuluu-next-7m8.27.20` |
| Status, character select, and the retained session | `kuluu-next-7m8.27.21` |
| Status, leaving the world | `kuluu-next-7m8.27.22` |
| Content ID list reload | `kuluu-next-7m8.27.23` |
| Message list, read, delete | `kuluu-next-7m8.27.24`, `.25`, `.26` |
| 100 s no-answer failure | `kuluu-next-7m8.27.27` |

## Limits

- Nothing here was observed at run time. The reference column is the port's code and a static reading.
- Upstream states that the game calls the content reload in the game. The `specs/` reading saw no live call of slot 175.
- The wire bodies and replies of cmd 1 sub 3 and cmd 3 are not recorded.
- A stub launcher on `--pol-status stdio` can observe the reference's call order and arguments without retail traffic.
- No test against Square Enix is allowed without the user's approval and their own account.
