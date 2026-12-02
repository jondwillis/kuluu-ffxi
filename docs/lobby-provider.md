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
| +0x06 | u16, probably the world id | `100efdb0`; meaning not confirmed |
| +0x08 | u16 status: 1 listed, 2 listed with view +0x98 set, other values hidden | `100ef920`, `f_1023f1c0` |
| +0x0A bit0 | rename required | `100ef950`; `f_10244c00` at `0x10244f70` opens the name entry |
| +0x0A bit1 | race change, by elimination | `100ef980` to view +0x94; no consumer found |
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
0x2B evidence: `f_10246240` lists worlds 1..199 by name and skips the character's own world.
It stores the chosen id with `f_10116650` at ctx+0x1A18. Then `1023cb60` sends the request.
`f_10244c00` at `0x10244f50` calls it when view +0x2C is not 0.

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

No fixture stages a settings-backup record. See the open questions.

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

## Open questions

- Settings backup: no lobby packet for it is found in `f_10116760` or `f_10116f30`.
  The feature may use another channel. Find its menu owner in the reference before a fixture can exist.
- Entry +0x0A bit1: `100ef980` copies it to roster view +0x94. No reader of that field is found yet.
  Confirm the race-change mark with `race-change.json` in a live trial.
- Entry +0x06: `100efdb0` passes it with the content id to `100eff30`. Is it the world id?
- Status 2: `f_1023f1c0` lists the entry and sets view +0x98 to 1. What does the screen show?
- 0x2B: which menu mode sets view +0x2C to a value other than 0? What does the server reply?
- 0x03 OK body: the game reads no field. The provider sends size 0x20 with zero body.
- The 0x0B reply for an aliased select names the real character. Kuluu may show that name after hand-off.
- Error code meanings come from live trials only. The provider does not interpret codes.
- Per-account profiles need the data and view hashes to match. Confirm this live for each client.
- Live status: no client has run through the provider yet. All live acceptance is open.
