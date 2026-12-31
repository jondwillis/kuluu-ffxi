# Lines of the Mog House Moogle (system messages 46 to 99)

Game 30261102_0, texts in file 7031. Static read only. No client ran.

Read from: the Moogle print call `0x100A1860` with all its calls, the general print call `0x100A1AB0` with all its calls,
s2c 0x053 `0x100A2000`, s2c 0x009 `0x100FBE90`, layout and gardening view `0x101D4950`, pot count `0x10208970`,
placement list `0x101F58B0` with its count `0x101F57A0`, and the trip of the Moogle `0x101D69E0` and `0x101D6BA0`.

## Two ways to print

- The Moogle call prints one numbered message with the name of the Moogle as the speaker. It does nothing when no Moogle is in the zone.
- The general call takes a number and its parameters, and prints no speaker for these entries.
- In both, code `17 n` of the text starts motion n of the Moogle.

## Trigger of each message

| Message | Text | Trigger in the client |
| ---: | --- | --- |
| 46 | I'll look after your items | A storage window opens |
| 47, 48, 49 | Delivery Box | None |
| 50 | Chaaange...job! | Change Jobs opens |
| 51 | Choose a flowerpot, kupo! | None. The pot list prints 61, which ends with a full stop |
| 52, 53 | This plant is growing well, or fruiting | None. Examine prints 65 to 74 |
| 54 | You can place new furnishings | Layout opens |
| 55, 56 | Diary, album | None |
| 57 | It's dangerous to pile things so high | None |
| 59 | I can't raise plants without a flowerpot | Gardening: the chosen safe has no placed flowerpot |
| 60 | You have to select "Layout" from the menu | None |
| 61 to 79, 83 to 87, 139 | Gardening | Each step of the Gardening menus |
| 80, 81, 82 | The Moogle goes to the Mog House and comes back | The layout or gardening view opens and closes away from a Mog House |
| 98 | I can't look after any more flowerpots | Layout: a flowerpot is chosen while 10 or more are placed |
| 99 | Don't bring home any more mannequins | Layout: a mannequin is chosen while 8 or more are placed |

- No call of this build has the numbers 47 to 49, 51 to 53, 55 to 57 or 60. The calls with a computed number give other ranges.
  Only the server can show them, with s2c 0x053 or 0x009. Both packets accept any number. LSB has no name for these numbers and sends none.
  Thus no Mog House screen of Kuluu owes one of these lines.
- Kuluu prints the numbers that the server names, without a speaker, as the reference does. It starts no motion for them.

## Gardening without a flowerpot

- The test counts the furnishings of DAT type 12 with the placed bit (extdata byte 1, 0x40) in the chosen safe. The floor does not matter.
- With a count of 0 the client prints 59, opens no pot list and returns to the Mog Menu.
- Kuluu opened an empty pot list with line 61. It now follows the rule.

## Limits of the Layout list

- The count covers Mog Safe and Mog Safe 2 together, and both floors. Type 12 counts as a flowerpot and type 14 as a mannequin, when placed.
- At the limit the line prints and the list stays open. The furnishing is not picked up.
- The refusal does not look at the chosen furnishing itself. A placed flowerpot of the list is refused too. Rearrange has no limit.
- Kuluu follows this rule since 2026-12-30. No trial.

## Not read

- Whether the pot list itself hides pots of another floor. Kuluu shows those of the present floor.
- The screens that open the layout or gardening view away from a Mog House. The menu of a Nomad Moogle has no such row.
