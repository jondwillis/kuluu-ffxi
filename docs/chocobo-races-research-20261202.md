# National Chocobo Races: static reference research

## Sources

- Bead: `kuluu-next-f6s0.27.8`. Census gap 150: "National Chocobo Races: registration, Official Race and Private Race".
- Actor: `survey-e1c4-zz5`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no lease, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Recomp read: `generated/all/funcs_012.c` (event VM, opcode `0xBF` handler `0x100bbd80`).
- Event bytecode was decoded with a scratch disassembler. It uses the Kuluu width table with one correction: opcode `0xBF` subs `0x00` and `0x60` are 8 bytes (see Finding 9).
- DATs read from `build/game-installs/30261102_0`:

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 5890 | Event DAT, zone 70 Chocobo Circuit | `ROM4/0/75.DAT` | `8c131c30dedcb8983887c6a80f0b69d6d6b5b0b4a2df3ce48a65f9cf7307b6b4` |
| 6490 | Dialog DAT, zone 70 | `ROM4/1/15.DAT` | `36511a9400d2eef07c88f3c9eb27b031c2991d5096e5ce17566ec683e7990cd9` |

- Dialog search over every zone dialog DAT (file id 6420 + zone) for "private race".
- Prior Kuluu research reused, not repeated:
  - `docs/chocobo-racing-0x069-research-20261201.md`: s2c `0x069`, opcode `0xBF` table, event 210 race flow, `cr069-*` fixtures.
  - `docs/chocobet-research-20261202.md`: Chocobet clerks, s2c `0x073`/`0x074`, c2s `0x09B`.
  - `docs/chocobo-raising-research-20261202.md`: raising, chocobo names and stats wording.
- Server scripts and `npcs.yaml` in `vendor/` and the deployed trial image are actor-name and staging hints only. They are not behaviour authority.
- All statements below are static and unobserved. No reference frame supports them yet.

## Actors (zone 70, Chocobo Circuit)

| Actor | Hex | Name hint | Block | Events | Role |
| --- | --- | --- | --- | --- | --- |
| 17063941 | 0x01046005 | Alangriche | 1 | 420-429, 450 | San d'Oria branch desk, beginner and intermediate |
| 17063943 | 0x01046007 | Jazgeh | 3 | 451-461 | Bastok branch desk, same role |
| 17063945 | 0x01046009 | Rungaga | 5 | 462-472 | Windurst branch desk, same role |
| 17063942 | 0x01046006 | Lafaurelle | 2 | 473-481 | Veteran (Monster Race) service area |
| 17063944 | 0x01046008 | Zagied | 4 | 482-490 | Veteran service area |
| 17063946 | 0x0104600a | Chualulu | 6 | 491-499 | Veteran service area |
| 17063947 | 0x0104600b | (blank) | 7 | 427, 458, 469 | Race scene helper actor |

- Jazgeh and Rungaga use the same message ids and structure as Alangriche, offset by 31 and 42 event ids. Event 458 and 469 equal event 427.
- The branch welcome (8926) selects San d'Oria, Bastok or Windurst wording from param0.
- Event mapping for the San d'Oria desk: 420 enrolment, 421 redirect, 422 team change, 423 item hand-in, 424 registration, 425 prize delivery, 426 CRA Classic thanks, 427 race desk, 428 no races, 429 silent update, 450 position.

## Findings

### 1. Enrolment (event 420)

1. Messages 8926 (branch welcome), 8928 (requires item 2313 or a full-grown chocobo), 8929 and 8930 (join pitch, naming the two rival nations).
2. Query 8931: "Tell me more." / "Sign me up!" / "Not today."
3. "Tell me more." opens FAQ query 8934. Rows: why race, how to register, how to prepare, chocobucks, race kinds, racing teams, Quit, Return. Answers are 8935-8964. The FAQ loops until Quit or Return.
4. "Sign me up!" shows 8932 and ends with option 1 in Work_Zone[1]. "Not today." shows 8933 and ends with option 0.

### 2. Redirect, team change and item hand-in (events 421-423)

- Event 421: 8926 then 9377. The player must finish processing at the veteran service area.
- Event 422: team change. Messages 8965-8967 warn that Solo Victory Points are lost. Query 8968 Yes/No. Yes shows 8969 and ends with option 1. No shows 8970.
- Event 423: item hand-in result.
  - Messages 8971 and 8972.
  - The event loops bits 1-30 of param1. For each set bit it shows 8973 with the item and a description line (9024-9036 for item indexes 1-9 and 27-30).
  - Then 8974 or 8975 (item stored in the safe). Bits of param3 mark items the player already holds: 8976 or 8977.

### 3. Registration (event 424)

1. Message 9046.
2. Window opcode `0xB4` case 1 copies two pending strings (s2c `0x05D`) into work strings `0x103c` and `0x100e`. These hold chocobo names.
3. param0 selects the branch:
   - Already registered: 9047/9048, or 9052.
   - Confirm path: query 9049 Yes/No. Yes shows 9050 and ends with option 1. No shows 9051 and ends with option 0.
4. Chocobo names print through formatter `{01}{05}{84}`. Bead `kuluu-next-f6s0.27.7.1` covers formatter kinds `0x84`/`0x85` and opcode `0xC3`.

### 4. Prize delivery (events 425, 426)

- Event 425: held-prize delivery. Messages 9059, 9064, 9060 and 9065. The item parameter is a script constant (308).
- Event 426: CRA Classic thanks, messages 9061-9063.

### 5. Race desk (event 427; 458 and 469 mirror it)

Opening:

1. The event sends an update with option 246 (SENDTAG). The s2c `0x05C` reply rewrites the parameters.
2. Reply param0 is a packed status word:

| Bits | Meaning (from use) |
| --- | --- |
| 0-15 | Chocobuck balance |
| 16-18 | Nation branch |
| 19-23 | Official stages cleared (0-8) |
| 24 | Flag (use unknown) |
| 25 | Chocobo registered |
| 29 | Flag (use unknown) |
| 30 | Race pending |

3. Reply param1 is the 30-bit held-item mask. param2 bits 0-3 hold jockey orders, bits 4-9 the equipped item, bit 10 a debug flag. param5 is a stage value; at 64 or more the free-run fee becomes 100000.
4. Greeting 8978. If a race is pending, the event sends option 14 and resumes race preparations.

Main query 8979 (variant 8980). Rows:

| Row | Text | Gate |
| --- | --- | --- |
| header | "(You have N chocobucks.)" | param3 |
| 1 | Chocobo registration / confirmation | wording from registered bit |
| 2 | Item confirmation | none |
| 3 | Free run (N gil) | fee in param1 |
| 4 | Official race (N chocobucks) | fee in param2 |
| 5 | Re-run | hidden until a stage is cleared |
| 6 | Rule confirmation | none |
| 7 | Nothing | none |

- A local hide mask removes rows that do not apply.
- Row 1, unregistered: 8982 and 8983 (bring one of two named items first).
- Row 1, registered: chocobo card. Option 6 returns the stats. The card is 9013 (name, owner, affiliation, gender), 9016 (four stat ranks in 8 grades from the top 3 bits of each byte) and 9017 (weather likes, dislikes, abilities).
- Row 2: query 8984 lists the 30 held items and shows their descriptions.
- Row 3: needs registration, else 8981. Option 16 carries the fee in bits 8-31. A failed reply shows 9039 (not enough gil). Success opens race preparations.
- Row 4: needs registration. Fee above balance shows 9038. At 8 cleared stages no next race exists. Otherwise preparations open for stage cleared+1.
- Row 5: 8985 and 8986, then query 8987. Rows: Novice Race I, II, III, Challenge Race I, International Race I, II, Challenge Race II, CRA Classic, Quit, Return. Uncleared races are hidden. The fee shows as 9011, or 9038 when the balance is short.
- Row 6: the enrolment FAQ.

Race preparations query 8988 (variant 8989):

| Row | Behaviour |
| --- | --- |
| Race overview | 8990 or 8994, separator 8991, then the race card |
| Visit the paddock | Query 9012: Entry No. 1-8, Quit, Return |
| Jockey orders | Query 9018: Sprint, Keep pace, Final spurt |
| Equipment | Query 9023: Nothing plus the 30 items |
| Start race | See section 6 |
| Quit / Return | Leave or go back |

- Race card text. Free run uses 8992 and 8993. Official races use 8995-9010:

| Race | Field | Needed place |
| --- | --- | --- |
| Novice Race I | 4 | 3rd |
| Novice Race II | 6 | 3rd |
| Novice Race III | 8 | 3rd |
| Challenge Race I | 2 | 1st |
| International Race I | 8 | 3rd |
| International Race II | 8 | 3rd |
| Challenge Race II | 3 | 1st |
| CRA Classic | 8 | 1st |

- Paddock: option 7 or 8, entry in bits 16-23, race in bits 24-31. The reply holds the entrant stats. Card 9014 or 9015 (with orders), then 9016 and 9017.
- Orders: explanation 9019-9021, confirm 9022, then option 4 with the order in bits 16-31.
- Equipment: confirm 9022, then option 3 with the item in bits 16-31.

### 6. Start, wait and skip

1. The event sends option 258 (free run) or 514 with the race id in bits 16-31 (official race).
2. A nonzero reply param7 is an error:

| param7 | Message |
| --- | --- |
| -1 | 9053 (come back later) |
| -2 | 9039 (not enough gil) |
| -3 | 9054 (other chocobos still resting) |
| -7 | 9038 (not enough chocobucks) |

3. Otherwise 9055, "One moment please...". The event sets param7 to -4 and polls with option 5, up to 31 times, until -5 or -6. This is the same loop as event 210.
4. -4 after the last poll, or -6: 9053.
5. -5: the event keeps param4 as the result word and param5/param6 as race values. It then asks query 9447, "Skip the racing scene?": "Yes, please." / "No. I've got front-row seats!"
   - Yes: 9448, "You have placed {nth}!", from bits 0-3 of the result word.
   - No: the race scene plays through the helper actor (block 7) and the 0x069 race task. Scene data comes from opcode `0xBF` reads.
6. A debug option (9087) appears only when the param2 debug bit is set. It is not baseline.

### 7. Results

1. The event sends option 11. The reply holds the earnings and prize values.
2. No earnings: 9042 (consolation).
3. Otherwise opcode `0xBF` sub `0x60` reads ResultParam. Place 1st shows 9040, "Congratulations[ on your victory]". 9041 reports "You have earned N chocobucks".
4. A stage 8 (CRA Classic) victory shows 9043 and 9044, sends option 12, then shows 9045.
5. A farewell subroutine closes the desk.

### 8. Strategy input

- Jockey orders and equipment are chosen before the race only.
- No in-race whip or strategy input was found in the event code. During the race the player can only skip or watch.

### 9. Opcode 0xBF width (Kuluu defect)

- Handler `0x100bbd80` dispatches the sub byte through jump table `0x100bbf08`.
- Subs `0x20` and `0x40` leave through `0x100bbeb4` and advance 10 bytes.
- Subs `0x00` and `0x60` leave through `0x100bbefa` and advance 8 bytes.
- This matches the size column in `docs/chocobo-racing-0x069-research-20261201.md`.
- With a fixed width of 10, decoding desynchronises at every sub `0x60` read in event 427 (code offsets `0x0e68`, `0x22cd`, `0x2300`, `0x2333`). With width 8 the trace decodes cleanly.

### 10. Other events

- Event 428: 8926 then 8927, "no races scheduled".
- Event 429: one update (SENDTAG) and END, no text.
- Event 450: opcodes `0x33` and `0x37` with constants -6123, -69317, -4000 and 1000. Likely a position or warp. No text.
- Block 0 event 406: teleport lines 9509 and 9510.
- Block 0 events 249-258: "Use the device?" (9508) with an update.
- Block 0 event 355: closes the odds board and racecard (`B4 10`, `B4 12`).

### 11. Veteran service area (Lafaurelle 473-481)

- Messages 9371-9376, FAQ 9378-9413, item text 9433-9445.
- Registration (477) and race desk (479) repeat the branch desk menus.
- 9401 says free runs are not offered there.
- 9248 says its races are "almost identical to the official and private races held at the other racetracks".

### 12. "Private Race"

- The phrase "private race" appears only in the line above. It appears in zones 70, 230-232, 234-236, 238, 240 and 241 (dialog ids 9248, 12670, 16538, 10548, 14820, 11590, 12035, 14257, 14972, 12532).
- No menu row or event in zone 70 is named "Private Race".
- The branch desk offers "Free run (N gil)" beside "Official race (N chocobucks)". Free run is the likely counterpart of a private race. This is an inference.

### Packets and contracts (interoperability)

| Direction | Id | Role | Source |
| --- | --- | --- | --- |
| c2s | `0x05B` | Event update; option in Work_Zone[1] (values above) | event bytecode |
| s2c | `0x05C` | Update reply; rewrites param0-7 | event bytecode |
| s2c | `0x05D` | Pending strings for chocobo names | `B4 01` use |
| s2c | `0x069` | Race, chocobo, section and result data | 0x069 doc |
| s2c | `0x073`, `0x074` | Odds board and racecard (Chocobet) | Chocobet doc |
| c2s | `0x09B` | Odds request (Chocobet) | Chocobet doc |

The option numbers and param bit fields above are an event-script contract between the server and the DAT. They are not client code.

## Kuluu state

- No race-specific plugin. The desk events run on the generic event path (`ffxi-event`) with the baseline event dialog.
- SENDTAG and the `0x05C` parameter rewrite are implemented (`ffxi-event/src/vm.rs`).
- `B4` case 1 pending-string copy is implemented (`apply_pending_str`).
- The `ffxi-event/src/opcode_meta.rs` width table gives `0xBF` a fixed size of 10. `sub_size` has no `0xBF` arm. The VM has no `0xBF` data source. Classification: `needs-fix`.
- Formatter kinds `0x84`/`0x85` and opcode `0xC3`: open in `kuluu-next-f6s0.27.7.1`.
- No s2c `0x069` decode. s2c `0x073`/`0x074` render work is open in `kuluu-next-f6s0.27.45` and `kuluu-next-f6s0.27.46`.

## Staging

- xi-trial with own leased characters: not sufficient. The trial image has no scripts for these desks, so Talk gives no race menus.
- xi-survey lock server (`server:lock`, bundle `kuluu-next-9mxi`): use this. The existing overlay `scripts/synthetic-provider/fixtures/alangriche-talk-420-429-450/` cycles events 420-429 and 450 with zero params.
- Zero params reach only the unregistered paths. Realistic desk menus need scripted update replies. See Bead M3.
- Stand position near Alangriche: (-499.454, 0, -371.542), rotation 64.
- Race scene: needs the existing `cr069-*` fixtures plus the event 210 update fixture in `scripts/synthetic-provider/registry.json`.

## Paired-trial recipe

1. Lease `server:lock` and one lock-server account. Load bundle `kuluu-next-9mxi` with the M3 overlay.
2. Launch the reference in the launcher baseline profile. Verify effective settings. Record host, game hash, pin and settings.
3. Stand at Alangriche. Talk once per scripted event: 420, 422, 423, 424, 427, 428.
4. For event 427, step through each main row, the preparations rows, paddock, orders, equipment and start.
5. Drive the start reply to -5, answer "Yes, please." and capture 9448. Repeat with "No." for the race scene and results.
6. Drive error replies -1, -2, -3, -7 and the timeout path.
7. Capture a frame at each query and message. Record the c2s `0x05B` options in the packet log.
8. Repeat in Kuluu with `scripts/run-client.py`, Minimum graphics, 30 FPS. Use `--graphics-profile saved` for the race scene.
9. Compare rows, order, wording, hidden rows and option values. Release the leases.

## Proposed rows

Family: activities. All rows are unscored until a paired trial.

| Scenario | Suggested status | Reason class |
| --- | --- | --- |
| Enrolment event 420: welcome, query 8931, FAQ 8934 | open | - |
| Team change event 422 | open | - |
| Item hand-in event 423 | open | - |
| Registration event 424 with chocobo names | open (depends on `.27.7.1`) | - |
| Race desk main query 8979 with hide mask and fees | open | - |
| Chocobo card 9013/9016/9017 | open | - |
| Item confirmation 8984 | open | - |
| Free run preparations and fee errors | open | - |
| Official race card 8995-9010 | open | - |
| Paddock 9012 and entrant card | open | - |
| Jockey orders 9018-9022 | open | - |
| Equipment 9023 | open | - |
| Confirmation wait 9055 and errors 9038/9039/9053/9054 | open | - |
| Skip scene 9447 and place 9448 | open | - |
| Race scene from the desk | open (blocked on M2 and fixtures) | - |
| Results 9040-9045 via `0xBF` sub `0x60` | different | `needs-fix` |
| Re-run query 8987 | open | - |
| No races event 428 | open | - |
| Prize delivery 425/426 | open | - |
| Veteran desk events 473-481 | open | - |
| "Private Race" surface | open | `undecided` |

## Proposed mechanism Beads

### M1. Event VM: correct opcode 0xBF sub widths

- Design:
  - Owner: `ffxi-event` opcode metadata (`sub_size`).
  - Contract: subs `0x00` and `0x60` advance 8 bytes; `0x20` and `0x40` advance 10; other subs do not advance.
  - Ordering: none beyond the VM step.
  - Cleanup and profile: none; baseline behaviour.
- Acceptance:
  - Unit tests for each sub width.
  - Event 427 in zone 70 decodes with no invalid opcode after offset `0x22cd`.
  - Existing event tests pass.

### M2. Race data plugin: s2c 0x069 decode and 0xBF reads

- Design:
  - Owner: new `ChocoboRaceDataPlugin` in the activities group. Reuse `DialogUiPlugin` and `BaselineEventDialogPlugin`.
  - Contracts: a race-data resource with RaceParam, ChocoboParam, SectionParam and ResultParam. The VM reads it through an adapter trait for `0xBF`. Unready data reads as 0.
  - Ordering: packet decode before the event VM step in the same frame.
  - Cleanup: clear on zone change, disconnect and event end of the race task.
  - Profile: baseline.
- Acceptance:
  - Decode tests against the `cr069-*` fixtures.
  - `0xBF` reads return the fixture values.
  - Composition check: omitting the plugin leaves reads at 0 and other events unchanged.

### M3. Lock fixture: scripted race desk update replies

- Design:
  - Owner: `scripts/synthetic-provider` overlay for Alangriche, under bundle `kuluu-next-9mxi`.
  - Contract: scripted `0x05C` replies for options 246, 6, 7/8, 3, 4, 16, 258/514, 5 (-5, -6, timeout), 11 and 12.
  - Cleanup: overlay removal restores the deployed scripts.
  - Profile: harness only.
- Acceptance:
  - A reference Talk reaches every row in section 5 and each error message in section 6.
  - The overlay manifest records its SHA-256.

Related open Beads: `kuluu-next-f6s0.27.7.1`, `kuluu-next-f6s0.27.45`, `kuluu-next-f6s0.27.46`, `kuluu-next-f6s0.27.8.1`.

## Open questions

1. Is "Private Race" in the census the Free run row, or a feature absent from this build? Needs a human preference or a retail source.
2. What do param0 bits 24 and 29 control? The event tests them, but their text effect is unclear.
3. Which item ids map to the 30 item bits? The descriptions are 9024-9036 and 9433-9445; the full map needs the item DAT.
4. Does event 450 move the player or the camera?
5. Does the server send `0x069` before the option 5 reply of -5 for desk races, as for event 210?
6. Do veteran desks (479, 488, 497) differ from 427 beyond the free-run row?
