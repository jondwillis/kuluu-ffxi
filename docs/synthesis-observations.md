# Crystal synthesis and History: observed specification

This file is the specification that the Kuluu Synthesis route implements.
It collects stored reference observations. It adds no new reference capture.

## Evidence

| Batch | Identity | Scenario | Evidence |
| --- | --- | --- | --- |
| O9 | pin feca21f0, game 30261006_0, baseline | One cancel, one success, History with materials exhausted | `docs/feature-census-october-synthesis.json`, `artifacts/feature-census-o9/` |
| November y | pin 4cb22de, game 30261102_0, baseline | Side menu, crystal list, grid, list hand-off, Cancel | `artifacts/parity-survey-20261111/sheets/y2-4.png`, `y5-7.png`, `y8-11.png`; frames in `ref-sh5/` |
| w4 | pin 4cb22de, game 30261102_0 | Desynthesis failure, skill-up | `artifacts/parity-survey-61fc/w4/pairs/sy4.png`, `sy8.png`, `sy11.png`, `sy16.png` |
| w9, w10 | pin 4cb22de, game 30261102_0 | Empty History; History after one success | `artifacts/parity-survey-61fc/w9/notes.md`, `w10/notes.md`, `w10/ref2/h1.png` to `h9.png` |
| g5 | pin 4cb22de, game 30261102_0 | Empty-grid and wrong-recipe refusals, HQ line | `artifacts/parity-survey-61fc/g5/notes.md`, `g5/ref1/sy0.png` to `sy6.png` |
| f643 | pin 4cb22de, game 30261102_0 | Fire Crystal window | `artifacts/survey-f643/craft/crafter-fire-ok.png` |
| 8409-j | pin 4cb22de1, game 30261102_0 | Skill too low | `docs/craft-commerce-paired-observations-20261128.json` |

## Menu flow

1. Commands page one, row Synthesis. Help: "View the list of synthesis-related options."
2. Enter replaces Commands with the side menu titled Synthesis.
   Rows: Crystal Synthesis ("Expend crystals and synthesize items.") and History ("View the list of previously synthesized items.").
3. Crystal Synthesis opens the crystal list. Title "Items", counter `crystal rows / bag capacity` ("1/30", "4/40", "0/30"), help "Select an item."
   Each crystal stack is one row in bag order. A description box shows the highlighted crystal.
4. Enter on a crystal opens the Synthesis window (menu `tskill1`). Title "Synthesis", help "Select the items you wish to synthesize."
   - Header: crystal icon and action word. Observed words: Wind "Carve", Fire "Heat", Lightning "Split". Other crystals are unobserved.
   - Eight slots, two rows of four. OK above Cancel to their right. The first slot has focus.
   - The inventory list at the right, in bag order. The chosen crystal row and equipped rows are dim. A placed row is orange.
   - An item card below shows the highlighted list row, or the focused slot's item.
5. Enter on a slot moves the hand to the list. Title "Items", help "Select materials for synthesis." The cursor starts on the first row.
   - Enter on a dim row keeps the list, the cursor and the empty slot.
   - Enter on a bright row puts the item in the slot with quantity 1 and returns to the grid on the same slot (O9 `synth-added`).
   - Up on the first row does not wrap. Right pages the list down.
6. Escape in the grid moves the cursor to Cancel, help "Cancel." Further Escape keeps Cancel.
   Enter on Cancel returns to the crystal list. Escape there returns to the side menu.
   Up from Cancel focuses OK, help "Synthesize this combination of items." Right from the fourth slot reaches OK.
7. OK with an empty grid prints "You must specify the correct materials." in chat mode 123. The window stays open on OK.
8. OK with materials closes all synthesis windows to Commands with Synthesis selected.

## Full inventory (kuluu-next-dd51)

Observed 2026-12-23 (reference 4cb22de baseline, game 30261102_0, xi-trial, main bag 30/30).
Items > crystal > Use prints error table entry 140, "Unable to execute that command. Your inventory is full.", in chat mode 123.
No grid opens and the Use menu stays open.
Commands > Synthesis > Crystal Synthesis > crystal prints the same line and stays on the crystal list.

## Server results

The server answers each accepted request. The result is authoritative; the client does not change inventory itself.

| Case | Lines, in order (chat mode) |
| --- | --- |
| Success, skill gain | "&lt;name&gt;'s woodworking skill rises 0.1 points." (129), "You synthesized a piece of arrowwood lumber." (121) |
| HQ1 | "You synthesized 2 pieces of arrowwood lumber." (121) |
| Break | "Synthesis failed. You lost the crystal you were using." (121), "An arrowwood log was lost." (121) |
| Desynthesis success | "You obtained a bronze ingot." (121), no skill-up line (cf72 2026-12-01) |
| Desynthesis failure | "Synthesis failed. You lost the crystal you were using." (121) |
| Another player's success | "&lt;name&gt; synthesized a piece of arrowwood lumber." (121) |
| Another player's desynthesis success | "&lt;name&gt; obtained a bronze ingot." (121) |
| Another player's failure | no line |
| Wrong recipe | "Synthesis canceled. That combination of materials cannot be synthesized." (121) |
| Skill too low | "Synthesis canceled. That formula is beyond your current craft skill level." (121); materials kept |

The skill line is a battle message. The other lines come from install tables that the client composes:

- System-message table (file 7031) entries 160 to 163: "You synthesized ..." with count and item. The entry is 160 plus the HQ grade.
- System-message table entry 169: "You obtained a ..." for the crafter's desynthesis success (result 12).
- System-message table entries 200 to 203 and 205: the same lines for another player, with the crafter's name in text parameter 2. Entry 200 plus the HQ grade is a success. Entry 205 is a desynthesis success. s2c 0x070 carries the name.
- A success prints after the skill-up line that follows it in the datagram (cf72 2026-12-01: both lines in one frame, skill line first). The result effect ends before the packet arrives, so the lines are not held for the animation. A failure prints its result line first and the skill line after.
- System-message table entry 164: "&lt;Article&gt; &lt;item&gt; was lost." once for each broken material.
- Refusal table (file 47) entry 98: "You must specify the correct materials."
- Result table (file 49, `ROM/97/37.DAT` on game 30261102_0) entries 9 to 16. Kuluu maps a result code to the entry whose text equals the server's description of that code:

| Result | Server meaning | Entry |
| --- | --- | --- |
| 1 | Failed | 10 |
| 2 | Interrupted | 12 |
| 3 | Bad recipe | 9 |
| 4 | Canceled | 14 |
| 6 | Skill too low | 13 |
| 7 | Rare item | 16 |
| 14 | Critical interruption | 12 |

An observer receives s2c 0x070 GP_SERV_COMMAND_COMBINE_INF. Its first fields repeat 0x06F (Result, Grade, Count, ItemNo at body offsets 0, 1, 2, 4). The crafter follows the broken materials: UniqueNo u16 at 22, ActIndex u16 at 24, name char[16] at 26.

## Wire formats

These are interoperability contracts. Kuluu encodes them directly.

c2s 0x096 GP_CLI_COMMAND_COMBINE_ASK, 36 bytes with the header:

| Offset | Field |
| --- | --- |
| 0x04 | HashNo u8, sent as 0 |
| 0x05 | padding u8 |
| 0x06 | Crystal u16, the crystal item id |
| 0x08 | CrystalIdx u8, the crystal's main-bag slot |
| 0x09 | Items u8, 1 to 8 |
| 0x0A | ItemNo u16[8], one item id per filled slot |
| 0x1A | TableNo u8[8], the main-bag slot of each ItemNo |
| 0x22 | padding u16 |

s2c 0x06F GP_SERV_COMMAND_COMBINE_ANS, body after the 4-byte header:

| Body offset | Field |
| --- | --- |
| 0 | Result u8 |
| 1 | Grade i8 |
| 2 | Count u8 |
| 4 | ItemNo u16 |
| 6 | BreakNo u16[8] |
| 22 | UpKind i8[4] |
| 26 | UpLevel i8[4] |
| 30 | CrystalNo u16 |
| 32 | MaterialNo u16[8] |

Provenance: the LSB server structures and handlers that the trial server runs.
`vendor/server/src/map/packets/s2c/0x06f_combine_ans.h` is vendored here.
The 0x096 layout, its validation (`Items` from 1 to 8, a known crystal) and the result codes come from the same LSB tree's
`src/map/packets/c2s/0x096_combine_ask.h`, `0x096_combine_ask.cpp` and `src/map/enums/synthesis_result.h`, read in the legacy checkout without change.
Both name atom0s XiPackets `world/client/0x0096` and `world/server/0x006F` as their layout source.
The server needs no other client packet: c2s 0x059 is accepted and ignored.

## History

- The History window is the Synthesis window with the recipe list at the right. Title "Synthesis", help "Synthesize this combination of items."
- Each row is the product's short name ("Arrowwood Lbr."). The card shows the product.
- The grid shows the recipe. A crystal or material that the bag cannot supply carries a red cross. OK is then dim.
- Enter on a row moves focus to OK, dim or not. Enter on a lit OK sends one request. Escape moves focus to Cancel. Enter on Cancel returns to the row.
- Escape on the row returns to the side menu. An empty History shows a blank highlighted row and a dim OK.
- An Options box shows Favorite and Unfavorite. Activation is not observed.

Kuluu fills History from the crystal and materials of each success, desynthesis success and failure result (s2c 0x06F `CrystalNo` and `MaterialNo`).
A failure lists the refuse item the server names (item 29695, "Mangled Mess", card "Refuse from a failed synthesis attempt."). A desynthesis success lists its product.
There is one row for each crystal and material set. A new result replaces its row and moves it to the top (3cb8 re-trial `ref/r47.png`, `r51.png`).
The reference shows the recipe after one success in the same session. Whether it reads the result packet or its own request is not established.
Interrupted results (codes 2 and 14) add no row; the reference is not observed for them.

## Count control (No. of Items)

Observed 2026-12-01 (cf72, `artifacts/synthesis-cf72/notes.md`, `ref/e01.png`, `e02_montage.png`, `g01_montage.png`):

- Enter on a material row that holds two or more units opens menu `itemctrl`. Title "No. of Items", help "Set the number of items." The box "All < n /max > 1" sits at the lower left of the window, left of the item card. The count starts at 1.
- Up adds one and stops at the stack size. Down takes one and stops at 1. Left takes the stack size (All). Right returns to 1.
- Enter puts one slot holding that count, shown as the icon with the number at its corner. The list row turns orange. The hand returns to the slot grid.
- Escape closes the box and the list together. The hand returns to the slot grid and nothing is placed.
- A single unit places at once, with no box.
- Not observed: the cap when other slots already hold units, and the request wire for a count above 1. Kuluu caps the count at the eight request entries and sends one entry for each unit. The LSB handler counts repeated entries of one slot against its quantity (`0x096_combine_ask.cpp`, read in the legacy checkout without change).

## Unresolved

- The action words of Water, Earth, Ice, Light and Dark crystals.
- The count control's cap beside other filled slots, and its request wire.
- Enter on a filled slot, removal of an ingredient, and Escape in the material list.
- Whether interrupted results add rows. The saved History files are in
  [the window key chart](charts/ui-menus-window-key-panes.md#the-saved-history-files).
- Enter on a dim OK.
- The element effect on the crafter (s2c 0x030): the paired timing to 0.1 s. See "Crafter effect and stand-up" below.
- A valid synthesis while engaged.

## Material picker with a filled slot (kuluu-next-zdd.23.5.14)

Paired trial 2026-12-21, evidence `artifacts/implement-3471-w223/` (m*, p*, q*, c* pairs).

- Both clients dim the chosen crystal row in the material picker once a material sits in slot 1. Enter on that row keeps the picker open.
- Other crystal stacks, other elements and logs stay bright and selectable in both. Equipped items (Linkshell) are dim in both.
- Escape closes the picker to the grid on both clients. Escape in the grid moves the hand to Cancel, and Enter on Cancel returns to the crystal list.
- This is the designed rule, so the Bead needed no fix. The earlier report that no key closes the picker missed Escape.
- The reference reopens the picker with the hand on the last cursor row, on the page it showed (kuluu-next-zdd.23.5.15, see "Picker cursor memory" below).

## Crafter effect and stand-up (kuluu-next-zdd.23.5.2, kuluu-next-zdd.23.5.13)

Reference capture (about 5 fps) contact sheet `artifacts/implement-3471-w223/synth1/ref_sheet1.png`, beside a Kuluu key-drive capture sheet `artifacts/implement-3471-w223/kul_sheet.png` (2 fps, debug build; the frame rate fell to 1.4 to 2.7 fps during the capture). Both sheets stamp each frame in seconds from the 0x030 start.
Times are from the s2c 0x030 arrival, read in the Kuluu log (the reference run is timed from the matching 0x030 and 0x070 stamps).

| Event | Reference | Kuluu |
| --- | --- | --- |
| Crafter kneels | at once, about 1.4 s | at once |
| Green ring and swirl start | about 3.3 s | about 3 to 5 s |
| End flash, then stand | flash at about 14.5 s, standing by 15.3 s | result 18.6 s, standing by 19.2 s |
| Pose 5 s after the result | idle standing | idle standing (frame 23.6 s) |

- The kneel-to-idle fix works: Kuluu stands within one frame of the status returning to 0x00 and holds idle five seconds after the result.
- Kuluu ends the swirl without the reference's large green burst at the end. The next check is a paired run with a release build, so the stamps resolve 0.1 s.
- The 0.1 s timing comparison is not met. The reference was sampled at 5 fps and Kuluu at 1.4 to 2.7 fps.

## Timed crafter effect, paired at 15 fps (kuluu-next-zdd.23.5.2)

Trial 2026-12-21, actor implement-3471-w227, evidence `artifacts/implement-3471/synthesis-effect-times/`.
Wind Crystal plus Arrowwood Log (Carve). Reference capture 15 to 16 fps (max gap 0.2 s). Kuluu release build at 9fa048dc5 with `--timing`, key-drive capture 10 fps.
Times are seconds from the s2c 0x030 arrival. The reference stamp is the packet tap `t_mono`. The Kuluu stamp is the `recv` log line, mapped to the capture clock through `t_wall`.
Contact sheets: `sh1a.png`, `sh1b.png` (reference trial 1), `sh2ab.png`, `sh2c.png` (reference trial 2), `shk3.png` (Kuluu). Packet and routine data: `tap1.json`, `tap2.json`, `rt1.jsonl`, `rt2.jsonl`.

| Event | Reference trial 1 | Reference trial 2 | Kuluu |
| --- | --- | --- | --- |
| Crafter starts to kneel | 0.5 | 0.2 | 0.3 |
| Crafter fully kneeling | 1.0 | 0.9 | 0.95 |
| Arms rise, small crystal appears | 3.5 to 4.0 | 3.5 to 3.7 | 3.0 |
| Green ring starts | 4.5 | 4.5 | 3.96 |
| End burst starts | 15.5 | 15.3 | 13.5 |
| End burst peak (full-screen green) | 16.5 | 16.8 | 14.4 |
| End burst gone | 17.0 | 17.5 | 14.8 |
| Crafter starts to stand | 17.5 | 17.7 | 17.1 |
| Standing | 17.9 | 18.3 | 17.6 |
| s2c 0x06F result | 19.4 | 17.7 | not read; server status 0x2c to 0x00 at 17.06 |

Reference effect scheduler routines (trial 2, `rt2.jsonl`, trace clock aligned to the tap `t`; no recomp C was read):

| Time | Routine id | Stage |
| --- | --- | --- |
| 0.0 | `res0` | kneel wait, ends at about 3.0 |
| 3.06 | `frst` | start of the loop, draws the crystal and the green ring |
| 3.37 | `strt` | start effect, steps with opcode 10 then 2 |
| 6.55 to 13.1 | `loop` | the ring repeats, about 2.5 to 3 s each |
| 14.95 | `ednn` | end routine for the type, opcode 10 then opcode 2 steps at 15.0 to 16.5. This draws the large green burst |
| 17.32 | `res2` | the result routine, and the stand |

The scheduler opcodes seen are 0, 1, 2, 3, 5 and 10. Opcode 2 steps carry the effect spawns of `strt` and `ednn`.

Answer:
- The reference draws the end burst. It starts when `ednn` starts, about 14.95 s after 0x030, peaks about 1.5 s later, and ends before the crafter stands. The stand starts about 0.2 to 0.5 s after the burst ends.
- Kuluu draws the end burst too. w223's "no burst" came from the 2 fps debug capture, which missed a burst that lasts about 1.3 s.
- Kuluu runs 0.5 s early at the ring start, 1.8 to 2.4 s early at the burst start, and 0.6 s early at the stand.
- Fix contract: delay the Kuluu end routine to start at 15.0 s after 0x030 (the reference `frst` to `ednn` span, 3.06 to 14.95 s). Keep the stand at the status change to 0x00, so the stand follows the burst. Check with a 15 fps paired capture.

## Picker cursor memory (kuluu-next-zdd.23.5.15)

Paired trial 2026-12-21, evidence `artifacts/implement-3471/picker-memory/` (`c2_*`, `d1_*`, `b1_*`, `b2_*`).
- Place a material from list row 3 (Hume M Gloves) in slot 1, move to slot 2, press Enter. The reference reopens with the hand on row 3. Kuluu reopens on row 0.
- Place row 2 (Hume Tunic), reopen on the next slot. The reference reopens on row 2. Kuluu reopens on row 0.
- Page the list with Right, press Escape, press Enter. The reference reopens on page 2, with the hand on that page's first row. So the reference remembers the last cursor row and the page, whether or not the hand placed a material.
- Fix: `SynthesisGrid.picker_memory` holds the last cursor row. `open_picker` reopens there and keeps the viewport. Escape leaves it alone. Unit tests `the_list_reopens_on_the_row_last_placed_for_any_row` and `the_list_reopens_where_escape_left_the_hand`.

## End burst start depends on the reference frame rate (kuluu-next-zdd.23.5.16)

The reference routine clock advances about 2 ticks for each rendered frame. At the 17 fps of the earlier trial it ran about 52 routine frames a second: `res0` took 155 frames in 3.05 s, `frst` 617 frames in 11.89 s, and `ednn` started 14.95 s after s2c 0x030. Kuluu advances 60 routine frames a second whatever the frame rate. The two lengths are the same in routine frames (145 + 630 against 155 + 617).

Paired re-trial 2026-12-21 at `--timing` (30 fps reference, 13 fps capture), each client stamped from its own 0x030, evidence `artifacts/implement-3471-w227/synthesis-end-burst-fps/` (`shA_ref.png`, `shA_kul.png`, `tap3.json`, `rt3.jsonl`). The Kuluu client was a nearby observer of the crafting reference character.

| Stage, seconds after 0x030 | Reference at 30 fps | Kuluu observer |
| --- | --- | --- |
| Burst starts | 14.5 | 14.5 |
| Burst peak | 15.0 | 15.0 |
| Burst gone | 16.0 | 16.0 |
| Crafter stands | 17.1 to 17.5 | 17.5 |

Answer:
- At the baseline rate the reference starts the end burst at 14.5 s, not 15.0 s, and Kuluu matches it within 0.1 s. The 1.5 s gap in the 17 fps trial came from the reference host's low frame rate, not from Kuluu. No retiming is needed; a 15.0 s constant would make Kuluu late at the baseline rate.
- The crafter's effect is visible to a second Kuluu client at the same times.
- The stage times stay derived from routine data (`res0` length, then `frst` completion).
- Not measured: the ring start (`frst`, `strt`) at 30 fps, and the own-crafter case at 30 fps. Both need a longer capture at 15 fps or more.
