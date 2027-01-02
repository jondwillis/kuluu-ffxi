# Map server packet key: how the game seeds it

Serves `kuluu-next-7m8.27.31`. Static read only. No client ran, and no traffic went to a PlayOnline or retail host.

## Evidence identity

- Game `30261102_0` (build 2026-11-02), `FFXiMain.dll` SHA-256 `d809ebe3...7d48fb`, reference pin `4cb22de`. Read with `scripts/reference_function.py`.
- Local server: LandSandBoat `src/login/data_session.cpp`, the 0xA2 case, in `build/lsb-server`.

## Rule

The packet key is MD5 of 20 bytes: the 16-byte session value, then the md5key as a little-endian u32.

| Part | Source | Place |
| --- | --- | --- |
| Session value | PlayOnline status reply (4,5), bytes 0..16. It is not in a lobby reply | lobby context +0x10 |
| md5key start | Lobby reply 0x05, word at 0x1C, plus 1 | `0x10116F30`, case 0x05 |
| md5key steps | 1 for each request that carries a passwd, and 1 for each 0x03, 0x0B, 0x20 and 0x23 reply | `0x10116760`, `0x10116F30` |
| Zone-connect steps | 2, immediately before the key is made | `0x100EF2E0`, steps 4 and 6, through `0x10115A30` |
| Key | MD5 of the session value and the md5key | `0x100EF2E0`, step 10, through `0x10115B00` and `0x10116ED0` |
| Cut at a zero byte | The digest is copied as text, so each byte from the first zero byte on becomes zero. The key length stays 16 | `0x100FA000`, `0x100DD520` |

After the 0x07 request, the first map key therefore uses the md5key plus 3: one step for the 0x0B reply and two for the zone connect.
This is the passwd rule of the lobby requests, with a later md5key.
The 0x0B reply gives the server address. It gives no part of the key.

## Zone change

The connection state machine (`0x100DA750`) enters its map-connect state again from the in-game state (`0x100DB170`).
In the online mode it starts at step 0. So each zone change adds 2 to the md5key and makes a new key from the same session value.
The game keeps the lobby context for this: it saves it after the two steps and loads it at the next connect.
Kuluu's `rotate_session_key_seed` already adds 2 at each zone change.

## One rule for both lobby kinds

- The game has one path. No branch in it tests the kind of lobby or server.
- On a local server, the session value is MD5 of the login session hash. The reference host supplies that value, and the server's login code uses it.
- On PlayOnline, the session value is the 16 bytes of the status reply. Kuluu already hashes the same bytes into each lobby passwd.

## The fixed value in Kuluu

The PlayOnline branch of `LobbyWire::map_key_seed` returned a byte pattern that each caller computed from two constants.
It came in with the code import (`2021d91d5`). No comment, document, test or commit message gives a reason for it.
No record shows a zone-in with it. So it is a placeholder, not a decision about the real service.

## Limits

- The real service was not contacted. This read shows what the game does, not what a real server accepts.
- The local-server half of the rule works in live use. The PlayOnline half needs the run in `kuluu-next-7m8.27.31`.
- `scripts/pol_fake_service.py` sent the session hash itself as the session value. It now sends the MD5 of that hash, because the server seeds its key with it.
