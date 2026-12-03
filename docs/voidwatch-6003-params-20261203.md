# Voidwatch Riftworn Pyxis event 6003 parameters

Bead `kuluu-next-4y3c.1`, gap 235 ("Voidwatch: rift, pyxis rewards and cruor/light lines"). Surveyed 2026-12-03 by survey-4ce9-w31.

## Evidence

- Event DAT: `ROM/20/63.DAT` in the pinned install `build/game-installs/30261102_0`, block 96, actor 17293811 (0x0107e1f3), event 6003 at bytecode offset 1.
- Text DAT: `ROM/24/63.DAT`, entry index = message id, body XOR 0x80.
- Method: a static decode of the bytecode with the opcode sizes of `ffxi-event/src/opcode_meta.rs` and the operand routing of `ffxi-event/src/vm.rs` (`getworkofs`, `op_if`). It is an observable read of the pinned DAT, not a copy of recomp output.
- Not done: a live trace of the reference with the new params. The first live trial is the Q2 leg of the 4y3c runsheet.

## Result

The trigger packet's eight `num[]` values land in Work_Zone slots 2..9. Event 6003 copies them to locals 6..13 and reads nothing else from the trigger.
So the event takes exactly eight parameters, `p0..p7`, and each one is an item id of the reward list. A zero is an empty slot.

| Param | Meaning | Source |
| --- | --- | --- |
| p0..p7 | Item id of reward slot 0..7. 0 = empty slot. | The menu text 11665 lists `{Item:0}`..`{Item:7}` one per row. The bytecode tests each local for zero (offset 0x6c-0xa4). |
| p0 (extra role) | If p0 is one of 11855, 11856, 11857, 11866, 11867, 11868, 18457, 18542, 18904, 19144, 19145, 19174, 19794, a flag is set (subroutine at 0x426). The flag selects the pulse-cell variant. | Bytecode offsets 0x426-0x4fb. The flag sets the event-message parameter `PX[0]` to 1 (offset 0x1ce). |

Behaviour by branch (decoded, not yet observed):

- All eight zero: the event sets the cancel state and ends at once (offsets 0x6c-0xb9 then 0x421). No text. This is the silent result of the earlier zero-parameter fixture.
- At least one nonzero: a loop at 0x196 builds the menu of message 11665 ("Which item will you obtain?", rows: None of them, the items, Relinquish all, Obtain all).
  - Picking an item row: message 11631 ("Obtain this item?") with the chosen id in Work_Zone[2]. With the pulse-cell flag the first prompt is 11666 ("Obtain the X?" Yes, No, Obtain as pulse cell) and notice 11667.
  - Relinquish all: message 11637 ("Relinquish all reward items?", Yes, relinquish. / On second thought...).
  - The chosen option goes back to the server in Work_Zone[1] as the event-finish option. The overlay does not act on it.

## What the event does not read

- No cruor amount, no light/alignment value and no flag param exists in event 6003. Param slot 8 and above are never read (only the write `PX[0]` appears).
- Cruor and alignment text are zone messages that the server sends separately:
  - 11630: `<name> obtains <p0> cruor. (Total: <p1>)`
  - 11633: `<name> obtains the <item p0>!`
  - 11639: `Your attack staggers the fiend! Alignment level increases!` with `Blue p0%, Red p1%, Yellow p2%, White p3%, Green p4%`.
- "Light value" in the Bead is read here as the alignment percentages of 11639 and 11640. This reading is an assumption. The Bead text does not name the message.
- `messageSpecial` carries up to four parameters, so the Green slot (p4) of 11639 stays unset. Cruor lines 12501-12504 (cruor costs) belong to the rift menu events 6000-6002, not 6003.

## Fixtures

- `voidwatch-riftworn-pyxis-6003` (overlay `Riftworn_Pyxis.lua`): successive Talks start 6003 with
  1. p0 = 4112 (one plain item),
  2. p0 = 11856, p1 = 4112 (pulse-cell branch),
  3. all zero (silent baseline).
  Item ids 4112 and 11856 are representative choices. Their names are not decoded here. Record the shown names in the trial.
- `voidwatch-spoils-lines-126` (GM lines): `messageSpecial(11633, 4112)`, `(11630, 50, 1250)`, `(11639, 40, 30, 20, 10)`.

## Open questions

- Which row index the option value of each menu row has in the finish packet. The overlay ignores it.
- Whether the reference and Kuluu show the item names for ids 4112 and 11856 alike.
- Whether the pyxis needs the status line fix from the chunk 2 corrections (`setStatus(2)` then `setStatus(0)`) before it renders.
