# PlayOnline handle and content tables: static research and stub harness (2026-12-02)

Bead: `kuluu-next-f6s0.32.1.1`. Serves census gap 512 (PlayOnline handle association).
Gap 270 (other worlds) does not need these tables; see [Other worlds](#other-worlds).

## Provenance

| Item | Value |
| --- | --- |
| Host | `JonathaMini8044` (Mac mini), macOS |
| Reference pin | `reference/xi-on-anything` at `4cb22de` (`4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`), no local changes |
| Game | `30261102_0` (build 2026-11-02) |
| `FFXiMain.dll` SHA-256 | `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| Method | Static only. Host sources (`host/host64.c`, `runtime/portable/gamecore_*.c`, `ws2.c`) and the generated translation of this build. No client was launched. |
| Settings | Not applicable (no observation). The live trial uses the launcher baseline profile. |

Addresses below are guest addresses in this build. They locate evidence; they are not a Kuluu contract.
`specs/gamecore-slots.presence.txt` in the reference uses an older build's addresses.
This document maps the same functions to build `30261102_0` through the gamecore slot thunks.

## Summary

1. `--pol-status stdio` with `--server` does **not** keep lobby traffic on the LSB server in the pinned host.
   The lobby host `ffxi00.pol.com` resolves through DNS. A small host patch fixes this (see [Lobby routing](#lobby-routing)).
2. In this build, no code path opens the `hnhead` handle list or fills it.
   The hn* screens are registered, but the only lobby caller closes them. The handle prompt appears unreachable.
3. World entry links an unlinked character to the first handle with a free slot. No prompt appears.
   The pinned host does not update its table on link, so this path fails in the reference host on the second check.
4. `scripts/pol_stub.py` stages both tables from a JSON fixture and answers the host's requests.
   `scripts/run-reference.py --pol-status stdio` forwards the flag. It refuses a host without the routing patch.

## Host protocol (`--pol-status stdio`)

Source: `host/host64.c` (POL stdio block above `pol_req_stdio_begin`, argument parser), `runtime/portable/gamecore_config.h`.

- The host prints one stdout line per request: `[pol-req] begin <id> <verb> <data hex>`.
- The launcher answers on stdin: `pol-req <id> <result> [<payload hex>]`.
  A result above 0 completes the request. A negative result is the error the game slot returns. 0 is not an answer.
- `id = gen << 4 | slot`. There are 8 slots and a 20-bit generation. A late answer for a reused slot is dropped.
- A request with no answer fails with -260 after 100 s. When stdin closes, all waiting requests fail with -260.
- With no free slot, a begin returns -256. The payload limit is 0x4000 bytes.

| Verb | Game slots | Request data | Reply payload | Host use of the reply |
| --- | --- | --- | --- | --- |
| `status` | 195 begin, 196 poll | six int32 LE: handle, chr, mode, openstat, friendauth, class | exactly 0x44 bytes (16-byte V + 0x34-byte authCode), or empty | 0x44 bytes replace V and authCode. Any other size keeps the current V. Without any V, slot 196 returns -515. |
| `contentlist` | 175 begin, 176 poll | none | 64 x 0x68 table, or empty | A full table becomes the new slot 177 table. A -5136 answer keeps the table. |
| `msglist` | 278, 279 | u16 cap | n x 0x48 headers | Headers copied; valid bit cleared in the rest. |
| `msgread` | 275, 276 | 0x48 header | body (header +0x38 bytes) | Copied to the game buffer. |
| `msgdelete` | 280, 281 | 0x48 header | none | Result only. |

Environment, read only with `--pol-status stdio`. A wrong length prints an error to stderr and the table is ignored.

- `FFXI_POL_HANDLES`: 5120 hex digits (64 x 0x28). Without it, slot 173 reports handle 0 as valid with the name `FFXI`.
- `FFXI_POL_CONTENTS`: 13312 hex digits (64 x 0x68). Without it, slot 177 builds records from the game's character list, each registered to handle 0.
- `FFXI_POL_STATUS`: `<handle> <chr> <mode> <openstat> <class> <member id hex> <member key hex>`. Sets presence, member id (slot 283) and member key.

Slots 179 and 181 start and slots 180 and 182 report done at once. Slots 183, 184 and 174 return 0.
They make no network request and do not change either table.

## Handle record (0x28 bytes, slot 173)

Retail polcore holds the table at `0x10405800`. FFXiMain reads one record through slot thunk `0x103115b5` (wrapper `0x100f1710`).

| Offset | Size | Meaning | Confidence |
| --- | --- | --- | --- |
| +0x00 | u64 | bit 0 = valid. Bits 45..50 (high dword bits 13..18) are compared by slot 174 callers. Other low bits are flags. | bit 0 read by FFXiMain; other bits unresolved |
| +0x08 | char[16] | handle name. FFXiMain copies at most 15 characters and terminates at +0x0f (`0x100f1ba0`). | read by FFXiMain |
| +0x18 | u32 | bits 0..1 online status, bits 2..7 flags | host spec; FFXiMain use not traced |
| +0x1c | u32 | unknown | unresolved |
| +0x20 | u8[8] | character slots. Bit 0 = used. Bits 1..6 = content table index. | read by FFXiMain (`0x100efe60`) |

## Content record (0x68 bytes, slot 177)

Retail polcore holds the table at `0x10403080`. FFXiMain reads one record through slot thunk `0x103115e1` (wrapper `0x100f16c0`).

| Offset | Size | Meaning | Confidence |
| --- | --- | --- | --- |
| +0x00 | u8 | bit 0 = valid (`0x100f1670`) | read by FFXiMain |
| +0x02 | u16 | content type; 1 = FFXI character | read by FFXiMain |
| +0x04 | u32 | packed character: `(charId & 0xffff) \| world << 16 \| ((charId >> 16) & 0xff) << 24` | read by FFXiMain |
| +0x08 | u32 | content id | read by FFXiMain |
| +0x0c | u32 | must be 0 for a match | read by FFXiMain |
| +0x10 | u64 | bit 15 = registered to a handle (`0x100f1680`). Bits 16..21 = handle index (`0x100f16a0`). | read by FFXiMain |
| +0x18 | 0x50 | unknown | unresolved |

## World entry (network mode 3, `0x100ee2a0`)

Mode 3 runs after Select Character, inside the lobby's generic network operation `0x1023cb60` (op 1: mode 1 lobby connect, then mode 3).
Each state shows a progress message from table 8 through `0x101544c0` and `0x100f0140`.

| State | Message (table 8) | Action |
| --- | --- | --- |
| 14 | 0x10 | Find the content record (`0x100efee0`): valid, type 1, content id, +0x0c = 0, and packed character from the selected list entry. No match fails (-1). Read it with slot 177. |
| 14, registered | — | Slot 195 (handle = bits 16..21, chr = index, mode 0, openstat -2, friendauth -1, class 1). Go to 15. |
| 14, not registered | — | Go to 16. |
| 15 | 0x11 | Poll slot 196. Done goes to 22; an error fails. |
| 16 | 0x12 | Find the first valid handle with a free slot (`0x100efe60`). None fails. Slot 184 (unlink), 183 (link), 179 (commit). |
| 17 | 0x13 | Poll slot 180. |
| 18 | 0x14 | Slot 181 (refresh). |
| 19 | 0x15 | Poll slot 180. |
| 20 | 0x10 | Same check as 14. Not registered now fails (-1). |
| 21 | 0x11 | Same as 15. |
| 22 | — | Done. |

Observable consequences:

- An unlinked character is linked automatically to the first valid handle with a free slot. No naming, Yes/No or Cancel prompt is part of this path.
- In the reference host, slots 183 and 181 do not change the content table. State 20 then finds the record still unregistered and fails.
  The `unlinked.json` fixture therefore shows an entry error in the reference host. Retail would update the record through PlayOnline.
  This is a platform-layer gap, not original behavior. Treat it as a suspected translation-environment defect.
- With an empty content table, state 14 finds no record and fails.

## hn* screens (handle association UI)

Callers from the lobby loop `0x10246c80`:

- `0x10241200(0)` after Select Character (`0x10244c00` returns 1).
- `0x10241200(1)` after Create Character (`0x1023ad30` returns 1).

`0x10241200` sequence:

1. Take a word parameter. For 0: the selected character list entry +0x64 (list base `0x1066a238`, stride 0xb0, selection `0x1066a244`). For 1: `[[0x103611bc] + 0x80]`.
2. Open `hnbackwi`, close `lobyhelp`, fade in.
3. Run `0x1023cb60(0, 1, 0, 1, param)`: lobby connect, then world entry (mode 3). It returns 0, -1 or -2.
4. Wait 10 frames.
5. On success: close `hncansel`, `hnwarnin`, `hnhead`, `hnyesno`, `hnnaming`, then `0x102413f0` closes `hn1exist`..`hn3exist` and `hn1blank`..`hn3blank`. Fade out, close `hnbackwi`, return the result.
6. On -2, or on a failure with last error 0x14b: close the same screens and return -2. The lobby takes its exit path (`0x1024702f`).
7. On another failure: return it. -1 returns to the title menu (corrected 2026-12-24; see [Answers](#answers-to-questions-4-and-5-static-2026-12-24)).

Layouts and instances (descriptor table from `0x10376e6c`, stride 0x2c):

- `hnhead` (instance `0x1066a1f4`, size 0xc48, handlers init `0x102404e0`, render `0x10240590`, input `0x102402a0`, click `0x10240db0`).
  It holds a list of 64 x 0x30-byte rows at +0x40, a top index at +0x24 (0..0x3d), and a cursor row at +0x28 (0..2, or 3 when +0x30 is nonzero). It shows 3 rows.
- `hn1exist`/`hn2exist`/`hn3exist` and `hn1blank`/`hn2blank`/`hn3blank`: one row each. Row bit 0 set shows `exist`; otherwise `blank`. `0x10240210` copies a 0x30-byte row and its index into the row widget.
- `hnwarnin`, `hnyesno`, `hncansel`, `hnnaming`: warning, Yes/No, Cancel and naming dialogs.
- The `hnhead` render draws message table 0xa id 0x2a with the values at +0x14 and +0x18, and table 8 id 0xcc with +0x34.
- Strings: `ROM/97/36.DAT` XISTRING entries 63-81 (from the gap 512 basis).

Finding: in this build, no code outside registration, the handlers, and the `0x10241200` cleanup refers to the `hnhead` or row instances or their layout names.
No path opens `hnhead` or fills its row list. The handle association UI appears vestigial.
The static pass below excludes a layout-DAT chain.

### Layout-DAT chaining (static, survey-67d9-w24, 2026-12-05)

Inputs: pin `4cb22de`, generated translation of build `30261102_0` (`generated/build.json` 2026-11-02).
`FFXiMain.dll` SHA-256 `d809ebe3...48fb`. `ROM/119/50.DAT` SHA-256 `fc868f04...cbbc`. No client was launched.

Result: no layout DAT, descriptor flag or broadcast hook opens an hn* screen. Only `hnbackwi` opens, from `0x10241200`.

- A menu opens only when code passes its name to the menu manager open call `0x1015f920`.
  Each of its 515 call sites passes a constant or a name from a static FFXiMain table.
  The dynamic names come from tables `0x1038b998`, `0x103865bc` and `0x103726f0`, or from constant constructor names.
  Some come from `+0x44` and `+0x54` getters that return constants (`iteminfo`, `logwindo`, `logwin2`). None is an hn* name.
- The hn* name strings `0x1038957c`..`0x10389650` occur only in `0x10241200` and `0x102413f0`.
  There, only `hnbackwi` is opened. The other names are closed.
  A raw scan of the DLL finds no data pointer to these strings or to the hn* descriptor entries.
- The descriptor table starts at `0x10373320` (373 entries, stride 0x2c, hn* entries 345-355).
  Iterator `0x101609b0` opens entries whose flag word +0x24 has bit 0x400 or 0x80.
  The hn* entries have 0x2, 0x10002 or 0x90002, so the iterator never opens them. `hnbackwi` (entry 327) has 0x11002f.
- Iterators `0x10160470` and `0x101604c0` broadcast vtable slots +0x2c and +0x30 to every instance.
  Iterator `0x101609b0` also broadcasts slot +0x40. For the hn* classes, these three slots are `ret` stubs (`0x101171e0`, `0x101171f0`, `0x10117230`).
- In the install, each hn* name occurs only in its own kind 0x30 record header.
  The search found that header in `ROM/119/50.DAT`, `ROM/0/2.DAT`, `ROM/91/16.DAT`, `ROM/118/112.DAT`, `ROM/176/74.DAT` and `ROM/178/13.DAT`.
  No other menu record names an hn* layout.

One hn* window can be seen: `hnbackwi`. Its record bytes are the same as `ptcbgwin`, the Create Character backdrop.
`0x10241200` opens it after the login Yes and after Create Character, and closes `lobyhelp`.
It stays open behind `netwait` and `netbar` through lobby connect and world entry. Then it fades out and closes.
This step happens on every world entry, so it can be paired on the LSB trial without the POL stub.

## Lobby routing

Source: `host/host64.c` (`--pol-status`, `--server`, the game-hosts block after `ws2_init()`), `runtime/portable/ws2.c` (`is_game_host_name`), `host/lsb_login.c`.

- `--pol-status` sets the same `have_session` flag as `--session`.
- With `have_session`, the host calls `ws2_set_game_server(0)` and `gamecore_set_lobby_resolver(ws2_resolve_ipv4)`.
  All game hosts then resolve through DNS. This includes the lobby `ffxi00.pol.com` (slot 221) and `pp%03d.pol.com`.
- `--user` with `FFXI_PASSWORD` still signs in to the `--server` LSB address. It sets V, the lobby session hash, and the view port.
- Result: the game sends the LSB session to the DNS address of `ffxi00.pol.com`. Do not run this combination on the pinned host.

Proposed reference change (not applied; patch at `scratchpad/survey-e1c4-zz27/pol-status-server-redirect.patch`, outside Git):

- Use the DNS branch only when `server_name` is NULL, that is, when `--server` and `--lobby` are absent.
- When a session flag and `--server` are both present, log `[recomp] session with --server: game hosts stay on the server`.
- `--session` without `--server` keeps retail DNS behavior. The patch changes 2 lines and adds 4.
- `run-reference.py --pol-status` checks the app for that log string and refuses an app without it.

Alternative: map `ffxi00.pol.com` and the `*.pol.com` game hosts in `/etc/hosts`. That needs root and changes shared host state. It is not preferred.

## Stub harness

Files:

- `scripts/pol_stub.py`: `run`, `env` and `validate` commands.
- `scripts/pol-stub/*.json`: fixtures with synthetic values.
- `scripts/test_pol_stub.py`: offline tests for record encoding, request parsing, answers and a spawned fake host.
- `scripts/run-reference.py --pol-status stdio`: forwards the flag after the routing-marker check.

Fixtures:

| Fixture | Handles | Contents | Expected path (static) |
| --- | --- | --- | --- |
| `no-handle.json` | none | empty | State 14 finds no record; entry fails. |
| `one-slot.json` | 0 `Kuluuone`, slot 0 used | 0, registered to handle 0 | Registered path: status request with handle 0, chr 0. |
| `three-slots-blanks.json` | 0, 2, 4 valid; 1, 3 blank; handle 2 has a free slot before its used slot | 0, 1, 2 registered to 0, 2, 4 | Status request names the selected character's handle. |
| `unlinked.json` | 0 `Kuluuone`, no used slot | 0, not registered | Link path (states 16-20); fails at state 20 in the reference host. |

Replace `content_id`, `char_id` and `world` with the leased character's roster values before a live trial.
Otherwise state 14 finds no record. Keep such copies under `scratchpad/`.

Answers: `status` returns 1 with no payload, so the LSB V stays. `contentlist` returns the fixture table.
`msglist`, `msgread` and `msgdelete` return 1 with no payload. A fixture `replies` object can change the result, payload or delay per verb.
Never store a session value, authCode or password in a fixture.

Log: one JSON line per request with wall time, elapsed time, id, slot, generation, verb, data hex, decoded fields and the answer.
`start` and `exit` lines bracket each run.

## Live-trial recipe (not run)

Preconditions:

1. A reference tree with the routing patch applied and built. Run it through `--reference-root`; leave the submodule pin unchanged.
2. Host capacity for one reference client.

Commands:

```sh
python3 scripts/lease.py acquire --pool reference --note kuluu-next-f6s0.32.1.1
python3 scripts/lease.py acquire reference-port:54300 --ttl 30m
cp scripts/pol-stub/one-slot.json scratchpad/<actor>/pol-one-slot.json   # set roster values
python3 scripts/pol_stub.py run --fixture scratchpad/<actor>/pol-one-slot.json \
  --log artifacts/<run>/pol-stub.jsonl -- \
  python3 scripts/run-reference.py --credentials <leased credentials file> \
  --reference-root <patched reference tree> --pol-status stdio
```

`run-reference.py` replaces its process with the app, so the stub keeps the app's stdin and stdout.
`run-reference.py` reads the password into `FFXI_PASSWORD`; it never appears in the command line or the log.
Release both leases after the trial.

## Scenarios and proposed rows

| Scenario | Fixture | Capture | Proposed row |
| --- | --- | --- | --- |
| Lobby to character list | any | stub log, frames | `lobby: PlayOnline status request at lobby entry (class 1, no character)` |
| Select a registered character | `one-slot` | stub log, frames, packets | `lobby: status request names handle and content index at character select` |
| Select with three handles and blanks | `three-slots-blanks` | stub log, frames | `lobby: hn handle list with 1-3 handles and blanks` (expected absent) |
| Select with no handle and an empty table | `no-handle` | frames, error text | `lobby: entry with no PlayOnline content record shows an error` |
| Select an unlinked character | `unlinked` | stub log, frames, progress text | `lobby: unlinked character auto-linked to first free handle, no prompt` |
| Look for naming, Yes/No and Cancel | all | frames | `lobby: handle naming, Yes/No and Cancel dialogs` (expected unreachable) |
| Progress text during entry | `one-slot`, `unlinked` | frames | `lobby: world entry progress messages (table 8 ids 0x10-0x15)` |

## Other worlds

Gap 270 changes the world list and roster. `scripts/lobby_provider.py` already stages several worlds.
The POL tables carry the world only inside the packed character at content +0x04.
A multi-world fixture must give each content record the world of its roster entry.

## Open questions

1. Does any layout DAT open `hnhead` or a row screen? No: see [Layout-DAT chaining](#layout-dat-chaining-static-survey-67d9-w24-2026-12-05). The `hnbackwi` backdrop is the only hn* window that appears.
2. What is the 0x30-byte `hnhead` row format? It is not the 0x28-byte handle record.
3. What do table 0xa id 0x2a and table 8 id 0xcc show, and what fills `hnhead` +0x14, +0x18 and +0x34?
4. What is last error 0x14b (331), the condition that sends the lobby to its exit path? Answered [below](#question-4-last-error-0x14b).
5. What is the character list entry +0x64 word passed as the mode 3 parameter? It does not appear to be a handle. Answered [below](#question-5-list-field-0x64).
6. Should the host emulate PlayOnline's link (slot 183 sets content +0x10 and the handle slot byte)? This needs the argument order of slots 183 and 184, which this research did not confirm.
7. Which bits of handle +0x00 do slot 174 callers compare, and what do they mean?

## Answers to questions 4 and 5 (static, 2026-12-24)

Worker: `implement-0e8f-w18`, Bead `kuluu-next-f6s0.32.1.2`. Host: `JonathaMini8044` (Mac mini). No client was launched.
Identity: pin `4cb22de1`, game `30261102_0`, `FFXiMain.dll` SHA-256 `d809ebe3...48fb`, generated translation `generated/build.json` 2026-11-02.
Addresses are evidence locators for this build only.

### Question 4: last error 0x14b

It is the lobby server's refusal code 331, "the game's data has been updated" (box FFXI-3331). It is not a PlayOnline handle error.

- **Set by:** a view-socket error reply `0x04`. The client stores the reply's u32 at offset 0x20 unchanged as the lobby error.
  Evidence: `0x10115ea0`, stores at `0x10115f66`, `0x10115fc2`, `0x1011616d` and `0x1011629e`.
  No instruction in the lobby code writes the constant 331; the code only compares with it.
- **Read by:** the last-error getter (`0x100db130` to `0x100efa60`). It prefers the server code, then the platform or socket error, then 113.
  The handle path (`0x100ee2a0`, states 14 to 21) writes only the platform error: -1 or the negative slot result. That gives a POL box, not 331.
- **When at world entry:** `0x10241200` runs lobby login again, then the character select request, then the handle states.
  A 331 reply to the login or to the select request reaches the test at `0x102412ad`. Both come before the handle states.
- **Then:** the FFXI-3331 box shows with one OK. After OK the backdrop closes and the lobby takes its exit path (`0x1024702f`).
  That path closes the lobby connection and ends the lobby with result -1 (`0x1066a25c`). It does not open the title menu.
- **Other codes:** the result is -1, and the lobby loop goes back to the title menu (`0x10246ed8` to `0x10246df5`, title menu `0x10241ce0`).
- **Result -2 without 331:** not possible from `0x10241200`. The operation returns -2 only when network mode 0x13 or 2 fails.
  `0x10241200` passes arguments that run modes 1 and 3 only (`0x1023cb60`, return at `0x1023d0e6`).
- **Same test elsewhere:** Create Character (`0x1023ba10`, `0x1023bb94`, `0x1023bf52`) and two other character operations (`0x1023c9b7`, `0x10245189`).
  In Create Character and in the operation at `0x10245189`, 331 also closes the screens and returns -2.

Observed anchors:

- `docs/lobby-refusal-paired-observations-20261202.json` case A-331: a staged 331 at the first lobby login shows the FFXI-3331 box. After OK the app exits.
  That site exits on every failure (`0x10246def`), and case A2-332 also exits. It confirms the box and the exit path, not the 331 test.
- The same record, case B-208: a select refusal with 208 returns to the title menu. This agrees with the -1 route.
- `docs/pol-stub-handle-paired-observations-w56-20261204.json`: `no-handle` ends in POL-0001 and `unlinked` in FFXI-3113. Neither is 331.
  POL-0001 agrees with the -1 that state 14 stores.

Not observed: 331 at world entry. To watch it, stage `0x04` code 331 for the select request with `scripts/lobby_provider.py`.
Expect the FFXI-3331 box, then an app exit after OK. A POL stub reply cannot cause it.

### Question 5: list field +0x64

It is the character's slot number, 0 to 15, in the lobby server's 16-entry character list. It is not a handle, a content index or an id.

- **Set by:** the roster builder `0x1023f1c0`, which runs after a successful lobby operation and when the title menu opens. It walks server slots 0 to 15.
  It skips slots with no character and appends each used slot as the next 0xb0-byte row. It stores the server slot number in the row (`0x1023f315`).
  A row number and its slot number therefore differ when an empty slot comes first.
- **Create Character variant:** `[[0x103611bc] + 0x80]` is the same kind of value. It is the slot of the last operation (`0x100db170`).
  Create Character takes the first unused slot (`0x1023f530`) and passes it to the reserve and create operations.
- **Read by, 1:** the select request `0x07` (`0x101157e0`, `0x10116889`). The slot picks the 0x8c-byte server record that gives the content id, character id and name.
- **Read by, 2:** the content lookup `0x100efee0`. The slot picks the content id, character id and world that must match a PlayOnline content record.
  The handle and content index in the status request come from that content record, not from +0x64.
- **Read by, 3:** `0x10244c00` uses the same field to name the character for its operation (`0x10245111`).
- **Player sees:** nothing direct. The slot number is not drawn by this path. Its effect is that the highlighted character is the one that enters the world.

Observed anchors: the `one-slot` run sends handle 0, chr 0. The `three-slots-blanks` run sends handle 2, chr 1 for the trial character.
In the second run the fixture put that character at content index 1 on handle 2. Both values follow the content table, as this rule requires.

### Kuluu comparison (source read only)

- Question 5: no difference. Kuluu drops empty slots and selects by character id, so row and slot numbers cannot be mixed.
- Question 4: a difference. Kuluu routes every select refusal, including 331, to the title menu. A 331 at the name check returns to the name stage.
  The reference leaves the lobby in both cases. Kuluu's settled counterpart for that exit is its login form (`kuluu-next-f6s0.32.14`).
