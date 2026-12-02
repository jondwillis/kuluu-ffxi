# Synthetic lobby provider

`scripts/lobby_provider.py` sits between a client and the trial lobby.
It changes the character list, the world list and the login flags from a JSON fixture.
It stages lobby states that the LSB trial server cannot stage.
Bead: `kuluu-next-q8gx`. It uses the Python standard library only.

## How it works

The provider is a proxy. It forwards each connection to the trial relay on loopback.
Login, the 0x05 key and the 0x0B map hand-off come from the real server.
So a selected character still enters a real zone.

| Port | Default upstream | Provider action |
| --- | --- | --- |
| auth | 58431 (TLS) | Copies bytes. TLS passes through unchanged. |
| data | 58430 | Copies bytes. Rewrites the 0x03 list after a client 0xA1. |
| view | 58001 | Frames IXFF packets. Rewrites 0x05, 0x20 and 0x23. Answers some client packets. |
| search | 58002 | Copies bytes. |

Map traffic is UDP to `zone_settings.zoneip`. It does not go through the provider.
A pure-serve mode is not necessary, because the proxy keeps login and map hand-off real.

### TLS

Kuluu pins its certificate for a loopback server (`scripts/trial_relay.py`).
The provider listens on `127.0.0.1` and copies the TLS bytes. It needs no certificate.
The client sees the same certificate as through the trial relay.

### Session to account

The data port 0xA1 holds the account id at +1 and the session hash at +12.
Both clients send it: Kuluu in `build_data_a1`, the reference host in `host/lsb_login.c` `data_thread`.
Client view packets hold the same hash at +0x0C on LSB.
The reference gets it from `runtime/portable/ws2.c` `lobby_session`. Kuluu gets it from `LobbyWire`.
The provider uses this hash to select the fixture profile for the account.
Without a match, it uses the `"*"` profile.

## Run

```
BEADS_ACTOR=<owner> python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-q8gx
python3 scripts/lobby_provider.py validate scripts/lobby-provider/*.json
python3 scripts/lobby_provider.py run --fixture scripts/lobby-provider/rename-required.json \
  --listen 54310,54311,54312,54313 --log /tmp/lp-<owner>.jsonl
```

- `--listen` gives the auth, data, view and search ports on loopback.
- `--upstream` and `--upstream-host` default to the trial relay: `127.0.0.1` and 58431,58430,58001,58002.
- For the lock server, give `--upstream 59431,59430,59001,59002`.
- `--login-error N` answers every 0x26 with a 0x04 error code N.
- `--select-error N` answers 0x07 for fixture characters with error code N.
- Lease the first listen port. Stop and abort if the output says `held by`. Release it afterwards.

Point each client at the provider:

| Client | Flag | Source |
| --- | --- | --- |
| Kuluu | `--server-ports 54310,54311,54312,54313` | `scripts/run-client.py:91`, `:129` |
| Reference | `--server-ports 54310,54311,54312` | `scripts/run-reference.py:393`, `:502` |

### Log

`--log` appends JSON lines. Each line has `ev`, `mono` and `wall`, as in `docs/fault-proxy.md`.
Events: `start`, `conn`, `session`, `rewrite`, `local`, `upstream_error` and `stop`.
A `rewrite` line for 0x20 lists the names that the client received.

## Layouts and provenance

Evidence: pinned recomp `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
The source is `generated/all/funcs_*.c` and `FFXiMain.unpacked.dll`.
These are interoperability layouts. The provider encodes them directly. It copies no recomp code.
All values are little-endian.

### IXFF envelope (every view packet)

| Offset | Field | Provenance |
| --- | --- | --- |
| +0x00 | u32 size, 0x1C..0xFC0 | `f_10116690` range check |
| +0x04 | `IXFF` (0x46465849) | `f_10116760` builder |
| +0x08 | u32 command, masked 0x7FFFFFFF | `f_10115ea0` dispatcher |
| +0x0C | MD5 identifier, 16 bytes | `f_10116690` check, `f_10116de0` seal |

The game checks every received view packet in `f_10116690`.
It zeroes +0x0C..+0x1C and runs MD5 over `size` bytes.
`100d7420` uses the standard MD5 start values (0x67452301 and so on).
A mismatch makes `f_10116670` return command 0. The game treats that as an error.
So the provider seals every changed or local packet again.
Client packets keep +0x0C unchanged, because LSB reads the session hash there.

### Server packets (parser `f_10116f30`, jump on command minus 3)

| Command | Size | Fields | Provenance |
| --- | --- | --- | --- |
| 0x03 OK | 0x20 | no body | `0x10116fd1`; Kuluu reads size 0x20 |
| 0x04 error | 0x24 | u32 code at +0x20, stored at ctx+0x13C | `f_10115ea0`; getter `f_10116600` |
| 0x05 login good | 0x28 | +0x1C key, +0x20 expansion bits, +0x24 feature bits | `0x10116f5b`: ctx+0x138, +0x1A20, +0x1A24 |
| 0x0B next login | 0x48 | +0x38 map IP, +0x3C map port, +0x40 search IP, +0x44 search port | `0x10116ff5`: ctx+0x124..+0x130 |
| 0x20 character list | 0x20 + n*0x8C | u32 count at +0x1C, entries at +0x20 | `0x10116f94`: ctx+0x144, ctx+0x148 |
| 0x23 world list | 0x20 + n*0x14 | u32 count at +0x1C, entries of u32 id + name[16] | `0x1011703d`: ctx+0xA64, ctx+0xA68 |

The 0x20 copy has no bound check. The space ends at ctx+0xA08, so the provider sends 16 entries or fewer.
The roster screen `f_1023f1c0` also loops 16 slots.

### Roster entry (0x8C bytes)

The getters read the game copy at `[0x104e0920]+0x13824+i*0x8C`.

| Offset | Field | Getter or consumer |
| --- | --- | --- |
| +0x00 | u32 content id | `100efde0` |
| +0x04 | u16 char id, bits 0-15 | `100efee0` |
| +0x06 | u16 world id, below 256 | `100efdb0`, `100efee0`; see [Recomp answers](#recomp-answers-survey-e1c4-wh) |
| +0x08 | u16 status: 1 listed, 2 listed but locked (view +0x98), other values hidden | `100ef920`, `f_1023f1c0` |
| +0x0A bit0 | rename required | `100ef950`; `f_10244c00` at `0x10244f70` opens the name entry |
| +0x0A bit1 | race change | `100ef980` to view +0x94; `f_10243020` draws the mark |
| +0x0B | u8 char id, bits 16-23 | `100efee0` |
| +0x0C | name[16] | `100ef900` |
| +0x1C | world name[16] | `100efe00` |
| +0x2C | u16 race; the screen uses race minus 1 | `100efc00` |
| +0x30 | u16, probably the face | view +0x7C; Kuluu reads the face here |
| +0x38 | 8 x u16 equipment models | `100efd20` |
| +0x48, +0x4F bit0 | 9-bit zone id | `100efd40` |
| +0x49 | u8, view +0x8C, 1 when 0 | `100efd80`; meaning not confirmed |

A status 1 entry named `" "` (string at `0x103502b8`) is an empty, creatable slot.
The provider keeps unknown bytes from an upstream entry.
A new entry copies bytes +0x2C..+0x8C from `appearance_from`, then sets the named fields.

### Client packets (builder `f_10116760`, jump on command minus 7)

| Command | Size | Fields the provider reads | Provider action |
| --- | --- | --- | --- |
| 0x07 select | 0x58 | +0x1C content id, +0x20 u16 char id, +0x24 name | Rewrites to `select_as`, or answers `replies.select` |
| 0x14 delete | 0x34 | +0x1C content id | Answers `replies.delete` |
| 0x1F get characters | 0x2C | none | Answers `login.list_error` |
| 0x24 get worlds | 0x2C | none | Answers the fixture world list |
| 0x26 login | 0x98 | none | Answers `login.error` |
| 0x28 rename | 0x44 | +0x1C content id, +0x24 new name | Answers `replies.rename` |
| 0x2B world pick | 0x44 | +0x1C content id, +0x20 u32 world id | Answers `replies.world_pick` |

The 0x07 rewrite keeps the +0x48 checksum. LSB does not check it (`docs/lobby-login-bytes.md`).
0x2B evidence: `f_10246240` lists worlds 1..199 by name. It skips the world whose name matches entry +0x1C.
It stores the chosen id with `f_10116650` at ctx+0x1A18. Then `1023cb60` sends the request.
`f_10244c00` at `0x10244f50` calls it when view +0x2C is not 0. No code sets that field; see the recomp answers.

### Data port list (LSB format, not from the recomp)

The reference host ignores the data 0x03 list (`host/lsb_login.c`, `data_thread`).
So the recomp does not define it. Kuluu reads it in `read_data_charlist`.
This is the format that the deployed LSB lobby sends today, as Kuluu reads it:
- 0x148 bytes, byte 0 is 0x03, byte 1 is the count.
- Entry i is at 16*(i+1): u32 content id, u16 char id, u8 world id, u8 char id bits 16-23.
The provider keeps other bytes, such as the capability word at +2.

## Fixture schema

Schema id: `kuluu-lobby-provider/1`.

```json
{
  "schema": "kuluu-lobby-provider/1",
  "description": "...",
  "serves": ["kuluu-next-f6s0.32.6 (forced rename)"],
  "worlds": [{"id": 1, "name": "Kuluuone"}, {"id": 2, "name": "Kuluutwo"}],
  "accounts": {
    "*": {
      "login": {"expansions": null, "features": null, "error": null, "list_error": null},
      "roster": {
        "keep_upstream": true,
        "keep_empty": true,
        "edit": [{"match": "*", "world_id": 1}],
        "add": [{"content_id": 900201, "char_id": 15729153, "name": "Renameme",
                 "rename_required": true, "appearance_from": "@first", "select_as": "@first"}]
      },
      "replies": {"select": "forward", "delete": "ok", "rename": "ok", "world_pick": "forward"}
    }
  }
}
```

- `accounts` keys are a decimal account id or `"*"`. The provider uses `"*"` for other accounts.
- `worlds` is optional. When set, it replaces 0x23 and fills `world_name` from `world_id`.
- Entry fields: `content_id`, `char_id`, `world_id`, `status`, `flags`, `rename_required`, `race_change`, `name`, `world_name`, `race`, `face`, `equipment`, `zone`.
- `edit.match` is a content id, a name or `"*"`. Set `"remove": true` to hide the entry.
- `add` entries need `content_id`, `char_id` and `name`. They follow the live entries and come before empty slots.
- `appearance_from` and `select_as` name an upstream character, or `"@first"` for the first one.
- A reply is `"forward"`, `"ok"` or a 0x04 error code. Replies apply to added and edited entries only.
- A local rename `"ok"` changes the name and clears bit0 in later lists. A local delete `"ok"` hides the entry.
- Added entries in shipped fixtures use content ids from 900101 and char ids from 0xF00101.

## Fixtures and the gaps they serve

| Fixture | State | Owner Beads |
| --- | --- | --- |
| `two-worlds.json` | Two worlds. Upstream characters on world 1, one added character on world 2. | `kuluu-next-f6s0.32`, `kuluu-next-f6s0.32.6` |
| `rename-required.json` | One added character with bit0 set. Local rename OK. | `kuluu-next-f6s0.32.6`, `kuluu-next-7m8.27.7` |
| `race-change.json` | One added character with bit1 set. | `kuluu-next-f6s0.32.7`, `kuluu-next-7m8.27.10` |
| `multi-character.json` | Eight added characters, race values 1..8, on two worlds. | `kuluu-next-f6s0.32`, `kuluu-next-f6s0.32.6` |
| `lobby-error.json` | One added character whose select gets a chosen 0x04 code. | `kuluu-next-f6s0.32.3`, `kuluu-next-f6s0.32.3.1` |

No fixture stages a settings-backup record. The Server slot uses the PlayOnline gamecore, not the lobby. See the recomp answers.

## Live acceptance

Do these steps for each fixture. Use one leased trial account pair.

1. Lease the account pair and the provider port. Stop on `held by`.
2. Start `scripts/trial_relay.py --check`. Then start the provider with the fixture.
3. Launch the reference with the baseline profile and the provider ports. Capture the character list.
4. Launch Kuluu with the provider ports at Minimum graphics, 30 FPS. Capture the character list.
5. Check the log. Each 0x20 `rewrite` line must list the fixture names.
6. Check that each client shows the fixture rows in the same order and with the same marks.
7. Select an added character with `select_as`. Each client must enter the zone of the real character.
8. For `rename-required.json`, select the added character. Record the rename dialog and the result.
9. For `lobby-error.json`, sweep `--select-error` codes. Record the message each code selects.
10. Record the host, game hash, reference pin, settings, fixture and log path on the owner Bead.

## Recomp answers (survey-e1c4-wh)

Evidence: pinned recomp `4cb22de`, game `30261102_0`, static research only. No client ran.
Message texts come from the game DATs named below. "Table 8" is lobby text `ROM/97/36.DAT`.
An error code shows as FFXI-(code + 3000). Error text is in `ROM/165/70.DAT`, through table `0x10351988`.
The view is the roster screen object at `[0x1066a238]`. Row i starts at view + i*0xB0.

### Settings Management backup and restore (`kuluu-next-f6s0.32.4`)

Answer: local file I/O for slots 1..4, and PlayOnline gamecore account storage for the Server slot. No lobby packet. Confidence high.

- Owner: the character-select loop `f_10244c00`. View +0x30 is a save request, +0x31 a load request, +0x32 a delete request.
- The slot picker is `10245520`. The dispatcher `f_10245600` takes the content id, slot, direction and character name.
- Slot 0 is the Server slot: save `10246170`, load `10245fa0`. Slot n is local file `FFXI<n-1>.DAT`: save `10245df0`, load `10245750`.
- Local path: PlayOnline path id 0x24, `<viewer>/pub/homeNN/open/ContentsData/FinalFantasyXI/FFXI0.DAT` to `FFXI3.DAT`.
- The local file uses the gamecore file cipher (`101c5f80`, `101c21e0`). Data is padded to 8 bytes.
- Delete (`101c62d0`) removes the character's settings. It shows table 8 0xdf or 0xe0.

Archive contents (`10245e80`): the game walks `USER/<content id hex>` and packs each file.
It skips `is.dat`, `is_2.dat`, `bs.dat`, `cl.dat`, `ti.dat`, `mb.dat`, `sb.dat`, `sk.dat`, `ca.dat`.
It also skips `wr.dat` to `wr_8.dat`, `mix.dat`, `aix.dat`, `eix.dat`, `moix.dat`, `timestamp.dat` and `slot.dat`.
It also skips names that start with `cmb` or `newui_`.

Archive layout (interoperability contract, writer `10212dc0`, `10212fa0`, `10212e40`):
- A ZIP container: local headers `PK\x03\x04`, version 0x0A, method 0, then a central directory and an end record.
- Each header has CRC32 (`101ca220`), DOS time and date (`101ca260`), sizes and the member name.
- Member data uses zero-run encoding. A nonzero byte is literal. Zero bytes become 0x00 and a count of 1 to 255.
- Pass one sizes each member as 2*size + 0x80. Pass two reads and appends each file.

Server slot: the record name is `<character name>-<n>`. The number comes from gamecore +0xAC4, probably the account.
- Save: gamecore slot 1535 uploads the archive. Slot 465 is polled until it returns 100. Text 0xf2 shows with a progress bar.
- Load: slot 464 queries the size, and 0 gives "File not found". Slot 1536 downloads, then `102457f0` unpacks.
- The reference host has no storage server. Slots 1535 and 1536 fail, so the Server slot fails at once.
- Result texts, table 8: save 0xdb, 0xdc, 0xef; load 0xdd, 0xde, 0xf0. Picker help is 0x102 to 0x10d.
- The q8gx lobby provider cannot stage this channel. A gamecore storage stand-in in the reference host is needed.

### Entry +0x0A bit1, race change

Answer: it draws the race-change mark left of the name. It gates nothing. Confidence high.
- Path: `100ef980` reads bit1. `f_1023f1c0` copies it to row +0x94 at `0x1023f409`.
- The only reader is the row drawer `f_10243020` at `0x1024318b`.
- It draws one icon from the `menu    lobbywin` resource, 22 units left of the row text, with neutral colour.
- This matches the gold star seen live (`kuluu-next-7m8.27.10`).

### Entry +0x06, world id

Answer: +0x06 is the world id of the character. Confidence medium-high.
- `100efdb0` reads it. Callers use it as a world value, not as a character value.
- `100efee0` passes the content id, +0x06 and the char id to `100eff30`.
- `100eff30` matches the 64 gamecore character records (slot 177, `103115e1`).
- A record matches when bit0 is set, type is 1, content id is equal and the packed id is equal.
- Packed id: char id bits 0-15, +0x06 in bits 16-23, char id bits 16-23 in bits 24-31.
- This is the same dword as the data port list: u16 char id, u8 world id, u8 char id bits 16-23.
- `100e3070` keeps only friend records whose u8 world field equals +0x06.
- `100ef600` stores it at game context +0x130 when the character enters the world.
- The 0x2B world picker compares names (+0x1C), not +0x06. The provider sets both.
- Correction: earlier text said `100efdb0` calls `100eff30`. It does not; `100efee0` does.

### Status 2, locked character

Answer: the row is listed but locked. Confidence high.
- `f_1023f1c0` sets row +0x98 and does not count the row as a used slot.
- The row drawer shows the name in dim grey (0x50 of 0x80). A rename row is yellow, and others are neutral.
- Select (`f_10244c00` at `0x10244d69`) and delete (`f_1023c840` at `0x1023c8d8`) show error 0x74 instead.
- 0x74 is FFXI-3116: "Cannot select this character. Character's content ID is no longer valid."
- The full text adds "Please restore the content ID to select this character."

### 0x2B world pick, character transfer

Answer: 0x2B is a character world transfer. No input sets view +0x2C in this build. Confidence high for both.
- Only zero is written to view +0x2C: `10165dd0`, `f_1023f1c0` and the command handler `10243670`.
- The command table at `0x10243798` has nine cases. None sets +0x2C. So the transfer branch is dormant.
- If reached, `f_10246240` lists the other worlds and stores the choice. `1023cb60` runs operation 6.
- Operation 6 runs network mode 0x17 (`100eef20`). It shows table 8 0x19, "Transferring character."
- `10115e10` sends 0x2B for the roster index. The waiter `10115ea0` then expects one reply.
- Reply 0x03 OK: `f_10116f30` accepts it. The game runs gamecore slots 175 and 176, then 0x1F for a new list.
- Reply 0x04: the code shows as an error. Another reply type gives code 0x65.
- After any failure, the game also shows 0x73, FFXI-3115: "Connection to the FINAL FANTASY XI server lost."
- Rename uses the same sequence with mode 0x16 and 0x28. Its status text is 0x18, "Checking name."

## Open questions

- Settings backup, race-change flag, entry +0x06, status 2 and 0x2B: answered in the recomp answers above.
  Live trials still confirm the race-change mark and the status 2 row.
- 0x2B: the world transfer path has no trigger in this build. Is a hidden input or a later build the trigger?
- 0x03 OK body: the game reads no field. The provider sends size 0x20 with zero body.
- The 0x0B reply for an aliased select names the real character. Kuluu may show that name after hand-off.
- Error code meanings come from live trials only. The provider does not interpret codes.
- Per-account profiles need the data and view hashes to match. Confirm this live for each client.
- Live status: no client has run through the provider yet. All live acceptance is open.
