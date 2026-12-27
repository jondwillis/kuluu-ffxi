# Race desk, veteran desk, Mog Garden harvest and Brenner FAQ overlays in one local-server hold

Author: survey-b64a-w12, 2026-12-27. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.27.8.7`, `.24.15.2`, `.27.12.2`.
Pins, profiles and the evidence label are those of [the NPC event overlays runsheet](npc-event-overlays-survey-b64a-w3-20261226.md).
Every "expect" line below is a prediction from a static read. It is not an observation.

## 0. How the branches were decoded

Same method as section 0 of that runsheet. Two additions:

- Message ids of zone 280 come from dialog file id 85615 (`ROM/303/32.DAT`).
- Operand `0x3E` reads the word from operand 1 and the bit number from operand 3, as `ffxi-event/src/vm.rs` does.

## 1. Two premises of the Beads that the event DAT does not support

| Premise | What the DAT holds |
| --- | --- |
| Afdeen event 179 offers the Brenner subjects (`.27.12.2`) | Event 179 has messages 11013 and 11018, travel queries 11019 and 11020, and update option 1. Query 8607 is in event 178 of the same block. It needs no server reply. |
| All three garden actor kinds have a result event (`.24.15.2`) | Furrow blocks hold only Talk, seed Trade and fertilizer Trade events. Harvest is update option 18 inside the Talk event. Groves have results 1033 to 1040, veins 1057 to 1064. |

## 2. Ready branches

| Key | Zone, actor | Gap |
| --- | --- | --- |
| A | 70, 17063941 Alangriche, event 427 | Race desk race run (`.27.8.5`) |
| B | 70, 17063942, 17063944, 17063946 | Veteran service desks (`.27.8.5`) |
| C | 70, 17064070 Laujaquetemps, event 232 | Chocobet cash-in announcement (`.27.6.1`) |
| D | 280, groves, veins and furrows | Mog Garden harvest results (`.24.15`) |
| E | 244, 17776805 Afdeen, event 178 | Brenner instruction subjects (`.27.12`) |

## 3. Setup and first checks (only a server start can validate these)

Follow section 3 of the NPC event overlays runsheet, steps 1 to 3, 5, 7 and 9, with these changes:

- Acquire with `--why overlay --note kuluu-next-f6s0.27.8.7`. Skip its step 4.
- Set `KULUU_TRACE_OUT_IDS=0x05B`.

First checks, in order:

1. Both characters can use `!exec`.
2. Talk on Alangriche after `!exec player:setLocalVar('synE',427)` prints 8978 and opens query 8979. If not, read the map log for a Lua error.
3. Unvalidated until live: every update reply, the chained `startEvent` in a garden finish handler, and event 178 with zero parameters.

If an event stops with no text and no menu, record the last `0x05B` option. Release the character with `!release`.

## 4. Positions

Send the `!pos` line twice after a zone change, 2 s apart, then target the actor and Talk.

| Actor | Line |
| --- | --- |
| Alangriche | `!pos -499.454 0 -371.542 70` |
| Lafaurelle | `!pos -497.6 0 -366.55 70` |
| Zagied | `!pos -496.7 0 -532.79 70` |
| Chualulu | `!pos -138.5 -0.99 -537.48 70` |
| Laujaquetemps | `!pos -311.232 -4 -428 70` |
| Mog Garden first furrow | `!zone 280` then `!pos 3 0.1 2.053 280` |
| Afdeen | `!pos 1.462 0 19.6 244` |

Garden actors are hidden. Run the `setStatus` loop of the registry entry first.

## 5. Ordered inputs and compare points

Compare for every step: lines and order, speaker label, menu rows and order, default cursor, and c2s `0x05B` option.
Selectors hold value + 1, so `synBal` 1001 means 1000 chocobucks. Local variables clear on zoning.

### A. Race desk (set `synE` 427 and `synBal` 1001)

Prediction source: event 427 bytecode in `ROM4/0/75.DAT` block 1 and the overlay replies.

| Step | Input | Expect | Option |
| --- | --- | --- | --- |
| A1 | Talk | 8978, then 8979: 1000 chocobucks and seven rows | 246 |
| A2 | Row 1 (registration) | Card 9013, 9016, 9017 with name Synstar | 6 |
| A3 | Row 2 (item confirmation) | 8984 lists items 1, 2, 27 and 28; Quit ends | none |
| A4 | Talk, row 3 (free run) | Preparations 8989, equipment "None" | 16 with fee in bits 8-31 |
| A5 | Race overview | 8990, 8992, 8993 | 246 |
| A6 | Paddock, first entry | Query 9012 with 8 entries; row 1 is the own card 9014 | 6 |
| A7 | Paddock, Entry No. 2 | Card 9015 with name Synrival, then 9016, 9017 | 7 with entry 1 in bits 16-23 |
| A8 | Jockey orders, Keep pace, Definitely | 9020, 9022; the preparations row then shows "Keep pace" | 4 with 1 in bits 16-31 |
| A9 | Equipment, item 27, Definitely | Preparations 8988 with the item name | 3 with 27 in bits 16-31 |
| A10 | Start race | 9055, then 9447 | 258, then 5 |
| A11 | "Yes, please." | "You have placed third!", then 9040 and the desk closes | 11 |
| A12 | Talk, row 4 (official race) | Preparations for Challenge Race I: card 9001, 9002, fee 9011, paddock with 2 entries | 246 |
| A13 | Start race, "Yes, please." | As A10 and A11 | 514 with race 4 in bits 16-31 |
| A14 | Talk, row 5 (re-run) | 8985, 8986, query 8987 with three races, Quit, Return | none |
| A15 | `synErr` 2, 3, 4, 8, then Start | 9053, 9039, 9054, 9038 | 258 |
| A16 | `synPoll` 2, then Start | 9055, then 9053 | 5 |
| A17 | `synStage` 8 and `synResult` 2, Start, Yes | 9043, 9044, 9045 | 11, then 12 |
| A18 | `synResult` 3, Start, Yes | 9042 | 11 |

Do not answer "No. I've got front-row seats!". The race scene needs s2c `0x069` data that nothing here sends.
The result path reads race data with opcode `0xBF`. With no `0x069` the values are unknown; record what each client shows.

### B. Veteran desks

Set `synNation` to value + 1 of the desk (2, 3 or 4) if the desk refuses the character (9372).

| Step | Input | Expect |
| --- | --- | --- |
| B1 | First Talk on each desk | Event 473, 482 or 491: 9371 and the branch lines that follow |
| B2 | Later Talks | Events 474 to 481 (and the ranges of the other desks) in order |
| B3 | `synE` 479 (488, 497), Talk | Desk greeting and query 8979 with no free run row |

B2 and B3 go past the gap acceptance. Record any event that stops on an unanswered update.

### C. Cash-in announcement

`!exec player:setLocalVar('synCash',1)`, Talk. Expect 9482 and nothing else (block 109, event 232).

### D. Garden harvest (`synS` 1 for groves and veins, `synS` 5 for furrows)

Character needs free bag slots. Prediction source: events 1012, 1017, 1033, 1041 and 1057 in `ROM/303/28.DAT`.

| Step | Input | Expect | Option |
| --- | --- | --- | --- |
| D1 | Talk grove 17924131, "Prune the trees." | 7370, 7372; then the obtained line for item 688; node model depletes; event 1033 runs with no text | update 0, end 0 |
| D2 | Talk grove, "Multiple prunings." | 7545 "1 time", then the same award and result | update 0 |
| D3 | Talk vein 17924139, "Mine it." | 7385, 7387; item 642; event 1057 | update 1, end 1 |
| D4 | Talk furrow 17924128, "Harvest crops.", "Yes." | 7342, 7351; the furrow empties; item 4366; no result event | update 18, end 18 |
| D5 | Talk any node, "Nothing." | No award and no result event | end `0x40000000` |

Compare the item delta with the inventory on both sides. The award, its item and its timing are synthetic.

### E. Brenner FAQ (`synBrenner` 1)

Prediction source: event 178 in zone 244 block 143.

| Step | Input | Expect |
| --- | --- | --- |
| E1 | Talk | 10960, query 10964 with rows Quit, Reserve the Isle (now), Reservation status, FAQ: Reserving, FAQ: What is Brenner?, Official match dates |
| E2 | Down 4, Enter | 11059, then query 8607 with nine rows |
| E3 | Row 1 | 8608 to 8614, then 8607 again |
| E4 | Rows 2 to 8 | 8615-8620, 8621-8622, 8623-8625, 8626-8627, 8628-8631, 8632, 8633-8634 |
| E5 | "Return." | Back to query 10964 |
| E6 | "Quit." | Event ends |

Do not choose "Reserve the Isle (now)" or "Reservation status". Their updates get no reply.

## 6. Restore

As section 6 of the NPC event overlays runsheet. The release removes the database.
On a hold that stays up, set `synE`, `synBrenner`, `synCash`, `synS` and every `syn` selector back to 0, or zone the character.

## 7. Run notes (survey-b64a-w25, 2026-12-27)

Record: [paired observations](../race-garden-brenner-paired-observations-survey-b64a-w25-20261227.json).

- Run: section A steps A1 to A11, section E steps E1 to E4 for subject 1. Sections B, C and D are not run.
- A reference `!exec` with two `setLocalVar` calls did not apply. Set its variables from Kuluu with `GetPlayerByName`, one per line.
- The two characters overlap at the desk. In Kuluu, Tab to Alangriche. In the reference, use `reference_target.py` before each Talk.
- A11 printed the victory line, not the third place line.

## 8. Run notes (survey-b64a-w66, 2026-12-27)

Record: [paired observations](../race-chocobet-brenner-paired-observations-survey-b64a-w66-20261227.json).

- Run: A12 to A18, Chualulu, the undecided ticket, Brenner rows 2 to 8 with E5 and E6, and the Pursuivant return.
- A `!pos` with a zone id clears the local variables, also inside the same zone. Set every `syn` selector after the last `!pos`.
- The clerk overlay now has `synUndecided`. A traded ticket from `!additem 2479` is the last row of the reference Trade list.
- The Kuluu 0x05B trace needs `RUST_LOG=info,map_packet=trace` as well as `KULUU_TRACE_OUT_IDS=0x05B`.
- Subject query 8607 has eight subjects; row 9 is Return.

