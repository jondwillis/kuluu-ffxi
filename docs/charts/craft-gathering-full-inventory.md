# Gathering with a full inventory chart

Read from game 30261102_0: the zone event files (file id 5820 + zone) and the zone message files (file id 6420 + zone).

## Harvesting, mining and excavation with a full inventory

Scenario: `Harvesting, mining and excavation with a full inventory: result line`.

### Question

A player with a full bag trades the tool to a Harvesting, Mining or Excavation Point.
Which result line does the client show, and does a broken tool or an empty result change it?

### Rule

- The server starts the point's event with three parameters: the item, 1 when the tool broke, and 1 when the bag is full.
- The script turns the player to the point, then tests the full-bag parameter before the other two.
- When it is 1, the script prints one line and ends: "You cannot carry any more items. Your inventory is full."
- So a tool that breaks on a full bag gives no break line. An attempt that finds nothing gives no "unable to" line.
- With room in the bag, the script tests the item first and then the break. The four lines are: nothing found, obtained, broken, obtained and broken.
- Logging uses the same tests in the same order.

### Where it was read

| Point | Zone | Event | Full-bag message |
|---|---|---|---|
| Logging (control, trialled) | 101 East Ronfaure | 901 | 7517 |
| Harvesting | 115 West Sarutabaruta | 901 | 7469 |
| Harvesting | 145 Giddeus | 70 | 7444 |
| Mining | 172 Zeruhn Mines | 165 | 7378 |
| Mining | 196 Gusgen Mines | 11 | 7390 |
| Excavation | 117 Tahrongi Canyon | 901 | 7463 |
| Excavation | 198 Maze of Shakhrami | 60 | 7393 |

The scripts of zones 115, 172, 196 and 117 are byte for byte the same. Only their constants differ: motion, tool item and message ids.
Zones 145 and 198 add one branch for a special item value, "you might need two people". The full-bag test still comes first.
The logging trial fixes the sense of the test: full = 1 printed message 7517, and full = 0 printed the obtained line
(docs/gathering-full-inventory-observations-implement-5f9d-w49-20261228.json).
The server side is the LSB gathering logic. It sets the item to 0 after the event starts, so a full bag gains nothing and the point stays.

### Unknowns

- No trial ran a harvesting, mining or excavation point with a full bag.
- The break on a full bag was not seen on screen. The trial had no broken tool.
- Zones not in the table were not read.
- What a retail server sends for a broken tool on a full bag.
