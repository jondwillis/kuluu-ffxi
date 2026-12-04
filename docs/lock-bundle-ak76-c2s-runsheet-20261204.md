# Lock hold run sheet: c2s tap live check and three c2s gaps (bundle kuluu-next-ak76)

Author: survey-a0a0-w7, 2026-12-04. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock image `3177d4f6` (LSB `73e01519`).
Base: [run sheet 20261203](lock-bundle-ak76-runsheet-20261203.md) and the [w54 observations](lock-bundle-ak76-paired-observations-20261203-w54.json).
The coordinator scores. Do not edit the scorecard or the gap file. Write `docs/lock-bundle-ak76-c2s-paired-observations-<date>.json` and comment on each Bead.

## 0. Summary

| Step | Gap and Bead | State |
| --- | --- | --- |
| T0 Tap live check, c2s 0x0DD from `/check` | `kuluu-next-8nus` acceptance | READY |
| T1 Celestite registration pick, c2s 0x0C5 | Trust Ascension residual, `f6s0.27.2.5`, fixture `0ott` | READY (reference); Kuluu leg records "no window" only |
| T2 Vana'Bout hold removal, c2s 0x10D, V1.2 to V1.4 | `f6s0.21.4`, bundle `ak76` | READY (reference); Kuluu leg NOT READY (no Quests window) |
| T3 Scout and Sprint at allegiance 3, c2s 0x01A | `f6s0.27.2.2`, Petra gate `f6s0.27.2.15` | READY |

Time estimate: P0 25 min, T0 8, T1 25, T2 25, T3 25, P9 10. Total about 120 min. Request `--ttl 3h`.
Run order: T1 in the Mog House, then G01 and G02, then T0 and T2 in Southern San d'Oria, then T3 in Jugner Forest. T0 gates the reference captures of T1 to T3, so if T0 fails, stop the later reference captures. See section 3, item 8.
If time runs short, drop T2 Kuluu leg first, then T3 S3 and S4.

## 1. Static checks (done 2026-12-04, no lock needed)

- Registry `scripts/synthetic-provider/registry.json`: every fixture id in section 5 exists. Checked 17 of 17:
  `trust-ascension-celestite-0x08f`, `-after-register`, `-points-0x08e`, `-equipment-0x08f-slots`, `-points-0x08e-cleanup`, `-equipment-0x08f-zero`,
  `roe-plaudits-0x110`, `roe-activelog-0x111-slots-43-62`, `-vanabout-removed-slot43`, `-empty`, `roe-plaudits-0x110-zero`, `vanabout-plaudits-0x110`,
  `ballista-0x0e6-mode3-rook`, `-mode3-no-rook`, `-mode2-petra0`, `-mode2-petra3`, `-mode2-scoreboard`.
  `inject-command` printed `!inject synthetic/<id>.bin` for `trust-ascension-celestite-0x08f` and `ballista-0x0e6-mode2-petra3`.
- Tap tool: `scripts/reference_packet_tap.py --port <p> install --direction c2s --ids <list> --payload` exists (commit `e1ef8680`). `--payload` needs `--ids`; the ring shrinks to 512 records. The tap holds one direction at a time. `install` again switches it.
  The tool states: run the c2s tap "in a build whose host wraps the packet encrypt hook". Whether the reference build in the lease has that hook is the unknown T0 answers.
- Kuluu: `KULUU_TRACE_OUT_IDS` is read in `kuluu-session/src/map_client.rs` and documented in `docs/npc-packet-trace.md`. It needs the `map_packet` target at TRACE level. Without the variable only 0x015 and 0x01A log.
  It refuses 0x00A, 0x00B, 0x0B5 and 0x0B6. None of the ids below are refused.
- GM lines: section 4 lists each with its byte length. All are under 130 bytes (the longest is 34 bytes).

## 2. Why w54 key navigation failed (what the record shows)

The w54 run left no script and no log (`artifacts/ak76-w54` is empty). The cause is read from its observation file, the verify skill and the runsheet rules:

1. w54 recorded: "registration pick in fe_equip did not complete by key script" and "key navigation into the Vana'Bout list did not land". Both were Reference-side Status menu walks. The record does not show the keys sent.
2. Silent drops. The Kuluu key driver drops unknown key names without an error. `Minus`, `ArrowRight` and `ArrowLeft` do not resolve. Use `-` or `NumpadSubtract` for the menu key and `Up`, `Down`, `Left`, `Right`, `Enter`, `Escape`.
3. Chained key counts. The old sheet said "do not chain key counts". A Status menu has a remembered cursor, so a counted `Down x N` lands on the wrong row after the first visit.
4. Hold input on a new connection. A hold needs down, sleep, up on one connection. The reference control `keys` call takes a bounded hold duration. A release before the gauge fills resets it (w103 saw 23 percent).
5. GM lines in Kuluu need the agent socket (`FFXI_AGENT_LISTEN`). The old launch line left it out. The key-drive `slash_line.py` cannot type `!` lines.

Fix used in this sheet: one key per call, a screenshot crop after every press, the target row named by its text (not by a count), and a Reset (`{"reset":true}` for Kuluu, `game_release_keys` for the reference) before each walk.
Where a row index is shown below, treat it as a guess to check against the crop, not an instruction.

## 3. Before the hold (P0)

Stop on `held by` at any lease or lock command. Touch no fixture before the lock holds.

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6). Read any newer `docs/lock-bundle-*-paired-observations-*.json` and strike gaps it scored.
2. `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. The build must include `e1ef8680` (the c2s tap) and the `KULUU_TRACE_OUT_IDS` reader.
3. Leases: `python3 scripts/lease.py acquire --pool pair --note kuluu-next-8nus`, one `reference-port:<n>`, one `kuluu-keydrive-port:<n>`. Record the ids.
4. Lock: `python3 scripts/synthetic_provider.py lock acquire --ttl 3h --note kuluu-next-ak76-c2s`. Exit 75 from a launcher means the host gate queued the launch: wait, never bypass.
5. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/ref.json` and the same for `nat.json`.
6. Staging (both clients stopped), per character `<char>`, each through `synthetic_provider.py sql`:
   - Mog House start and level (T1): `UPDATE chars SET moghouse=charid, pos_zone=230 WHERE charname='<char>'`. Read `DESCRIBE chars` first for the three position column names and set them to 0.
   - Faith Points: `UPDATE char_points cp JOIN chars c ON c.charid=cp.charid SET cp.alter_ego_points=50 WHERE c.charname='<char>'`, then `SELECT` it back.
   - Restore: none by hand. `lock release` resets `xidb`.
7. Launch (record both PIDs):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
   - Kuluu: `RUST_LOG=map_packet=trace KULUU_TRACE_OUT_IDS=0x0DD,0x0C5,0x10D,0x01A FFXI_AGENT_LISTEN=/tmp/ak76c.sock FFXI_KEY_DRIVE=127.0.0.1:<kport> KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002`
     Check that the `RUST_LOG` value reaches the client (the launcher may set its own). Find the Kuluu log path in the launcher output and grep it for `map subpacket`. If no such line appears for `/check`, T0 fails on the Kuluu side: stop and record.
   - Keep the Kuluu stdout log path; every Kuluu step below greps it: `grep 'map subpacket' <log> | grep -i 0x0dd`.
8. Zone order: start in the Mog House (zone 230 interior). T1 runs here. Then G01 to leave, T0 and T2 in Southern San d'Oria (230), then G04 for T3 in Jugner Forest (104). T3 last avoids a second zone entry and its allegiance reset.

### Rules for every step

- Reference first, then Kuluu, same input order. One GM line per step, 2 s or more apart.
- Print inject lines with `python3 scripts/synthetic_provider.py inject-command <id>`. `!inject` reaches only the character who types it: type it in each client.
- Reference GM and slash lines: `python3 scripts/slash_line.py reference --port <P> '<line>'`. Kuluu slash lines: `python3 scripts/slash_line.py kuluu --key-drive <KPORT> '<line>'`. Kuluu GM lines: agent socket `{"cmd":"chat","kind":0,"text":"!..."}`.
- Tap order: install before the action, `read --out`, then `remove`. Read after every action so records stay under the 512 cap.
- Stop each client with `/shutdown`; never `kill -9` or `pkill -f`.

## 4. GM lines (byte lengths, all under 130)

| Id | Line | Bytes (names of 15 chars) |
| --- | --- | --- |
| G01 | `!zone 230` | 9 |
| G02 | `!pos -86 2 -31 230` | 18 |
| G04a | `!zone 104` | 9 |
| G04b | `!pos -594 -7.76 -442 104` | 24 |
| G06a | `!changejob WAR 99` | 17 |
| G06b | `!addkeyitem 3361` | 16 |
| G06c | `!addkeyitem 3375` | 16 |
| G07a | `!delkeyitem 3375` | 16 |
| G07b | `!delkeyitem 3361` | 16 |
| G03a | `!setallegiance 3` | 17 |
| G03b | `!setallegiance 0` | 17 |
| G03c | `!setallegiance 1 <name>` | 32 |

Unverified on the deployed image: `!changejob WAR 99` (used unrun elsewhere). If it errors, set level and job by `sql` offline and relaunch.

## 5. Steps

### T0. Tap live check with c2s 0x0DD (/check), 8 min. State READY

Purpose: accept `kuluu-next-8nus`. A paired capture of a known c2s id on both clients.
Position: zone 230 after G01 and G02, both characters about 2.4 yalms apart (each does G02, then one walks a step). The Mog House has no second player, so T0 cannot run there.
If T1 must wait for a free reference tap, T0 may run first in zone 230 and T1 after a return to the Mog House with `!zone` is not planned: keep the order above.

| Step | Reference | Kuluu | Expected output |
| --- | --- | --- | --- |
| T0.1 | `python3 scripts/reference_packet_tap.py --port <P> install --direction c2s --ids 0x0DD --payload` | Already set by the launch line | Install prints a clock offset and its error bound, `dir` c2s |
| T0.2 | `/targetnpc` not used. Target the other character: `slash_line.py reference --port <P> '/target <nat>'` then `'/check'` | `slash_line.py kuluu --key-drive <KPORT> '/target <ref>'` then `'/check'`. Clear the target afterwards (Enter with a target runs a check) | Check window opens on the reference. Kuluu prints an "examines you" side effect on the target, not on itself |
| T0.3 | `python3 scripts/reference_packet_tap.py --port <P> read --out /tmp/ak76c-t0-ref.json` | `grep 'map subpacket' <log> \| grep -i 0x0dd` | Reference: one record, `dir` c2s, id 0x0DD, `hex` payload of the check request, with target id and index fields. Kuluu: one log line with the same id and bytes |
| T0.4 | `remove` | none | Tap removed |

Pass: both sides show a 0x0DD with the same size and the same field layout (target id, target index, kind). Header bytes (sequence) may differ.
Fail on the reference side (no c2s record, or `install` errors about the encrypt hook): record the error text, leave T1 to T3 reference legs NOT READY, and comment on `kuluu-next-8nus`. Do not retry with other ids.
Fail on the Kuluu side (no log line): check `RUST_LOG`, and record. T1 to T3 reference captures still count.

### T1. Celestite registration pick, c2s 0x0C5, 25 min. Gap: Trust Ascension c2s 0x0C5. State READY (reference)

Fixtures: `trust-ascension-celestite-0x08f`, `-after-register`, `-points-0x08e`, `-equipment-0x08f-slots`, cleanups. Both characters start in the Mog House at level 99 (P0 step 6).

1. Apply G06a, G06b, G06c on both. Read the Status menu: Trust Ascension row enabled (reference). Kuluu stays dim (w54).
2. Reference tap: `install --direction c2s --ids 0x0C5 --payload`.
3. Type `!inject synthetic/trust-ascension-celestite-0x08f.bin` (reference). Wait 3 s.
4. Menu walk, reference (one key per call, crop after each). Reset keys first (`game_release_keys`).

| Key | Expected crop |
| --- | --- |
| `-` (menu key) | Main menu |
| `Down` until the row text reads Status, then `Enter` | Status page 1 |
| `Down` until the row text reads Trust Ascension (page 1, not page 2), `Enter` | `fe_main`: Alter Ego Points, Tank, Melee Fighter, ... Support |
| `Down` to Tank (a name check, not a count), `Enter` | `fe_equip`: slot rows, then six Celestite rows, owned rows green (w54 saw this) |
| `Right` or `Down` to the Celestite list, cursor on the first owned row (green), `Enter` | A slot pick prompt or the row marked as picked. Observe which |
| If a slot pick follows: `Up` or `Down` to slot 0, `Enter` | The registration is sent |

5. Right after the final `Enter`: `read --out /tmp/ak76c-t1-ref.json`. Expected: a c2s record id 0x0C5 with a payload carrying the category (Tank), slot and Celestite index. If the pick did not send (no record): w103 saw a second Enter outside the Mog House print refusal 70.DAT 178 and send no 0x0C5. Check the Mog House status by reading zone and `moghouse` from `sql` and take a crop of the refusal.
6. Type `!inject synthetic/trust-ascension-celestite-0x08f-after-register.bin`. Reopen the Celestite row. Capture owned rows, the equipped colour and help text (the registration echo).
7. Kuluu leg: open Status, record the Trust Ascension row (dim) and take one frame. No window exists (`f6s0.27.2.5.4`, `f6s0.27.70.4`). `grep 'map subpacket' <log> | grep -i 0x0c5` returns nothing, and that absence is the Kuluu observation.
8. Cleanup: `!inject synthetic/trust-ascension-equipment-0x08f-zero.bin`, `-points-0x08e-cleanup`, then G07a and G07b. Take the tap down: `remove`.

Expected: reference c2s 0x0C5 bytes recorded (the gap's goal). Unknown content: observe. NOT READY sub-step: if `fe_equip` shows no pickable green row after injection, the registration pick is not reachable and the step stays open; record the crop and the row text.

### T2. Vana'Bout hold removal, c2s 0x10D (V1.2 to V1.4), 25 min. State READY (reference), NOT READY (Kuluu)

Position: Southern San d'Oria after G01 and G02 (the Mog House exit). Fixtures: `roe-plaudits-0x110`, `roe-activelog-0x111-slots-43-62`, `-vanabout-removed-slot43`, `-empty`, `roe-plaudits-0x110-zero`. w103 paired the list, the detail and the hold prompt to an early release. This step adds the full hold, the c2s bytes and the rebuild.

1. Reference tap: `install --direction c2s --ids 0x10D --payload`.
2. Type `!inject synthetic/roe-plaudits-0x110.bin`, then `!inject synthetic/roe-activelog-0x111-slots-43-62.bin`.
3. Menu walk, reference, one key per call:

| Key | Expected crop |
| --- | --- |
| `-`, `Down` to Status, `Enter` | Status page 1 |
| Page to page 2 (try `Right` once; if the crop shows no page change, try `Down` past the last row) | Page 2 rows, one reads Quests |
| `Down` to Quests, `Enter` | `quest00`: Current, Completed, Records of Eminence block. Header Plaudits 789, Sparks 1234, Deeds 56 |
| `Down` to Vana'Bout (the row is dim before injection, enabled after), `Enter` | List: orb icons, cyan rows, bars 1/3 and 6/1000 |
| `Down` to the slot 43 row (text "1/3" bar), `Enter` | Detail: Special Reward 25 plaudits, Number Required 1/3, Rewards 1000 Spa. 5000 EXP |
| `Enter` on Remove, then Yes ("Remove objective?") | Hold prompt, cursor on No |
| `Up` to Yes | Cursor on Yes |
| Hold `Enter` (control `keys` with hold duration; try 1000 ms first, read the gauge percent in the crop, then hold for the full gauge, repeating with longer holds up to the control limit) | Gauge fills. Reference early release at 23 percent resets it (w103) |

4. After the full hold: `read --out /tmp/ak76c-t2-ref.json`. Expected: one c2s 0x10D with the slot number. Capture frames at about 25 percent, 75 percent and completion.
   If the control `keys` hold limit stops the gauge short of full, do not mark the step done. Record the limit, and use the Lua route in the reference-client skill (`lua` command SDL key events) as the second route before marking it blocked.
5. V1.3 rebuild: type `!inject synthetic/roe-activelog-0x111-vanabout-removed-slot43.bin`. Capture the list: slot 43 gone, the others stay.
6. V1.4 cleanup: `!inject synthetic/roe-activelog-0x111-empty.bin`, then `!inject synthetic/roe-plaudits-0x110-zero.bin`. Header zeros. `remove` the tap.
7. Kuluu leg: NOT READY. Quests prints "This command is not available yet." and opens no window (w54, w103). Record one frame and the log grep for 0x10D (none). Do not repeat the walk.

Reason for NOT READY on Kuluu: no Quests window exists, so no Vana'Bout row can send 0x10D. Owner of the missing feature: `kuluu-next-f6s0.21.4` family.

### T3. Scout and Sprint at allegiance 3, c2s 0x01A, 25 min. Gap: Ballista Scout/Sprint c2s 0x01A. State READY

Position: Jugner Forest. G04a then G04b on both. Fixtures: `ballista-0x0e6-mode2-petra0`, `-petra3`, `-mode3-rook`, `-mode3-no-rook`. Source facts: Sprint and Scout are client-side Conflict slash commands (`/sprint`, `/scout`), not server abilities (see the 20261203 sheet, section 5).

1. Reference tap: `install --direction c2s --ids 0x01A --payload`. 0x01A is the general action request. Many actions send it. Keep the character still, send no other action, and read after every command so the record belongs to one command.

| Step | Input | Capture | Expected |
| --- | --- | --- | --- |
| S0 | G03b, then `/sprint`, `/scout` (slash_line, reference then Kuluu) | Chat line, tap read, Kuluu grep `0x01A` | Reference: line 123 "You can only perform that action when participating in Conflict.", no 0x01A (w54 and November). Kuluu: no line; grep shows whether it sends 0x01A |
| S1 | G03a, then `/sprint`, `/scout` | Same | w54: no chat line on the reference. Now the tap shows whether a 0x01A leaves. Record action, target and param fields |
| S2 | `!inject synthetic/ballista-0x0e6-mode2-petra0.bin`, then `/sprint`, `/scout` | Same | Observe |
| S3 | `!inject synthetic/ballista-0x0e6-mode2-petra3.bin`, `/echo <petra>` (expect 3), then `/sprint`, `/scout` | Same | Prediction (unverified): Sprint refused with message 7389 text, Scout allowed |
| S4 | Inject `-petra0` again, `/sprint`, `/scout` | Same | Sprint available again (7390) |
| S5 | G03c for both characters | none | Restored |

For each command: `read --out /tmp/ak76c-t3-<step>-<cmd>-ref.json` then `read --clear` is not needed if `read` is called once per command (use `--clear` to empty the ring, which is the documented option).
Kuluu: `grep 'map subpacket' <log> | grep -i 0x01a` after each command. Kuluu already traces 0x01A without the new variable, so this leg is READY even if T0 failed on the Kuluu side.
w54 found Kuluu prints no line for either command in any state. A 0x01A in the Kuluu log would show whether it sends a request that the server silently drops.
If every step shows line 123 and no 0x01A: record that the Conflict predicate needs more than allegiance and PetraCount, and file one follow-up Bead (the predicate source, not a guest address in Kuluu code).

## 6. After the hold (P9)

1. All clients: `/shutdown`. `python3 scripts/synthetic_provider.py lock release`. Record "database restored to baseline; checksum verified".
2. `python3 scripts/lease.py release --all`.
3. Write the observation JSON. Comment on `kuluu-next-8nus` (T0 verdict), `kuluu-next-ak76`, and each owner Bead. Do not drop `needs` in the gap file: the coordinator does it after T0 passes.

## 7. Expected outputs summary

| Step | Expected reference output | Expected Kuluu output |
| --- | --- | --- |
| T0 | c2s 0x0DD record with `hex` | `map subpacket` line for 0x0DD |
| T1 | c2s 0x0C5 record after the pick | No window, no 0x0C5 |
| T2 | c2s 0x10D record after the full hold, list rebuild after `-removed-slot43` | No window, no 0x10D |
| T3 | c2s 0x01A records or none per state | 0x01A lines or none per state |

## 8. NOT READY list

| Part | Reason |
| --- | --- |
| T2 Kuluu leg | No Quests window ("This command is not available yet."). Record only |
| T1 Kuluu leg | No Trust Ascension window. Record absence only |
| Reference c2s tap itself | Unproven until T0 passes; the encrypt-hook build requirement may fail |
| Key sequences in T1 and T2 | Row positions are unobserved for the pick and the Quests page change. Row names are given, counts are not. The walk is READY only with a crop after each key |
| T2 hold gauge duration | Full gauge time is unknown; the control hold limit may stop it short. Fallback route named in T2 step 4 |
