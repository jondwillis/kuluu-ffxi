# Login refusal static research (2026-12-02)

Census gap: "Login refused: version mismatch, server full or maintenance".
Owner Bead: `kuluu-next-f6s0.32`. This note is static evidence only. It does not change any scorecard row.

## Provenance

| Item | Value |
| --- | --- |
| Worker | survey-e1c4-yl (static survey, no client launch) |
| Host | JonathaMini8044 (Mac mini) |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean tree |
| Game | `30261102_0`, install `build/game-installs/30261102_0` |
| Evidence binary | `generated/FFXiMain.unpacked.dll` and `generated/all/funcs_*.c` (read as evidence, not copied) |
| Message file d_msg | ROM/165/70.DAT, file id 55646, sha256 `461a985be105cfc30a80d5ac3614bfad8b166b6970e556bb6caac3c896190828`, 201 records |
| XISTRING table 7 | file id 47, ROM/97/35.DAT, sha256 `174c2c8c63990f2d72ba1b38495d85eea512f1b4b1305c3bf3a31d8d165217f6` |
| XISTRING table 8 | file id 48, ROM/97/36.DAT, sha256 `38472e95c194ecf0fdad81a2163865d467ac120132aa11c222a97298c0d98e1e` |
| Kuluu source | `main` at `84bbd676` (lobby code unchanged since `a0767997`) |
| Server source | `vendor/server/src/login/login_errors.h`, `vendor/server/settings/default/login.lua` (staging only, not authority) |
| Settings | Not applicable. No launch, so no effective settings were read. |

Reused evidence: `docs/lobby-provider.md` (view packet layouts, provider recipe, 3115/3116 answers), `docs/lobby-login-bytes.md` (0x26 bytes), and the notes and comments on `kuluu-next-f6s0.32` (observed 3201 and 3316, LSB version and maintenance rules, survey-e1c4-wn code mapping).

## Wire contract

- Server view packet `0x04` (error reply) is 0x24 bytes in the IXFF envelope. The error code is a little-endian `u32` at offset `0x20`.
- The client parser (f_10116f30) stores the code in the lobby context at `+0x13C`. The view wait loop (f_10115ea0) reports failure as `-1`.
- Client packet `0x26` (lobby login) is 0x98 bytes. The version string is at `0x74..0x83`, for example `30261102_0`. The reference writes `0xFF` at `0x83`.
- The client sends the version only. The client does not compare versions. The server does the comparison.

## Error presentation pipeline (reference)

1. A lobby operation fails. The client gets a code from the lobby context (f_100efa60):
   - the `0x04` code at `+0x13C`; if that is zero,
   - the socket or connect error at `+0x136AC`; if that is also zero,
   - code 113 (protocol time out).
   - With no lobby context, the code is 101.
2. f_1023fab0 hides the progress windows. It shows number `3000 + code` (f_1023d440 → f_100182e0). Code 108 and negative codes take a separate "POL-%04d" path.
3. The number table at `0x10351988` has 16-byte records `{number, class, text table, entry}`. Number 9999 ends the table.
4. The box text is line 1 "Error code: FFXI-%04d" (table 7 entry 1), a newline, then the message entry. Numbers 3313, 3322 and 3335 use a name-substitution buffer instead of a plain entry.
5. A number that is not in the table shows only the code line.
6. The box is a modal message window with one OK button. The caller waits for OK (f_1023f6d0).
7. Class decides the action after OK:
   - Class 0 (2001, 2002, 2003): box, then network mode 0x15.
   - Class 1 (3001, 4001-4006): box, then network mode 0xC. The texts say "Press OK to shut down."
   - Class 2 (all 31xx-33xx lobby numbers): box only. The calling operation decides what follows.

### What follows a class 2 box

Every lobby operation (f_1023cb60) first runs lobby login (network mode 1: send `0x26`, then `0x1F`, then `0x24`, and so on). A refusal at `0x26` therefore fails every operation, not only the first login.

| Operation | After OK |
| --- | --- |
| Select Character from the title menu (op 1, f_1023fc20) | Close the character windows. Return to the title menu. |
| Login succeeds but the roster is empty | Table 8 entries 0x7A "An error has occurred." and 0x7B "Please restart the PlayOnline Viewer.", OK, back to the title menu. |
| Character create, rename or transfer steps (network modes 0x13, 0x02) | First the refusal box, then a second box FFXI-3115 "Connection to the FINAL FANTASY XI server lost. Returning to the PlayOnline FINAL FANTASY XI top page." Return -2. |
| Character creation name check (f_1023ad30) | 3313 and 3322 cache the refused name and world. Code 331 takes a separate branch. Creation returns to its stage (observed for 3316 and 3322). |
| Internal packet build failure | Code 103 (FFXI-3103 "Transmission packet error #2"). |

## Per-code table

Text entry numbers are d_msg records in ROM/165/70.DAT. The "LSB trigger" column is staging knowledge from the vendored server, not authority.

| LSB code | FFXI number | Class | Entry | English text (70.DAT) | LSB trigger (staging) | After OK |
| --- | --- | --- | --- | --- | --- | --- |
| 101 | 3101 | 2 | 3 | Transmission error with lobby server. | No lobby context (client-side) | Title menu |
| 103 | 3103 | 2 | 5 | Transmission packet error #2 | Client packet build failure | Title menu |
| 113 | 3113 | 2 | 10 | Protocol time out error. | Wait fails with no code and no socket error | Title menu |
| 115 | 3115 | 2 | 12 | Connection to the FINAL FANTASY XI server lost. / Returning to the PlayOnline FINAL FANTASY XI top page. | Shown by the client after a create, rename or transfer failure | Title menu |
| 116 | 3116 | 2 | 13 | Cannot select this character... | Select status 2 (see `docs/lobby-provider.md`) | Not traced |
| 201 | 3201 | 2 | 17 | Same character is already logged in. / Please wait a few minutes before trying to reconnect. | Account or character session already active | Title menu (observed box) |
| 206 | 3206 | 2 | 23 | Unable to log on to area server. / Server currently congested. | Zone server refuses | Title menu (inferred; select path not traced) |
| 208 | 3208 | 2 | 22 | Unable to log on to world server. / Server currently congested. | `isZoneAtPlayerCap` | Title menu (inferred; select path not traced) |
| 214 | 3214 | 2 | 24 | Expansion pack area not registered. | Synthetic provider (S10/S11, 2026-12-04) | Title menu from select; login exits |
| 215 | 3215 | 2 | 25 | Expansion pack area not installed. | Synthetic provider (S10/S11, 2026-12-04) | Title menu from select; login exits |
| 305 | 3305 | 2 | 31 | Unable to connect to world server. / Specified operation failed. | Generic select or zone failure | Title menu (inferred; select path not traced) |
| 308 | 3308 | 2 | 34 | Could not connect to world server. / Please check this title's news for announcements. | World unavailable | Title menu (inferred; select path not traced) |
| 313 | 3313 | 2 | 39 (name buffer) | Observed 2026-12-21 (implement-3471-w236, artifacts/implement-3471-w236/a07b3_ref.png): "That name is taken. Choose a different one." The table entry reads other wording. | Name taken | Creation stage, name kept (observed) |
| 314 | 3314 | 2 | 40 | Failed to register with name server. | Name registration failure | Creation stage |
| 316 | 3316 | 2 | 42 | Incorrect Gold World Pass. | Creation refused (observed) | Creation stage (observed) |
| 317 | 3317 | 2 | 43 | Gold World Pass expired. | Pass expired | Creation stage |
| 321 | 3321 | 2 | 47 | Character's parameters are incorrect. | Bad creation parameters | Creation stage |
| 322 | 3322 | 2 | 48 (name buffer) | "That name is taken. Choose a different one." (same box as 3313) | Name refused | Creation stage (observed) |
| (none in LSB list) | 3327 | 2 | 52 | Unable to create a character on the specified world server. / Server population limit reached. | World population limit | Creation stage |
| 331 | 3331 | 2 | 55 | The game's data has been updated. / Please return to the PlayOnline FINAL FANTASY XI / top page and download the latest version. | Version lock (see below) | Title menu |
| 332 | 3332 | 2 | 56 | Could not connect to lobby server. / Please check this title's news for announcements. | Maintenance with an empty roster | Title menu |
| 339 | 3339 | 2 | 180 | A Gold World Pass is valid / for your first character only. | Second character with a pass | Creation stage |

Other table rows (not lobby refusals): 3001 → entry 169 (time out, shut down, class 1); 4001-4006 → entries 170-175 (connection lost, shut down, class 1); 3117 → table 27 entry 0.

## Rules found

### Version mismatch

- The client sends its version string in `0x26` at `0x74`. It shows no version text before the server answers.
- LSB (`view_session.cpp`, opcode 0x26) compares the first 6 characters with `login.CLIENT_VER`. `VER_LOCK` 0 is off, 1 is strict, and 2 (default) refuses only an older client.
- A refusal is `0x04` with code 331. The client shows FFXI-3331 (entry 55) with one OK. After OK it returns to the title menu.
- There is no retry and no download. The text tells the player to update through PlayOnline.

### Server full

- There is no client-side login queue in the reference. No queue text or queue packet exists in the lobby path.
- A full world is code 208 (FFXI-3208, "Server currently congested."). A full area is 206 (FFXI-3206).
- At creation, the world population limit is FFXI-3327 (entry 52).
- LSB `LOGIN_LIMIT` is a per-IP session limit. It has no distinct client error.

### Maintenance

- LSB `MAINT_MODE` lists only characters with `gmlevel > 0`. An empty roster for a non-GM account gives code 332 at the data-port `0xA2` step. A non-GM select is refused.
- The client shows FFXI-3332 (entry 56, "Could not connect to lobby server.").

### Already logged in

- Code 201 shows FFXI-3201 (entry 17). The box was observed earlier on `kuluu-next-f6s0.32`: code line, two-line sentence, one OK.

### Reference host additions (not original)

- `host/lsb_login.c` performs TLS account auth on port 54231 before the game runs. Its refusals use host-only text:
  - result 0: suspended or banned
  - result 2: bad password
  - result 0x0A: "this account is already signed in"
  - result 0x0B: loader version unsupported
  - results 0x13 and 0x14: trust token and launch token
- It retries with the loader version that the server names, up to 3 times.
- Its data thread answers `0x01` with `0xA1` and `0x02`/`0x15` with `0xA2`. It ignores `0x03` and other data-port messages. LSB errors therefore reach the game only as view `0x04` replies.
- These host refusals have no counterpart in the original client. They are not a parity baseline.

## Open questions

1. Text table 7 has an override object (`0x10579840`, loaded with the file id from f_1025cb90(7)). That function reads a runtime per-language table at `[0x1066a61c]`. The file id is not visible statically. The entry indices 170-175 and 180 match 70.DAT (file id 55646) and do not match file id 47. Confidence that table 7 is 70.DAT: medium. A live read of `[0x1066a61c]+0x1C` closes this.
2. Dialog layout beyond "code line, sentence, one OK" is not measured. Capture the 3331, 3332 and 3208 boxes in a paired trial.
3. The exact screens after class 0 (mode 0x15) and class 1 (mode 0xC) are inferred as shutdown from the text. They are not lobby refusals, but they share the box.
4. Code 331 has a separate branch in the creation path (f_1023ad30, jump to 0x1023c187). Its after-OK target during creation is not traced.
5. Which LSB step sends 206 and 308 on the current trial server is not confirmed.
6. The after-OK target for select-path refusals (206, 208, 305, 308, 116) is inferred from the observed 3201 case. The select operation's own return path is not traced.

## Kuluu comparison

Kuluu files: `kuluu-session/src/lobby_client.rs`, `kuluu/src/view_native/launcher_ui/async_work.rs`, `ffxi-dat/src/menu_text.rs` (`ERROR_MESSAGE_FILE_ID = 55646`), `ffxi-dat/src/xistring.rs`.

| # | Difference | Reference | Kuluu | Suggested status | Reason class |
| --- | --- | --- | --- | --- | --- |
| a | `0x26` refusal display | FFXI-3331 box with entry 55 text, one OK | `AuthRejected` string "lobby login: server rejected the client version with loginErrors code N (...)". No `LobbyRefusal`, so no FFXI box. | different | needs-fix |
| b | Code meaning at `0x26` | Any code; text from the number table | Assumes every `0x26` error is a version rejection | different | needs-fix |
| c | Select refusals other than 201 (208, 206, 305, 308, 332) | Heading plus the mapped entry text | Heading plus raw "lobby select: server refused ..." text. `refusal_sentence_entry` maps only 201 → 17. | different | needs-fix |
| d | Target after OK | Title menu for login and select refusals | Character list (select) or login screen (re-login) | different | needs-fix (owner `kuluu-next-f6s0.32.1`) |
| e | Code width | `u32` at `0x20` | Read as `u16` | different (no visible effect for codes below 65536) | undecided |
| f | Follow-up box after create, rename or transfer failure | Second box FFXI-3115, then return | No follow-up box | different | needs-fix |
| g | Fallback codes | 3113 (time out), 3101 (no lobby), socket errors shown as FFXI numbers | Generic error text for socket and time-out failures | different | needs-fix |
| h | Lobby login per operation | Every operation re-runs lobby login, so a refusal can appear at any operation | Kuluu reopens the lobby on re-login and select; refusals there are not boxed | different | needs-fix (covered by a and c) |
| i | Host auth refusals (banned, bad password, loader version, tokens) | Not in the original client; reference host only | Kuluu has its own login screen errors | no reference counterpart | intentional, port-addition (record contract only) |
| j | `0x83` version terminator | `0xFF` | zero (see `docs/lobby-login-bytes.md`) | different (server ignores it) | undecided |

Matching items: the message file (70.DAT, file id 55646), the heading entry 1, and the 3201 sentence entry 17 match the reference.

Suggested fix direction (for the owner Bead, not this survey): derive the full number → entry map from the reference number table as a recorded interoperability layout. Route every view `0x04` code, including `0x26`, through one `LobbyRefusal` box. Return to the title menu after OK.

## Staged live scenarios (staging, not authority)

These routes only provoke the server reply. The reference client's response is the observation. Lease first and stop on "held by". Never reconfigure the shared trial server.

| Id | Route | Expected reference box |
| --- | --- | --- |
| A | `lobby_provider --login-error 331` on a leased proxy port, `--upstream 59431,59430,59001,59002` (see `docs/lobby-provider.md`) | FFXI-3331, OK, title menu |
| A2 | Same with `--login-error 332`, `208`, `201`, and an unknown code such as `250` | FFXI-3332, 3208, 3201; code line only for 3250 |
| B | `lobby_provider --select-error N` with fixture `lobby-error.json`, N in 208, 206, 305, 308, 332 | Matching box, then the after-OK target |
| C | Private LSB copy with `CLIENT_VER` above the client and `VER_LOCK` 2 (or 1) | FFXI-3331 from a real server |
| D | Private LSB copy with `MAINT_MODE` 1, a `gmlevel` 0 account with characters | FFXI-3332 at the roster step |
| E | Private LSB copy with a zone player cap of the current count | FFXI-3208 on select |
| F | Provider drops the view socket after `0x26` with no reply | FFXI-3113 or a socket-error number |
| G | Provider fails a rename or create step after `0x13` | Refusal box, then FFXI-3115 |

Capture both clients with the baseline profile. Record the box text, the button, and the screen after OK for each scenario.
