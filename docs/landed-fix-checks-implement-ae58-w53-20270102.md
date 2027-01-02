# Live checks of five landed fixes

Serves `kuluu-next-dwfc.4.83`, `.84` and `kuluu-next-7m8.27.23`, `.31`, `.32`.

## Evidence identity

- Kuluu: `build/implement-ae58/kuluu-stage2`, commit `ed1642174`, SHA-256 `95edffab3c036fd6d31541a07988b7cdae56b0ca8921a60e6e60c7f658038cb7`. Baseline menu profile, minimal-ui, 30 FPS.
- Server: one private local slot (`--why inject`), removed after the run. Nothing went to the shared server.
- Reference: stored observations only. No new reference run.
- Logs and frames: `artifacts/implement-ae58-w53/`.

## Injected finishes (synthetic 0x028)

The packets are those of `injected-finish-targets-paired-implement-ae58-w29-20270102.json`, byte for byte, with the same two synmobs.
Each case ran twice. A new one-target packet with two results (151, 152) is the control for `.84`.

| Case | Stored reference | Kuluu ed1642174 |
| --- | --- | --- |
| one present target | `main`; one line and number | same |
| only target absent | no `main`; no line, number or effect | same |
| present, then absent target | no `main`; line and number 121 at once | same |
| one result, then two on a second target | lines and numbers 141, 142 | same; no 143 |
| one target, two results (control) | two lines | lines and numbers 151, 152 |

In the multi case Kuluu draws 142 about 4 s after 141. The stored reference gap for a second target is 0.4 to 0.6 s.
That delay is `kuluu-next-dwfc.4.85`.

## PlayOnline sign-in against the synthetic local service

`scripts/pol_fake_service.py` answered each request. So this run does not show that the real service accepts them.
Kuluu ran in the loopback-only sandbox. The service peers sampled from the client were all `127.0.0.1`.
The client tried to fetch navmesh files from GitHub at zone-in. The sandbox refused the name lookup.

- The sign-in form opened with the remembered account's PlayOnline ID and Square Enix ID in their own fields.
- A new character was registered. The order was view `0x21`, profile content list (no body), data `0xA1`.
- The new character was selected. The status request named handle 0, found, index 1. It entered Northern San d'Oria.
- A second sign-in selected the first character (handle 0, index 0). It entered West Ronfaure and then zoned to Bastok Mines.
- No map datagram was undecodable in either run.

Not covered: Kuluu still sends the content list request at lobby sign-in, and the reference game sends none.
Rename and race change were not run.
