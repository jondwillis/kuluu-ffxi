# Chocobet: static reference research

## Sources

- Bead: `kuluu-next-f6s0.27.6`. Census gap 149: "Chocobet: view odds, purchase a ticket and redeem it".
- Actor: `survey-e1c4-zp`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no lease, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, image base `0x10000000`).
- Installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Recomp read: `generated/all/funcs_012.c` (event VM dispatch and opcode `0x71`), `funcs_036.c` (text-input window).
- Event bytecode was decoded with a scratch disassembler that uses the Kuluu width table (`ffxi-event/src/opcode_meta.rs`). Events 212, 217, 221 and 232 decode with no invalid opcode.
- DATs read from `build/game-installs/30261102_0`:

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 5890 | Event DAT, zone 70 Chocobo Circuit | `ROM4/0/75.DAT` | `8c131c30dedcb8983887c6a80f0b69d6d6b5b0b4a2df3ce48a65f9cf7307b6b4` |
| 6490 | Dialog DAT, zone 70 | `ROM4/1/15.DAT` | `36511a9400d2eef07c88f3c9eb27b031c2991d5096e5ce17566ec683e7990cd9` |
| 73 | Item DAT (general items, Retail2026 layout) | `ROM/118/106.DAT` | `72c1ce149a09aae8710d9fe2df4923948f4674e50f2a8309895ae4b97ede4a23` |

- Prior Kuluu research reused, not repeated:
  - Toteboard packet s2c `0x073`, request c2s `0x09B` and racecard s2c `0x074`: Bead `kuluu-next-f6s0.27.8.1`, commit `2348df29` (fixture `chocobet-odds-0x073`, overlay `chocobet-clerk-talk-212`, lock bundle `kuluu-next-9mxi`).
  - Race broadcast: `docs/chocobo-racing-0x069-research-20261201.md`.
  - Paired captures: `artifacts/chocobet-open94`, `artifacts/chocobet-tote94`, `artifacts/chocobet-retrial94`, `artifacts/chocobet-paddock94`.
- Server scripts are staging and contract hints only, not behaviour authority. They were read from the deployed trial image at `/Users/jon/OrbStack/docker/containers/xi-trial-map-1/server/scripts/globals/hobbies/chocobo_racing/`:

| File | SHA-256 |
| --- | --- |
| `betting.lua` (442 lines) | `26618f9889d30734447bf386d6b0411d0e0f2905e96cd34aa18135361dc78e7c` |
| `toteboard.lua` | `a43573d393575d7c360a306d9ce003b88fadab8158efd7cc6ec2681fc9a09b06` |
| `schedule.lua` | `212039f671e1e3a60eee79185e41552f68ff802a6a38af1895b2d1aabdedfd6a` |

## Findings

### Operand and protocol conventions

- `SENDTAG` (`0x43 00`) sends c2s `0x05B` with the option in `Work_Zone[1]`. `0x43 01` waits for the s2c `0x05C` reply. The reply overwrites param0-7.
- The event end option is `Work_Zone[1]` at `EXECEND`.
- The clerks are actors 17064070-17064089 (event blocks 109-128). This record traces Laujaquetemps, 17064070. Its events are 212 (menu), 217 (closed), 221 (ticket) and 232 (cash-in announcement). Other clerks use their own event numbers with the same layout (LSB hint).

### Event 212: counter menu

1. Start params: p0 bits 0-17 = race number, bits 18-23 = grade (local L18, L17).
2. Message 9449 "I am currently accepting chocobets for the following race:". A second message then uses the computed id L17 with p0 = L18 (open question 2).
3. Query 9450: Visit the paddock / See a list of the chocobos / Check the toteboard / Purchase a chocobet ticket / Get an explanation / Quit.
4. Paddock: query 9012 picks an entry. Option `0 | entry<<3`, `SENDTAG`. Entry text 9451, stats 9452/9453, 9016, weather 9017 and 9454.
5. List (bytecode `0x0494`): option 4, `SENDTAG`, `B4 11 [p7] [p5]` opens the racecard, message 9496, `B4 12` closes it.
6. Toteboard (`0x04d2`): option 4, `SENDTAG`, `B4 0F [p7] [p5]` opens the odds board, message 9455 "The current odds are as follows:", message wait, `B4 10` closes it. The board data path is c2s `0x09B` kind 1 and s2c `0x073` (prior research).
7. Purchase, pair selection: message 9456. Message 9457 "First/Second" with query 9458 (Entry No.1-8 / Quit / Return), asked twice. The picks go to L14 and L15. The same pick twice gives 9459 "already selected".
8. Purchase, odds quote (`0x06c5`): option `1 | L14<<3 | L15<<7`, `SENDTAG`, wait. The client sets p0 = L14+1 and p1 = L15+1. Message 9460: "You have selected Entries No. {p0} and No. {p1}. This pairing will pay back {p2} gil on each quill." p2 comes from the `0x05C` reply. Query 9461 "Proceed?" (default row 1).
9. Purchase, quill count (`0x0708`): message 9462 "100 gil per quill. How many quills...". Then opcode `71 10 00 80` opens a numeric text input. Then `71 11 10 00` waits and stores the number in L16.
10. Quill checks in bytecode: a value above 999 gives 9467 "up to 999 quills" and asks again. Zero gives 9465 and query 9466 "Cancel your bet?". Yes sets option 3 and shows the status lines below, then ends. No asks again.
11. Purchase, total: p1 = L16, p2 = L16 × 100. Message 9463 "{p1} quill(s) brings your total to {p2} gil". Query 9461.
12. Purchase, buy (`0x07a3`): option `2 | L14<<3 | L15<<7 | L16<<11` (quills in bits 11-22), `SENDTAG`, wait. Reply p0:
    - 1: 9464 "Best of luck!"
    - 2: 9469 not accepting.
    - 3: 9489 error.
    - Other values take the option-3 status path: p0 = -1 gives 9469, 0 gives 9480 (last call), n gives 9479 "Only {n} minute(s) remaining".
13. Explanation: query 9470, then messages 9471-9478. 9477 says to bring the ticket to any clerk. 9478 says a winning ticket is valid for one week.

### Option bit layout (c2s `0x05B` option in event 212)

| Bits | Meaning |
| --- | --- |
| 0-2 | Command: 0 paddock, 1 pick, 2 buy, 3 status/leave, 4 board |
| 3-6 | First entry (0-7) |
| 7-10 | Second entry (0-7) |
| 11-22 | Quill count (1-999), buy only |

The LSB `counterOp` table (PADDOCK 0, PICK 1, BUY 2, LEAVE 3, BOARD 4) agrees. That is a hint, not authority.

### Numeric text input, opcode `0x71` subs `0x10`/`0x11`

- Dispatch table `0x100bc960`. Opcode `0x71` enters at `0x100bc617` and calls `0x100b7e10`.
- Sub byte-map `0x100b8374`, jump table `0x100b8320`. Sub `0x10` goes to `0x100b7f4a`. Subs `0x11` and `0x13` go to `0x100b7f90`.
- Sub `0x10` sets flags `0x10480c60` and `0x1048aae0`. It calls `0x10207b50` on the object at `[0x106655bc]` with callback `0x100b83d0`, type = operand + 1, maximum length 8.
- `0x10207b50` opens the menu resource `"menu    passinpu"` (string `0x103865a4`) through `0x1015f920`. Field `+0x14` holds the type, `+0x18` the maximum length.
- Callback `0x100b83d0` copies 16 bytes of entered text to `0x10489890` and clears `0x1048aae0`.
- Sub `0x11` waits while `0x1048aae0` is set. It then converts the text with `atoi` (`0x10313eb2`) and stores the result to its operand.
- The same window serves sub `0x00` (password, type stored as 0, length 16) and sub `0x30` (type operand + 3, length 16).
- Event 212 passes operand 0, so the window type is 1 and the limit is 8 characters. Whether type 1 accepts digits only is open question 1.

#### Subs `0x12`, cancel and prompt type (static, implement-ec11-w4, 2026-12-06)

The pinned `FFXiMain.unpacked.dll` places the same handlers at other addresses.
The 0x71 handler is `0x100b7e10`, the callback `0x100b83d0` and the window opener `0x10206540`.

- Sub `0x12` is 6 bytes: `71 12 <type> <limit>`. The type is work operand +2 plus one. The limit is work operand +4.
  Sub `0x10` is the same with a fixed limit of 8.
- Both open subs set the "input open" flag and yield. Subs `0x11` and `0x13` share one handler.
- When the flag is clear, sub `0x11`/`0x13` converts the 16-byte text buffer with `atoi`, writes work operand +2 and advances 4.
  While the flag is set, it yields in place.
- The callback copies 16 bytes of text into the buffer when it gets a text pointer. With a null pointer it zeroes the buffer.
  Both paths clear the flag. A null result therefore reads as 0 [inf: the Escape path passes null].
- A type of -1 is stored as 0. Types 1 to 5 select resource `0x0B` strings `0xB9`, `0xBE`, `0xB9`, `0xC8` and `0xC9` for the prompt.
  Other types take another prompt path.
- Prompt strings, resolved 2026-12-07 (static reading, Kuluu `0c6f0a75c`): type 1 reads "Enter quill amount:", type 2 "Enter number:", type 4 "Enter password:", type 5 "Enter name:".
  Chocobet passes type 1. The casket, exchange and furnace events pass type 2. The reference showed "Enter quill amount:" and "Enter number:" live in the 2026-12-07 paired trial. The Kuluu label is not yet re-checked live. Digit-only filtering per type and the type-0 label are open.
- The brown casket (zone 101, event 1005) uses `71 12 0380 0480`: type = reference 3 + 1, limit = reference 4.

### Event 221: ticket redemption

- The player trades the ticket to a clerk (c2s `0x036`). The server starts event 221 (LSB hint for the trigger).
- Entry `0x0dc8` calls `0x0c26`. Start param p4 is the ticket status (L21). Option 0. Message 9492 "inquire as to the status of your chocobet ticket".
- Option 1, `SENDTAG`, wait.
- If p7 = 0: message 9493 "top two chocobos were No. {p1} and No. {p2}".
- Status branches (from L21, read before the reply):

| Status | Messages | End option |
| --- | --- | --- |
| 0 | 9489 error | 2 |
| 1 winner | 9483 "worth {p0} gil", query 9484 Collect? Yes / No → 9485 "ticket back" | 1 collect / 2 keep |
| 2 loser | 9486, 9494, query 9495 "processed?" | 3 dispose / 2 keep |
| 3 expired | 9487, 9494, query 9495 | 3 dispose / 2 keep |
| 4 not decided | 9488 "not yet decided" | 2 |

- Reachable opcodes in event 221: 0x01-0x03, 0x1A-0x1E, 0x21, 0x23-0x25, 0x42, 0x43. No sub-family opcode and no text input.

### Events 217 and 232

- 217: message 9481 "currently not accepting chocobets", then end.
- 232: message 9482, the cash-in announcement, then end.

### Ticket item 2479

- Item DAT 73 entry 2479: name "Chocobet Ticket", flags `0x7040` (includes Ex `0x4000`), stack 1, type 17.
- Description: "This CRA-issued ticket is used for selecting the order in which chocobos will place in races. Winning tickets should be taken to the nearest CRA outlet."
- No client string or exdata formatter for race, pair or quills was found. The unpacked DLL has no "quill", "Chocobet" or "Race No" strings. A DAT search found only debug text in `ROM/167/8x-9x`.
- Static result: the client shows only the DAT name and description. A live help-window check must confirm this (open question 3).

### LSB staging contract (hint only)

- Counters: 20 clerks with menu/closed/ticket event numbers and a colour. Laujaquetemps is 212/217/221, colour 0.
- Constants: 100 gil per quill, 999 maximum, 75% payout pool, `NO_BET` 50000, ticket grace 672 races.
- `buyResult`: SOLD 1, CLOSED 2, ERROR 3. `ticketStatus` 0-3 (no 4). `ticketOption`: COLLECT 1, KEEP 2, DISPOSE 3. These agree with the client branches.
- Menu start params: raceId, x/z/y × 1000, rot × 16, 0, weather, colour.
- PICK reply: (slip, 1, odds, odds, 0, 0, weather, colour). p2 is the per-quill payout used by 9460.
- BUY: adds item 2479 with exdata {raceId, raceGrade, pairing L/R, quills}, removes gil, grants the grandstand pass key item. A full inventory gives an item-id reply.
- Trade: if the race is not decided, LSB sends message text `RACE_NOT_DECIDED` and starts no event. The client status 4 branch is therefore unused on LSB.
- Otherwise LSB starts the ticket event with (winnings, raceId, first, second, status). The update reply is (payout, first+1, second+1, second, status, 0, 0, 0). It overwrites p0 with the per-quill payout. Message 9483 reads p0 after the reply, so LSB can show the per-quill value, not the total (open question 4).
- Finish: COLLECT on a winner confirms the trade and adds gil. DISPOSE on a loser or expired ticket confirms the trade. KEEP returns the ticket.

## Kuluu today

- Menu, paddock, list and toteboard dialogue run. The racecard (`B4 11/12`) and odds board (`B4 0F/10`) advance 6 bytes and open no window (`ffxi-event/src/opcode_meta.rs:1527`, `:1536`). Rows `kuluu-next-f6s0.27.45` and `.27.46` already record this as missing.
- Kuluu has no decoder for s2c `0x073`/`0x074` and no sender for c2s `0x09B`.
- `SENDTAG` and the `0x05C` reply are handled (`ffxi-event/src/vm.rs:2183`). The end option is `Work_Zone[1]` (`vm.rs:1924`). Pair selection and the 9460 odds quote should therefore run. Not yet paired.
- Quill entry stops the event. `is_input_wait` marks `0x71` sub `0x11` as an input poll (`opcode_meta.rs:1657`). The sub-family dispatch returns `StepResult::Unimplemented` for it (`vm.rs:3183-3197`). `ffxi-event/src/runner.rs:563` maps that to `DialogStep::Stopped`. `kuluu-session/src/event_dialog.rs:942-962` then logs "event VM stopped mid-dialog; releasing with the cancel line" and ends with end option 0 and an `UnsupportedOpcode` error line.
- Sub `0x10` has a defined width and advances without opening a window. Kuluu has no event text-input window.
- Effect: in Kuluu a player cannot buy a ticket. The event ends at bytecode `0x070c` after the 9462 prompt.
- Of the sub-family opcodes reachable in event 212, only `0x71/0x11` stops the VM. `0x5B`, `0x9D/00`, `0x46`, `0xBA` and `B4 0F-12` have widths.
- Redemption: NPC trade c2s `0x036` is supported (`ffxi-proto/src/map.rs:53`, `kuluu/src/view_native/text_input/trade.rs:742` `AgentCommand::NpcTrade`, `kuluu-session/src/session/codec.rs:246`). Event 221 uses only messages, queries and `SENDTAG`. It is probably drivable now. Not yet paired.
- Item 2479 text comes from the item DAT through the existing item pipeline. Not yet paired.

## Trial recipe

Use the lock server (`server:lock`) and the existing staging recipe `docs/trial-staging-recipes-20261201.json#recipes/chocobo-circuit-grandstand`. That recipe gives a 900 s cycle: bets close at +47 s, the race starts at +359 s and ends at +555 s. Run the reference and Kuluu sides one after the other with one leased character per side.

1. Lease the account, port and server clock with `scripts/lease.py`. Snapshot the character tables (32 tables) before staging.
2. Stage at least 200,000 gil and free inventory slots. Place the character near Laujaquetemps (17064070) before a +0 s slot.
3. Talk to the clerk. Capture 9449/9450. Check the toteboard.
4. Purchase: pick Entry 1, then Entry 1 again (9459), then Entry 2. Capture 9460 with the quoted payout. Choose Proceed.
5. Enter 1000 (expect 9467). Enter 0 (expect 9465/9466), choose No. Enter 1, confirm 9463, buy. Capture 9464.
6. Record the inventory and gil delta, the key item grant, and the item 2479 help text.
7. Repeat the purchase after +47 s. Expect 9469 or the status path.
8. Wait past +555 s. Trade the ticket. Capture 9492, 9493 and the status branch. On a winner, record 9483 p0 against the expected total. Choose Collect, then compare gil. On a loser, test Keep, then trade again and Dispose.
9. Trade a ticket during an undecided race. Record whether the status 4 branch or plain message text appears.
10. Capture c2s `0x05B` options and s2c `0x05C` replies on both sides. Restore the snapshot and release the leases.

## Window presentation

Observed 2026-12-22, pinned reference 4cb22de1, game 30261102_0, baseline profile, 15 FPS, shared trial server, stock LSB counter.
Character Shadecheck, clerk Cadwyn (17064071, colour 1), race 149433 (C3). Evidence: `artifacts/implement-1462-w28/chocobet/`.

Entrant card (`B4 11`), shown while message 9496 is up:

- No title and no countdown. Eight rows in entry order, upper left.
- Columns: entry number on its bib colour; name over `STR END DSC RCP` rank letters; sex mark on the plumage colour; weather icon; up to two ability names stacked; two arrows.
- Bib colours 1-8: white grey, black, red, blue, yellow, green, magenta, tan.
- Rank values 0-7 read F, E, D, C, B, A, S, SS. Colours: F purple, D blue, C cyan, B green, A pale yellow green, S orange, SS red. E was not seen.
- Plumage values 0, 1, 4 drew yellow, black, green. Gender 1 is female.
- Weather preference 0 draws nothing, 1 a flame, 2 a water drop.
- Ability ids 3, 1, 5 read `Burrow`, `Gallop`, `Regen`. Ids 2, 4 and 6 were not seen.
- Order (low nibble of record byte 0) 0 draws two grey up-right arrows, 1 two teal right arrows, 2 a blue down-right and a pink up arrow.
- Temperament, size and the high nibble of byte 0 are not drawn.
- Advancing the dialogue closes the card before the weather line.

Odds board (`B4 0F`), shown while message 9455 is up:

- Title `Chocobo Races`, then the race name and number, then `Betting ends in (m:ss)` right aligned.
- Four columns. Column 1 holds entry 1's pairs; columns 2, 3, 4 stack entries 2 over 7, 3 over 6 and 4 over 5, the lower group bottom aligned.
- Each group has a bib-coloured header; each row has the second entry in a grey blue chip and the odds.
- Footer `Toteboard updated in (m:ss)`, right aligned.
- After the close the countdown line reads `Bet placement closed`, the footer goes and the board stays until the dialogue advances.
- Only the 50000 (orange) tier was seen. `Bet placement ending momentarily` was not seen.

## Board refresh

The board sends c2s `0x09B` (Param = attendant colour, Kind 1) at the open and again while it stays open. The server answers each with s2c `0x073`.
Observed spacing: 30 s until under 3 minutes were left, then 15 s, then 10 s under 1 minute.
The pinned handler's timer (`0x1020abc0`) agrees: 1800, 900 and 600 ticks at 60 per second.
The reference also repeats some requests within 0.5 s, more often late in the run, and after the close it sends several per second.
Kuluu sends one request per period and none after the close.

The entrant card sends one `0x09B` with Kind 2 and gets `0x074` modes 1 to 4.

## Proposed rows

All rows are proposals for family `activities`. The scorecard is not edited. The three existing rows stay in family `npc`: open-counter menu (matched), entrant card (missing, `.27.45`), toteboard (missing, `.27.46`).

| Scenario | Status | Reason class | Mechanism |
| --- | --- | --- | --- |
| Chocobet purchase: quill count numeric entry (`0x71 10/11`) | different | needs-fix | M1 |
| Chocobet purchase: pair selection and duplicate refusal (9456-9459) | open | — | M4 |
| Chocobet purchase: pairing odds quote (9460) and Proceed (9461) | open | — | M4 |
| Chocobet purchase: quill limits (9467; 9465/9466 cancel) | open (blocked by M1) | — | M1, M4 |
| Chocobet purchase: total cost (9463) and result (9464/9469/9489, status lines) | open (blocked by M1) | — | M4 |
| Chocobet purchase: ticket receipt, gil delta and key item | open (blocked by M1) | — | M4 |
| Chocobet ticket: item 2479 help text | open | — | M5 |
| Chocobet redeem: trade inquiry (9492) and result line (9493) | open | — | M4 |
| Chocobet redeem: winner collect or keep (9483-9485) and gil delta | open | — | M4 |
| Chocobet redeem: loser or expired dispose or keep (9486/9487, 9494/9495) | open | — | M4 |
| Chocobet counter: explanation pages (9470-9478) | open | — | M4 |
| Chocobet counter: cash-in announcement (event 232) | open | — | M4 |

Mechanisms, one per independently implementable piece:

- **M1. Event numeric text input.** Implement `0x71` subs `0x10`/`0x11` (and `0x13` for the same wait) in the event VM. Open a shared text-input window owned by a dialog plugin. Return the parsed number to the operand. The mechanism is generic. Other events use the same opcode.
- **M2. Odds board.** c2s `0x09B` kind 1 and s2c `0x073`, drawn on `B4 0F/10`. Existing Bead `kuluu-next-f6s0.27.46`.
- **M3. Racecard.** c2s `0x09B` kind 2 and s2c `0x074`, drawn on `B4 11/12`. Existing Bead `kuluu-next-f6s0.27.45`.
- **M4. Purchase and redeem flow.** Uses only the existing query, `SENDTAG`/`0x05C` and NPC trade paths. Needs a paired trial, no new code expected.
- **M5. Ticket item text.** Item DAT name and description through the existing item help path.
- **Plugin boundary.** A `ChocobetPlugin` owns M2 and M3 and reuses `DialogUiPlugin` and `BaselineEventDialogPlugin`. M1 belongs in the shared event dialog plugin, not in `ChocobetPlugin`.

## Open questions

1. Does window type 1 of `"menu    passinpu"` accept digits only, and what does it show (prompt, caret, limit)? A live reference capture must answer this.
2. What is the race name shown by the computed message id L17 (grade) after 9449? Map grade values to dialog ids.
3. Does the reference show ticket exdata (race, pair, quills) anywhere, for example in the item help window? Static search found no formatter.
4. LSB overwrites p0 with the per-quill payout in the event 221 reply. Does 9483 then show the per-quill value instead of the total? This is a possible LSB defect, not a client fact.
5. LSB never reaches the client status 4 branch (9488). Confirm on the trial whether a trade during an undecided race shows plain text.
6. What do the option 3 (status) and option 4 (board) `0x05C` replies contain?
7. What does opcode `0x42` do at the start of events 212 and 221? Kuluu skips it by width.
