# Key item page

## Name and description of one key item

Scenario: `Key item page: bead, name, and a description that wraps to the window`.

The Key Items window shows this page after Examine, and opcode 0xCC case 0x20 shows it in an event
([event opcodes](npc-event-opcodes-stepped-over.md)).

Observed in the pinned reference (game 30261102_0, 1280x720), event 5227 of zone 257, key item 2842:

- The window is about 366 by 246 pixels at the upper left. It has no help bar in the event.
- The name stands after the green bead of the lists. Its first letter is a capital.
- The description starts about 46 pixels under the name, left of the name's text, at a pitch of 16 pixels.
- It wraps at word ends to the window. The longest line there has 39 characters.

The text table (file 55695):

- Older descriptions have a line break about every 35 characters, and many start with an empty line.
- Newer ones hold a whole paragraph in one line. 742 of about 3240 have a line over 40 characters, and 418 over 100.
- Wrapped at 40 characters, the tallest has 13 lines.

Not observed: how the reference fits a description of more than about 11 lines. Kuluu lets the window grow.
