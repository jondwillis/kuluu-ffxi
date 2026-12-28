# Map refusal on carriers charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Map hotkey on a lift deck

Scenario: `Map hotkey on a lift deck, and whether a map is refused on ships or other lifts`.

### Question

Which test refuses the map, does the map hotkey pass the same test, and on which carriers is it true?

### Rule

- The test is a zone data volume, not an entity kind, a zone id, or a restriction bit.
  Zone files hold oriented boxes with a four-character id. An id whose first character is `@` marks an elevator shaft.
- On each movement update the client takes the player's previous and new positions.
  The player is "on an elevator" when either point lies in an `@` box, or the line between them crosses a box face.
  The update sets or clears one flag on the player actor. Whether a lift platform moves, or is there at all, is not an input.
  The same update places a player in the box at the platform height that the box holds. So a player in the box is on the deck, at any distance before the update.
- A map that an event script opens meets the same test, except for the zone argument of -100 or less.
- `/map` tests in this order, and stops at the first refusal:
  1. Mog House restriction set: "You cannot use that command here."
  2. Map window already open: nothing happens.
  3. Elevator flag set: "You cannot view maps while riding on elevators." No window opens.
  4. No map table row for the zone: "There is no map for this area."
- Command menu > Map skips steps 1 and 2 and calls the same map open. In a Mog House, one state of that menu opens the Mog House window instead.
- The hotkey handler queues the text `/map`, so it gets the same refusals as the typed command.
- The elevator test is in the function that fills the map window. All its callers but one ask for the test.
  The exception is an internal request (mode 7) with no zone. Mode 2 also skips the test: an event script reaches it with a zone argument of -100 or less.
- The game version holds 16 `@` boxes in five zones that it can load. The box is as tall as the shaft, so the refusal holds at each stop and between them.

| Zone | `@` boxes | Box size x, y, z |
|---|---|---|
| 9 Pso'Xja | 11, `@090` to `@09a` | 8 x 50 to 65 x 8, and 16 x 50 x 16 |
| 141 Fort Ghelsba | 1, `@3x0` | 6.0 x 37.2 x 5.8 |
| 143 Palborough Mines | 1, `@3z0` | 6.2 x 44.9 x 5.1 |
| 149 Davoi | 1, `@450` | 6.0 x 18.6 x 5.9 |
| 237 Metalworks | 2, `@6l0` and `@6l1` | 5.2 x 31.5 x 5.2 |

- No other zone refuses with the elevator message. A platform in another zone does not refuse, whatever moves it.
- Ferries, barge and airships do not refuse. Their zones have no `@` box; zones 1 and 223 to 226 have no box data at all.
  Zones 1, 3, 46, 47, 58, 59, 220, 221 and 223 to 228 each have a map table row, so they do not give the "no map" message either.
- Docks do not refuse. Zones 2, 4, 48, 53, 232, 236, 240, 246, 248, 249 and 250 have no `@` box and have map rows.

### Where it was read

- Messages: `ROM/165/70.DAT`, entry `0x61` (elevators), `0x62` (no map), `0x44` (Mog House). Message table `0x10377478`, index `0x1f`, `0x20` and `2`, shown by `f_1012b220`.
- Map window fill `f_101fb060`: elevator test through actor virtual slot `0x19c`, then map row lookup `f_101f8a40` (table `0x103832b8`, 14-byte rows) and the no-map message `f_101f9cc0`.
- Callers of the fill: `f_101f8e20`, `f_101f8ef0`, `f_101f8ff0` (test on) and `f_101fc750` (mode 7, test off). The event path is `f_100b2570` to `f_101f8ef0`.
- Event callers pass request mode 1 or 4 to `f_100b2570`, for example `f_100b9300`, `f_100b9330` and `f_100b9490`.
- Flag getter `f_100a46f0`, actor byte `0x5e2`. Only `f_100a4ed0` sets it, from `f_100c63d0`. Other actor classes return false (`f_10082060`).
- Box search `f_10182b30` to `f_10177bf0` (unit cube of half size 0.5, first id byte `0x40`), face crossing `f_10177e70`.
- Box loader `f_101751e0`: data chunk type `0x36`, header `RID`, 64-byte records; position, rotation and size as floats, id at `0x24`.
- All DAT files of the install were searched for `RID` data with an `@` id. `ROM/0/39.DAT` holds a second Fort Ghelsba copy that no file id names.
- `/map` handler `f_1007d2c0`; command menu `f_10141800`, case at `0x10141a53`; Mog House bit `0x100` read by `f_100f0d90`.
- Hotkey handler `f_101acd40`, action `0xba`, string `/map` at `0x1037bc3c`.

### Unknowns

- Which key or button starts action `0xba`. Its default keyboard entries are empty and it reads an input state word (`f_10124190`).
  A key that opens the map by another route still reaches the fill function.
- Whether the flag changes when a lift moves a player who stands still, or only at the next movement update. The box covers the shaft, so the message is the same.
- The label of the command menu case was not read. It is the only case of that menu that opens the map.
- What the map window shows on a ride zone, and whether a missing map key item changes it. The chart covers the refusal only.
