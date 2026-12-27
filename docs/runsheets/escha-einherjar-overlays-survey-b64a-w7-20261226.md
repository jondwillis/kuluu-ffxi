# Escha and Einherjar overlays in one local-server hold: Dremi, Geas Fete, Grimslight, chests, Register, Einherjar chambers

Author: survey-b64a-w7, 2026-12-26. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.27.17.2`, `.27.18.2`, `.27.18.3`, `.27.69.2`.
Pins, profiles and the evidence label are those of [the NPC event overlays runsheet](npc-event-overlays-survey-b64a-w3-20261226.md).
Every "expect" line below is a prediction from a static read. It is not an observation.

## 0. How the branches were decoded

Same method as section 0 of that runsheet. Two additions:

- The Escha chest events are 9250, 9251 and 9252 in the player block of zones 288, 289 and 291. No chest actor exists in LSB.
- The overlay starts them on Grimslight. That the client resolves them from the player block there is a prediction.

## 1. Already answered by a matched row (do not re-run)

| Branch | Exact row text |
| --- | --- |
| Grimslight, nothing line 7338 | `Escha - Zi'Tah Grimslight event 900 with zero params prints 'You are unable to procure anything.'` |
| Geas refusal reopens the list | `Geas Fete: ??? Proffer list opens as a long list, Commence battle? Yes/No and refusal reopens the list (synthetic provider)` |
| Geas refusal without a key item | `Geas Fete: refusal without the key item` |
| Zi'Tah accept lines | `Geas Fete: success lines (Zi'Tah ??? key item accepted)` |
| Register menu rows | `Register of Deeds with rdS 1: 'What will you verify?' rows Nothing for now., Notorious monsters defeated., Victory tallies. (synthetic provider)` |
| Tribulens price at the base count | `Affi: Tribulens key item price line and default choice` |
| Two-digit lock menus of field caskets | `Treasure casket combination lock menus` |
| Chamber list, Wing I mask | `Einherjar Smoldering Lamp trade event 2: prompt 8054, three-row menu 8055 (Cancel default) and chamber list 8056 (synthetic provider, not LSB-produced behaviour)` |

## 2. Not producible: propose `retail-only` for this part

| Branch | Exact unknown input |
| --- | --- |
| Escha two-digit lock as a menu flow (7728, 7729 queries of `.27.18.3` chests gap) | No Escha event references 7728 to 7744. Which event id and parameters, if any, the retail server uses for that lock in Escha is unknown. |

The result lines 7730 to 7744 are still compared as zone messages (script C).
The Escha chest lock that the client events do implement is the greater-or-less dial (event 9252, script B).
Gap states are not edited here.

## 3. Ready branches

Script names are `docs/runsheet-scripts/escha-einherjar-overlays-<key>-survey-b64a-w7.jsonl`. Run in table order (four zone changes).

| Key | Zone, actor | Gap (owner) |
| --- | --- | --- |
| `A-grimslight-288` | 288, 17957420 Grimslight | Grimslight event 900 (`.27.18.3`) |
| `B-chests-288` | 288, same actor | Escha chests (`.27.18.3`) |
| `C-chest-lines-288` | 288, no actor | Escha chests result lines (`.27.18.3`) |
| `D-register-288` | 288, 17957450 Register of Deeds | Victory tallies (`.27.18.3`) |
| `E-geas-refusals-288` | 288, 17957437 `???` | refusal lines (`.27.18.2`) |
| `F-geas-ruaun-289` | 289, 17961699 `???` | Ru'Aun proffer and accept (`.27.18.2`) |
| `G-dremi-289` | 289, 17961711 Dremi | three Dremi gaps (`.27.17.2`) |
| `H-geas-reisenjima-291` | 291, 17969965 `???` | Reisenjima proffer and accept (`.27.18.2`) |
| `I1` to `I8` `-einherjar-78` | 78, 17097343 Entry Gate | chamber list and end options (`.27.69.2`) |

Changed overlays: `grimslight-talk-900` (parameters and chest events) and `einherjar-entry-hazhalm` (`synMask`, `synReg`).
`dremi-talk-9700-9704` and `geas-fete-qm-affi-register-9200-9708` are unchanged.

## 4. Setup and first checks (only a server start can validate these)

Follow section 3 of the NPC event overlays runsheet, steps 1 to 3, 5, 7 and 9, with these changes:

- Acquire with `--why overlay --note kuluu-next-f6s0.27.18.3`. `--full` is not needed: no instance or battlefield is entered.
- Skip its step 4. No `char_vars` or `place` staging is needed.
- Set `KULUU_TRACE_OUT_IDS=0x05B`.

First checks, in order:

1. Both characters can use `!exec`. If `!godmode` exists, turn it on in Escha.
2. In zone 288 run `!gfclear go` in each client before `!pos`. Dragons near the `???` points killed characters in an earlier run.
3. Talk on Grimslight prints line 7338. If it does not, read the map log for a Lua load error.
4. `!exec player:setLocalVar('synEv',9251)` then Talk opens "Which item will you obtain?". If not, skip section B and continue with C.
5. In zone 78 the trade opens line 8054. `synMask` and `synReg` skip the enable switch and the mission check.
6. Unvalidated until live: Lua calls in the two changed overlays, the 289 and 291 `???` overlays, and the reply layouts.

If a Talk does nothing while the other client holds the same event, run that script with `--side ref`, then `--side kuluu`.
If a `wait` times out, one message page is probably still up. Press Enter once on both sides and continue.
Capture names tell the step. Record the c2s `0x05B` values from both sides after each script.

## 5. Positions

All staging lines in the scripts are under 129 bytes and are followed by 2 s. Local variables clear on zoning.
Send the `!pos` line twice after a zone change, then target (`reference_target.py --name`, Kuluu `/target`).

| Zone, actor | Line |
| --- | --- |
| 288 Grimslight | `!pos -494.02 -0.34 136.41 288` |
| 288 Register of Deeds | `!pos -357 0.16 -166.5 288` |
| 288 `???` | `!pos -238 0 609.5 288` |
| 289 `???` | `!pos -291.4 -42 -398.6 289` |
| 289 Dremi | `!pos -10 -34 -457 289` |
| 291 `???` | `!pos -640 -39.4 -252.5 291` |
| 78 Entry Gate | `!zone 78` then `!pos 486 -227.6 -20 78` |

## 6. Expectations

Compare for every step: lines and order, speaker label, menu rows and order, default cursor, and c2s `0x05B` option.

### A. Grimslight event 900 (p0 item, p1 key item, p2 full)

| Step | p0, p1, p2 | Line |
| --- | --- | --- |
| A1 | 4096, 0, 0 | 7336 "You successfully procure a fire crystal!" |
| A2 | 4096, 2895, 0 | 7337 procure, but the key item of p1 breaks |
| A3 | 0, 2895, 0 | 7335 breaks. The event names key item 1021 itself, not p1 |
| A4 | 0, 0, 1 | 7339 inventory full |
| A5 | zone messages | 7333 with the articled key item; 7334 "Chance of breaking: 500/10000" |

### B. Chests (events 9251, 9250, 9252)

Item rows: "None of them.", one row per nonzero 16-bit item of p1 and p2, then "Destroy treasure chest.".

| Step | Expect | Option words |
| --- | --- | --- |
| B1 (9251) | 4 items; row 1, item card, 7745, "Obtain this item?" default No; Yes reopens with 3 items; Destroy, 7629 default No; Yes ends | 1, then 3, end `0x40000000` |
| B2 (9250) | Query 7622 "temporary item", 2 item rows, then 1 after the take; None of them ends | 1, end `0x40000000` |
| B3 (9252, p5 1, p6 3, p7 40) | 7727, 7624, menu 7631; dial "Previous: 40 (3 tries left)"; a failed twist prints 7627 and shows "Previous: 50 (2 tries left)" | 65538, 131074, end `0x40000000` |
| B4 (`synUnlock` 1) | The twist unlocks; the item list 7623 follows | 65538 |
| B5 (p6 1) | The only try fails; the event ends | 65538, end `0x40000000` |
| B6 | "Destroy the chest.", 7629; No returns to 7631; Yes ends | 3, end `0x40000000` |

The server order of 7627 and the reply is a probe choice of the overlay.
Scripts B reach the last or first row with eight presses. This assumes the query does not wrap; check the row capture.

### C. Chest lines

Zone messages 7626, 7628, 7630, 7632, 7633, 7730 to 7744 and 7746. Compare text, colour, plural and log mode.
The parameters are probes; `<0c>` pairs should read greater or less, and even or odd.

### D. Victory tallies (p0 high half 7, p2 123, p3 1053699, p5 2)

| Step | p4 | Window 7685 |
| --- | --- | --- |
| D1 | 0 | Monsters 123, notorious 7, Azi Dahaka 3 times, Mireu 2 times |
| D2 | 1 | Azi Dahaka 5 times |
| D3 | 2 | Azi Dahaka 1 time (singular) |

"Go back." returns to 7682. No c2s option before the end.
p4 selects a 10-bit field of p3; the three values show which field each client reads.
Zones 289 and 291 have the same event with Naga Raja and Quetzalcoatl; the gap is closed by one zone plus those names if time allows.

### E. Refusals (Zi'Tah, `gfRefuse` 2 to 10)

Each Yes sends option 2 (level), then option 1 (key item). The reply is `0xFFFFFFFF`, a zone message and the menu again.
Lines: 7689 to 7696 for 2 to 9, and 7718 with the key item for 10. They carry colour code `0x1F 123`.

### F and H. Ru'Aun and Reisenjima

`gfMask` 0 shows every row: 32 in zone 289 and 28 in zone 291, 16 per page, then "Next page." or "Previous page.".
Query ids 7806/7807 (289) and 7833/7834 (291). Commence defaults to No.
Yes sends `2 | level<<16`, then `1 | keyitem<<16`, and the event ends with value 1.
Then lines 7828, 7821 (30 minutes), 7830 in 289; 7855, 7848, 7857 in 291. No monster spawns (`gfPost` 0, no mob id).

### G. Dremi

G0 is manual, once per side: `vsScen` 3, Talk, read the introduction to the menu, Escape. Later Talks are event 9701.

| Step | Stage | Expect |
| --- | --- | --- |
| G1 | `vsNotes` 1052677 | Notes rows: entries 1, 3, 13 and "Next page."; page 2 entry 21 and "Previous page."; 7589 then the item list; an item row prints 7588 with the item card |
| G2 | `vsNotes` 0 | All 21 entries over two pages |
| G3 (9702) | hide 0 | "None." and 12 key items; row 3 ends with 768 |
| G4 (9702) | hide 5 | Rows 1 and 3 hidden; first key item row is entry 2; ends with 512 |
| G5 (9703) | hide `0xFFFFFFF0` | 3 key items (2911, 2913, 2915); row 2 ends with 512 |
| G6 (9703) | hide `0xFFFFFFF4` | Second key item hidden; visible row 2 is entry 3, ends with 768 |
| G7 (9704) | hide `0xFFFFFFF0` | KIs 2912, 2914, 2916; row 3 ends with 768 |
| G8 (9704) | Escape | ends with `0x40000000` |
| G9 to G11 | `vsXTrib` 4, 5, 6 | Tribulens row and 7637 price 1400, 1800, 2600; decline on "Maybe not." |
| G12 | message 7740 | "A new blessing is now in effect for the area." |

After each pick on 9702 to 9704 line 7694 prints. An optional probe is 9703 with hide 0: record what rows 4 and later show.
In G1 and G9 the menu row position assumes rows 1 and 2 are hidden. Check the row capture before trusting the Enter.

### I. Einherjar chamber list

Needs a Smoldering Lamp: `!additem 5413 1` on each character. Run one side at a time, because the gate is busy while a player holds it.
Trade, then run the script while line 8054 is on screen.

- Reference: `python3 scripts/pair_drive.py --ref-port P trade --index 639 --slot <row of the lamp>`. See `scripts/reference_trade.py`.
- Kuluu: agent command `{"cmd":"npc_trade","target_id":17097343,"target_index":639,"offer":[[<inventory slot>,1]]}`.
- If the reference no longer lists the lamp after a run, `!delitem 5413` then `!additem 5413 1`.

| Script | `synMask` | Visible chambers | `synReg`, chamber | Update, then end option |
| --- | --- | --- | --- | --- |
| I1 | 3968 (`0xF80`, Wing II) | 1 to 6 | 4, 4 | 4, 68 |
| I2 | 3968 | 1 to 6 | 3, 6 | 6, 54 |
| I3 | 3072 (`0xC00`, Wing III) | 1 to 9 | 3, 7 | 7, 55 |
| I4 | 3072 | 1 to 9 | 4, 9 | 9, 73 |
| I5 | 2048 (`0x800`) | 1 to 10 (Odin's Chamber) | 4, 10 | 10, 74 |
| I6 | 4096 (no row hidden) | 1 to 11 | 4, 11 | 11, 75 |
| I7 | 4096 | 1 to 11 | 3, 10 | 10, 58 |
| I8 | 4096 | 1 to 11 | 3, 11 | 11, 59 |

Line 8064 prints before the registration wait. The overlay issues no Glowing Lamp, chamber or lockout.
LSB never produces masks `0x800` or `0x000`; the Odin rows are a client-only probe.

## 7. Cleanup

As section 6 of the NPC event overlays runsheet. The release removes the database, so no row restore is needed.

## 8. Run log (survey-b64a-w23, 2026-12-27)

A, B and C are paired; D to I were not run. See `docs/escha-einherjar-paired-observations-survey-b64a-w23-20261227.json`.

Fixes found live, for the next hold:

- Local vars clear on every `!pos`. Send `!pos` before the `setLocalVar` lines.
- Kuluu `/target <name>` takes players only. Talk with agent `{"cmd":"action","target_id":I,"target_index":N,"kind":{"kind":"talk"}}`.
- Reference: run `reference_target.py --name`, then `/target <name>`, then Enter.
- Kuluu at Grimslight: use `!pos -492.8 -0.1 136.76 288`; the sheet position puts it on top of the cleft.
- `pair_drive.py script` `wait menu==query` did not match and ran to its timeout. Use a `sleep` step.
- Loaded host: run captures outside the script; a stall stops the script.
- Start Kuluu with `RUST_LOG=info,map_packet=trace` or `KULUU_TRACE_OUT_IDS` records nothing.

## 9. Run log (survey-b64a-w32, 2026-12-27)

D, E, F, H, G3 to G12 and the lines 7620, 7621 and 7625 are paired and matched. G1, G2 and I1 to I8 were not run.
See `docs/escha-einherjar-paired-observations-survey-b64a-w32-20261227.json`.

Fixes found live, for the next hold:

- E: the reply `0xFFFFFFFF` ends the event on both clients. The list does not reopen, so send one Talk for each `gfRefuse` value.
- G0: send `vsScen` 3 after the zone change has finished, and check that both sides took it. `pair_drive` sends to neither side while the reference zones.
- G0: after one introduction on each side, the next Talk shows the same 9701 menu.
- Query windows show three rows. `menu_stack.top.row` is window-relative on the reference and absolute on Kuluu; keep it out of goldens.
- A long list is faster as one `pair_drive.py script` of `key down down down` and `capture` steps than as separate calls.
