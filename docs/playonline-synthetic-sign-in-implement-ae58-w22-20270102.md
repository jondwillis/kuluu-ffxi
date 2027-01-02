# PlayOnline sign-in against a synthetic local service

Serves `kuluu-next-7m8.27.20`, `.21` and `.23`. `scripts/pol_fake_service.py` answered each PlayOnline request.
The service is synthetic and follows this repository's `ffxi-pol` crate. So this run does not show that the real service accepts the requests.

## Evidence identity

- Kuluu: `build/implement-ae58/kuluu-batch3`, SHA-256 `31471b4217e180de63f5e7957ac1ca9bb7057e9be38fa58546c0bc66490cb05e`. Main was at `c80e662fb`. Baseline menu profile, minimal-ui, 30 FPS.
- Server: local slot 1, account copy `xsjwnat1102`, character Shadenative (content ID 8, linked to handle 0, position 0). One launch.
- Reference: the stored observations in `playonline-status-request-fields-implement-5f9d-w22-20261228.md` and `playonline-message-rows-implement-ae58-w19-20270102.md`. No new reference run.
- Logs and frames: `artifacts/implement-ae58-w22/` (`requests.jsonl`, `kuluu.log`, `sandbox-denials.log`, `socks1.log`).

## No traffic left the host

- Kuluu ran in a macOS sandbox that refuses each network peer except loopback. It also refuses name lookups.
- `KULUU_POL_HOST_OVERRIDE` was `127.0.0.1` in the process environment. The server profile named `127.0.0.1`. The credentials were drawn at service start.
- The sandbox refused one action: a name lookup at launch, before the sign-in. From code, this is the launcher's release check. No other refusal was logged.
- The sampled TCP peers were all `127.0.0.1`.

## Requests (observed)

Times are seconds after the chat connection.

| Time | Request | Data |
| --- | --- | --- |
| 0.00 | chat sign-in | key agreement and digest correct |
| 0.67 | member login (4,7), world select (4,6) | authenticators correct |
| 0.67 | lobby view and data TCP connect | |
| 0.80 | status (4,5) | body 0x10..0x19 `00 00 00 01 01 00 01 00 01 01` |
| 0.80 | content ID list (1,3) | no body |
| 0.82 | lobby login 0x26, then 0x1F, 0xA1, 0x24 | authCode set |
| 38.12 | select 0x07, then 0xA2 | content ID 8 |
| 38.18 | status (4,5) | body 0x10..0x19 `00 01 00 01 01 00 01 00 01 01` |

## Comparison

| Row | Reference | Kuluu | Result |
| --- | --- | --- | --- |
| Lobby status | After the lobby connect, before 0x26. Arguments (-2,-1,0,-2,-1,1), which give the body above | Same order, same bytes | matched |
| Character-select status | After 0x07 and 0x0B, before zone-in. Arguments (0,0,0,-2,-1,1) | Same order. Handle 0, character found, index 0, login mode, class 1 | matched |
| Content ID list | Only after a new character was registered. None at sign-in | At sign-in, after the lobby status | different |

- The reference log holds the six arguments, not wire bytes. The wire body comes from the static reading in the status record.
- Kuluu sends no content list after character creation. This is from code; creation was not run.
- Handle 0 and position 0 match the reference scenario. Another handle was not run live; a unit test covers it.

## Defects found

- The character did not enter the world. Each map datagram was undecodable, and the screen stayed on `Downloading data`.
  Kuluu seeds the map key with a fixed value for a PlayOnline session. The local server uses MD5 of the session value and the lobby counter. See `kuluu-next-7m8.27.31`.
  Whether the real service needs the same rule is not known.
- With a remembered account, the sign-in form puts the PlayOnline ID in the Square Enix ID field and leaves PlayOnline ID empty. See `kuluu-next-7m8.27.32`.
