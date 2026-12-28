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
So an added character that logs in as a real one must carry the real ids in its roster entry.
See [Character ids at select and zone-in](#character-ids-at-select-and-zone-in).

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

The account is not known when the view connection starts. The order on LSB is:
1. The data connection opens. The reference sends 0xFE with the hash at +12, but no account (`host/lsb_login.c`).
2. View 0x26 and its 0x05, then view 0x1F. The provider sees the hash, but not the account.
3. LSB sends data 0x01. The client answers 0xA1 with the account (`host/lsb_login.c` `data_thread`).
4. LSB sends the data 0x03 list and the view 0x20 roster.

So the 0x20 is the first view packet after the account is known.
Evidence for steps 3 and 4: LSB `73e01519` `src/login/view_session.cpp` case 0x1F writes the data 0x01.
`src/login/data_session.cpp` case 0xA1 writes the 0x148 data list, then the view roster.
The reference sends 0xA1 only as an answer to 0x01.
In the w30 and w34 provider logs, each `session` line comes 16 to 122 ms before its 0x20.
The data 0x03 and view 0x20 rewrites come within 1 ms of each other.
The provider resolves the account from the hash when each server or client view packet passes (`Provider.resolve_account`).
Before that, a view connection uses a slot for its session hash (`hash:<hex>`), from the `"*"` fixture.
When the account resolves, roster state in that slot moves to the account slot.
The `"*"` fixture is a template. Each account gets its own `Profile` copy.
An explicit account key cannot apply to the first 0x26, 0x05 or 0x1F of a run. Those use the `"*"` fixture.
A later view connection with the same hash knows the account from its first packet.

Correction: before this, only client view packets resolved the account.
The 0x20 passed with no account and stored the roster in the shared `"*"` slot.
The next client packet resolved the account to an empty per-account slot.
So the 0x07 of an added character found no `select_as` source and went to the server unchanged.
That was the w34 P0 failure ("mismatched character name").

### Character ids at select and zone-in

LSB `73e01519` uses one number as content id and char id (`data_session.cpp` case 0xA1, `contentId = charId`).
The ids pass through these packets:

| Packet | Id field | Who reads it |
| --- | --- | --- |
| view 0x20 entry | +0x00 content id; +0x04 and +0x0B char id | Each client keeps the entry |
| view 0x07 | +0x1C id, +0x24 name | LSB `view_session.cpp` case 0x07: `WHERE charid = ? AND charname = ?` |
| view 0x0B | +0x1C `ffxi_id` = charid, +0x24 DB name | Kuluu `read_lpkt_next_login` compares +0x1C with its selected id |
| data 0xA2 | none | LSB `data_session.cpp` 0xA2 inserts `accounts_sessions` for the selected charid |
| map 0x00A (UDP) | `UniqueNo` | LSB `map_networking.cpp` needs a pending session for that charid |

The clients take the map `UniqueNo` from different entry fields:
- Reference: the entry char id (+0x04, +0x0B). Evidence: the w38 map log `0x00A for charid 15728897`.
  15728897 is 0xF00101, the fixture char id of Otherworld, and the 0x0B named charid 7.
  This is a live observation. The recomp path that reads it is not traced.
- Kuluu: the entry content id (+0x00). `parse_view_chr_info2` takes it as the slot `char_id`.
  `map_client.rs` `build_bootstrap_packet` sends the same value.

The map 0x00A is UDP and does not pass the provider.
So `Profile.wire_ids` gives an added character the ids of its `select_as` character in the 0x20.
These are the content id and the char id.
Conditions: `select_as` resolves to an upstream character, `replies.select` is `"forward"` and `alias_ids` is not `false`.
Then LSB, the 0x0B and the map session all use the real charid, and both clients send it.
The fixture `content_id` stays the row key inside the provider: overrides, deletes and the roster order use it.
A client request with a shared id goes to a row by `Profile.resolve`:
- 0x07: the name at +0x24 picks the row. The real character's own name forwards the packet unchanged.
- 0x28: the row that still has the rename bit.
- 0x14 and 0x2B carry no name. The provider takes the first row with that id and logs `alias_ambiguous`.
- A request with a fixture content id (an unaliased row) still names that row.

The data 0x03 list keeps the fixture ids. Kuluu only counts its entries, and the reference ignores it.

Correction: before this, the provider rewrote only the c2s 0x07. That was the w38 P0 failure at zone-in.
LSB accepted both selects (charid 7 and 8), but the reference sent 0xF00101 to the map.
Kuluu stopped at `lpkt_next_login char_id 0x8 != requested 0xdbc05`; 0xDBC05 is the fixture content id 900101.
A rewrite of the 0x0B for Kuluu would not help. Kuluu would then send 900101 to the map.

Not chosen: database character rows whose charid equals the fixture ids.
That needs SQL staging for each account, and LSB still reads one id where Kuluu and the reference read two fields.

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
Key counter events: `key_pad`, `key_pad_timeout` and `key_drift`. See [Lobby key counter](#lobby-key-counter-lsb).
Account events:
- `session`: a data 0xA1, with `account` and the first 8 hex digits of the `hash`.
- `account`: a view connection resolved its account. `via` names the packet, such as `s2c 0x20`.
- `profile`: one line for each profile lookup, with `via`, `account`, fixture `key`, `slot`, `hash` and `upstream` count.
- `adopt`: roster state moved from a hash slot to an account slot.
- `select_unresolved`: a 0x07 for an added character found no `select_as` source and went to the server unchanged.
- `alias_ambiguous`: a 0x14 or 0x2B, or a 0x07 with no matching name, named an id that several rows share.
  It has `cmd`, the sent `content_id`, the `candidates` names and the row it `chose`.
- `handoff`: a 0x0B passed to the client. `char_id` is +0x1C and `name` is +0x24.

A `rewrite` line for 0x20 lists the names that the client received, and `ids` lists their wire content ids.
A `rewrite` line for 0x07 adds the `sent_id` from the client and the `char_id` of the `select_as` character.
The `profile` lines for `s2c 0x20` and `c2s 0x07` of one client must name the same account `slot`.
A `key_drift` line means the map key will not match. Treat the zone-in of that session as invalid.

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
| 0x0B (LSB fields) | 0x48 | +0x1C `ffxi_id`, +0x20 `ffxi_id_world`, +0x24 name | LSB `view_session.cpp`; the provider only logs them |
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
| 0x21 register | 0x90 | +0x1C content id, +0x30 0x60-byte info block | Answers `replies.register`; adds the character |
| 0x22 name check | 0x60 | +0x20 name, +0x40 world name | Answers `replies.name_check`; keeps the name |
| 0x24 get worlds | 0x2C | none | Forwards. Replaces the 0x23 reply with the fixture worlds. Answers `login.list_error` |
| 0x26 login | 0x98 | none | Answers `login.error` |
| 0x28 rename | 0x44 | +0x1C content id, +0x24 new name | Answers `replies.rename`: one reply, or `{"default": reply, "by_name": {new name: reply}}` |
| 0x2B world pick | 0x44 | +0x1C content id, +0x20 u32 world id | Answers `replies.world_pick` |

Builder cases (jump table at `0x10116d90`, index at `0x10116db8`):
- 0x22 at `0x10116a67`: +0x1C slot content id from ctx+0x148+i*0x8C, where i is at ctx+0x140.
  +0x20 name from entry +0x0C. +0x30 password. +0x40 world name from entry +0x1C. +0x50 Gold World Pass from ctx+0xA08.
- 0x21 at `0x101169de`: +0x1C slot content id, +0x20 password, +0x30 0x60 bytes from entry +0x2C.
- So the reference sends the new character's appearance in the shape of a roster entry at +0x2C.
  The provider copies those 0x60 bytes to entry +0x2C of the new roster entry.
- Kuluu sends the 0x22 and 0x21 in the reference shapes (`kuluu-session` `build_view_name_check`
  and `build_view_register_char`). Race is at +0x30 and face at +0x3C.
  The provider copies +0x30..+0x90 to entry +0x2C. The rest of the entry comes from `appearance_from`.
- LSB answers 0x21 only for the name that its 0x22 reserved. So `validate` rejects a local `name_check` with a forwarded `register`.

A content id shared by an aliased row and its real character goes to one row by `Profile.resolve`.
See [Character ids at select and zone-in](#character-ids-at-select-and-zone-in).
The 0x07 rewrite keeps the +0x48 checksum. LSB does not check it (`docs/lobby-login-bytes.md`).
0x2B evidence: `f_10246240` lists worlds 1..199 by name. It skips the world whose name matches entry +0x1C.
It stores the chosen id with `f_10116650` at ctx+0x1A18. Then `1023cb60` sends the request.
`f_10244c00` at `0x10244f50` calls it when view +0x2C is not 0. No code sets that field; see the recomp answers.

### Lobby key counter (LSB)

Source: LandSandBoat `73e01519`, `src/login/view_session.cpp` and `src/login/data_session.cpp`. Not from the recomp.
LSB counts lobby steps per session. The 0x0B map hand-off seeds the map key with this counter plus 3 (`data_session.cpp:366`).
Kuluu counts the same steps (`kuluu-session` `lobby_wire.rs`). The reference counts them in its game code.
- A 0x05 sets the counter to the 0x05 +0x1C key plus 1 (`view_session.cpp:569`).
- These requests step it once: 0x07, 0x14, 0x1F, 0x21, 0x22, 0x24, 0x28, 0x2B.
- These replies step it once: 0x03, 0x0B, 0x20, 0x23.
- A 0x04 steps it once only after 0x22, 0x24, 0x28 or 0x2B.

A local answer steps the client counter but not the server counter.
The provider keeps this drift per session hash (`Provider.key_drift`).
Before it forwards the next view packet, it sends one 0x24 per two steps of drift.
Each 0x24 and its 0x23 add two server steps. The provider drops the 0x23, so the client does not count it.
It sends one 0x24 at a time and waits up to 5 s for the reply. LSB reads with `async_read_some`, so joined packets can be lost.
0x2B cannot pad: LSB has no 0x2B case and then stops reading that connection.
An odd drift cannot be repaired. It comes from a local 0x04 to 0x07, 0x14 or 0x21. The provider logs `key_drift`.
A 0x05 resets the drift to 0.

The 0x24 request is now always forwarded, so the server counts it. Only its 0x23 reply is replaced.

### Data port list (LSB format, not from the recomp)

The reference host ignores the data 0x03 list (`host/lsb_login.c`, `data_thread`).
So the recomp does not define it. Kuluu reads it in `read_data_charlist`.
This is the format that the deployed LSB lobby sends today, as Kuluu reads it:
- 0x148 bytes, byte 0 is 0x03, byte 1 is the count.
- Entry i is at 16*(i+1): u32 content id, u16 char id, u8 world id, u8 char id bits 16-23.
The provider keeps other bytes, such as the capability word at +2.
Added entries keep their fixture ids here, also when the 0x20 carries the real ids.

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
      "replies": {"select": "forward", "delete": "ok", "rename": "ok", "world_pick": "forward",
                  "name_check": "forward", "register": "forward"},
      "create": {"world_id": 2, "content_id": 900901, "char_id": 15730945, "select_as": "@first"}
    }
  }
}
```

- `accounts` keys are a decimal account id or `"*"`. The provider uses `"*"` for other accounts, one copy for each account.
- `worlds` is optional. When set, it replaces 0x23 and fills `world_name` from `world_id`.
- Entry fields: `content_id`, `char_id`, `world_id`, `status`, `flags`, `rename_required`, `race_change`, `name`, `world_name`, `race`, `face`, `equipment`, `zone`.
- `edit.match` is a content id, a name or `"*"`. Set `"remove": true` to hide the entry.
- `add` entries need `content_id`, `char_id` and `name`. They follow the live entries and come before empty slots.
- `appearance_from` and `select_as` name an upstream character, or `"@first"` for the first one.
- `alias_ids` (add and create, default `true`): send the `select_as` ids in the 0x20 when `replies.select` is `"forward"`.
  Set it to `false` to send the fixture ids. A select of that row then fails at zone-in.
- A reply is `"forward"`, `"ok"` or a 0x04 error code. Replies apply to added and edited entries only.
- A local rename `"ok"` changes the name and clears bit0 in later lists. A local delete `"ok"` hides the entry.
- Added entries in shipped fixtures use content ids from 900101 and char ids from 0xF00101.
- A local `name_check` `"ok"` keeps the name and world name of the 0x22.
  A local `register` `"ok"` then adds a roster entry. Nothing is written to the database.
- The new entry takes the 0x21 content id when it names an empty upstream slot. Otherwise it takes `create.content_id` plus n.
- Its world is the 0x22 world name when it matches a fixture world. Otherwise it is `create.world_id`.
- Its char id is `create.char_id` plus n. A select logs in as `create.select_as`.
- With `alias_ids`, later 0x20 lists give the new entry the ids of `create.select_as`.

## Fixtures and the gaps they serve

| Fixture | State | Owner Beads |
| --- | --- | --- |
| `roster-states.json` | Two worlds. Upstream characters on world 1. Otherworld on world 2, Renameme with bit0, Racechange with bit1. Local rename, delete and creation. | `kuluu-next-q8gx`, `kuluu-next-f6s0.32`, `kuluu-next-f6s0.32.6`, `kuluu-next-f6s0.32.7` |
| `two-worlds.json` | Two worlds. Upstream characters on world 1, one added character on world 2. Local creation, default world 2. | `kuluu-next-f6s0.32`, `kuluu-next-f6s0.32.6` |
| `rename-required.json` | One added character with bit0 set. Local rename OK, except `Takenname` (313) and `Worlddown` (305). | `kuluu-next-f6s0.32.6`, `kuluu-next-f6s0.32.12`, `kuluu-next-7m8.27.7` |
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
   The `handoff` line and the map log must name the real charid.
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

### FFXI-3322 at the pass stage with no 0x22 (`kuluu-next-f6s0.32.15`)

Answer: a local name check fails because the PlayOnline Viewer dictionary is missing. No lobby state is read. Confidence high.
- Enter on the Gold World Pass stage runs the creator step in `f_1023ad30`. Its checks run in this order before any packet:
  1. A world name that does not resolve (`1023c3c0`) gives 0x76. A pass with no world name gives 0x77.
  2. A pass of 1 to 9 characters gives 0x6F. These three return to the pass stage (creator state 6).
  3. A name shorter than 3 bytes gives 0x6E (FFXI-3110).
  4. The local name check `101bb810` runs. A nonzero result gives 0x142, FFXI-3322 "That name is taken." (`1023b91f`).
  5. A name and world equal to the last server-refused pair show the stored code again.
  Steps 3 to 5 return to the name stage (state 5). Only after step 5 does `1023cb60` start the operation that sends 0x22.
- `101bb810` returns -1 when the filter object `[0x10663f70]` is absent. Otherwise `101bbaf0` checks the name.
- `101bbaf0` returns -1 when its name dictionary (object +0x14) is not loaded. Every name then fails.
- `101bba50` loads that dictionary from `entryz.dic`, PlayOnline path id 0x13 (`<viewer>\data\dic\`).
  `101bb960` loads `vulgar2.dic` into another field for the chat filter. The name check does not use it.
- The host mounts `<game>/../PlayOnlineViewer` as the viewer (`host/host64.c`). `build/game-installs` on the mini has no such sibling.
- Every survey-2xn8-w41 launch used `--game build/game-installs/30261102_0` (each launch's `reference-profile.json`).
  So 3322 came from step 4, with or without the provider. The account's characters, world list and fixture are not inputs.
- Executable confirmation on this pin: `kuluu-next-f6s0.27.3` traced no socket call between Enter and the box.
  survey-e1c4-zz31 and survey-5ef9-w80 passed the name check with the dictionaries in a private namespace.
- Remedy: launch the reference with `--game` set to a namespace that has `PlayOnlineViewer/data/dic/entryz.dic` beside it.
  Add `vulgar2.dic` too, as retail installs have it. Do not add a viewer beside the shared `build/game-installs`.
  Copy the files from the retail Viewer, `entryz.dic` sha256 `c8074018...d3edf5` (626608 bytes) and `vulgar2.dic` `d0f945de...4e69`.

## Open questions

- Settings backup, race-change flag, entry +0x06, status 2 and 0x2B: answered in the recomp answers above.
  Live trials still confirm the race-change mark and the status 2 row.
- 0x2B: the world transfer path has no trigger in this build. Is a hidden input or a later build the trigger?
- 0x03 OK body: the game reads no field. The provider sends size 0x20 with zero body.
- The 0x0B reply for an aliased select names the real character. Kuluu may show that name after hand-off.
  The map also loads the real character, so the zone-in shows its name.
- With aliased ids, the 0x20 has two entries with one content id. Does the reference list, select or check them differently?
- Kuluu finds the hand-off world name by the first slot with the selected char id. It shows the real row's world.
- Kuluu sends the entry content id as the map `UniqueNo`; the reference sends the entry char id.
  LSB hides this, because both ids are equal there. This is a Kuluu fidelity difference to file and trace.
- Error code meanings come from live trials only. The provider does not interpret codes.
- Per-account profiles need the data and view hashes to match. Evidence so far is indirect.
  In the w34 run, each client's 0x07 resolved an account slot that differed from its 0x20 slot.
  That needs a hash match (reference 1010, Kuluu 1011). Confirm it directly from the `account` lines.
- Live status: the w30 and w34 P0 gates failed at select. The w38 gate (58d988d8) failed at zone-in.
  The id alias fix has loopback tests for both client shapes only. The P0 gate is open.
- Does each client send 0x07 after a local 0x28 rename OK? LSB sets its selected character in 0x28; the provider does not.
- After a local 0x21 OK the reference sends 0x1F 0.41 s later, reconnects and reads a new 0x20 (survey-67d9-p90, `docs/lobby-create-second-world-paired-observations-survey-67d9-p90-20261205.json`). Kuluu sends no 0x1F there.
- Does the reference world stage write the chosen world name into entry +0x1C before 0x22? The provider trusts 0x22 +0x40.
- Kuluu has no world stage, so its 0x22 world name is empty. Its new characters always go to `create.world_id`.
- A local select error leaves an odd drift. Select after such an error can fail at zone-in.
- Does the xi-trial relay upstream run the same key counter? The loopback test models `73e01519` only.
- Settings backup: the Server slot needs a gamecore storage stand-in (`kuluu-next-wg6q`), not this provider.

## Runsheet: roster states under a lock hold

Run this only under a lock hold that owns the lock server (`server:lock`) and a free paired slot.
Do not change the server configuration. The provider changes only lobby replies.

### Leases and provider

```
BEADS_ACTOR=<owner> python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-q8gx
python3 scripts/lobby_provider.py validate scripts/lobby-provider/*.json
python3 scripts/lobby_provider.py run --fixture scripts/lobby-provider/roster-states.json \
  --listen 54310,54311,54312,54313 --upstream 59431,59430,59001,59002 --log /tmp/lp-<owner>.jsonl
```

For the trial relay, leave out `--upstream`. Run one fixture for each provider start.

### Launch flags

Reference:

```
XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement \
  --credentials <ref creds> --character <ref char> --server-ports 54310,54311,54312
```

Kuluu:

```
KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline \
  --graphics-profile saved --credentials <nat creds> --character <nat char> --server-ports 54310,54311,54312,54313 \
  --server 127.0.0.1
```

Leave out `--character` to stop at the character list. The reference flag takes three ports.
For reference character creation, also pass `--game <namespace>/30261102_0` with viewer dictionaries beside it.
Without them every name shows FFXI-3322 (see the `kuluu-next-f6s0.32.15` answer above).

### States and census gaps

The scenario text is exact, from `docs/feature-census-gaps.json`.

| Fixture | Client action | Census gap scenario |
| --- | --- | --- |
| `roster-states.json` | Open the character list. Compare rows, worlds and marks. | "Character list with several characters: switch character and world" |
| `roster-states.json` | Look for a world switch control on the roster. The reference has none (dormant 0x2B). | "Character list: switch world from the roster" |
| `roster-states.json` | Select Renameme. Record the rename prompt, enter a name, record the result row. | "Forced character rename at login (You need to change this character's name.)" |
| `roster-states.json` | Record the yellow Renameme row before rename. | "World Transfer: resolve a destination name collision from the yellow roster entry" |
| `roster-states.json` | Record the mark left of Racechange. | "Character list: race-change eligibility marker on a roster entry" |
| `two-worlds.json` | Create Character. Type the name first. Record the world stage. | "Create Character world stage with two worlds listed" |
| `two-worlds.json` | Pick Kuluutwo and finish creation. Record the new row and its world. | "Create Character on a second world" |
| A fixture with `login.expansions`; `lobby-error.json` with `--select-error 214` or `215` | Scenarios S1..S10 in `docs/lobby-expansion-notices-research-20261202.md` (owner `kuluu-next-f6s0.32.13`) | "Expansion entitlement and update notices in the lobby" |
| none | Settings Management Server slot | "Settings Management: per-character local and server backup and restore". Not stageable here; see `kuluu-next-wg6q`. |

### Checks for each run

1. The log has a `session` line for each client and a 0x20 `rewrite` line with the fixture names.
   Each client has an `account` line, and its `s2c 0x20` and `c2s 0x07` `profile` lines name one account slot.
   A select of an added character has a 0x07 `rewrite` line and no `select_unresolved` line.
   The 0x20 `rewrite` `ids` show the real charid for added rows. The `handoff` `char_id` is the real charid.
   The log has no `alias_ambiguous` line for a select.
2. The log has no `key_drift` and no `key_pad_timeout` line. Otherwise discard the zone-in result.
3. A select of Otherworld, Renameme or Racechange enters the zone of the first upstream character.
4. After creation, the log has `local` 0x22 and 0x21 `ok` lines, and the next 0x20 lists the new name.
5. Record host, game hash, reference pin, fixture, provider log path and captures on the owner Bead.
6. Release `proxy-port:54310`.
