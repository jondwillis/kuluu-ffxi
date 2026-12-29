# PlayOnline status request fields (cmd 4 sub 5): settled meanings and the lobby form

Serves `kuluu-next-7m8.27.20` and `kuluu-next-7m8.27.21`.
This record settles the meaning of request body bytes `0x10..0x18` and records a live reference observation of the lobby and character-select status requests.

## Evidence identity

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (build 2026-11-02).
- Reference build: `build/reference-pol-stub` (pin plus `scripts/pol-stub/host64-pol-status-server.patch`), launched with `--pol-status stdio`, baseline profile, `--timing` (30 FPS), `--reference-root build/reference-pol-stub`.
- Server: local synthetic-provider slot 0 (`xi-local`), ports 57431/57430/57001 (reference `--server-ports 57431,57430,57001`).
- Account: private local copy `xsjwref1102`, character `Shadecheck` (char id 7, content id 7 from the 0x20 roster entry, world word 0).
- Stub fixture: `build/implement-5f9d-w22/pol-lobby.json` (one handle at index 0, content record 0 registered to handle 0 with content id 7, char id 7, world 0).
- Host: laptop. Date: 2026-12-28.
- Static reading: `reference/xi-on-anything/specs/gamecore-slots.session.txt` (slots 195/196, sections C and D) and `specs/gamecore-slots.presence.txt` (slots 189/190/204/206/207), both from the retail `gamecore` module of game `30261102_0`.
- Reference host protocol: `docs/pol-stub-handle-research-20261202.md` and `host/host64.c` (`--pol-status stdio`, verb `status`, six int32 little-endian).

## Observed reference requests

`artifacts/implement-5f9d-w22/ref-pol.log` (host log with `FFXI_NET_TRACE=1`) and `artifacts/implement-5f9d-w22/pol-reference.jsonl` (stub log):

| Order | Request | Stub log | Args (handle, chr, mode, openstat, friendauth, class) | Host log |
| --- | --- | --- | --- | --- |
| 1 | status, lobby | n=1, elapsed 5.190 s, wall 1798498807.149, id 16 | `-2, -1, 0, -2, -1, 1` | `status request 16 (handle -2, chr -1, mode 0, openstat -2, friendauth -1, class 1)` |
| 2 | msglist | n=2, elapsed 5.395 s, id 32 | cap 16 (other Bead) | |
| 3 | status, character select | n=3, elapsed 14.748 s, wall 1798498816.706, id 48 | `0, 0, 0, -2, -1, 1` | `status request 48 (handle 0, chr 0, mode 0, openstat -2, friendauth -1, class 1)` |

Request data hex: lobby `feffffff ffffffff 00000000 feffffff ffffffff 01000000`; character select `00000000 00000000 00000000 feffffff ffffffff 01000000`.

Timing in the host log (`artifacts/implement-5f9d-w22/ref-pol.log`):

- line 38: `[net] connect 127.0.0.1:57001 -> -1 (errno 36) non-blocking` (the lobby view TCP connect)
- line 40: `[recomp] gamecore: status request 16 (...)` (lobby status request)
- line 42: `[net] send 127.0.0.1:57001 152 bytes: ... 26 00 00 00 ...` (the 0x26 RequestLobbyLogin)
- line 58: `[net] send 127.0.0.1:57001 88 bytes: ... 07 00 00 00 ...` (0x07 select of char id 7), line 60: 0x0B handoff to 127.0.0.1:57430
- line 65: `[recomp] gamecore: status request 48 (...)` (character-select status request)
- line 71: `[recomp] out of a Mog House`; control `state` reports `login_status 2`, zone 102 La Theine Plateau, `character_launch.phase done` (`artifacts/implement-5f9d-w22/ref-zone.png`).

So the lobby status request follows the lobby TCP connect and precedes the 0x26 login.
The character-select status request follows the 0x07 select and 0x0B handoff and precedes zone-in.

## Settled body bytes 0x10..0x18

The body is the 0x24-byte payload `0x1001d7e0` builds for cmd 4 sub 5 (slot 195). Slot 195 takes six integer arguments `(handle, chr, mode, openstat, friendauth, class)`; `-2` means keep the current global. The reference host forwards the same six values as six int32 LE. The static reading of the same globals is read back by FFXiMain through presence slots 189/190/204/206/207 (`chan`, `sub`, `flag`, `mode`, `word`), and the account server's presence handler decodes `+0x10..+0x17` as the 8-byte ChangeMyStatus block.

| Offset | Size | Meaning | Evidence | Lobby value |
| --- | --- | --- | --- | --- |
| 0x10 | u8 | handle index 0..63; 0 when the handle is negative | slot 195 arg a1 / presence slot 190 `chan` (global 0x1007541c); observed lobby arg -2 (keep), live global 0 after sign-in | 0 (kept) |
| 0x11 | u8 | 1 when `chr` is found in the handle's character table, else 0 | `0x1001d7e0` lookup at 0x10405820; observed lobby arg chr -1 | 0 |
| 0x12 | u8 | the character's index 0..7 in that table, 0 when not found | same lookup; observed character-select arg chr 0 with content record index 0 | 0 |
| 0x13 | u8 | 1 when mode is 0 (login mode), else 0 | slot 195 arg a3 / presence slot 204 `flag` (global 0x100ac54c); observed lobby and character-select arg mode 0 | 1 |
| 0x14..0x15 | u16 LE | contents class (1 = FFXI) | slot 195 arg a6 / presence slot 207 `word` (global 0x10075428); observed lobby and character-select arg class 1 | 1 |
| 0x16 | u8 | open status + 1; 0 when the handle is negative | slot 195 arg a4 / presence slot 206 `mode` (global 0x10075424); live global 0 after sign-in, handle 0 -> 0 + 1 | 1 |
| 0x17 | u8 | 1 when friend authorisation is not 0 | slot 195 arg a5 (global 0x100aaac8); observed lobby and character-select arg -1 (keep) | 0 (kept; initial value not recorded) |
| 0x18 | u8 | changed flag: 1 when a field differs from the current global or on the first call ever | slot 195/196: `[0x100ac548]==0` sets `conn+0xde` to 1; slot 196 state 0 skips the network when 0; the live log polls 196 15 times then 1, so the first call hits the network. The lobby call also changes mode (1 -> 0) and class (0x3e8 -> 1) from the sign-in values. | 1 |
| 0x19 | u8 | constant 1 | `0x1001d7e0` | 1 |

The observation document's table (`docs/playonline-request-comparison-implement-0e8f-w3-20261224.md`) listed `0x18` as `0` on the first call, copied from the parenthetical in section C of the specs.
Line 130 of the same specs and slot 196 state 0 give `1`; the live poll count agrees.
This record settles `0x18` as 1 on the first call.

### Why the gamecore reading applies to the game's request body

`authcode::CommunityRequest` names the same offsets `content_index`, `service_available`, `service_index`, `context_unset`, `region`, `world_index_plus1`, `service_flag`, `cached` from the Viewer's reading of the same function and globals.
The gamecore reading is the one tied to the game's request:
- FFXiMain's call sites pass slot 195 the six status arguments (lobby `(-2,-1,0,-2,-1,1)`, character select `(handle, idx, 0, -2, -1, 1)`, world leave `(-2,-1,-2,-2,...)`), and the pinned reference forwards those values.
- Presence slots 189/190/204/206/207 read the same globals as character/handle/flag/mode/word; the globals start at handle 0, character -1, flag 1, mode 0, word 0x3e8 after sign-in.
- The account server decodes `+0x10..+0x17` as ChangeMyStatus.

The `region` default 1000 in Kuluu is the initial value of the contents-class word (`0x3e8`); the game's lobby call overwrites it with class 1.
The world-select reply decode (`SelectReply`) remains as parsed for the 4/6 transaction; the lobby status request no longer takes its body from that reply.

### Lobby form

Applying the observed lobby call to the post-sign-in values gives body bytes `0x10..0x19` = `00 00 00 01 01 00 01 00 01 01`:
handle 0 (kept), character not found 0, index 0, mode 0 -> 1, class 1, open status 0 + 1, friend auth 0 (kept), changed 1, constant 1.

### Known uncertainty

- The reference host forwards the six arguments to a launcher outside the checkout; it does not build the wire body itself. The wire body bytes come from the gamecore static reading and the host protocol, not from a captured reference packet.
- The initial friend-authorisation value is not recorded in the presence specs; 0 is assumed and kept.
- The world-select reply's leading bytes and the Viewer's names remain unsettled for the 4/6 transaction; no request in this change uses them for cmd 4 sub 5.

## Kuluu before and after

Before (`artifacts/implement-5f9d-w22/kuluu-pre.log`, binary `kuluu-c39b6f376`, baseline, local slot 0, account `xsjwnat1102`):
Kuluu signed in with the LSB auth flavor, sent the 0x26 with `playonline=false auth_code=none`, selected `Shadenative` (char id 8), received the handoff on port 57430 and entered the zone.
It sent no PlayOnline status request; an automated run cannot reach the PlayOnline account hosts, and the in-house PlayOnline path is proven against the in-process mock only.

After: `ffxi_pol::transport::sign_in` sends chat, member login (4/7) and world select (4/6) only.
`RetainedSession::lobby_status` sends cmd 4 sub 5 with the lobby form.
`kuluu_session::lobby_client::LobbyClient::open` calls it after the view and data TCP connects and before the 0x26, and the 0x26 carries the reply's value and authCode.
`PolSession::character_selected` sends the character-select status (handle, content index, mode 0, class 1) for a Content ID linked to a handle; no content link source exists yet (`kuluu-next-7m8.27.23`), so nothing is sent at select in a live sign-in.
