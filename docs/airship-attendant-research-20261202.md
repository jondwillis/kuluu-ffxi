# Airship timetable attendants: static reference research

## Provenance

- Bead: `kuluu-next-f6s0.30.6` (owned by another session; this record is linked from a comment only).
- Census gap 394: "Airship timetable attendants: remaining terminals, docked departure and imminent reports".
- Actor: `survey-e1c4-yu`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Recomp read: `generated/all/funcs_012.c` (event VM), `funcs_016.c` (0x00A handler), `funcs_017.c` (game clock).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- DATs read from `build/game-installs/30261102_0`. File ids come from the install's `VTABLE.DAT`/`FTABLE.DAT` (ROM2 has its own tables):

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 6052 | Event DAT, zone 232 Port San d'Oria | `ROM/21/41.DAT` | `5d8ff00b95f98413692ef82987f61717141ba6d97b92eab0cf5c03e32f9a804c` |
| 6056 | Event DAT, zone 236 Port Bastok | `ROM/21/45.DAT` | `c0e6dbad530f4645e2a35d92930ada37721c052caef47d65c426515a037adea8` |
| 6060 | Event DAT, zone 240 Port Windurst | `ROM/21/49.DAT` | `9e064a8d0b920373f0a472935c661239c630e35507fe954bc966d38b3080c5f7` |
| 6070 | Event DAT, zone 250 Kazham | `ROM2/13/47.DAT` | `66dcd4006272df66982654e3c5ecac19ba37353a7c07bf45453075aedc57f952` |
| 6652 | Dialog DAT, zone 232 | `ROM/25/41.DAT` | `d9f6e3ba0c66508827351b83ab8f5a2b6323c1489bfd168038d5334ea33cdb60` |
| 6656 | Dialog DAT, zone 236 | `ROM/25/45.DAT` | `916ceb1213d70c164739712b9f7d9087500fa61b82f2b10abbc58dd76bb642f1` |
| 6660 | Dialog DAT, zone 240 | `ROM/25/49.DAT` | `2322ed574385b1b1abd1f55e2c28756a66e337abcd01b2b03955f2725f49eb82` |
| 6670 | Dialog DAT, zone 250 | `ROM2/18/55.DAT` | `ee3035cef47ed140afa96c5810b4dced0418f80e2c1114992e46d98cdcef23f8` |

- Server scripts read from the deployed lock-server image: `/Users/jon/OrbStack/docker/containers/xi-survey-map-1/server/scripts/`.
  The `xi-trial-map-1` copies of these NPC scripts are identical. The image build log has no core commit hash.
- `SetTimeOffset` was read only in an older LSB copy (commit `3086db6`, 2022): `research-docs/lsb/src/map/lua/luautils.cpp:1179`.
- Kuluu files read at commit `44750d56`: `ffxi-event/src/vm.rs`, `ffxi-event/src/opcode_meta.rs`, `ffxi-event/src/vm/scene.rs`,
  `ffxi-dat/src/event_dat.rs`, `ffxi-dat/src/event_locate.rs`, `ffxi-dat/src/dmsg.rs`, `ffxi-proto/src/decode/login.rs`,
  `kuluu-session/src/session/mod.rs`, `kuluu-session/src/session/event_transport.rs`, `kuluu-render/src/transport.rs`.
- Addresses are provenance only. The rules below are our own description. No recomp code is copied.
- Event bytecode, operand encoding and dialog strings are interoperability contracts and are given exactly.

Guest functions:

| Address | Role |
| --- | --- |
| `0x100bc290` | Event VM opcode dispatch (jump table `0x100bc960`) |
| `0x100bc6a7` | Dispatch case for opcode `0x83`; calls `0x100b90e0` |
| `0x100b90e0` | Opcode `0x83`: writes the game clock to operand 1, then advances 3 bytes |
| `0x100af310` / `0x100af330` | Work-variable store used by `0x100b90e0` |
| `0x10103b30` | Game clock read: platform seconds plus the stored offset at `0x104e1ca8` |
| `0x100dc130` | Platform seconds source (`[*(0x10493fc0)+0xc]`) |
| `0x10103af0` | Sets the offset to `GameTime - ntTimeSec` |
| `0x100fae40` | s2c `0x00A` (zone-in) handler; calls `0x10103af0` at `0x100fb007`. Registered at `0x100f9c60` |
| `0x10103b10` | Second offset writer; called from `0x10102490` (`0x1010331c`). Caller chain not identified |
| `0x100afd10` | Opcode `0x02` IF (case table `0x100afe8c`) |
| `0x100b05c0` | Opcode `0x15` DIV (truncating; result 0 when either operand is 0) |
| `0x100b2d20` | Opcode `0x1E` look-and-talk |

## 1. Who decides the report

The client event script decides the whole report. The server only starts the event and, for some terminals, supplies param 0.
All branching, arithmetic, and string selection happen in the event bytecode.

The phase source differs by terminal:

- Port Bastok and Port Windurst read event param 0 (work `Z2`) directly.
- Port San d'Oria and Kazham ignore param 0. They run opcode `0x83` to read the client game clock into `Z2`, then `MOD 864`.

Opcode `0x83` stores the client's synchronized game timestamp (Earth seconds). The offset comes from the `0x00A` zone-in packet.
The client resyncs it only at zone-in (one other writer is unidentified; see section 7).
`864` Earth seconds is six Vana'diel hours, so `Z2 MOD 864` is the phase in the current six-hour block.

The deployed LSB scripts pass the same phase as param 0 for all eight attendants:
`seconds = math.floor(2.4 * ((vHour * 60) + vMin))`, with `vHour` folded to `hour mod 6`. So param 0 is in `[0, 862]`.
Aigneis (Port Windurst) comes from `DefaultActions.lua` as `['Aigneis'] = { event = 192 }` and receives no param.

## 2. Branch logic (all eight attendants)

Let `t` be the phase in seconds, `A` the arrival threshold and `D` the departure threshold.

| Condition | Seconds left `Z3` | Direction `Z4` | Meaning |
| --- | --- | --- | --- |
| `t < A` | `A - t` | 0 (arrive) | Ship is coming |
| `A <= t < D` | `D - t` | 1 (depart) | Ship is docked; this is the docked report |
| `t >= D` | `A + 864 - t` | 0 (arrive) | Ship has left; wrap to the next arrival |

Then the script computes:

- `Z5 = Z3 / 144`: Vana'diel hours, truncated. It is the hours option index (144 Earth s = 1 Vana'diel hour).
- `Z3 = Z3 / 60`: Earth minutes, truncated.
- If the Earth minutes are 0 (seconds left below 60), the script shows the "soon" message. Otherwise it shows the interval message.
  Kameel tests `Z3 < 60` before the division. The result is the same.

Opcode semantics checked against the reference handlers:

- `0x02` IF is 8 bytes: operand 1, operand 2 at +3, kind byte at +5, target at +6.
  Kind 0 jumps when `v1 != v2`, kind 3 when `v1 >= v2`, kind 4 when `v1 < v2`.
- `0x15` DIV truncates toward zero. `0x3F` MOD is 7 bytes.
- Operands: `0x8000 | i` selects reference `i`. Values below 2048 are local work. `4096 + n` is zone work `Z[n]`.
  `Z2..Z9` hold event params 0..7 and also message params 0..7.

## 3. Per-terminal thresholds and messages

| Zone | Actor (block) | Event | Phase source | A | D | Wrap | Interval msg | Soon msg |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 232 Port San d'Oria | Louis `17727597` (86) | 763 | `0x83` clock, `MOD 864` | 457 | 607 | 1321 | 7928 | 7929 |
| 232 Port San d'Oria | Nazar `17727596` (85) | 703 | same code | 457 | 607 | 1321 | 7928 | 7929 |
| 236 Port Bastok | Bodaway `17743895` (42) | 45 | param 0 | 30 | 173 | 894 | 7238 | 7239 |
| 236 Port Bastok | Bruno `17743896` (43) | 364 | param 0 | 30 | 173 | 894 | 7238 | 7239 |
| 240 Port Windurst | Kameel `17760328` (72) | 193 | param 0 | 689 | 828 | 1553 | 3575 | 3576 |
| 240 Port Windurst | Martin `17760329` (73) | 628 | param 0 | 689 | 828 | 1553 | 3575 | 3576 |
| 250 Kazham | Majjih Bakrhamab `17801250` (36) | 261 | `0x83` clock, `MOD 864` | 257 | 388 | 1121 | 9954 | 9955 |
| 250 Kazham | Shey Wayatih `17801251` (37) | 303 | `0x83` clock, `MOD 864` | 257 | 388 | 1121 | 9954 | 9955 |
| 240 Port Windurst | Aigneis `17760327` (71) | 192 | none | - | - | - | 3574 (fixed) | - |

Kameel also turns to the player (`0x1E`), runs `0x6F`/`0x70`, wraps the line in `0x29` priority requests (tags 1 and 2), and ends with `0x20 00`.

Phase boundaries in Vana'diel time (each repeats at +06:00, +12:00, +18:00). The phase at minute `m` of the block is `floor(2.4 * m)`:

| Zone | First docked minute | First departed minute | Docked length | Largest hours index |
| --- | --- | --- | --- | --- |
| San d'Oria | 03:11 | 04:13 | 150 s | 4 (714 s) |
| Bastok | 00:13 | 01:13 | 143 s | 5 (721 s) |
| Windurst | 04:48 | 05:45 | 139 s | 5 (725 s) |
| Kazham | 01:48 | 02:42 | 131 s | 5 (733 s) |

The soon window is the last 60 s (25 Vana'diel minutes) before each event. Minute buckets are 60 s wide. Hour buckets are 144 s wide.

## 4. Dialog strings (decoded)

Message params: param 1 = Earth minutes, param 2 = direction, param 3 = hours index.
Control codes: `<0c><n>` = choice by param n, `<0a><n>` = number param n, `<7f><92><n>` = singular/plural by param n, `<07>` = line break.

| Id | Text |
| --- | --- |
| 7928, 7238 | "The airship will [arrive/depart] in [less than an hour/about 1 hour/.../about 7 hours] (`<n>` [minute/minutes] in Earth time)." |
| 7929, 7239 | "The airship will [arrive/depart] soon." |
| 3575 | "Sorry to keep you waiting.`<07>`The [arrival/departure] of the next airship will be in [hours] (`<n>` [minute/minutes] in Earth time)." |
| 3576 | "Please hurry!`<07>`The next airship will soon [arrive/depart]!" |
| 3574 | "For the arrival time of the next airship, you will need to speak with Kameel at the landing dock. We hope you have a pleasant flight." |
| 9954 | "The next flight will [arrive/depart] in [hours] (`<n>` [minute/minutes] in Earth time)." |
| 9955 | "The next flight is now [arriving/departing]." |

The hours list has eight options (index 0..7). Only 0..5 are reachable.
Plural selection uses param 1: 1 is singular, every other value is plural. The soon message never shows 0 minutes.

## 5. Kuluu comparison (source only)

| Item | Kuluu | Assessment |
| --- | --- | --- |
| IF kinds 0/3/4, DIV truncation, MOD | `op_if`, `OP_DIV`, `OP_MOD` in `ffxi-event/src/vm.rs` | Same semantics |
| Param 0 in `Z2` | `EVENT_PARAM_WORK_BASE = 2` | Same |
| Opcode `0x83` | No handler. `opcode_meta` size 3; the default arm skips it | Different |
| Game clock source in the VM | None. `vana_clock.sync(game_time)` exists in `kuluu-session/src/session/mod.rs` but is not exposed to the VM | Missing |
| Look-and-talk `0x1E` | `OP_LOOK_AND_TALK` in `ffxi-event/src/vm/scene.rs` | Present |
| Choice, number, plural codes | `ffxi-dat/src/dmsg.rs` (`MARKER_CHOICE`, `MARKER_NUM`, `AUTO_PLURAL` `0x92`) | Present |
| Event and dialog DAT location | `ffxi-dat/src/event_locate.rs` | Present |

Effect: in San d'Oria and Kazham, Kuluu skips `0x83`, so `Z2` keeps server param 0. The `MOD 864` then leaves it unchanged.

- With the LSB natural clock, param 0 equals the reference clock phase within one Vana'diel minute (2.4 s) plus latency.
  The two clients then differ only at minute or phase edges.
- After `!addtime` without a zone change, they differ. The reference keeps its stale clock until the next `0x00A`. Kuluu follows the new server time.
- Any server that sends a different param 0 (or none) changes Kuluu output but not reference output.

Bastok and Windurst should match, because both clients read param 0.

## 6. Suggested scorecard rows

| Scenario | Status | Reason class |
| --- | --- | --- |
| Port San d'Oria and Kazham attendants take the phase from the client game clock (`0x83`), not param 0 | different | needs-fix |
| Bastok (Bodaway/Bruno): arrival interval, plural minutes | open until paired | - |
| Bastok: docked departure report | open until paired | - |
| Bastok: arrival soon and departure soon | open until paired | - |
| Windurst (Kameel/Martin): arrival less than an hour, singular minute | open until paired | - |
| Windurst: docked departure report (3575 departure option) | open until paired | - |
| Windurst: arrival soon and departure soon (3576) | open until paired | - |
| Windurst: Aigneis fixed redirect (3574) | open until paired | - |
| San d'Oria (Louis/Nazar): docked departure, arrival soon, departure soon, wrap after departure | open until paired | - |
| Kazham (Majjih/Shey): arrival less than an hour, docked departure, arrival soon, departure soon, wrap | open until paired | - |

Expected result for the open rows on a freshly zoned client is matched. The needs-fix row stays different until Kuluu implements `0x83`.

## 7. Open questions

1. What calls `0x10102490`, the second offset writer `0x10103b10`? It could resync the clock without a zone change.
2. Does the retail service send a meaningful param 0 to the Bastok and Windurst terminals? Kuluu output depends on it.
3. What is shown when the reference clock lands exactly on `A` or `D`? Static reading predicts the docked or departed branch; a live edge sample is needed.
4. Do the ship motion schedules in `kuluu-render/src/transport.rs` agree with these thresholds? Not checked.
5. Does the deployed LSB core still implement `SetTimeOffset` as a custom epoch without a client push? Only the 2022 copy was read.
6. Other `0x83` users (Port Jeuno gate attendants, zones 231, 235 and 240 actor `17760469`) belong to `kuluu-next-f6s0.30.5`.
   Port Jeuno thresholds `A/D/wrap`: event 10024 `26/177/890`, 10025 `458/609/1322`, 10026 `242/393/1106`, 10027 `693/811/1557`.

## 8. Paired lock-server trial recipe

Server: `xi-survey` (lock server). The scenarios need `!addtime`. Attach this to the existing lock bundle `kuluu-next-vw15` (fixture `transport-timekeeper-clock`) when possible.

Setup:

1. `python3 scripts/synthetic_provider.py lock acquire` (leases `server:lock`).
2. `python3 scripts/lease.py acquire --pool pair --note kuluu-next-f6s0.30.6`. Lease a `reference-port:<port>` too.
3. Use the baseline reference profile. Record settings, host, game hash and both commits.
4. Positions from the h8 recipe (`survey-485f-h8`): Louis `(-37.297, -8, 30.338)`, Bodaway `(-29.579, 7.363, -54.363)`,
   Bruno `(-98.028, -2.615, -10.733)`, Kameel `(220.994, -5.834, 89.828)`, Majjih `(-6.129, -2.5, 15.308)`, Shey `(-15.614, -4, -21.134)`.
   Do not reuse the h8 sample times. The thresholds differ per terminal.

Per sample:

1. `!addtime <seconds>` sets an absolute Earth-second offset. It does not accumulate. One Vana'diel minute is 2.4 Earth seconds.
   Aim about 30 Vana'diel minutes before the target. Read `!time`.
2. Zone both characters out and back in after each `!addtime`. The reference clock resyncs only at zone-in.
3. Read `!time` again. Wait until the target Vana'diel minute. Talk to the attendant in both clients within the same Vana'diel minute.
4. Capture the full dialog text in both clients. Record `!time` before and after the talk.

Sample targets (any of the four equivalent blocks works). Each is chosen away from minute and hour edges:

| Zone | Scenario | Vana'diel time | Phase t | Seconds left | Msg | Expected text options |
| --- | --- | --- | --- | --- | --- | --- |
| San d'Oria | Arrival, plural | 00:28 | 67 | 390 | 7928 | arrive, about 2 hours, 6 minutes |
| San d'Oria | Arrival, singular | 02:33 | 367 | 90 | 7928 | arrive, less than an hour, 1 minute |
| San d'Oria | Arrival soon | 02:58 | 427 | 30 | 7929 | arrive soon |
| San d'Oria | Docked | 03:35 | 516 | 91 | 7928 | depart, less than an hour, 1 minute |
| San d'Oria | Departure soon | 04:00 | 576 | 31 | 7929 | depart soon |
| San d'Oria | Wrap after departure | 05:38 | 811 | 510 | 7928 | arrive, about 3 hours, 8 minutes |
| Bastok | Arrival soon | 00:00 | 0 | 30 | 7239 | arrive soon |
| Bastok | Docked | 00:35 | 84 | 89 | 7238 | depart, less than an hour, 1 minute |
| Bastok | Departure soon | 01:00 | 144 | 29 | 7239 | depart soon |
| Bastok | Wrap after departure | 02:40 | 384 | 510 | 7238 | arrive, about 3 hours, 8 minutes |
| Windurst | Arrival, plural | 01:15 | 180 | 509 | 3575 | arrival, about 3 hours, 8 minutes |
| Windurst | Arrival, singular | 04:10 | 600 | 89 | 3575 | arrival, less than an hour, 1 minute |
| Windurst | Arrival soon | 04:35 | 660 | 29 | 3576 | soon arrive |
| Windurst | Docked | 05:08 | 739 | 89 | 3575 | departure, less than an hour, 1 minute |
| Windurst | Departure soon | 05:33 | 799 | 29 | 3576 | soon depart |
| Windurst | Wrap after departure | 05:52 | 844 | 709 | 3575 | arrival, about 4 hours, 11 minutes |
| Windurst | Aigneis | any | - | - | 3574 | fixed text |
| Kazham | Arrival, singular | 01:10 | 168 | 89 | 9954 | arrive, less than an hour, 1 minute |
| Kazham | Arrival soon | 01:35 | 228 | 29 | 9955 | arriving |
| Kazham | Docked | 02:04 | 297 | 91 | 9954 | depart, less than an hour, 1 minute |
| Kazham | Departure soon | 02:29 | 357 | 31 | 9955 | departing |
| Kazham | Wrap after departure | 04:15 | 612 | 509 | 9954 | arrive, about 3 hours, 8 minutes |

For Bastok, every arrival interval report comes from the wrap branch, because `A = 30`.
The Kazham and Bastok wrap samples cover the plural hours case for those terminals.

Diagnostic trial for the needs-fix row (San d'Oria Louis and Kazham Majjih):

1. Zone in both clients at Vana'diel 00:28 (San d'Oria plural sample). Talk once; expect a match.
2. Without a zone change, `!addtime` to move the server about 2 Vana'diel hours ahead (for example to the docked sample 03:35).
3. Talk again in both clients. Prediction: the reference still reports from its stale clock (an arrival interval).
   Kuluu reports from the new param 0 (the docked departure).
4. Repeat at a Bastok terminal as a control. Prediction: both clients follow param 0 and match.

Cleanup: release the account and port leases, then `python3 scripts/synthetic_provider.py lock release` (resets the database).
