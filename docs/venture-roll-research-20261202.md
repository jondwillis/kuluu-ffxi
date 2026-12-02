# Venture Roll: static reference research

## Sources

- Bead: `kuluu-next-f6s0.27.13`. Census gap 385: "Venture Roll: read the rules and join or leave a table with its area-specific entry fee".
- Sibling gap 386 ("double up, hold fast, bust and collect the table payout") shares the same event. This record covers both flows.
- Actor: `survey-e1c4-zz6`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no lease, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Recomp read: `generated/all/funcs_011.c` (s2c `0x05C`/`0x05D` handlers), `funcs_012.c` (event VM dispatch, `0xB4`, scheduler loader).
- Event bytecode was decoded with a scratch disassembler that uses the Kuluu width table (`ffxi-event/src/opcode_meta.rs`). All Venture Roll blocks decode with no invalid opcode.
- Official web authority: Square Enix PlayOnline update notes, 2007-03-08 (`https://www.playonline.com/pcd/update/ff11eu/20070308tgD5b1/detail.html`).
  - It lists Game Tables in Nashmau, Southern San d'Oria, Northern San d'Oria, Port Bastok, Windurst Waters, Windurst Woods, Upper Jeuno, Lower Jeuno and Port Jeuno.
  - Quote: "Two to four people can play Venture Roll, with the winner walking away with the combined participation fee."
  - Quote: "The participation fee varies from 300 gil to 10,000 gil, depending on the area."
- No community wiki was used as evidence.
- DATs read from `build/game-installs/30261102_0`:

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 6065 | Event DAT, zone 245 Lower Jeuno | `ROM/21/54.DAT` | `94a10cf70dffa1de440dfe728ed7d327520842626bd0643bd18908c0ce3b3956` |
| 6665 | Dialog DAT, zone 245 | `ROM/25/54.DAT` | `ed04190977b5eb3a266dbf5ab4f257491ea15e5c05c198840f586420b973375b` |
| 56745 | Dice scheduler DAT (56685 + 60) | `ROM/184/31.DAT` | `30cfa15254bc12bc892d671931483107398e323735358962b12270a4d1e11d7b` |
| 30905 | Win fanfare scheduler DAT (30704 + 201) | `ROM/62/111.DAT` | `d5788937158b6ddc07708d5083fd94fd75786c9531bc0736fa1e7e2eec507ccf` |
| 5873 | Event DAT, zone 53 Nashmau | `ROM4/0/58.DAT` | `a42432acc8cdb1c34e36a3d749dacc365396114c5c9210696bc6290af5e69909` |
| — | Event DAT, zone 230 | `ROM/21/39.DAT` | `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81` |
| — | Event DAT, zone 231 | `ROM/21/40.DAT` | `447ec72a2546987028f19aa9efb89a576ee65809c32854a620154ae4bdabfea5` |
| — | Event DAT, zone 236 | `ROM/21/45.DAT` | `c0e6dbad530f4645e2a35d92930ada37721c052caef47d65c426515a037adea8` |
| — | Event DAT, zone 238 | `ROM/21/47.DAT` | `29d756320228d7a322fca5d1f44a0becf41443c3956e9137f8b4afaf1f56d4eb` |
| — | Event DAT, zone 241 | `ROM/21/50.DAT` | `3b2a51c0cb803f5a02efb36c1a239b4ae7e8428b831e3911c29d13dbf8d7c46c` |
| — | Event DAT, zone 244 | `ROM/21/53.DAT` | `9e3833c60c415610183e1ee6a8984d224591af33fed5c344cd4de5fde07880aa` |
| — | Event DAT, zone 246 | `ROM/21/55.DAT` | `3d63c9ce05920ad6c532c87543236fb66110429eae7d1f217d9c01fd21ae2a5e` |

- Prior Kuluu work reused, not repeated:
  - Overlay fixture `venture-roll-game-table-talk-10073-10075` (`scripts/synthetic-provider/fixtures/venture-roll-game-table-talk-10073-10075/Game_Table.lua`). Its presets are blind probes, not the decoded layout below.
  - Earlier Bead comments by `survey-485f-*` and `survey-e1c4-wl` (commit `70b415f8`). Hold plan `artifacts/survey-485f/h30/hold-plan.md`, spec `artifacts/survey-485f/h37/spec.md`.
  - Operand and `SENDTAG` conventions: `docs/chocobet-research-20261202.md`.

## Surface

### Tables

Every table runs the same 4592-byte event. Only the `REQSET` tag byte differs per zone. Every block has 53 references.

| Zone | Event DAT | Block | Actor | Event id | Dialog base | Gil message ids |
| --- | --- | --- | --- | --- | --- | --- |
| 53 Nashmau | `ROM4/0/58.DAT` | 98 | 16994428 | 307 | 11374 | 6397 / 6400 |
| 230 Southern San d'Oria | `ROM/21/39.DAT` | 255 | 17719608 | 873 | 13281 | 6441 / 6444 |
| 231 Northern San d'Oria | `ROM/21/40.DAT` | 211 | 17723656 | 833 | 17149 | 6605 / 6608 |
| 236 Port Bastok | `ROM/21/45.DAT` | 127, 128 | 17744041, 17744042 | 374, 375 | 12646 | 6397 / 6400 |
| 238 Windurst Waters | `ROM/21/47.DAT` | 225 | 17752341 | 970 | 14868 | 6556 / 6559 |
| 241 Windurst Woods | `ROM/21/50.DAT` | 228 | 17764597 | 788 | 13143 | 6556 / 6559 |
| 244 Upper Jeuno | `ROM/21/53.DAT` | 163 | 17776824 | 10110 | 11765 | 6556 / 6559 |
| 245 Lower Jeuno | `ROM/21/54.DAT` | 155, 156, 157 | 17780925-17780927 | 10073-10075 | 9606 | 6397 / 6400 |
| 246 Port Jeuno | `ROM/21/55.DAT` | 76 | 17784963 | 318 | 8134 | 6397 / 6400 |

- The census lists only Lower Jeuno. The other 8 zones are the same feature on other actors.
- The fee is not in the bytecode. It is event parameter p2. The server sets the per-zone fee.

### Dialog, zone 245 (fid 6665)

Code notation: `{pN}` is control `0x0A N` (event parameter N). `{sN}` is control `0x1C N` (string slot N). `{08}` is control `0x08` (player name).

| Id | Role | Text (abridged where long) |
| --- | --- | --- |
| 9606 | Talk header | "You see a single, ivory venture roll die on the table. / There are currently {p0}/{p1} other players wishing to participate." |
| 9607 | Main menu | "What would you like to do? Join table ({p2} gil). / Leave. / Read manual." |
| 9608 | Waiting | "There are currently {p0}/{p8} players at the table. Please wait a moment until the remaining participants have arrived. (You may still leave the table at any time.)" |
| 9609 | Fee paid | "You place {p6} gil in the pot." No event references it. |
| 9610 | Start | "The final participant has arrived. / Your group is allowed {p8} [minute/minutes] at the table." |
| 9611 | Primary roll | "{s0}'s primary roll is {p0}!" |
| 9612 | Turn menu | "Double up? (Currently: {p0}) Yes. / No." |
| 9613 | Double up | "{08} doubles up... / Your venture roll total is now {p0}!" |
| 9614 | Bust | "{08} doubles up... / BUST!!!" |
| 9615 | Hold | "{s0} holds fast." |
| 9616 | Phase end | "Double up complete." |
| 9617 | Results header | "Results..." |
| 9618 | Final total | "{s0}'s final total is {p0}!" |
| 9619 | Seat bust | "{s0} has gone BUST!" |
| 9620 | Draw | "The game has ended in a draw!" |
| 9621 | Winner | "The winner is {s0}!" |
| 9622 | Abort | "Someone has dropped the die down the drain! You can no longer continue playing." |
| 9623 | Full | "The final place at the table has already been taken." |
| 9624 | No gil | "You do not have enough gil." No event references it. |
| 9625 | Abort | "Someone has dropped the die!" |
| 9626 | Manual menu | "Read which chapter? 1. The Heart of Venture Roll. 2. Rules of the Roll. 3. Putting the Book Down." |
| 9627-9631 | Chapter 1 | Goal near 11 with corsair-style dice; double up within {p8} Earth minutes; hold fast; over 11 loses; closest to 11 wins the pot. |
| 9632-9634 | Chapter 2 | Six-sided die; a tie for closest is a draw and fees are repaid in full; no refund after start except a draw. |
| 6397 | Gil gain | "Obtained {p0} gil." |
| 6400 | Gil refusal | "You do not have enough gil." |

- 9609 and 9624 are not event text here. The server probably sends them as zone messages. The packet is unverified.

### Client resources

| Resource | Use | Evidence |
| --- | --- | --- |
| Dice schedulers `m<face><total>` in DAT 56745 | Own roll animation on the local player. Face 1-6, total 01-11. `m<face>12` for faces 2-6 is the bust animation. | 223 chunks; type-7 schedulers m101-m112, m202-m212, m303-m312, m404-m412, m505-m512, m606-m612. |
| Scheduler `qstc` in DAT 30905 | Win fanfare on the event entity when the local player wins. | Type-7 chunk list of `ROM/62/111.DAT`. |
| Message window, menus | Standard event dialog and query menus. | Opcodes `0x48`, `0x24`. |
| Timer window "menu    eventtim" | Not opened by this event. `0xB4 0C` only reads it. | `0xB4` subcases below. |

- No dedicated Venture Roll menu, HUD or sound effect exists in the event. Sound comes only from the schedulers, if any.
- `m112` exists but no reachable path selects it (face 1 cannot bust).

## Contracts

### Operand conventions

| Contract | Detail | Address |
| --- | --- | --- |
| Operand `0x8000\|i` | Reference table entry i. | — |
| Operand below `0x0800` | WorkLocal `L[i]`. Int and string accessors share one u32 table, so a 16-byte string at `L10` fills `L10..L13`. | table at `[esi+0x260]`; readers `0x100af4c0`, `0x100af970` |
| Operand `0x1000+z` | Work_Zone. `Z0` query selection, `Z1` option and end value, `Z2..Z9` = p0..p7. | `0x104899a8`; p0 at `0x104899b0` |
| Operand `0x1700+` | Parameter extension; `pX8` is shown as `{p8}`. | — |
| `0x02 IF` | Jumps to the target when the condition fails. | — |
| `0x43 00` / `0x43 01` | `SENDTAG`: send c2s `0x05B` with option `Z1`; then wait for s2c `0x05C`. | — |
| `0x42` / `0x2E` | Disarm / arm cancel. An armed Esc ends with `0x40000000`. | `0x2E` stub `0x100b55d0` |
| `0x40` / `0x41` / `0x3E` | `SETBITWORK lo hi dst src`, `GETBITWORK lo hi src dst`, `BITTEST src bit target`. | `0x100b61e0`, `0x100b6250`, `0x100b0250` |
| `0x27 REQSET` | Request on actor `0xFFFFF009`-class selector, priority `0x7F`, per-zone tag. | `0x100b3930` |
| `0xBB` / `0xBC` | Scheduler play with base 56685, then wait. | `0x100b44f0` (push `0xdd6d`); loader `0x100b4390` |
| `0x45` | Scheduler play with base 30704 and the dat-id remap helper. | `0x100b44c0` (push `0x77f0`); helper `0x100b4350` applied at `0x100b4478` |
| Scheduler operand layout | +1 file work, +3 actor 1 u32, +7 actor 2 u32, +0xB fourcc, +0xF duration. | `0x100b4390` |

### `0xB4` subcases used

| Sub | Effect | Address |
| --- | --- | --- |
| `0x01` | Work string at +2 ← message-string table entry (index at +4, clamped to 0..3). | `0x100b0ab0` |
| `0x04` | Copies the work string at +2 into string slot (index at +4) in both string tables. Messages show it as `{sN}`. | `0x100b0b16`; tables `0x10489eb8`, `0x10489468` |
| `0x0A` | Opens "menu    eventtim" with a seconds value. Not used here. | `0x100b0dfc`; string `0x1035e294`; opener `0x1012d900` |
| `0x0B` | Closes that menu. Not used here. | `0x100b0e40` |
| `0x0C` | Writes remaining timer seconds to the operand, or 0 when the menu is closed. | `0x100b0e65`; reads `[0x10579338]+0x18` |
| `0x08`, `0x09` | Another menu, string `0x1035e2a8`. Not used here. | — |

Handler `0x100b0a00`, jump table `0x100b1090`. VM dispatch table `0x100bc960`.

### Packets

| Packet | Role in Venture Roll | Address |
| --- | --- | --- |
| s2c `0x032`/`0x033`/`0x034` | Event start. p0-p3 at start: p0 players waiting, p1 table size, p2 fee, p3 time limit in seconds. | `0x100a0200`, `0x100a03c0`, `0x100a02d0` |
| c2s `0x05B` | Each poll and each turn answer. Option `Z1`: 0 poll/join; bits 0-3 = turn choice (0 double up, 1 hold fast). | — |
| s2c `0x05C` | Copies 8 u32 from packet+4 into p0-p7. Carries every game state below. | `0x100a00f0` |
| s2c `0x05D` | Copies four 16-byte strings from packet+0x28 into both string tables, stride `0x100`. Carries the four seat names. | `0x100a0110` |
| s2c zone message | Probably 9609 (fee placed) and 9624 (no gil). Unverified. | — |

Handlers are registered near `0x10094560`/`0x1009456c`.

### `0x05C` parameter layout (decoded from bytecode)

| Field | Meaning | Phase |
| --- | --- | --- |
| p1 bits 0-7 | Phase: 0 join, 1 waiting, 2 own turn, 3 waiting for others, 4 results, other = abort | all |
| p7 | Error: 0 none, 1 die lost (9622), 2/3 silent, 4 table full (9623), 5 no gil (6400) | all |
| p0 bits 0-3 | Players present | 1 |
| p0 bits 4-7 | Table capacity (`L26`, shown as `{p8}` in 9608) | 0 |
| p0 bits 20-23 | Time limit in minutes (`{p8}` in 9610) | 0, 1 |
| p0 bits 0-15 | Primary roll per seat, 4 bits each | primary roll |
| p0 bits 16-19 | Own primary total | primary roll |
| p0 bits 0-3 / 4-7 | Turn reply: die face / new total (0 = bust) | 2 |
| p2 bits 24-27 | Seats finished mask | 3, 4 |
| p0 bits 0-15 | Final total per seat, 4 bits each (0 = bust) | 4 |
| p0 bits 16-19 | Winner seat; 10 = draw | 4 |
| p0 bit 20 | Local player won | 4 |
| p6 | Pot in gil | 4 |

## Flow (zone 245, block 155)

Offsets are event-code offsets. The entry is offset `0x0001`.

| Step | Behaviour | Offset |
| --- | --- | --- |
| Init | `L0`, `L2`, `Z1`, `L27`, `L4`, `L28` ← 0. | `0x0001`-`0x0016` |
| Talk | Message 9606, then wait for a key. | `0x001b` |
| Menu | Query 9607, default 0. Join calls the game; Leave ends; Read manual opens 9626. Other values repeat the menu. | `0x001f` |
| Manual | Chapter 1 sets `pX8` = p3 / 3600 and shows 9627-9631. Chapter 2 shows 9632-9634. Chapter 3 returns. | `0x0075`, `0x007a` |
| End | `EXECEND` with `Z1`. | `0x00c3` |
| Game loop | Zero p0-p7, then loop on `L4` until `L2` is set. Subroutine sets `L4` ← p1 bits 0-7 after each reply. | `0x00c5`, `0x0642` |
| Phase 0 | Disarm cancel; `SENDTAG` 0/1. Error check. Store capacity. If phase 2 follows: `pX8` ← minutes, 9610, wait 1 s, primary roll. | `0x00f8` |
| Phase 1 | Arm cancel. When the count changes, show 9608. Disarm; poll; error check. Start as phase 0, else arm and wait 3 s. | `0x0142` |
| Primary roll | `0xB4 01` loads seat names into `L10`, `L14`, `L18`, `L22`. Play the own dice animation. For each named seat: `0xB4 04` slot 0, then 9611. `REQSET` tag `0x5f`. | `0x059b` |
| Phase 2 | Query 9612 (p0 = own total). `0xB4 0C` → `L12`. If `L0` = 0, force choice 1. Choice → `Z1` bits 0-3. `SENDTAG`. Error check. On Yes: animation `m<face><total>`, then 9613, or `m<face>12` and 9614. | `0x01aa` |
| Phase 3 | Poll; error check. Each newly finished seat (mask vs `L28`) gets `0xB4 04` and 9615. Wait 3 s. | `0x0325` |
| Phase 4 | `REQSET` tag `0x60`. 9616, 9617. Per seat: 9619 or 9618. Draw → 9620. Else, if own win: `qstc` on `0x7FFFFFF8`. Then 9621. On own win: p0 ← p6, 6397 with no key wait. `L2` ← 1. | `0x0346` |
| Abort | Phase above 4: `L2` ← 1, `REQSET`, 9625. | `0x0589` |
| Error | `REQSET`, then by p7: 9622, silent, 9623 or 6400. `L2` ← 1. | `0x11a5` |
| Dice | `0xBB` file 60 → DAT 56745, actors `0x7FFFFFF0` (local player), fourcc `m<L29><L30 two digits>`, then `0xBC`. | `0x064c` |

REQSET tag bytes in zone 245: `0x60` at `0x034e`, `0x058c`, `0x11a5`; `0x5f` at `0x063a`. Zone 230 uses `0x8d` and `0x8c`.

### Possible reference defect

`0xB4 0C` writes the timer value (0, because no timer is open) into `L12`. `L12` lies inside seat 0's name (`L10..L13`). After the first turn query, seat 0's name could print cut to 8 bytes in 9615, 9618, 9619 and 9621. This is a defect in the original game logic, not a translation defect. A live trial must confirm it.

## Kuluu today

`grep` for `10073`, `Venture` and `Game_Table` finds no hit in Kuluu client crates. Hits exist only in `scripts/synthetic-provider/` and `docs/`. The generic parts:

| Part | State | Location |
| --- | --- | --- |
| `IF`, `SET`, bit ops, `CALL`/`RET`, `MSGNN`, `QUERY`/`QUERYWAIT` | Implemented. | `ffxi-event/src/vm.rs` |
| `SENDTAG` and `0x05C` | Implemented. | `ffxi-event/src/vm.rs` (~2183) |
| Cancel arm/disarm | Implemented. Disarmed `BackCancel` is ignored. | `vm.rs` (~3277), `kuluu-session/src/event_dialog.rs` |
| s2c `0x05D` decode | Implemented; lands in the VM through `apply_pending_str`. | `kuluu-session/src/session/mod.rs` (~6682) |
| `0xB4 01` | Implemented. | `vm.rs` (~3225) |
| `0xB4 04` | Advances by width only. String slots are not set. | `ffxi-event/src/opcode_meta.rs` (~1525) |
| `0xB4 0A`/`0B`/`0C` | `0C` advances by width only; no timer window. | `opcode_meta.rs` (~1525) |
| `{sN}` in event text | Cleared to empty by `clear_event_chocobo_names`. Seat names would print empty. | `event_dialog.rs` (~2348) |
| `{08}` player name | Substituted. | `ffxi-dat/src/dmsg.rs`, `event_dialog.rs` |
| `0xBB`/`0x45` scheduler cues | Implemented as cues; base 56685 for `0xBB`. Playback of `mXYY`/`qstc` is not verified. | `vm.rs` (~2615-2650), `ffxi-event/src/cue.rs` |

These are leads, not reference evidence.

## Mechanisms

| Id | Mechanism | Proposed Kuluu owner | Contracts | Ordering | Cleanup | Acceptance check |
| --- | --- | --- | --- | --- | --- | --- |
| M1 | Event string slots: `0xB4 04` sets slot N; `0x05D` fills slots 0-3; `{sN}` renders the slot. | `ffxi-event` VM plus `BaselineEventDialogPlugin` text substitution | `0xB4` sub 4; s2c `0x05D` | `0x05D` lands before the next VM step; slot text resolves at message display | Clear slots at event end | Unit test: `0x05D` names then `0xB4 04` then 9611 prints the name. Paired row "primary roll names". |
| M2 | Poll loop with cancel policy: `SENDTAG` repeat, arm only while waiting, Esc ends with `0x40000000`. | Existing VM and event dialog; no boundary change | c2s `0x05B`, s2c `0x05C` | Reply lands before the step after `0x43 01` | No pending tag after cancel | Paired row "waiting and Esc leave"; packet order check. |
| M3 | Dice animation: `0xBB` scheduler `m<face><total>` from DAT 56745 on the local player; `0xBC` waits. | Event scheduler cue plugin | `0xBB`/`0xBC`, DAT 56745 | Message after animation end | Stop scheduler on event cancel or zone | Paired row "double up animation", timing capture. |
| M4 | Win fanfare: `0x45` scheduler `qstc` (DAT 30905) on the event entity. | Event scheduler cue plugin | `0x45`, remap helper, DAT 30905 | Before 9621 | Same as M3 | Paired row "winner fanfare". |
| M5 | Event timer: `0xB4 0A` opens "eventtim", `0B` closes, `0C` reads remaining or 0. | New `EventTimerPlugin` (generic, other events use it) | `0xB4` subs 10-12 | `0C` reads current frame value | Close on event end | Unit test `0C` returns 0 when closed. Here only the 0 value matters. |
| M6 | Staging provider: scripted Venture Roll server state for trials. | `scripts/synthetic-provider` overlay | Layout above | Server replies per `0x05B` | Restore fixture | Overlay drives every phase in the recipe. |

- Plugin boundary: no dedicated `VentureRollPlugin` is needed. All behaviour is generic event VM, dialog text and scheduler playback.
- The server owns fees, seats, rolls and payout. Kuluu has no Venture Roll state.
- Profile selection: M1-M5 belong to the baseline profile.

## Proposed scorecard rows

Family `npc`, scenario names:

| Scenario | Status | Reason class | Mechanism |
| --- | --- | --- | --- |
| Venture Roll: talk shows the die line and waiting count (9606) | not compared | undecided | existing |
| Venture Roll: menu shows join fee from p2 (9607) | not compared | undecided | existing |
| Venture Roll: manual chapters with time limit minutes (9626-9634) | not compared | undecided | existing |
| Venture Roll: leave ends the event | not compared | undecided | existing |
| Venture Roll: join refused, table full (9623) | not compared | undecided | M2 |
| Venture Roll: join refused, not enough gil (6400) | not compared | undecided | M2 |
| Venture Roll: waiting count line and Esc leaves the table (9608) | not compared | undecided | M2 |
| Venture Roll: start line with minutes (9610) | not compared | undecided | M2 |
| Venture Roll: primary rolls with seat names (9611) | not compared | needs-fix | M1, M3 |
| Venture Roll: double up query and new total (9612/9613) | not compared | undecided | M3 |
| Venture Roll: bust line and bust animation (9614) | not compared | undecided | M3 |
| Venture Roll: holds fast broadcast with seat name (9615) | not compared | needs-fix | M1 |
| Venture Roll: results per seat (9616-9619) | not compared | needs-fix | M1 |
| Venture Roll: draw (9620) | not compared | undecided | existing |
| Venture Roll: winner name, fanfare and gil line (9621/6397) | not compared | needs-fix | M1, M4 |
| Venture Roll: die dropped abort (9622/9625) | not compared | undecided | M2 |
| Venture Roll: seat 0 name after first turn query | not compared | undecided | M1, M5 |
| Venture Roll: same flow at a non-Jeuno table (fee differs) | not compared | undecided | existing |

`needs-fix` marks rows where static reading shows a Kuluu gap (`{sN}` cleared, `0xB4 04` unimplemented, or `qstc` unverified).

## Staging recipe

For a future paired trial on lock server `xi-survey`. Do not run it from this record.

1. Lease the trial account and server with `scripts/lease.py`. Take the server lock with `scripts/synthetic_provider.py lock acquire`.
2. Install overlay `venture-roll-game-table-talk-10073-10075`. Replace its blind presets with the decoded layout.
3. Place the character at Lower Jeuno (-55, 4.999, -69.3, rot 227), per the Bead recipe.
4. Talk preset: `startEvent(10073, p0 = waiting, p1 = size, p2 = fee, p3 = seconds)`. Example: 1, 4, 300, 180.
5. Menu and manual rows need only the talk preset. Leave sends option 1 at end.
6. Scripted `onEventUpdate` replies, one per `0x05B`:
   - Full: p1 = 0, p7 = 4. No gil: p1 = 0, p7 = 5.
   - Waiting: p1 = 1, p0 = count \| capacity << 4 \| minutes << 20.
   - Start: p1 = 2 after a phase 0/1 reply, p0 with minutes in bits 20-23 and per-seat primaries in bits 0-15, own primary in 16-19.
   - Turn: p1 = 2 or 3, p0 = face \| new total << 4 (total 0 = bust).
   - Hold broadcast: p1 = 3, p2 = finished mask << 24.
   - Results: p1 = 4, p2 = mask << 24, p0 = per-seat finals \| winner << 16 \| own win << 20, p6 = pot.
   - Draw: winner = 10. Abort: p1 = 5 or p7 = 1.
7. Send seat names through s2c `0x05D` before the primary-roll reply. A Lua call that emits it is a staging question. LSB names are hints only.
8. Capture Kuluu and reference with the baseline profile. Record messages, query placement, animation timing and packet order.
9. A full 2-player trial needs two leased accounts. Synthetic replies can stand in for the second player.
10. Restore the fixture and release the leases.

## Open questions

1. Which packet carries 9609 (fee placed) and 9624 (no gil)? Static reading finds no event reference.
2. What does `0x05D` hold before +0x28? Only the string area was traced.
3. What is the `REQSET` target `0xFFFFF009`-class selector, and what do tags `0x5f`/`0x60` run?
4. Why does the turn force choice 1 when `L0` = 0? The guard's intent is unclear.
5. Does a cancel on query 9607 or 9612 repeat the menu or end the event? The bytecode repeats; the cancel arm state decides.
6. Does seat 0's name print cut after the first turn query (`L12` overwrite)?
7. What fee does each zone use? Square Enix states 300 to 10,000 gil.
8. How does phase 3 distinguish a bust seat from a hold seat? Both set the finished mask and print 9615.
9. Is `m112` ever played? No reachable path selects it.
10. Does any server state open the event timer? This event never calls `0xB4 0A`.
11. What do error codes p7 = 2 and 3 mean? Both end silently.

## Newly discovered gaps

- Venture Roll exists at 9 tables in 8 more zones (Nashmau, both San d'Oria, Port Bastok, both Windurst, Upper and Port Jeuno). The census lists only Lower Jeuno.
- Dice roll animation (DAT 56745 schedulers) and the win fanfare (`qstc`, DAT 30905) have no census row.
- The generic event timer window "menu    eventtim" (`0xB4 0A`-`0C`) is absent in Kuluu.
- `0xB4 04` string-slot set and `{sN}` event text are absent in Kuluu; event text clears `{sN}`.
